//! `(ProviderId, model, overrides)` → [`ResolvedModel`]: the only place that reads the
//! catalogue, built-ins, custom providers, credentials and endpoint rules (contract
//! `provider-layer.md` § Resolution).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::auth::{CredentialSource, StaticKey};
use super::dialect::DialectKind;
use super::effort::{Effort, Reasoning, Refusals, Target};
use crate::catalogue::data::{Capabilities, Cost};
use crate::config::provider::ProviderId;

/// Where an agent's effective context window came from, shown in agent health.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ContextSource {
    /// The agent's own `context_window`.
    Override,
    Catalogue,
    /// The provider's model listing (OpenRouter, Ollama `/api/show`, …).
    Listing,
    /// Detected from the model name.
    Name,
    Unknown,
}

/// Everything a dialect and `HttpModel` need to talk to one model (data-model §6).
#[derive(Clone)]
pub struct ResolvedModel {
    pub provider: ProviderId,
    pub model: String,
    pub dialect: DialectKind,
    pub base_url: String,
    pub credential: Arc<dyn CredentialSource>,
    /// Extra fixed headers (opencode-go's session id, a custom provider's own headers).
    pub headers: Vec<(String, String)>,
    /// Query parameters on every request (Azure's `api-version`).
    pub query: Vec<(String, String)>,
    pub context_window: Option<u64>,
    pub context_source: ContextSource,
    /// The agent's `max_tokens`: always sent when set.
    pub max_tokens: Option<u64>,
    /// The catalogue's output limit, sent only where the dialect requires a value.
    pub max_output: Option<u64>,
    pub caps: Capabilities,
    pub cost: Option<Cost>,
    /// The backend only answers as a stream (ChatGPT): the body is read as SSE.
    pub stream_required: bool,
    /// Instructions merged ahead of the request's own (ChatGPT's default instructions).
    pub default_instructions: Option<String>,
    /// The thinking fields every request of this model carries.
    pub reasoning: Reasoning,
    /// Where a refused thinking field is remembered.
    pub refusals: Arc<Refusals>,
}

impl std::fmt::Debug for ResolvedModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolvedModel")
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("dialect", &self.dialect)
            .field("base_url", &self.base_url)
            .field("context_window", &self.context_window)
            .field("context_source", &self.context_source)
            .field("max_tokens", &self.max_tokens)
            .field("max_output", &self.max_output)
            .finish_non_exhaustive()
    }
}

impl ResolvedModel {
    /// A model with no credential and no limits, for tests and fixtures.
    #[cfg(test)]
    pub fn test(model: &str) -> Self {
        Self {
            provider: ProviderId::new_static("test"),
            model: model.to_string(),
            dialect: DialectKind::OpenAiChat,
            base_url: "http://127.0.0.1:1".into(),
            credential: StaticKey::none(),
            headers: vec![],
            query: vec![],
            context_window: None,
            context_source: ContextSource::Unknown,
            max_tokens: None,
            max_output: None,
            caps: Capabilities::default(),
            cost: None,
            stream_required: false,
            default_instructions: None,
            reasoning: Reasoning::default(),
            refusals: Default::default(),
        }
    }

    pub fn target(&self) -> Target<'_> {
        Target {
            provider: &self.provider,
            model: &self.model,
            dialect: self.dialect,
            caps: &self.caps,
        }
    }

    /// Whether the model wants the `reasoning_content` it wrote in earlier turns. Only Chat
    /// Completions has the field.
    pub fn reads_reasoning_back(&self) -> bool {
        self.dialect == DialectKind::OpenAiChat
            && self.caps.interleaved.as_deref() == Some("reasoning_content")
    }

    /// Decide the thinking fields for `effort`, from the caps and limits known so far.
    fn plan_reasoning(&mut self, effort: Option<Effort>) {
        self.reasoning =
            self.target()
                .plan(effort, self.max_tokens.or(self.max_output), &self.refusals);
    }
}

// Resolution -------------------------------------------------------------------------------------

use super::auth::{ChatGptAccount, CopilotExchange, KeyStyle};
use crate::catalogue::Catalogue;
use crate::catalogue::builtin::{self, CHATGPT_BASE_URL};
use crate::catalogue::data::{self as catalogue_data, CatalogueModel, Limits, ProviderKind};
use crate::schema::provider::{CustomProtocol, CustomProvider, ProviderCredentials};
use crate::VizierError;

/// The agent's own values, which win over the catalogue's.
#[derive(Debug, Clone, Default)]
pub struct ModelOverrides {
    pub context_window: Option<u64>,
    pub max_tokens: Option<u64>,
    /// `None` leaves the model at its own default.
    pub effort: Option<Effort>,
}

/// Everything `resolve_with` needs, already looked up: the catalogue, the custom provider with
/// this id if there is one, and the provider's credentials (saved, or from the environment).
pub struct ResolveContext<'a> {
    pub catalogue: &'a Catalogue,
    pub custom: Option<&'a CustomProvider>,
    pub credentials: Option<ProviderCredentials>,
    pub http: reqwest::Client,
    /// The SSO provider's role credential. Built by the async caller because producing it reads
    /// the session store; `None` for every other provider and in tests that never reach
    /// the SSO provider.
    pub sso: Option<BedrockCredential>,
}

/// Azure OpenAI's API version when `AZURE_API_VERSION` is unset (rig 0.39's default).
const AZURE_API_VERSION: &str = "2024-10-21";
const CHATGPT_DEFAULT_INSTRUCTIONS: &str = "You are ChatGPT, a helpful AI assistant.";

pub fn not_available(provider: &ProviderId) -> VizierError {
    VizierError(format!(
        "provider \"{provider}\" is not available; pick another provider"
    ))
}

/// Expand `${VAR}` from the environment, or from `extra` (e.g. Azure's resource name taken
/// from a saved endpoint).
fn expand(template: &str, extra: &[(&str, String)]) -> crate::Result<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after
            .find('}')
            .ok_or_else(|| VizierError(format!("bad URL template {template}")))?;
        let name = &after[..end];
        let value = extra
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var(name).ok().filter(|v| !v.is_empty()))
            .ok_or_else(|| VizierError(format!("set {name} to use this provider")))?;
        out.push_str(&value);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Context window and output limit from the catalogue, in the research R8 order: `limit.input`
/// is the real prompt budget where it differs from the context.
fn limits(overrides: &ModelOverrides, limit: Option<&Limits>) -> (Option<u64>, ContextSource, Option<u64>) {
    let catalogue = limit.and_then(|l| l.input.or(l.context));
    let (window, source) = match (overrides.context_window, catalogue) {
        (Some(w), _) => (Some(w), ContextSource::Override),
        (None, Some(w)) => (Some(w), ContextSource::Catalogue),
        (None, None) => (None, ContextSource::Unknown),
    };
    (window, source, limit.and_then(|l| l.output))
}

fn key_style(dialect: DialectKind) -> KeyStyle {
    match dialect {
        DialectKind::Anthropic => KeyStyle::Header("x-api-key"),
        DialectKind::Gemini => KeyStyle::Header("x-goog-api-key"),
        DialectKind::Bedrock => KeyStyle::None,
        _ => KeyStyle::Bearer,
    }
}

fn base(provider: &ProviderId, model: &str, dialect: DialectKind) -> ResolvedModel {
    ResolvedModel {
        provider: provider.clone(),
        model: model.to_string(),
        dialect,
        base_url: String::new(),
        credential: StaticKey::none(),
        headers: vec![],
        query: vec![],
        context_window: None,
        context_source: ContextSource::Unknown,
        max_tokens: None,
        max_output: None,
        caps: Capabilities::default(),
        cost: None,
        stream_required: false,
        default_instructions: None,
        reasoning: Reasoning::default(),
        refusals: Default::default(),
    }
}

fn missing_key(provider: &ProviderId, env: &[String]) -> VizierError {
    let hint = env
        .iter()
        .find(|e| e.contains("KEY") || e.contains("TOKEN"))
        .map(|e| format!(" or set {e}"))
        .unwrap_or_default();
    VizierError(format!(
        "no API key found for provider \"{provider}\": add one in Settings › Providers{hint}"
    ))
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
}

/// The region a Bedrock connection uses: the saved value, then `AWS_REGION`, then
/// `AWS_DEFAULT_REGION`. Never guessed.
pub(crate) fn bedrock_region(
    id: &ProviderId,
    creds: &ProviderCredentials,
) -> crate::Result<String> {
    let region = creds
        .region
        .clone()
        .filter(|r| !r.is_empty())
        .or_else(|| env_non_empty("AWS_REGION"))
        .or_else(|| env_non_empty("AWS_DEFAULT_REGION"))
        .ok_or_else(|| {
            VizierError(format!(
                "no AWS region for \"{id}\": set the region in Settings › Providers, \
                 or set AWS_REGION (or AWS_DEFAULT_REGION)"
            ))
        })?;
    if !crate::llm::bedrock::valid_region(&region) {
        return Err(VizierError(format!(
            "invalid AWS region {region:?} for \"{id}\": use a form like us-east-1"
        )));
    }
    Ok(region)
}

/// The access key pair, refusing a bearer token and an incomplete pair with a message that names
/// what is missing.
pub(crate) fn bedrock_keys(creds: &ProviderCredentials) -> crate::Result<(String, String, Option<String>)> {
    let access = creds.access_key_id.as_deref().filter(|v| !v.is_empty());
    let secret = creds.secret_access_key.as_deref().filter(|v| !v.is_empty());
    let bearer = creds.api_key.as_deref().filter(|v| !v.is_empty());
    if access.is_none() && secret.is_none() && bearer.is_some() {
        return Err(VizierError(
            "Bedrock API keys are not supported; set an access key ID and secret access key \
             (AWS_ACCESS_KEY_ID / AWS_SECRET_ACCESS_KEY)"
                .into(),
        ));
    }
    let access = access.ok_or_else(|| {
        VizierError(
            "no AWS access key ID for \"amazon-bedrock\": set the access key ID in \
             Settings › Providers or set AWS_ACCESS_KEY_ID"
                .into(),
        )
    })?;
    let secret = secret.ok_or_else(|| {
        VizierError(
            "no AWS secret access key for \"amazon-bedrock\": set the secret access key in \
             Settings › Providers or set AWS_SECRET_ACCESS_KEY"
                .into(),
        )
    })?;
    Ok((
        access.to_string(),
        secret.to_string(),
        creds.session_token.clone().filter(|t| !t.is_empty()),
    ))
}

/// The one credential a Bedrock request signs with, whichever Bedrock provider it belongs to:
/// the static pair for `amazon-bedrock`, the role credentials derived from the stored SSO session
/// for `amazon-bedrock-sso`.
#[derive(Clone)]
pub struct BedrockCredential {
    /// The Bedrock region requests go to — never the SSO region.
    pub region: String,
    pub credential: Arc<dyn CredentialSource>,
}

/// The credential both chat and media use for a Bedrock provider, from the saved row.
///
/// This is the one place the static pair and the SSO session differ: everything past it — the
/// dialect, the signer, the endpoint, the path encoding, the error translation — is shared.
pub async fn bedrock_role_credentials(
    deps: &crate::dependencies::VizierDependencies,
    id: &ProviderId,
    profile: Option<&str>,
) -> crate::Result<BedrockCredential> {
    let env = provider_env(&deps.catalogue, id);
    let credentials = crate::provider_keys::resolve_credentials(&deps.storage, id, &env)
        .await
        .map(|(credentials, _)| credentials)
        .unwrap_or_default();
    bedrock_credentials_from(deps, id, &credentials, profile)
}

/// [`bedrock_role_credentials`] over credentials already looked up — an unsaved form's values laid
/// over the stored row, as the Test action has them.
pub fn bedrock_credentials_from(
    deps: &crate::dependencies::VizierDependencies,
    id: &ProviderId,
    credentials: &ProviderCredentials,
    profile: Option<&str>,
) -> crate::Result<BedrockCredential> {
    let region = bedrock_region(id, credentials)?;
    if *id != ProviderId::AMAZON_BEDROCK_SSO {
        let (access_key_id, secret_access_key, session_token) = bedrock_keys(credentials)?;
        return Ok(BedrockCredential {
            credential: super::auth::SigV4Credential::bedrock(
                access_key_id,
                secret_access_key,
                session_token,
                region.clone(),
            ),
            region,
        });
    }

    let required = |value: &Option<String>, what: &str| {
        value
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .ok_or_else(|| {
                VizierError(format!(
                    "the Bedrock (SSO) connection has no {what}; complete it in Settings › \
                     Providers and sign in again"
                ))
            })
    };
    let profile = profile
        .filter(|profile| !profile.is_empty())
        .or(credentials.sso_profile.as_deref().filter(|profile| !profile.is_empty()))
        .map(str::to_string)
        .ok_or_else(|| {
            VizierError(
                "the Bedrock (SSO) connection has no profile name; start a sign-in in Settings › \
                 Providers"
                    .into(),
            )
        })?;
    let sso_region = required(&credentials.sso_region, "SSO region")?;
    if !crate::llm::bedrock::valid_region(&sso_region) {
        return Err(VizierError(format!(
            "invalid SSO region {sso_region:?}: use a form like us-east-1"
        )));
    }
    let target = super::auth::SsoRoleTarget {
        profile,
        account_id: required(&credentials.account_id, "account")?,
        role_name: required(&credentials.role_name, "role")?,
        region: region.clone(),
    };
    let storage: Arc<dyn crate::storage::sso_session::SsoSessionStorage + Send + Sync> =
        deps.storage.clone();
    Ok(BedrockCredential {
        region,
        credential: Arc::new(
            super::auth::SsoRoleCredential::new(
                super::sso::SsoClient::new(deps.http.clone(), &sso_region),
                storage,
                target,
            )
            // A refused credential is reported where health and the provider row read it, and
            // the next successful sign-in clears it.
            .reporting(id.clone(), deps.sso_failures.clone()),
        ),
    })
}

/// Final assembly of a Bedrock model: the dialect was already chosen from the catalogue entry,
/// and everything here is what both Bedrock providers share.
fn resolve_bedrock_wire(
    model: &str,
    region: &str,
    credential: Arc<dyn CredentialSource>,
    mut resolved: ResolvedModel,
) -> ResolvedModel {
    resolved.model = model.to_string();
    resolved.base_url = crate::llm::bedrock::runtime_endpoint(region);
    resolved.credential = credential;
    resolved
}

fn resolve_bedrock(
    model: &str,
    creds: &ProviderCredentials,
    resolved: ResolvedModel,
) -> crate::Result<ResolvedModel> {
    // The static-credentials arm: the SSO row never reaches this function.
    let region = bedrock_region(&ProviderId::AMAZON_BEDROCK, creds)?;
    let (access_key_id, secret_access_key, session_token) = bedrock_keys(creds)?;
    let credential = super::auth::SigV4Credential::bedrock(
        access_key_id,
        secret_access_key,
        session_token,
        region.clone(),
    );
    Ok(resolve_bedrock_wire(model, &region, credential, resolved))
}

/// The SSO twin of [`resolve_bedrock`]: identical dialect, endpoint, signer and errors, with only
/// the credential source replaced.
fn resolve_bedrock_sso(
    model: &str,
    credential: BedrockCredential,
    resolved: ResolvedModel,
) -> ResolvedModel {
    resolve_bedrock_wire(model, &credential.region, credential.credential, resolved)
}

/// Resolve one `(provider, model)` (data-model §6). Custom providers come first, then the
/// catalogue, then the built-ins; anything else is "not available".
pub fn resolve_with(
    ctx: &ResolveContext,
    provider: &ProviderId,
    model: &str,
    overrides: &ModelOverrides,
) -> crate::Result<ResolvedModel> {
    let mut resolved = resolve_route(ctx, provider, model, overrides)?;
    resolved.refusals = ctx.catalogue.refusals().clone();
    resolved.plan_reasoning(overrides.effort);
    Ok(resolved)
}

fn resolve_route(
    ctx: &ResolveContext,
    provider: &ProviderId,
    model: &str,
    overrides: &ModelOverrides,
) -> crate::Result<ResolvedModel> {
    if let Some(custom) = ctx.custom.filter(|c| &c.id == provider) {
        return Ok(resolve_custom(ctx, custom, model, overrides));
    }
    // A built-in that is a second identity of a catalogue provider (the SSO Bedrock one,
    // FR-030) is *not* resolved here: it has the catalogue's entry, so it takes the same
    // dialect, limits and caps from that entry rather than a built-in's defaults.
    if let Some(b) = builtin::builtin(provider).filter(|b| b.model_source.is_none()) {
        return resolve_builtin(ctx, b, model, overrides);
    }
    let Some(p) = ctx.catalogue.provider(provider) else {
        return Err(not_available(provider));
    };
    let entry = p.models.get(model);
    let (dialect, api) = catalogue_data::dialect_for(&p, entry).ok_or_else(|| not_available(provider))?;
    let creds = ctx.credentials.clone().unwrap_or_default();

    let mut resolved = base(provider, model, dialect);
    let (window, source, output) = limits(overrides, entry.map(|m| &m.limit));
    resolved.context_window = window;
    resolved.context_source = source;
    resolved.max_output = output;
    resolved.max_tokens = overrides.max_tokens;
    if let Some(m) = entry {
        resolved.caps = m.caps.clone();
        resolved.cost = m.cost.clone();
    }

    // Bedrock signs with an IAM access key pair and talks to a regional host; it has no
    // `api_key` at all (research R5, contract `provider-layer.md` §4). The SSO provider speaks
    // the identical wire and differs only in where the signing keys come from.
    if dialect == DialectKind::Bedrock {
        if *provider == ProviderId::AMAZON_BEDROCK_SSO {
            // The role credential reads the session store; asked for only once a model is known
            // to exist on this connection, so a missing entry is reported as such.
            let sso = || {
                ctx.sso.clone().ok_or_else(|| {
                    VizierError(
                        "the Bedrock (SSO) connection has no role credential; sign in again in \
                         Settings › Providers"
                            .into(),
                    )
                })
            };
            // An inference-profile ARN names a **saved entry**, and the connection's list is the
            // authority — not the ARN grammar (data-model "agent model selection", FR-030). The
            // stored ARN is what goes to the runtime: unchanged, one encoded path segment, with
            // no foundation-model id substituted for it and no region or account rewritten.
            // A catalogue model id falls through to the catalogue, so both stay
            // selectable on one connection.
            if let Ok(arn) = crate::llm::bedrock::parse_inference_profile_arn(model) {
                let Some(entry) = creds
                    .profiles
                    .iter()
                    .find(|entry| entry.arn.trim() == arn.raw)
                else {
                    return Err(VizierError(
                        super::sso::SsoError::ProfileNotFound { arn: arn.raw }.to_string(),
                    ));
                };
                // FR-028: the entry supplies the limits and capabilities it has, and an unset
                // field stays `None` — unknown to every consumer (checkpointing, attachments,
                // tool warnings), never "unsupported". Nothing is inferred from the ARN and
                // nothing is copied from the catalogue model the entry is priced from,
                // which is why `entry` here is the profile entry and not
                // the catalogue's model of the same name.
                //
                // `limits()` is the same function every other provider goes through, so the
                // agent's own `context_window` still wins over the entry's (`Override`); the
                // entry's value reports as `Catalogue` — the saved selection, as opposed to a
                // detected or listed value.
                let saved_limits = Limits {
                    context: entry.context,
                    input: None,
                    output: entry.output,
                };
                let (window, source, output) = limits(overrides, Some(&saved_limits));
                resolved.context_window = window;
                resolved.context_source = source;
                resolved.max_output = output;
                resolved.caps = Capabilities {
                    tool_call: entry.tool_call,
                    image_input_override: entry.image_input,
                    ..Default::default()
                };
                // `cost` stays `None`: a turn never decides the price, a report does
                // (FR-034a.5, data-model "resolution order for the entry's price").
                return Ok(resolve_bedrock_sso(entry.arn.trim(), sso()?, resolved));
            }
            return Ok(resolve_bedrock_sso(model, sso()?, resolved));
        }
        return resolve_bedrock(model, &creds, resolved);
    }

    let key = creds.api_key.clone().filter(|k| !k.is_empty());
    if key.is_none() && p.kind != ProviderKind::Local {
        return Err(missing_key(provider, &p.env));
    }

    // Endpoint rules that are data on the provider, not branches in a dialect.
    let is_azure_openai = p.npm == "@ai-sdk/azure" && entry.and_then(|m| m.route.as_ref()).and_then(|r| r.api.as_ref()).is_none();
    let resource = creds
        .endpoint
        .as_deref()
        .and_then(|e| reqwest::Url::parse(e).ok())
        .and_then(|u| u.host_str().and_then(|h| h.split('.').next()).map(str::to_string));
    let extra: Vec<(&str, String)> = resource
        .iter()
        .map(|r| ("AZURE_RESOURCE_NAME", r.clone()))
        .collect();

    resolved.base_url = if is_azure_openai {
        let root = match creds.endpoint.as_deref().filter(|e| !e.is_empty()) {
            Some(endpoint) => endpoint.trim_end_matches('/').to_string(),
            None => expand("https://${AZURE_RESOURCE_NAME}.openai.azure.com", &extra)?,
        };
        resolved.query = vec![(
            "api-version".into(),
            std::env::var("AZURE_API_VERSION")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| AZURE_API_VERSION.into()),
        )];
        format!("{root}/openai/deployments/{model}")
    } else {
        let api = api.ok_or_else(|| not_available(provider))?;
        expand(&api, &extra)?
    };

    resolved.credential = if *provider == ProviderId::GITHUB_COPILOT {
        CopilotExchange::new(ctx.http.clone(), key.unwrap_or_default(), resolved.base_url.clone())
    } else if p.npm == "@ai-sdk/azure" && dialect == DialectKind::OpenAiChat {
        StaticKey::shared(KeyStyle::Header("api-key"), key)
    } else {
        StaticKey::shared(key_style(dialect), key)
    };

    // OpenCode Go routes and caches by a session id that stays stable across requests from
    // one client (https://opencode.ai/docs/go/).
    if *provider == ProviderId::OPENCODE_GO {
        resolved.headers.push((
            "x-opencode-session".into(),
            format!("vizier-{}", uuid::Uuid::new_v4()),
        ));
    }
    Ok(resolved)
}

fn resolve_builtin(
    ctx: &ResolveContext,
    b: &builtin::BuiltinProvider,
    model: &str,
    overrides: &ModelOverrides,
) -> crate::Result<ResolvedModel> {
    let dialect = b.dialect.ok_or_else(|| VizierError(format!(
        "\"{}\" is a media provider and can't be used for chat; pick another provider",
        b.id
    )))?;
    let creds = ctx.credentials.clone().unwrap_or_default();
    let mut resolved = base(&b.id, model, dialect);
    resolved.caps = builtin::caps(ctx.catalogue, &b.id, model);
    resolved.context_window = overrides.context_window;
    if overrides.context_window.is_some() {
        resolved.context_source = ContextSource::Override;
    }
    resolved.max_tokens = overrides.max_tokens;
    let configured = creds
        .base_url
        .clone()
        .filter(|u| !u.is_empty())
        .or_else(|| b.default_base_url.map(str::to_string))
        .unwrap_or_default();

    if b.id == ProviderId::CHATGPT {
        let token = creds
            .access_token
            .clone()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| {
                VizierError(
                    "no credentials found for chatgpt: add them in Settings › Providers or set \
                     CHATGPT_ACCESS_TOKEN and CHATGPT_ACCOUNT_ID"
                        .into(),
                )
            })?;
        resolved.credential = ChatGptAccount::new(token, creds.account_id.clone());
        resolved.base_url = if configured.is_empty() {
            CHATGPT_BASE_URL.into()
        } else {
            configured
        };
        resolved.stream_required = true;
        resolved.default_instructions = Some(
            std::env::var("CHATGPT_DEFAULT_INSTRUCTIONS")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| CHATGPT_DEFAULT_INSTRUCTIONS.into()),
        );
        return Ok(resolved);
    }

    resolved.base_url = if b.id == ProviderId::LLAMA_CPP && !configured.trim_end_matches('/').ends_with("/v1") {
        // llama.cpp's server serves the OpenAI API under `/v1`.
        format!("{}/v1", configured.trim_end_matches('/'))
    } else {
        configured
    };
    resolved.credential = StaticKey::shared(key_style(dialect), creds.api_key.clone());
    Ok(resolved)
}

/// A custom provider's model: the operator's row where set, then the first catalogue
/// model with the same id (preferring a provider of the same protocol), then unknown.
fn resolve_custom(
    ctx: &ResolveContext,
    custom: &CustomProvider,
    model: &str,
    overrides: &ModelOverrides,
) -> ResolvedModel {
    let dialect = match custom.protocol {
        CustomProtocol::OpenaiCompatible => DialectKind::OpenAiChat,
        CustomProtocol::Anthropic => DialectKind::Anthropic,
    };
    let row = custom.models.iter().find(|m| m.id == model);
    let borrowed: Option<CatalogueModel> = ctx.catalogue.find_model_by_id(model, Some(dialect));

    let mut limit = borrowed.as_ref().map(|m| m.limit.clone()).unwrap_or_default();
    let mut caps = borrowed.as_ref().map(|m| m.caps.clone()).unwrap_or_default();
    // How thinking is asked for belongs to the server, not to the model id it serves.
    caps.reasoning_options.clear();
    caps.interleaved = None;
    if let Some(row) = row {
        if row.context.is_some() {
            limit.input = None;
            limit.context = row.context;
        }
        if row.output.is_some() {
            limit.output = row.output;
        }
        caps.tool_call = row.tool_call.or(caps.tool_call);
        caps.reasoning = row.reasoning.or(caps.reasoning);
        if row.image_input.is_some() {
            caps.image_input_override = row.image_input;
        }
    }

    let mut resolved = base(&custom.id, model, dialect);
    let (window, source, output) = limits(overrides, Some(&limit));
    resolved.context_window = window;
    resolved.context_source = source;
    resolved.max_output = output;
    resolved.max_tokens = overrides.max_tokens;
    resolved.caps = caps;
    // The same answer a usage report gives: the maker's price first, then this
    // protocol's, borrowed from the same model id.
    resolved.cost = ctx
        .catalogue
        .price(
            &custom.id,
            &crate::catalogue::aggregate::Query {
                model,
                kind: crate::schema::usage::UsageKind::Text,
                has_tokens: true,
                prefer: Some(dialect),
            },
        )
        .price
        .and_then(|p| p.tokens);
    resolved.base_url = custom.base_url.clone();
    resolved.headers = custom
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    resolved.credential = StaticKey::shared(key_style(dialect), custom.api_key.clone());
    resolved
}

/// What only the provider itself can say, asked once before a model is built.
///
/// The context window, when neither the agent nor the catalogue gives one: Ollama's `/api/show`,
/// or the model listing (OpenRouter and many OpenAI-compatible servers report `context_length`,
/// Gemini `inputTokenLimit`), within 5s. And for Ollama, when an `effort` is chosen, the levels
/// the model takes. Never fails; the caller falls back to name detection.
pub async fn fill_from_provider(
    resolved: &mut ResolvedModel,
    http: &reqwest::Client,
    effort: Option<Effort>,
) {
    let mut shown = None;
    if resolved.dialect == DialectKind::Ollama && (resolved.context_window.is_none() || effort.is_some()) {
        let show = super::dialect::ollama::show(http, &resolved.base_url, &resolved.model).await;
        if let Some(show) = show {
            resolved.caps.reasoning_options = show.reasoning_options;
            shown = show.context;
        }
        resolved.plan_reasoning(effort);
    }
    if resolved.context_window.is_some() {
        return;
    }
    let found = match resolved.dialect {
        DialectKind::Ollama => shown,
        // Catalogue limits are authoritative; there is no model listing to ask.
        DialectKind::Bedrock => None,
        _ => {
            let model = super::build(
                resolved.clone(),
                http.clone(),
                crate::schema::agent::CompletionRetryConfig::default(),
            );
            match tokio::time::timeout(std::time::Duration::from_secs(5), model.list_models()).await {
                Ok(Ok(models)) => models
                    .into_iter()
                    .find(|m| m.id == resolved.model)
                    .and_then(|m| m.context),
                Ok(Err(e)) => {
                    tracing::debug!(provider = %resolved.provider, "model listing for the context window failed: {e}");
                    None
                }
                Err(_) => {
                    tracing::debug!(provider = %resolved.provider, "model listing for the context window timed out");
                    None
                }
            }
        }
    };
    if let Some(window) = found {
        resolved.context_window = Some(window);
        resolved.context_source = ContextSource::Listing;
    }
}

/// The env vars a provider's credentials may come from: the catalogue's, or a built-in's, plus
/// any names only the resolver knows about (Bedrock's session token and default region).
pub fn provider_env(catalogue: &Catalogue, provider: &ProviderId) -> Vec<String> {
    let mut env: Vec<String> = catalogue
        .provider(provider)
        .map(|p| p.env)
        .or_else(|| builtin::builtin(provider).map(|b| b.env.iter().map(|e| e.to_string()).collect()))
        .unwrap_or_default();
    env.extend(
        crate::provider_keys::extra_env(provider)
            .iter()
            .map(|name| name.to_string()),
    );
    env
}

/// [`resolve_with`] after looking up this provider's custom definition and credentials.
pub async fn resolve(
    deps: &crate::dependencies::VizierDependencies,
    provider: &ProviderId,
    model: &str,
    overrides: &ModelOverrides,
) -> crate::Result<ResolvedModel> {
    use crate::storage::provider::CustomProviderStorage;

    let custom = deps
        .storage
        .get_custom_provider(provider)
        .await
        .map_err(|e| VizierError(e.to_string()))?;
    let env = provider_env(&deps.catalogue, provider);
    let credentials = crate::provider_keys::resolve_credentials(&deps.storage, provider, &env)
        .await
        .map(|(c, _)| c);
    // The SSO credential reads the session store, so it is produced here and handed to the
    // synchronous resolver; every other provider carries `None`.
    let sso = if *provider == ProviderId::AMAZON_BEDROCK_SSO {
        Some(bedrock_credentials_from(
            deps,
            provider,
            credentials.as_ref().unwrap_or(&ProviderCredentials::default()),
            None,
        )?)
    } else {
        None
    };
    resolve_with(
        &ResolveContext {
            catalogue: &deps.catalogue,
            custom: custom.as_ref(),
            credentials,
            http: deps.http.clone(),
            sso,
        },
        provider,
        model,
        overrides,
    )
}

#[cfg(test)]
mod resolve_tests {
    use super::*;
    use crate::catalogue::data::parse;
    use crate::schema::provider::{CustomModel, ProfileEntry};

    fn catalogue() -> Catalogue {
        Catalogue::new(
            parse(
                br#"{
          "anthropic": {"id": "anthropic", "name": "Anthropic", "npm": "@ai-sdk/anthropic", "env": ["ANTHROPIC_API_KEY"], "models": {
            "claude-x": {"id": "claude-x", "tool_call": true, "modalities": {"input": ["text", "image"]},
                         "limit": {"context": 200000, "output": 64000}, "cost": {"input": 3, "output": 15}}
          }},
          "openai": {"id": "openai", "name": "OpenAI", "npm": "@ai-sdk/openai", "models": {
            "gpt-5": {"id": "gpt-5", "limit": {"context": 400000, "input": 272000, "output": 128000}}
          }},
          "routed": {"id": "routed", "name": "Routed", "npm": "@ai-sdk/openai-compatible", "api": "https://r.test/v1", "models": {
            "claude-x": {"id": "claude-x", "provider": {"npm": "@ai-sdk/anthropic", "api": "https://r.test/anthropic/v1"}}
          }},
          "azure": {"id": "azure", "name": "Azure", "npm": "@ai-sdk/azure", "env": ["AZURE_RESOURCE_NAME", "AZURE_API_KEY"], "models": {
            "gpt-4o": {"id": "gpt-4o", "limit": {"context": 128000}}
          }},
          "lmstudio": {"id": "lmstudio", "name": "LM Studio", "npm": "@ai-sdk/openai-compatible", "api": "http://127.0.0.1:1234/v1", "models": {}},
          "amazon-bedrock": {"id": "amazon-bedrock", "name": "Amazon Bedrock", "npm": "@ai-sdk/amazon-bedrock",
            "env": ["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_REGION", "AWS_BEARER_TOKEN_BEDROCK"],
            "models": {"amazon.nova-lite-v1:0": {"id": "amazon.nova-lite-v1:0", "tool_call": true,
              "modalities": {"input": ["text", "image"]}, "limit": {"context": 300000, "output": 10000}}}}
        }"#,
            )
            .unwrap(),
        )
    }

    fn ctx<'a>(c: &'a Catalogue, creds: Option<ProviderCredentials>) -> ResolveContext<'a> {
        ResolveContext {
            catalogue: c,
            custom: None,
            credentials: creds,
            http: reqwest::Client::new(),
            sso: None,
        }
    }

    fn key(k: &str) -> Option<ProviderCredentials> {
        Some(ProviderCredentials {
            api_key: Some(k.into()),
            ..Default::default()
        })
    }

    fn id(s: &str) -> ProviderId {
        ProviderId::new(s.to_string()).unwrap()
    }

    #[test]
    fn context_window_order_is_override_then_input_then_context() {
        let c = catalogue();
        let none = ModelOverrides::default();
        let r = resolve_with(&ctx(&c, key("k")), &id("openai"), "gpt-5", &none).unwrap();
        assert_eq!((r.context_window, r.context_source), (Some(272000), ContextSource::Catalogue));
        let r = resolve_with(&ctx(&c, key("k")), &id("anthropic"), "claude-x", &none).unwrap();
        assert_eq!(r.context_window, Some(200000));
        let r = resolve_with(
            &ctx(&c, key("k")),
            &id("anthropic"),
            "claude-x",
            &ModelOverrides {
                context_window: Some(50000),
                max_tokens: None,
                effort: None,
            },
        )
        .unwrap();
        assert_eq!((r.context_window, r.context_source), (Some(50000), ContextSource::Override));
        let r = resolve_with(&ctx(&c, key("k")), &id("anthropic"), "unlisted", &none).unwrap();
        assert_eq!((r.context_window, r.context_source), (None, ContextSource::Unknown));
    }

    #[test]
    fn max_output_comes_from_the_catalogue_and_max_tokens_from_the_agent() {
        let c = catalogue();
        let r = resolve_with(
            &ctx(&c, key("k")),
            &id("anthropic"),
            "claude-x",
            &ModelOverrides {
                context_window: None,
                max_tokens: Some(1000),
                effort: None,
            },
        )
        .unwrap();
        assert_eq!(r.max_output, Some(64000));
        assert_eq!(r.max_tokens, Some(1000));
        assert_eq!(r.base_url, "https://api.anthropic.com/v1");
        assert_eq!(r.caps.image_input(), Some(true));
        assert!(r.cost.is_some());
    }

    #[test]
    fn a_route_override_picks_the_dialect_and_url() {
        let c = catalogue();
        let r = resolve_with(&ctx(&c, key("k")), &id("routed"), "claude-x", &ModelOverrides::default()).unwrap();
        assert_eq!(r.dialect, DialectKind::Anthropic);
        assert_eq!(r.base_url, "https://r.test/anthropic/v1");
    }

    #[test]
    fn azure_builds_the_deployment_url() {
        let c = catalogue();
        let creds = Some(ProviderCredentials {
            api_key: Some("k".into()),
            endpoint: Some("https://myres.openai.azure.com/".into()),
            ..Default::default()
        });
        let r = resolve_with(&ctx(&c, creds), &id("azure"), "gpt-4o", &ModelOverrides::default()).unwrap();
        assert_eq!(r.base_url, "https://myres.openai.azure.com/openai/deployments/gpt-4o");
        assert_eq!(r.query[0].0, "api-version");
        assert_eq!(expand("https://${X}.test", &[("X", "abc".into())]).unwrap(), "https://abc.test");
        assert!(expand("https://${VZT_SURELY_UNSET}.test", &[]).is_err());
    }

    #[test]
    fn unknown_unsupported_and_keyless_providers_are_refused() {
        let c = catalogue();
        let err = resolve_with(&ctx(&c, None), &id("galadriel"), "m", &ModelOverrides::default()).unwrap_err();
        assert_eq!(err.0, "provider \"galadriel\" is not available; pick another provider");
        assert!(resolve_with(&ctx(&c, None), &id("anthropic"), "claude-x", &ModelOverrides::default()).is_err());
        // Local catalogue providers need no key.
        assert!(resolve_with(&ctx(&c, None), &id("lmstudio"), "x", &ModelOverrides::default()).is_ok());
    }

    fn bedrock() -> ProviderId {
        ProviderId::AMAZON_BEDROCK
    }

    fn bedrock_creds(region: Option<&str>) -> ProviderCredentials {
        ProviderCredentials {
            access_key_id: Some("AKIATEST".into()),
            secret_access_key: Some("secret".into()),
            region: region.map(str::to_string),
            ..Default::default()
        }
    }

    /// Save, clear and restore the AWS variables a Bedrock resolution reads, so a developer's
    /// own credentials never decide what the tests see.
    struct AwsEnv {
        saved: Vec<(&'static str, Option<String>)>,
    }

    impl AwsEnv {
        fn cleared() -> Self {
            let names = [
                "AWS_REGION",
                "AWS_DEFAULT_REGION",
                "AWS_ACCESS_KEY_ID",
                "AWS_SECRET_ACCESS_KEY",
                "AWS_SESSION_TOKEN",
                "AWS_BEARER_TOKEN_BEDROCK",
            ];
            let saved = names.iter().map(|n| (*n, std::env::var(n).ok())).collect();
            for name in names {
                // SAFETY: serialized by `tests_support::env_lock`; restored on drop.
                unsafe { std::env::remove_var(name) };
            }
            Self { saved }
        }
    }

    impl Drop for AwsEnv {
        fn drop(&mut self) {
            for (name, value) in &self.saved {
                // SAFETY: as above.
                match value {
                    Some(value) => unsafe { std::env::set_var(name, value) },
                    None => unsafe { std::env::remove_var(name) },
                }
            }
        }
    }

    #[test]
    fn bedrock_resolves_the_regional_endpoint_limits_and_capabilities() {
        let c = catalogue();
        let r = resolve_with(
            &ctx(&c, Some(bedrock_creds(Some("us-east-1")))),
            &bedrock(),
            "amazon.nova-lite-v1:0",
            &ModelOverrides::default(),
        )
        .unwrap();
        assert_eq!(r.dialect, DialectKind::Bedrock);
        assert_eq!(r.base_url, "https://bedrock-runtime.us-east-1.amazonaws.com");
        assert_eq!(r.context_window, Some(300000));
        assert_eq!(r.context_source, ContextSource::Catalogue);
        assert_eq!(r.max_output, Some(10000));
        assert_eq!(r.caps.image_input(), Some(true));
        assert!(r.headers.is_empty() && r.query.is_empty());
        assert!(!r.stream_required);
        // The id is never rewritten, cross-region prefixes included.
        let r = resolve_with(
            &ctx(&c, Some(bedrock_creds(Some("us-east-1")))),
            &bedrock(),
            "us.anthropic.claude-haiku-4-5-20251001-v1:0",
            &ModelOverrides::default(),
        )
        .unwrap();
        assert_eq!(r.model, "us.anthropic.claude-haiku-4-5-20251001-v1:0");
        assert_eq!(r.base_url, "https://bedrock-runtime.us-east-1.amazonaws.com");
    }

    #[test]
    fn bedrock_region_comes_from_the_setting_then_the_environment() {
        let _env = crate::tests_support::env_lock();
        let _aws = AwsEnv::cleared();
        let c = catalogue();
        let resolve = |creds: Option<ProviderCredentials>| {
            resolve_with(
                &ctx(&c, creds),
                &bedrock(),
                "amazon.nova-lite-v1:0",
                &ModelOverrides::default(),
            )
        };

        let err = resolve(None).unwrap_err().0;
        assert!(err.contains("no AWS region"), "{err}");
        assert!(err.contains("AWS_REGION") && err.contains("AWS_DEFAULT_REGION"), "{err}");

        // No saved value: AWS_DEFAULT_REGION, then AWS_REGION wins over it.
        // SAFETY: serialized by `env_lock` and restored by `AwsEnv`.
        unsafe { std::env::set_var("AWS_DEFAULT_REGION", "ap-southeast-2") };
        assert_eq!(
            resolve(Some(bedrock_creds(None))).unwrap().base_url,
            "https://bedrock-runtime.ap-southeast-2.amazonaws.com"
        );
        // SAFETY: as above.
        unsafe { std::env::set_var("AWS_REGION", "eu-west-1") };
        assert_eq!(
            resolve(Some(bedrock_creds(None))).unwrap().base_url,
            "https://bedrock-runtime.eu-west-1.amazonaws.com"
        );

        // The saved region wins over both.
        assert_eq!(
            resolve(Some(bedrock_creds(Some("us-west-2"))))
                .unwrap()
                .base_url,
            "https://bedrock-runtime.us-west-2.amazonaws.com"
        );

        // A malformed region is refused before any request.
        let err = resolve(Some(bedrock_creds(Some("not-a-region"))))
            .unwrap_err()
            .0;
        assert!(err.contains("invalid AWS region"), "{err}");
        assert!(err.contains("not-a-region"), "{err}");
    }

    #[test]
    fn bedrock_refuses_a_bearer_token_and_an_incomplete_pair() {
        let _env = crate::tests_support::env_lock();
        let _aws = AwsEnv::cleared();
        let c = catalogue();
        let resolve = |creds: ProviderCredentials| {
            resolve_with(
                &ctx(&c, Some(creds)),
                &bedrock(),
                "amazon.nova-lite-v1:0",
                &ModelOverrides::default(),
            )
        };

        let bearer = ProviderCredentials {
            api_key: Some("AWS_BEARER".into()),
            region: Some("us-east-1".into()),
            ..Default::default()
        };
        let err = resolve(bearer).unwrap_err().0;
        assert!(err.contains("Bedrock API keys are not supported"), "{err}");
        assert!(err.contains("AWS_ACCESS_KEY_ID") && err.contains("AWS_SECRET_ACCESS_KEY"), "{err}");

        let mut half = bedrock_creds(Some("us-east-1"));
        half.secret_access_key = None;
        let err = resolve(half).unwrap_err().0;
        assert!(err.contains("secret access key"), "{err}");
        assert!(err.contains("AWS_SECRET_ACCESS_KEY"), "{err}");

        let mut half = bedrock_creds(Some("us-east-1"));
        half.access_key_id = None;
        let err = resolve(half).unwrap_err().0;
        assert!(err.contains("access key ID"), "{err}");
        assert!(err.contains("AWS_ACCESS_KEY_ID"), "{err}");

        // A complete pair with an optional session token resolves.
        let mut complete = bedrock_creds(Some("us-east-1"));
        complete.session_token = Some("token".into());
        assert!(resolve(complete).is_ok());
    }

    #[test]
    fn builtins_resolve_with_their_defaults() {
        let c = catalogue();
        let r = resolve_with(&ctx(&c, None), &ProviderId::OLLAMA, "llama3.2", &ModelOverrides::default()).unwrap();
        assert_eq!((r.dialect, r.base_url.as_str()), (DialectKind::Ollama, "http://localhost:11434"));
        let r = resolve_with(&ctx(&c, None), &ProviderId::LLAMA_CPP, "m", &ModelOverrides::default()).unwrap();
        assert_eq!(r.base_url, "http://localhost:8080/v1");
        let r = resolve_with(&ctx(&c, None), &ProviderId::DUMMYPLUG, "any-model", &ModelOverrides::default()).unwrap();
        assert_eq!(r.dialect, DialectKind::OpenAiChat);
        assert_eq!(r.base_url, "http://127.0.0.1:9998/v1");
        let creds = Some(ProviderCredentials {
            base_url: Some("http://configured.test/v1".into()),
            ..Default::default()
        });
        let r = resolve_with(&ctx(&c, creds), &ProviderId::DUMMYPLUG, "alias", &ModelOverrides::default()).unwrap();
        assert_eq!(r.base_url, "http://configured.test/v1");
        let creds = Some(ProviderCredentials {
            access_token: Some("t".into()),
            ..Default::default()
        });
        let r = resolve_with(&ctx(&c, creds), &ProviderId::CHATGPT, "gpt-5.4", &ModelOverrides::default()).unwrap();
        assert!(r.stream_required);
        assert_eq!(r.base_url, CHATGPT_BASE_URL);
        assert!(resolve_with(&ctx(&c, None), &ProviderId::ELEVENLABS, "x", &ModelOverrides::default()).is_err());
    }

    /// The pay-as-you-go endpoint would bill outside the subscription.
    #[test]
    fn the_byteplus_agent_plan_resolves_to_its_own_endpoint() {
        let c = Catalogue::standard(crate::catalogue::seed::load_seed());
        let overrides = |effort| ModelOverrides { effort: Some(effort), ..Default::default() };
        let id = ProviderId::BYTEPLUS_AGENT_PLAN;
        let r = resolve_with(&ctx(&c, key("k")), &id, "seed-2.0-lite", &overrides(Effort::High)).unwrap();
        assert_eq!(r.dialect, DialectKind::OpenAiChat);
        assert_eq!(r.base_url, "https://ark.ap-southeast.bytepluses.com/api/plan/v3");
        assert_eq!(r.context_window, Some(256_000));
        let mut body = serde_json::json!({});
        r.reasoning.apply(&mut body);
        assert_eq!(body, serde_json::json!({"thinking": {"type": "enabled"}, "reasoning_effort": "high"}));

        let r = resolve_with(&ctx(&c, key("k")), &id, "seed-2.0-lite", &overrides(Effort::Off)).unwrap();
        let mut body = serde_json::json!({});
        r.reasoning.apply(&mut body);
        assert_eq!(body, serde_json::json!({"thinking": {"type": "disabled"}}));

        assert!(resolve_with(&ctx(&c, None), &id, "seed-2.0-lite", &ModelOverrides::default()).is_err());
    }

    #[test]
    fn dummyplug_url_environment_override_uses_the_normal_base_url_field() {
        // SAFETY: this unique test variable is removed immediately after resolution.
        unsafe { std::env::set_var("DUMMYPLUG_URL", "http://env.test/v1"); }
        let env = crate::provider_keys::credentials_from_env(
            &ProviderId::DUMMYPLUG,
            &["DUMMYPLUG_URL".into()],
        ).unwrap().0;
        let c = catalogue();
        let r = resolve_with(&ctx(&c, Some(env)), &ProviderId::DUMMYPLUG, "dummyplug", &ModelOverrides::default()).unwrap();
        assert_eq!(r.base_url, "http://env.test/v1");
        unsafe { std::env::remove_var("DUMMYPLUG_URL"); }
    }

    #[test]
    fn a_custom_model_fills_in_from_the_catalogue() {
        let c = catalogue();
        let custom = CustomProvider {
            id: id("home"),
            name: "Home".into(),
            protocol: CustomProtocol::Anthropic,
            base_url: "http://10.0.0.5/v1".into(),
            api_key: Some("k".into()),
            headers: [("x-extra".to_string(), "1".to_string())].into(),
            models: vec![CustomModel {
                id: "claude-x".into(),
                output: Some(8192),
                image_input: Some(false),
                ..Default::default()
            }],
            models_fetched_at: None,
        };
        let context = ResolveContext {
            custom: Some(&custom),
            ..ctx(&c, None)
        };
        let r = resolve_with(&context, &id("home"), "claude-x", &ModelOverrides::default()).unwrap();
        assert_eq!(r.dialect, DialectKind::Anthropic);
        assert_eq!(r.context_window, Some(200000), "from the catalogue");
        assert_eq!(r.max_output, Some(8192), "from the row");
        assert_eq!(r.caps.image_input(), Some(false), "the row wins");
        assert_eq!(r.caps.tool_call, Some(true), "filled in");
        assert_eq!(r.headers, vec![("x-extra".into(), "1".into())]);

        let r = resolve_with(&context, &id("home"), "own-model", &ModelOverrides::default()).unwrap();
        assert_eq!(r.context_window, None);
    }
    // ---- Amazon Bedrock (SSO): the saved entry is the model

    const SSO_ARN: &str =
        "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc123";

    /// A saved SSO connection: the five non-secret fields, a Bedrock region, and the entries.
    fn sso_creds(profiles: Vec<ProfileEntry>) -> ProviderCredentials {
        ProviderCredentials {
            start_url: Some("https://acme.awsapps.com/start".into()),
            sso_region: Some("us-east-1".into()),
            account_id: Some("123456789012".into()),
            role_name: Some("BedrockOperator".into()),
            sso_profile: Some("acme-bedrock".into()),
            region: Some("us-east-1".into()),
            profiles,
            ..Default::default()
        }
    }

    /// The role credential the SSO branch needs; the value itself is never used by resolution.
    fn sso() -> BedrockCredential {
        BedrockCredential {
            region: "us-east-1".into(),
            credential: StaticKey::none(),
        }
    }

    fn sso_context<'a>(c: &'a Catalogue, profiles: Vec<ProfileEntry>) -> ResolveContext<'a> {
        ResolveContext {
            sso: Some(sso()),
            ..ctx(c, Some(sso_creds(profiles)))
        }
    }

    #[test]
    fn a_saved_arn_is_the_model_string_and_one_encoded_path_segment() {
        let c = catalogue();
        let entry = ProfileEntry {
            arn: SSO_ARN.into(),
            name: Some("Acme Prod — Claude".into()),
            ..Default::default()
        };
        let context = sso_context(&c, vec![entry]);
        let r = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            SSO_ARN,
            &ModelOverrides::default(),
        )
        .unwrap();

        // The ARN, unchanged: no foundation-model id substituted, no region or account rewritten.
        assert_eq!(r.model, SSO_ARN);
        assert_eq!(r.dialect, DialectKind::Bedrock);
        assert_eq!(r.base_url, "https://bedrock-runtime.us-east-1.amazonaws.com");

        // One path segment: `aws_uri_encode` turns the ARN's `:` and `/` into `%3A`/`%2F`, so the
        // path has the three slashes of `/model/{id}/converse` and no more.
        let path = crate::llm::bedrock::model_path(&r.model, "converse");
        assert_eq!(
            path,
            format!("/model/{}/converse", crate::llm::bedrock::aws_uri_encode(SSO_ARN))
        );
        assert_eq!(
            path.matches('/').count(),
            3,
            "the ARN is one segment, not a path: {path}"
        );
        assert!(!path.contains("application-inference-profile/"), "{path}");
        assert!(path.contains("%2F") && path.contains("%3A"), "{path}");
    }

    #[test]
    fn a_well_formed_arn_that_is_not_saved_is_refused_by_the_list_not_the_grammar() {
        let c = catalogue();
        let unknown =
            "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/not-saved";
        let context = sso_context(
            &c,
            vec![ProfileEntry {
                arn: SSO_ARN.into(),
                ..Default::default()
            }],
        );
        let error = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            unknown,
            &ModelOverrides::default(),
        )
        .unwrap_err()
        .0;
        assert!(error.contains("no inference profile"), "{error}");
        assert!(error.contains(unknown), "{error}");

        // A saved entry still resolves, and so does a catalogue model on the same connection:
        // the grammar decides which path is taken, the list decides whether the ARN may run.
        let context = sso_context(
            &c,
            vec![ProfileEntry {
                arn: SSO_ARN.into(),
                ..Default::default()
            }],
        );
        assert_eq!(
            resolve_with(
                &context,
                &ProviderId::AMAZON_BEDROCK_SSO,
                SSO_ARN,
                &ModelOverrides::default()
            )
            .unwrap()
            .model,
            SSO_ARN
        );
        let r = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            "amazon.nova-lite-v1:0",
            &ModelOverrides::default(),
        )
        .unwrap();
        assert_eq!(r.model, "amazon.nova-lite-v1:0");
        assert_eq!(r.context_window, Some(300000), "from the catalogue entry");
    }

    #[test]
    fn an_entry_supplies_its_own_limits_and_the_agent_override_still_wins() {
        let c = catalogue();
        let entry = ProfileEntry {
            arn: SSO_ARN.into(),
            context: Some(200_000),
            output: Some(64_000),
            tool_call: Some(true),
            image_input: Some(false),
            // The pair sits on a catalogue model with limits of its own; they must not show up.
            model: Some("amazon.nova-lite-v1:0".into()),
            ..Default::default()
        };
        let context = sso_context(&c, vec![entry]);
        let r = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            SSO_ARN,
            &ModelOverrides::default(),
        )
        .unwrap();
        assert_eq!(r.context_window, Some(200_000), "the entry's own context window");
        assert_eq!(r.max_output, Some(64_000), "the entry's own output limit");
        assert_eq!(r.caps.tool_call, Some(true));
        assert_eq!(r.caps.image_input(), Some(false));
        assert_eq!(r.cost, None, "a turn never decides the price (FR-034a.5)");

        // FR-028's order: agent override, then the entry.
        let overridden = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            SSO_ARN,
            &ModelOverrides {
                context_window: Some(50_000),
                max_tokens: Some(1_000),
                effort: None,
            },
        )
        .unwrap();
        assert_eq!(
            (overridden.context_window, overridden.context_source),
            (Some(50_000), ContextSource::Override)
        );
        assert_eq!(overridden.max_output, Some(64_000), "the entry's output still applies");
        assert_eq!(overridden.max_tokens, Some(1_000));
    }

    #[test]
    fn an_unset_entry_field_is_unknown_and_never_copied_from_the_paired_model() {
        let c = catalogue();
        let entry = ProfileEntry {
            arn: SSO_ARN.into(),
            // Paired with a catalogue model that carries 300 000 context, a 10 000 output limit,
            // tool calling and image input. None of it may be copied onto the entry, and nothing
            // may be inferred from the ARN.
            model: Some("amazon.nova-lite-v1:0".into()),
            ..Default::default()
        };
        let context = sso_context(&c, vec![entry]);
        let r = resolve_with(
            &context,
            &ProviderId::AMAZON_BEDROCK_SSO,
            SSO_ARN,
            &ModelOverrides::default(),
        )
        .unwrap();
        assert_eq!(
            (r.context_window, r.context_source),
            (None, ContextSource::Unknown),
            "unknown, not unsupported and not the paired model's window"
        );
        assert_eq!(r.max_output, None);
        assert_eq!(r.caps.tool_call, None);
        assert_eq!(r.caps.image_input(), None);
        assert_eq!(r.cost, None);
    }

    /// T044: a price is a fact a report states, never an input to a
    /// turn. [`ResolveContext`] carries the catalogue, the connection's credentials and the role
    /// credential — no pricer and no entry price — so an entry with nothing to price from, a
    /// pairing the catalogue has since dropped, and a hand-entered price all build the same
    /// model, with `cost` `None` in every case. Only `usage::Pricer` prices a row, afterwards.
    #[test]
    fn a_missing_or_stale_price_never_blocks_a_turn() {
        use crate::service::catalogue::{entry_pricing, EntryPricing};

        let c = catalogue();
        let hand = Cost { input: 2.0, output: 8.0, cache_read: None, cache_write: None };
        let entry = |model: Option<&str>, price: Option<Cost>| ProfileEntry {
            arn: SSO_ARN.into(),
            name: Some("Acme Prod — Claude".into()),
            model: model.map(str::to_string),
            price,
            ..Default::default()
        };

        // The three absences a settings row names, each genuinely unpriced before resolving:
        // nothing paired, a pairing the catalogue no longer lists, a pairing it lists unpriced.
        let nothing_paired = entry(None, None);
        let gone = entry(Some("anthropic.claude-3-5-sonnet-20240620-v1:0"), None);
        let no_figure = entry(Some("amazon.nova-lite-v1:0"), None);
        assert!(matches!(entry_pricing(&c, &nothing_paired), EntryPricing::NotSet));
        assert!(matches!(
            entry_pricing(&c, &gone),
            EntryPricing::NotResolved { in_catalogue: false, .. }
        ));
        assert!(matches!(
            entry_pricing(&c, &no_figure),
            EntryPricing::NotResolved { in_catalogue: true, .. }
        ));

        let resolved = |entry: &ProfileEntry| {
            let context = sso_context(&c, vec![entry.clone()]);
            resolve_with(
                &context,
                &ProviderId::AMAZON_BEDROCK_SSO,
                SSO_ARN,
                &ModelOverrides::default(),
            )
            .expect("pricing never refuses a turn (FR-034a.5)")
        };
        let shape = |r: &ResolvedModel| {
            (
                r.provider.to_string(),
                r.model.clone(),
                r.dialect,
                r.base_url.clone(),
                r.context_window,
                r.max_output,
                r.caps.tool_call,
                r.cost.clone(),
            )
        };

        let unpriced: Vec<ResolvedModel> =
            [&nothing_paired, &gone, &no_figure].into_iter().map(resolved).collect();
        for r in &unpriced {
            assert_eq!(r.model, SSO_ARN, "the saved ARN is still the model");
            assert_eq!(r.cost, None, "an absent price is `None`, never 0 (FR-034b)");
        }
        // The three absences are one outcome at resolution: same provider, ARN, dialect, endpoint
        // and limits. The pairing is a reporting detail, so a stale one changes nothing here.
        assert_eq!(shape(&unpriced[0]), shape(&unpriced[1]));
        assert_eq!(shape(&unpriced[0]), shape(&unpriced[2]));

        // A hand-entered price resolves identically, to the same `None` cost: the path never
        // consults `entry_pricing`, which is exactly why no price can block a turn.
        let priced = resolved(&entry(Some("amazon.nova-lite-v1:0"), Some(hand)));
        assert_eq!(shape(&priced), shape(&unpriced[0]));
    }

}
