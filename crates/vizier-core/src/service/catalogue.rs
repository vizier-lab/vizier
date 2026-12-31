//! The catalogue (contract `http-api.md` § Catalogue): providers and models for the pickers.
//! Any signed-in person can read it; the refresh operations need `settings:providers`. No
//! secret is ever returned.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Local};
use serde::Serialize;

use crate::{
    auth::Principal,
    catalogue::{
        Catalogue, POPULAR, ProviderListing, ProviderOrigin,
        builtin::CredentialField,
        data::{Capabilities, CatalogueModel, Cost, Limits, ModelStatus, ProviderKind},
        seed,
    },
    config::provider::ProviderId,
    dependencies::VizierDependencies,
    llm::{DialectKind, Effort, effort::Target},
    schema::{Collection, CollectionKind, CustomProvider, ProfileEntry, RealModel},
    service::ServiceError,
    storage::{
        agent::AgentStorage,
        collection::CollectionStorage,
        provider::{CustomProviderStorage, ProviderStorage},
    },
};

pub use crate::catalogue::RefreshStatus;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct CatalogueStatus {
    /// `bundled` (the build-time seed) or `cached` (a refreshed copy).
    pub source: String,
    pub fetched_at: DateTime<Local>,
    pub checked_at: Option<DateTime<Local>>,
    pub refresh: RefreshStatus,
    pub provider_count: usize,
    pub model_count: usize,
    /// Every catalogue source, in registration order. The fields above stay
    /// models.dev's, so existing readers keep working.
    pub sources: Vec<SourceStatus>,
}

// One catalogue source's snapshot and refresh state. A plain comment: a doc
// comment would become the schema's description.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    /// `bundled` (the build-time seed) or `cached` (a refreshed copy).
    pub origin: String,
    pub fetched_at: DateTime<Local>,
    pub checked_at: Option<DateTime<Local>>,
    pub model_count: usize,
    /// Upstream entries left out because their names did not map onto vizier's ids.
    pub unmapped: u32,
    /// `None` for a source that never refreshes (vizier's own price table).
    pub refresh: Option<RefreshStatus>,
}

fn origin(o: crate::catalogue::data::SnapshotOrigin) -> String {
    match o {
        crate::catalogue::data::SnapshotOrigin::Bundled => "bundled".into(),
        crate::catalogue::data::SnapshotOrigin::Cached => "cached".into(),
    }
}

pub fn status(deps: &VizierDependencies) -> CatalogueStatus {
    let data = deps.catalogue.snapshot();
    let refresh = crate::catalogue::refresh::status(deps);
    let sources = deps
        .catalogue
        .sources()
        .iter()
        .map(|s| {
            let d = s.data();
            let refresh = if s.id() == crate::catalogue::SourceId::MODELS_DEV {
                Some(refresh.clone())
            } else {
                s.refresh_state().map(|r| r.status(&deps.config.catalogue))
            };
            SourceStatus {
                id: s.id().to_string(),
                name: s.name().to_string(),
                origin: origin(d.origin),
                fetched_at: d.fetched_at,
                checked_at: d.checked_at,
                model_count: d.model_count(),
                unmapped: d.unmapped,
                refresh,
            }
        })
        .collect();
    CatalogueStatus {
        source: origin(data.source),
        fetched_at: data.fetched_at,
        checked_at: data.checked_at,
        refresh,
        provider_count: data.providers.len(),
        model_count: data.model_count(),
        sources,
    }
}

/// One OpenRouter media capability's listing (spec 028, contract `media-catalogue-api.md`).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct MediaModels {
    pub capability: crate::catalogue::media::MediaCapability,
    /// `bundled` (the embedded seed) or `cached` (a refreshed copy).
    pub source: String,
    pub fetched_at: DateTime<Local>,
    pub checked_at: Option<DateTime<Local>>,
    /// The documented default voice; `Some` for speech, `None` otherwise.
    pub default_voice: Option<String>,
    pub refresh: RefreshStatus,
    pub models: Vec<crate::catalogue::media::MediaModelSummary>,
}

impl MediaModels {
    pub fn build(deps: &VizierDependencies, capability: crate::catalogue::media::MediaCapability) -> Self {
        use crate::catalogue::data::SnapshotOrigin;
        use crate::catalogue::media;
        let list = deps.catalogue.media_list(capability);
        MediaModels {
            capability,
            source: match list.source {
                SnapshotOrigin::Bundled => "bundled".into(),
                SnapshotOrigin::Cached => "cached".into(),
            },
            fetched_at: list.fetched_at,
            checked_at: list.checked_at,
            default_voice: capability.default_voice().map(str::to_string),
            refresh: media::status(deps, capability),
            models: media::listing(capability, &list.models),
        }
    }
}

pub const UNKNOWN_CAPABILITY: &str = "capability must be one of: speech, transcription, image";

pub fn parse_capability(value: &str) -> Option<crate::catalogue::media::MediaCapability> {
    crate::catalogue::media::MediaCapability::parse(value)
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Connection {
    /// `connected`, `missing` or `unreachable`.
    pub status: String,
    /// `saved`, `env:NAME`, or `null` (a local provider, or none found).
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ProviderSummary {
    pub id: ProviderId,
    pub name: String,
    pub origin: ProviderOrigin,
    pub kind: ProviderKind,
    pub dialect: Option<DialectKind>,
    pub logo: Option<String>,
    /// The logo has its own colours; don't invert it on a dark theme.
    pub logo_full_color: bool,
    pub model_count: usize,
    pub connection: Connection,
    pub env: Vec<String>,
    pub fields: Vec<CredentialField>,
    /// One of the providers vizier supported before the catalogue.
    pub popular: bool,
    /// Where requests go by default (may hold `${VAR}`); custom providers: their base URL.
    pub endpoint: Option<String>,
    /// The provider's documentation page.
    pub doc: Option<String>,
    /// The in-form setup guide, when this provider has one (Amazon Bedrock today).
    pub guide: Option<crate::catalogue::guide::ProviderGuide>,
}

impl ProviderSummary {
    /// Whether an agent's chat model can be chosen from this provider now.
    pub fn can_chat(&self) -> bool {
        (self.origin == ProviderOrigin::Collection && self.model_count > 0)
            || (self.dialect.is_some()
                && self.kind != ProviderKind::Media
                && (self.connection.status == "connected" || self.kind == ProviderKind::Local))
    }
}

/// Providers whose credentials a media or embedding feature uses (data-model §8).
const MEDIA_PROVIDERS: &[&str] = &[
    "openai", "google", "togetherai", "github-copilot", "groq", "mistral", "cohere",
    "openrouter", "huggingface", "xai", "elevenlabs", "voyageai", "hyperbolic", "ollama",
    "amazon-bedrock", "amazon-bedrock-sso", "venice", "byteplus-agent-plan",
];

pub fn logo_url(id: &str) -> Option<String> {
    seed::seed_logo(id).map(|_| format!("/api/v1/catalogue/logos/{id}.svg"))
}

/// A logo drawn in its own colours. The others are drawn in `currentColor`, which an `<img>`
/// renders black, so the WebUI inverts them on a dark theme.
pub fn logo_full_color(id: &str) -> bool {
    seed::seed_logo(id).is_some_and(|svg| {
        !svg.windows(b"currentColor".len()).any(|w| w == b"currentColor")
    })
}

/// Connection state for every listed provider, from one read of the saved rows plus the
/// environment.
pub async fn connections(
    deps: &VizierDependencies,
    listings: &[ProviderListing],
) -> HashMap<ProviderId, Connection> {
    let saved: HashSet<ProviderId> = deps
        .storage
        .list_providers()
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.credentials.is_empty())
        .map(|e| e.id)
        .collect();
    listings
        .iter()
        .map(|p| {
            let connection = if p.origin == ProviderOrigin::Custom {
                Connection {
                    status: "connected".into(),
                    source: saved.contains(&p.id).then(|| "saved".into()),
                }
            } else if saved.contains(&p.id) {
                Connection {
                    status: "connected".into(),
                    source: Some("saved".into()),
                }
            } else {
                match crate::provider_keys::credentials_from_env(&p.id, &p.env) {
                    Some((_, origin)) => Connection {
                        status: "connected".into(),
                        source: Some(origin.label()),
                    },
                    None => Connection {
                        status: "missing".into(),
                        source: None,
                    },
                }
            };
            (p.id.clone(), connection)
        })
        .collect()
}

pub async fn provider_summaries(deps: &VizierDependencies) -> Vec<ProviderSummary> {
    let custom = deps.storage.list_custom_providers().await.unwrap_or_default();
    let listings = deps.catalogue.providers(&custom);
    let mut connections = connections(deps, &listings).await;
    let snapshot = deps.catalogue.snapshot();
    let mut out: Vec<ProviderSummary> = listings
        .into_iter()
        .map(|p| {
            let entry = snapshot.providers.get(&p.id);
            let endpoint = custom
                .iter()
                .find(|c| c.id == p.id)
                .map(|c| c.base_url.clone())
                .or_else(|| entry.and_then(|e| e.api.clone()))
                .or_else(|| crate::catalogue::data::default_base_url(&p.id).map(String::from))
                .or_else(|| {
                    crate::catalogue::builtin::builtin(&p.id)
                        .and_then(|b| b.default_base_url.map(String::from))
                });
            let doc = entry.and_then(|e| e.doc.clone());
            // Static provider metadata, never for a custom provider that shadows the id.
            let guide = if p.origin == ProviderOrigin::Custom {
                None
            } else {
                crate::catalogue::guide::for_provider(&p.id)
            };
            let connection = connections.remove(&p.id).unwrap_or(Connection {
                status: "missing".into(),
                source: None,
            });
            ProviderSummary {
                logo: logo_url(p.id.as_str()),
                logo_full_color: logo_full_color(p.id.as_str()),
                popular: POPULAR.contains(&p.id.as_str()),
                name: if p.id == ProviderId::DUMMYPLUG {
                    "dummyplug (testing)".into()
                } else {
                    p.name
                },
                id: p.id,
                origin: p.origin,
                kind: p.kind,
                dialect: p.dialect,
                model_count: p.model_count,
                connection,
                env: p.env,
                fields: p.fields,
                endpoint,
                doc,
                guide,
            }
        })
        .collect();
    // Connected first, then custom, then the providers vizier supported before, then A–Z.
    out.sort_by_key(|p| {
        (
            p.connection.status != "connected",
            p.origin != ProviderOrigin::Custom,
            POPULAR
                .iter()
                .position(|id| *id == p.id.as_str())
                .unwrap_or(usize::MAX),
            p.name.to_lowercase(),
        )
    });
    out
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ModelCaps {
    pub tool_call: Option<bool>,
    pub reasoning: Option<bool>,
    pub image_input: Option<bool>,
    pub attachment: Option<bool>,
    /// The thinking levels this provider and model offer, in order. Empty when there are none.
    pub effort: Vec<Effort>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ModelSummary {
    pub id: String,
    pub name: String,
    pub default: bool,
    pub logo: Option<String>,
    pub logo_full_color: bool,
    pub limit: Limits,
    pub caps: ModelCaps,
    pub cost: Option<Cost>,
    pub status: ModelStatus,
    pub release_date: Option<NaiveDate>,
    pub knowledge: Option<String>,
    /// `server` for a local provider's live model the catalogue doesn't have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// Custom providers: the fields filled in from the catalogue.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filled_from_catalogue: Option<Vec<String>>,
    /// An inference-profile entry's computed pricing (contracts §5); absent for catalogue
    /// models, which carry their own `cost`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pricing: Option<EntryPricingView>,
    /// A collection model that has rules: the model it runs on depends on the message.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub routed: bool,
}

/// The thinking levels to offer for a model with these `caps`.
fn levels(
    catalogue: &Catalogue,
    provider: &ProviderId,
    model: &str,
    dialect: Option<DialectKind>,
    caps: &Capabilities,
) -> Vec<Effort> {
    dialect.map_or_else(Vec::new, |dialect| {
        Target { provider, model, dialect, caps }.offer(catalogue.refusals())
    })
}

fn summarize(catalogue: &Catalogue, id: &ProviderId, m: &CatalogueModel) -> ModelSummary {
    let provider = id.as_str();
    let dialect = catalogue
        .provider(id)
        .and_then(|p| crate::catalogue::data::dialect_for(&p, Some(m)))
        .map(|(dialect, _)| dialect);
    let logo_id = m
        .lab
        .as_deref()
        .filter(|lab| logo_url(lab).is_some())
        .unwrap_or(provider);
    ModelSummary {
        id: m.id.clone(),
        name: m.name.clone(),
        default: false,
        logo: logo_url(logo_id),
        logo_full_color: logo_full_color(logo_id),
        limit: m.limit.clone(),
        caps: ModelCaps {
            tool_call: m.caps.tool_call,
            reasoning: m.caps.reasoning,
            image_input: m.caps.image_input(),
            attachment: m.caps.attachment,
            effort: levels(catalogue, id, &m.id, dialect, &m.caps),
        },
        cost: m.cost.clone(),
        status: m.status,
        release_date: m.release_date,
        knowledge: m.knowledge.clone(),
        origin: None,
        filled_from_catalogue: None,
        pricing: None,
        routed: false,
    }
}

fn bare(provider: &str, id: &str, context: Option<u64>, origin: &str) -> ModelSummary {
    ModelSummary {
        id: id.into(),
        name: id.into(),
        default: false,
        logo: logo_url(provider),
        logo_full_color: logo_full_color(provider),
        limit: Limits {
            context,
            ..Default::default()
        },
        caps: ModelCaps {
            tool_call: None,
            reasoning: None,
            image_input: None,
            attachment: None,
            effort: vec![],
        },
        cost: None,
        status: ModelStatus::Active,
        release_date: None,
        knowledge: None,
        origin: Some(origin.into()),
        filled_from_catalogue: None,
        pricing: None,
        routed: false,
    }
}

/// A provider's owned media models (Venice's image list, OpenRouter's media rows): priced-only
/// catalogue facts, never chat choices.
fn media_priced_models(
    deps: &VizierDependencies,
    id: &ProviderId,
    kind: crate::schema::usage::UsageKind,
) -> Vec<ModelSummary> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for source in deps.catalogue.sources() {
        let data = source.data();
        let Some(provider) = data.providers.get(id) else {
            continue;
        };
        for (model, facts) in &provider.priced {
            if facts.kind != Some(kind) || !seen.insert(model.clone()) {
                continue;
            }
            let mut row = bare(id.as_str(), model, facts.limit.context, "catalogue");
            if let Some(name) = &facts.name {
                let is_edit = model.split('-').any(|part| part.eq_ignore_ascii_case("edit"));
                row.name = if is_edit && !name.to_ascii_lowercase().contains("edit") {
                    format!("{name} · Edit")
                } else {
                    name.clone()
                };
            }
            if crate::schema::agent::ImageGenProvider::for_provider(id)
                .is_some_and(|p| p.default_model() == model)
            {
                row.default = true;
            }
            out.push(row);
        }
    }
    out
}

/// A custom provider's own rows, with what the catalogue fills in marked per field.
pub fn custom_models(deps: &VizierDependencies, custom: &CustomProvider) -> Vec<ModelSummary> {
    let prefer = match custom.protocol {
        crate::schema::CustomProtocol::OpenaiCompatible => DialectKind::OpenAiChat,
        crate::schema::CustomProtocol::Anthropic => DialectKind::Anthropic,
    };
    custom
        .models
        .iter()
        .map(|row| {
            let borrowed = deps.catalogue.find_model_by_id(&row.id, Some(prefer));
            let mut filled = vec![];
            let mut pick = |own: Option<u64>, theirs: Option<u64>, name: &str| {
                own.or_else(|| {
                    theirs.inspect(|_| filled.push(name.to_string()))
                })
            };
            let b = borrowed.as_ref();
            let context = pick(row.context, b.and_then(|m| m.limit.input.or(m.limit.context)), "limit.context");
            let output = pick(row.output, b.and_then(|m| m.limit.output), "limit.output");
            let mut flag = |own: Option<bool>, theirs: Option<bool>, name: &str| {
                own.or_else(|| theirs.inspect(|_| filled.push(name.to_string())))
            };
            let tool_call = flag(row.tool_call, b.and_then(|m| m.caps.tool_call), "caps.tool_call");
            let image_input = flag(row.image_input, b.and_then(|m| m.caps.image_input()), "caps.image_input");
            let reasoning = flag(row.reasoning, b.and_then(|m| m.caps.reasoning), "caps.reasoning");
            ModelSummary {
                id: row.id.clone(),
                name: b.map(|m| m.name.clone()).unwrap_or_else(|| row.id.clone()),
                default: false,
                logo: b.and_then(|m| m.lab.as_deref()).and_then(logo_url),
                logo_full_color: b
                    .and_then(|m| m.lab.as_deref())
                    .is_some_and(logo_full_color),
                limit: Limits {
                    context,
                    input: None,
                    output,
                },
                caps: ModelCaps {
                    tool_call,
                    reasoning,
                    image_input,
                    attachment: b.and_then(|m| m.caps.attachment),
                    // A custom endpoint's own fields for it aren't known, so none is offered.
                    effort: vec![],
                },
                cost: b.and_then(|m| m.cost.clone()),
                status: ModelStatus::Active,
                release_date: b.and_then(|m| m.release_date),
                knowledge: b.and_then(|m| m.knowledge.clone()),
                origin: None,
                filled_from_catalogue: Some(filled),
                pricing: None,
                routed: false,
            }
        })
        .collect()
}

/// A local provider's live models, within 2 seconds.
async fn live_models(deps: &VizierDependencies, provider: &ProviderId) -> Vec<crate::llm::ListedModel> {
    let Ok(resolved) =
        crate::llm::resolve::resolve(deps, provider, "", &Default::default()).await
    else {
        return vec![];
    };
    let model = crate::llm::build(resolved, deps.http.clone(), Default::default());
    tokio::time::timeout(Duration::from_secs(2), model.list_models())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
}

/// How each installed Ollama model thinks, which only its own server says. One that doesn't
/// answer in time is listed without levels.
async fn fill_ollama_levels(deps: &VizierDependencies, models: &mut [ModelSummary]) {
    let Ok(server) =
        crate::llm::resolve::resolve(deps, &ProviderId::OLLAMA, "", &Default::default()).await
    else {
        return;
    };
    let ask = |model: String| {
        let (http, base_url) = (deps.http.clone(), server.base_url.clone());
        async move {
            let show = crate::llm::dialect::ollama::show(&http, &base_url, &model);
            tokio::time::timeout(Duration::from_secs(2), show).await.ok().flatten()
        }
    };
    let shown = futures::future::join_all(models.iter().map(|m| ask(m.id.clone()))).await;
    for (model, shown) in models.iter_mut().zip(shown) {
        let Some(shown) = shown else { continue };
        let caps = Capabilities { reasoning_options: shown.reasoning_options, ..Default::default() };
        model.caps.effort =
            levels(&deps.catalogue, &ProviderId::OLLAMA, &model.id, Some(DialectKind::Ollama), &caps);
    }
}

/// One real model as a picker knows it, without the collection around it.
async fn real_model_summary(
    deps: &VizierDependencies,
    real: &RealModel,
    all: bool,
    capability: ModelCapability,
) -> Option<ModelSummary> {
    if real.provider.is_collection() {
        return None;
    }
    Box::pin(models_for(deps, &real.provider, all, capability))
        .await?
        .into_iter()
        .find(|m| m.id == real.model)
}

/// A collection's models for one capability. Each takes its usual model's limits and
/// abilities, and reads images when any model in it does.
async fn collection_models(
    deps: &VizierDependencies,
    collection: &Collection,
    capability: ModelCapability,
    all: bool,
) -> Option<Vec<ModelSummary>> {
    let kind = match capability {
        ModelCapability::Chat => CollectionKind::Chat,
        ModelCapability::Image => CollectionKind::Image,
        ModelCapability::Embedding => return None,
    };
    let mut out = Vec::new();
    for model in collection.models.iter().filter(|m| m.kind == kind) {
        let Some(usual) = model.steps.first() else {
            continue;
        };
        let base = match real_model_summary(deps, usual, all, capability).await {
            Some(summary) => summary,
            None => bare(usual.provider.as_str(), &usual.model, None, "server"),
        };
        let mut reads_images = base.caps.image_input == Some(true);
        for real in model
            .steps
            .iter()
            .skip(1)
            .chain(model.rules.iter().map(|r| &r.r#use))
            .chain(model.reader.iter())
        {
            if !reads_images
                && let Some(summary) = real_model_summary(deps, real, all, capability).await
            {
                reads_images = summary.caps.image_input == Some(true);
            }
        }
        out.push(ModelSummary {
            id: model.id.clone(),
            name: model.name.clone(),
            default: false,
            logo: None,
            logo_full_color: false,
            limit: base.limit,
            caps: ModelCaps {
                image_input: reads_images.then_some(true).or(base.caps.image_input),
                ..base.caps
            },
            cost: base.cost,
            status: base.status,
            release_date: base.release_date,
            knowledge: base.knowledge,
            origin: None,
            filled_from_catalogue: None,
            pricing: None,
            routed: !model.rules.is_empty(),
        });
    }
    Some(out)
}

/// Collections that hold at least one chat model, as provider summaries for the chat picker.
async fn collection_summaries(deps: &VizierDependencies, kind: CollectionKind) -> Vec<ProviderSummary> {
    let collections = deps.storage.list_collections().await.unwrap_or_default();
    collections
        .into_iter()
        .filter_map(|collection| {
            let model_count = collection
                .models
                .iter()
                .filter(|m| m.kind == kind)
                .count();
            if model_count == 0 {
                return None;
            }
            Some(ProviderSummary {
                id: collection.id,
                name: collection.name,
                origin: ProviderOrigin::Collection,
                kind: ProviderKind::Cloud,
                dialect: None,
                logo: None,
                logo_full_color: false,
                model_count,
                connection: Connection {
                    status: "connected".into(),
                    source: None,
                },
                env: vec![],
                fields: vec![],
                popular: false,
                endpoint: None,
                doc: None,
                guide: None,
            })
        })
        .collect()
}

/// What a picker is choosing a model for (contracts `media-and-test.md` §2–§3, FR-033a).
///
/// Only chat may offer a saved inference-profile entry: an ARN is a chat model, so an embedding or
/// image list offers the foundation-model families alone and an entry is never substituted for one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModelCapability {
    #[default]
    Chat,
    Embedding,
    Image,
}

impl ModelCapability {
    pub const UNKNOWN: &'static str = "capability must be one of: chat, embedding, image";

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "chat" => Some(Self::Chat),
            "embedding" => Some(Self::Embedding),
            "image" => Some(Self::Image),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Embedding => "embedding",
            Self::Image => "image",
        }
    }

    /// Whether this capability may be offered a saved entry. `false` for both media capabilities:
    /// the ban on an ARN as a media model is the whole point of the list.
    pub fn offers_entries(&self) -> bool {
        *self == Self::Chat
    }
}

/// The origin of a family model the catalogue does not carry as a chat row: the picker still has
/// to offer it, because it is the only thing this capability can call.
const MEDIA_FAMILY_ORIGIN: &str = "family";

/// Which Bedrock ids answer media from a fixed set of foundation-model families.
fn is_bedrock(id: &ProviderId) -> bool {
    *id == ProviderId::AMAZON_BEDROCK || *id == ProviderId::AMAZON_BEDROCK_SSO
}

/// A media capability's whole offer on a Bedrock connection: the foundation models
/// `llm::media::bedrock` accepts, documented default first, and nothing else — no ARN entry,
/// no chat model, so the picker cannot name a model the build would refuse.
fn family_models(id: &ProviderId, capability: ModelCapability) -> Vec<ModelSummary> {
    use crate::llm::media::bedrock::{EmbeddingFamily, ImageFamily};
    let ids: &[&str] = match capability {
        ModelCapability::Embedding => &EmbeddingFamily::ALL,
        ModelCapability::Image => &ImageFamily::ALL,
        // Chat is the catalogue's job; it never comes through here.
        ModelCapability::Chat => return Vec::new(),
    };
    ids.iter()
        .map(|model| bare(id.as_str(), model, None, MEDIA_FAMILY_ORIGIN))
        .collect()
}

/// The picker's transport for one provider and one capability: chat offers the catalogue's models
/// plus the connection's saved entries, while embedding and image offer their foundation-model
/// families only (contracts `media-and-test.md` §2–§3, FR-033a).
pub async fn models_for(
    deps: &VizierDependencies,
    id: &ProviderId,
    all: bool,
    capability: ModelCapability,
) -> Option<Vec<ModelSummary>> {
    if id.is_collection() {
        let collection = deps.storage.get_collection(id).await.ok().flatten()?;
        return collection_models(deps, &collection, capability, all).await;
    }
    if let Ok(Some(custom)) = deps.storage.get_custom_provider(id).await {
        return Some(custom_models(deps, &custom));
    }
    let builtin = crate::catalogue::builtin::builtin(id);
    let catalogue = deps.catalogue.provider(id);
    if builtin.is_none() && catalogue.is_none() {
        return None;
    }
    let mut models: Vec<ModelSummary> = deps
        .catalogue
        .models(id, all)
        .iter()
        .map(|m| summarize(&deps.catalogue, id, m))
        .collect();
    let local = catalogue
        .as_ref()
        .map(|p| p.kind == ProviderKind::Local)
        .unwrap_or_else(|| builtin.is_some_and(|b| b.kind == ProviderKind::Local));
    if local && *id != ProviderId::DUMMYPLUG {
        for live in live_models(deps, id).await {
            if !models.iter().any(|m| m.id == live.id) {
                models.push(bare(id.as_str(), &live.id, live.context, "server"));
            }
        }
        if *id == ProviderId::OLLAMA {
            fill_ollama_levels(deps, &mut models).await;
        }
    }
    if *id == ProviderId::DUMMYPLUG {
        models.push(bare("dummyplug", "dummyplug", None, "builtin"));
    }
    // A built-in's models are listed live, by id alone.
    if let Some(b) = builtin.filter(|b| b.model_source.is_none()) {
        for model in models.iter_mut().filter(|m| m.caps.effort.is_empty()) {
            let caps = crate::catalogue::builtin::caps(&deps.catalogue, id, &model.id);
            model.caps.effort = levels(&deps.catalogue, id, &model.id, b.dialect, &caps);
        }
    }
    if is_bedrock(id) && !capability.offers_entries() {
        // A media capability never sees the entries and never sees a chat model: what it offers is
        // exactly what `llm::media::bedrock` accepts, so an ARN cannot be picked for it and none is
        // ever substituted.
        models = family_models(id, capability);
    } else if capability == ModelCapability::Image {
        // Image lists come from the providers' own media rows (Venice's image list,
        // OpenRouter's image rows), never the merged chat models.
        models = media_priced_models(deps, id, crate::schema::usage::UsageKind::Image);
    } else if *id == ProviderId::AMAZON_BEDROCK_SSO {
        // Entries come first: they are the reason the person is here (contracts §5). They are the
        // connection's own rows, so no AWS call and no second list is involved.
        let entries: Vec<ModelSummary> = saved_profile_entries(deps)
            .await
            .iter()
            .map(|entry| entry_model(&deps.catalogue, entry))
            .collect();
        models.splice(0..0, entries);
    }
    // The default stays the first catalogue model, so adding entries changes no existing picker's
    // default; when the list holds nothing but entries, the first of those is the default.
    if !models.iter().any(|m| m.default)
        && let Some(index) = models
            .iter()
            .position(|m| m.origin.as_deref() != Some(INFERENCE_PROFILE_ORIGIN))
            .or_else(|| (!models.is_empty()).then_some(0))
    {
        models[index].default = true;
    }
    Some(models)
}

/// One option the pricing dropdown offers (contracts §5a, FR-034a.1): only what the picker
/// shows and searches — the catalogue id and the name it displays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingModel {
    pub id: String,
    pub name: String,
}

/// The pricing dropdown's source (contracts §5a, FR-034a.1, FR-034c): the `amazon-bedrock` models
/// exactly as the catalogue currently holds them, reduced to name plus id, and filtered by `q`
/// when one is given.
///
/// The list is read, never fetched: `Catalogue::models` answers through the D2 alias with
/// `all = true`, so this is the same row the chat picker already offers — no AWS call, no
/// session and no second list. `all = true` is load-bearing: a person may hold
/// an inference profile over a deprecated model and must still be able to price it, so a
/// deprecated id stays in the list and is marked by the caller rather than hidden (contracts
/// §5a). A blank `q` is no `q` at all, and the rule is the provider list's: a case-insensitive
/// substring of either field, so `name` and `id` are both searchable.
///
/// Deliberately narrower than `models_for`, which is the picker's transport: no live listing is
/// asked for, and the connection's own ARN entries are never mixed in — an ARN cannot be paired
/// with an ARN, so it must never be an option here.
pub fn pricing_models(catalogue: &Catalogue, q: Option<&str>) -> Vec<PricingModel> {
    let q = q.map(|q| q.trim().to_lowercase()).filter(|q| !q.is_empty());
    catalogue
        .models(&ProviderId::AMAZON_BEDROCK_SSO, true)
        .into_iter()
        .filter(|m| match q.as_deref() {
            Some(q) => m.name.to_lowercase().contains(q) || m.id.to_lowercase().contains(q),
            None => true,
        })
        .map(|m| PricingModel { id: m.id, name: m.name })
        .collect()
}

/// One entry's `pricing` as the API reports it (contracts §4a): the state, the figure when there
/// is one, and — for every absence — the label plus a cause-specific reason that carries the way
/// out. Computed per request from the entry's current state, never stored (FR-034a.2, FR-034b,
/// SC-021). Fields that do not belong to an outcome are omitted, so the three absence shapes stay
/// distinct without a stored column.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct EntryPricingView {
    /// `explicit`, `from_catalogue`, `not_resolved`, `not_set` or `no_catalogue`.
    pub state: &'static str,
    /// The resolved figure, for the two priced states.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// The paired catalogue id, for `from_catalogue` and `not_resolved`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Where the figure came from, for `explicit` (`entered price`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'static str>,
    /// The label a person sees for an absence: `pricing not set` or `pricing not resolved`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flag: Option<&'static str>,
    /// Why it is unpriced and the way out: never empty, never shared between causes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl EntryPricingView {
    pub fn of(pricing: &EntryPricing) -> Self {
        Self {
            state: pricing.state(),
            cost: pricing.cost().cloned(),
            model: pricing.model().map(str::to_string),
            source: match pricing {
                EntryPricing::Explicit(_) => Some("entered price"),
                _ => None,
            },
            flag: pricing.flag(),
            reason: pricing.reason(),
        }
    }
}

/// What an entry's usage will cost right now: the five outcomes of data-model "profile entry",
/// in their fixed precedence (research D13, FR-034a.1-a.5, FR-034b).
#[derive(Debug, Clone, PartialEq)]
pub enum EntryPricing {
    /// A hand-entered price, used as given: no catalogue lookup happens.
    Explicit(Cost),
    /// The paired model's cost, re-resolved from the catalogue as it stands now.
    /// The id rides along so the response can name the model it was priced from (contracts §4a).
    FromCatalogue { cost: Cost, model: String },
    /// The paired id yields no price. `in_catalogue` says which of the two causes it is — the id
    /// is gone (withdrawn, or the catalogue has not caught up, FR-034a.3), or it is still listed
    /// and carries no cost. The state is the same; the reason must not claim an absence that is
    /// not there.
    NotResolved { model: String, in_catalogue: bool },
    /// No model was paired, so there is nothing to price from.
    NotSet,
    /// The catalogue carries no Bedrock list at all, so `model` could not be checked.
    NoCatalogue,
}

impl EntryPricing {
    /// The cost a report adds, or `None` when the entry is unpriced — never zero.
    pub fn cost(&self) -> Option<&Cost> {
        match self {
            Self::Explicit(cost) | Self::FromCatalogue { cost, .. } => Some(cost),
            Self::NotResolved { .. } | Self::NotSet | Self::NoCatalogue => None,
        }
    }

    /// The paired catalogue id, when there is one.
    pub fn model(&self) -> Option<&str> {
        match self {
            Self::FromCatalogue { model, .. } | Self::NotResolved { model, .. } => Some(model),
            _ => None,
        }
    }

    /// The `state` `contracts/provider-credentials-api.md` §4a reports.
    pub fn state(&self) -> &'static str {
        match self {
            Self::Explicit(_) => "explicit",
            Self::FromCatalogue { .. } => "from_catalogue",
            Self::NotResolved { .. } => "not_resolved",
            Self::NotSet => "not_set",
            Self::NoCatalogue => "no_catalogue",
        }
    }

    /// The label the settings row shows; `None` once the entry is priced.
    pub fn flag(&self) -> Option<&'static str> {
        match self {
            Self::Explicit(_) | Self::FromCatalogue { .. } => None,
            Self::NotResolved { .. } => Some("pricing not resolved"),
            Self::NotSet | Self::NoCatalogue => Some("pricing not set"),
        }
    }

    /// Why the entry is unpriced and the way out. Every absence carries its own, so no caller can
    /// render one without a cause, and no two causes share wording (FR-034a.2, FR-034a.3,
    /// FR-034b, SC-021). `None` once the entry is priced.
    pub fn reason(&self) -> Option<String> {
        match self {
            Self::Explicit(_) | Self::FromCatalogue { .. } => None,
            Self::NotResolved { model, in_catalogue: false } => Some(format!(
                "no price for {model}: it is no longer in the catalogue — pick another model \
                 or enter a price by hand"
            )),
            // The id is still listed, so the contract's gone-case wording would be false. Same
            // state and label (there is no price), its own reason (the catalogue carries none).
            Self::NotResolved { model, in_catalogue: true } => Some(format!(
                "no price for {model}: the catalogue lists it without a cost — pick another \
                 model or enter a price by hand"
            )),
            Self::NotSet => Some(
                "no model is paired with this ARN, so there is nothing to price it from — pick \
                 one from the list or enter a price by hand"
                    .to_string(),
            ),
            Self::NoCatalogue => Some(
                "the model catalogue carries no Bedrock model list, so there is nothing to \
                 price this against yet — this resolves itself once the list is present; or \
                 enter a price by hand"
                    .to_string(),
            ),
        }
    }
}

/// An entry's price, in the precedence data-model "profile entry" fixes — the order is
/// load-bearing, not incidental:
///
/// 1. `price` is checked **first and short-circuits**, so a hand-entered figure wins over every
///    absence below and no catalogue lookup happens at all.
/// 2. Catalogue readiness is checked **before `model` is looked at**: with no Bedrock list there
///    is nothing to resolve against, so `NoCatalogue` wins over both `NotSet` and `NotResolved`
///    — neither of their reasons could be acted on, or even be true, there.
/// 3. Only then is `model` resolved through the provider alias, and only then is an empty
///    `model` a `NotSet` (FR-034a.1-a.3).
///
/// Nothing is ever derived from the ARN.
pub fn entry_pricing(catalogue: &Catalogue, entry: &ProfileEntry) -> EntryPricing {
    if let Some(price) = entry.price.clone() {
        return EntryPricing::Explicit(price);
    }
    // The D2 alias is applied by `Catalogue::provider`, so this asks the same question the model
    // list and the pickers ask.
    if catalogue.provider(&ProviderId::AMAZON_BEDROCK_SSO).is_none() {
        return EntryPricing::NoCatalogue;
    }
    let Some(model) = entry.model.as_deref().map(str::trim).filter(|m| !m.is_empty()) else {
        return EntryPricing::NotSet;
    };
    match catalogue.model(&ProviderId::AMAZON_BEDROCK_SSO, model) {
        Some(found) => match found.cost {
            Some(cost) => EntryPricing::FromCatalogue { cost, model: model.to_string() },
            // Listed, but the catalogue carries no figure for it: still unpriced, but not gone.
            None => EntryPricing::NotResolved { model: model.to_string(), in_catalogue: true },
        },
        None => EntryPricing::NotResolved { model: model.to_string(), in_catalogue: false },
    }
}

/// The name an entry is shown by: its own, or the profile id from its ARN.
pub fn entry_display_name(entry: &ProfileEntry) -> String {
    match entry.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_string(),
        // A saved entry is validated, so this parses; a row edited by hand may not, and the ARN
        // is still the most useful thing to show.
        None => crate::llm::bedrock::parse_inference_profile_arn(&entry.arn)
            .map(|arn| arn.id)
            .unwrap_or_else(|_| entry.arn.clone()),
    }
}

/// The origin every saved inference-profile entry carries in the model list (contracts §5).
pub const INFERENCE_PROFILE_ORIGIN: &str = "inference_profile";

/// One saved entry as a selectable model (contracts §5): the ARN is the id, so the string an
/// agent selects is the string the runtime is asked for; the limits are only the entry's own
/// (never the paired model's, FR-034a.6); `cost` is its resolved price, `null` when it has none,
/// and `pricing` says which absence that is.
fn entry_model(catalogue: &Catalogue, entry: &ProfileEntry) -> ModelSummary {
    let pricing = entry_pricing(catalogue, entry);
    ModelSummary {
        id: entry.arn.clone(),
        name: entry_display_name(entry),
        default: false,
        logo: None,
        logo_full_color: false,
        limit: Limits {
            context: entry.context,
            input: None,
            output: entry.output,
        },
        caps: ModelCaps {
            tool_call: entry.tool_call,
            reasoning: None,
            image_input: entry.image_input,
            attachment: None,
            effort: vec![],
        },
        cost: pricing.cost().cloned(),
        status: ModelStatus::Active,
        release_date: None,
        knowledge: None,
        origin: Some(INFERENCE_PROFILE_ORIGIN.into()),
        filled_from_catalogue: None,
        pricing: Some(EntryPricingView::of(&pricing)),
        routed: false,
    }
}

/// The SSO connection's saved entries, read per request. Never from the session: the entries are
/// part of the connection and price it before signing in too (contracts §5a).
async fn saved_profile_entries(deps: &VizierDependencies) -> Vec<ProfileEntry> {
    deps.storage
        .get_provider(&ProviderId::AMAZON_BEDROCK_SSO)
        .await
        .ok()
        .flatten()
        .map(|entry| entry.credentials.profiles)
        .unwrap_or_default()
}

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError::invalid(message)
}

/// Status of the catalogue; a read of it may start the lazy refresh.
pub fn catalogue_status(deps: &VizierDependencies) -> CatalogueStatus {
    crate::catalogue::maybe_refresh(deps);
    status(deps)
}

/// `capability` is `speech`, `transcription` or `image`.
pub fn media_models(
    deps: &VizierDependencies,
    capability: Option<&str>,
) -> Result<MediaModels, ServiceError> {
    let Some(capability) = capability.and_then(parse_capability) else {
        return Err(invalid(UNKNOWN_CAPABILITY));
    };
    deps.catalogue.media().maybe_refresh(deps, capability);
    Ok(MediaModels::build(deps, capability))
}

pub async fn refresh_media(
    deps: &VizierDependencies,
    user: &Principal,
    capability: &str,
) -> Result<MediaModels, ServiceError> {
    use crate::catalogue::refresh::RefreshError;
    crate::access::require(user, "settings:providers")?;
    let Some(capability) = parse_capability(capability) else {
        return Err(invalid(UNKNOWN_CAPABILITY));
    };
    match deps.catalogue.media().refresh_now(deps, capability).await {
        Ok(()) => Ok(MediaModels::build(deps, capability)),
        Err(RefreshError::Disabled) => Err(ServiceError::Conflict {
            message: "catalogue refresh is disabled (catalogue.refresh: false)".into(),
            code: None,
            data: None,
        }),
        Err(RefreshError::Failed(e)) => Err(ServiceError::Invalid { status: 502, message: e, code: None }),
    }
}

pub async fn refresh(
    deps: &VizierDependencies,
    user: &Principal,
) -> Result<CatalogueStatus, ServiceError> {
    use crate::catalogue::{refresh::RefreshError, refresh_now};
    crate::access::require(user, "settings:providers")?;
    match refresh_now(deps).await {
        Ok(()) => Ok(status(deps)),
        Err(RefreshError::Disabled) => Err(ServiceError::Conflict {
            message: "catalogue refresh is disabled (catalogue.refresh: false)".into(),
            code: None,
            data: None,
        }),
        Err(RefreshError::Failed(e)) => Err(ServiceError::Invalid { status: 502, message: e, code: None }),
    }
}

/// The selectable providers, filtered by name, kind and connection.
/// What the caller may use: the agent owner's limit for `for_agent`, else the caller's role
/// (or everything with `settings:providers`). A storage error refuses.
pub async fn allowed_for(
    deps: &VizierDependencies,
    who: &Principal,
    for_agent: Option<&str>,
) -> Result<crate::model_access::Allowed, ServiceError> {
    if let Some(agent_id) = for_agent {
        let config = deps
            .storage
            .get_agent(agent_id)
            .await
            .map_err(|e| ServiceError::Internal(e.to_string()))?
            .ok_or_else(|| ServiceError::NotFound("Agent not found".into()))?;
        if !crate::access::can_view_agent(who, &config) {
            return Err(ServiceError::Forbidden("Access denied".into()));
        }
        return Ok(crate::model_access::for_agent(&deps.storage, &config)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("could not read the role model limit; refusing: {e}");
                crate::model_access::Allowed::Only(Vec::new())
            }));
    }
    if who.permissions.iter().any(|p| p == "settings:providers")
        || who.role.permissions.iter().any(|p| p == "settings:providers")
    {
        return Ok(crate::model_access::Allowed::Every);
    }
    Ok(crate::model_access::for_person(&deps.storage, &who.user_id)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("could not read the role model limit; refusing: {e}");
            crate::model_access::Allowed::Only(Vec::new())
        }))
}

pub async fn list_providers_allowed(
    deps: &VizierDependencies,
    allowed: &crate::model_access::Allowed,
    q: Option<&str>,
    kind: Option<&str>,
    connected: Option<bool>,
) -> Vec<ProviderSummary> {
    list_providers(deps, q, kind, connected)
        .await
        .into_iter()
        .filter(|p| allowed.permits(&p.id))
        .collect()
}

pub async fn list_providers(
    deps: &VizierDependencies,
    q: Option<&str>,
    kind: Option<&str>,
    connected: Option<bool>,
) -> Vec<ProviderSummary> {
    crate::catalogue::maybe_refresh(deps);
    let q = q.map(str::to_lowercase).filter(|q| !q.is_empty());
    let mut summaries = provider_summaries(deps).await;
    if kind.is_none() || kind == Some("chat") {
        summaries.extend(collection_summaries(deps, CollectionKind::Chat).await);
    }
    if kind == Some("image") {
        summaries.extend(collection_summaries(deps, CollectionKind::Image).await);
    } else if kind.is_none() {
        let shown: HashSet<ProviderId> = summaries.iter().map(|p| p.id.clone()).collect();
        summaries.extend(
            collection_summaries(deps, CollectionKind::Image)
                .await
                .into_iter()
                .filter(|p| !shown.contains(&p.id)),
        );
    }
    summaries
        .into_iter()
        .filter(|p| {
            q.as_deref().is_none_or(|q| {
                p.name.to_lowercase().contains(q) || p.id.as_str().contains(q)
            })
        })
        .filter(|p| match kind {
            Some("chat") => p.dialect.is_some() || p.origin == ProviderOrigin::Collection,
            Some("image") => {
                crate::schema::agent::ImageGenProvider::for_provider(&p.id).is_some()
                    || p.origin == ProviderOrigin::Collection
            }
            Some("media") => p.kind == ProviderKind::Media || MEDIA_PROVIDERS.contains(&p.id.as_str()),
            Some("local") => p.kind == ProviderKind::Local,
            Some("custom") => p.origin == ProviderOrigin::Custom,
            _ => true,
        })
        .filter(|p| connected.is_none_or(|want| (p.connection.status == "connected") == want))
        .collect()
}

/// One provider's models for one capability. `capability` is `chat` when absent, so every
/// existing caller keeps the list it had; an unknown value is refused rather than read as chat,
/// because a media picker silently handed chat models would offer what the call later refuses.
pub async fn list_models_allowed(
    deps: &VizierDependencies,
    id: &str,
    all: bool,
    capability: Option<&str>,
    allowed: &crate::model_access::Allowed,
) -> Result<Vec<ModelSummary>, ServiceError> {
    if let Ok(parsed) = ProviderId::parse(id)
        && !allowed.permits(&parsed)
    {
        return Ok(Vec::new());
    }
    list_models(deps, id, all, capability).await
}

pub async fn list_models(
    deps: &VizierDependencies,
    id: &str,
    all: bool,
    capability: Option<&str>,
) -> Result<Vec<ModelSummary>, ServiceError> {
    crate::catalogue::maybe_refresh(deps);
    let capability = match capability {
        None => ModelCapability::Chat,
        Some(value) => {
            ModelCapability::parse(value).ok_or_else(|| invalid(ModelCapability::UNKNOWN))?
        }
    };
    let Ok(id) = ProviderId::parse(id) else {
        return Err(invalid("invalid provider id"));
    };
    models_for(deps, &id, all, capability)
        .await
        .ok_or_else(|| ServiceError::NotFound("provider not found".into()))
}

/// Resolve an explicit chat choice against the current selectable providers and models.
/// Model identifiers are opaque; matching is exact and never splits on `/`.
pub async fn validate_chat_model_override(
    deps: &VizierDependencies,
    choice: &crate::schema::ModelOverride,
) -> Result<(ProviderId, String), ServiceError> {
    crate::catalogue::maybe_refresh(deps);
    let unavailable = || ServiceError::Invalid {
        status: 422,
        message: "the selected provider or model is unavailable".into(),
        code: Some("model_override_unavailable".into()),
    };
    let provider = ProviderId::parse(&choice.provider).map_err(|_| unavailable())?;
    if provider.is_collection() {
        let collection = deps
            .storage
            .get_collection(&provider)
            .await
            .ok()
            .flatten()
            .ok_or_else(unavailable)?;
        if collection
            .models
            .iter()
            .any(|m| m.id == choice.model && m.kind == CollectionKind::Chat)
        {
            return Ok((provider, choice.model.clone()));
        }
        return Err(unavailable());
    }
    let providers = provider_summaries(deps).await;
    let eligible = providers.iter().any(|summary| summary.id == provider && summary.can_chat());
    if !eligible {
        return Err(unavailable());
    }
    let models = models_for(deps, &provider, false, ModelCapability::Chat)
        .await
        .ok_or_else(unavailable)?;
    if !models.iter().any(|model| model.id == choice.model) {
        return Err(unavailable());
    }
    Ok((provider, choice.model.clone()))
}

pub async fn get_model(
    deps: &VizierDependencies,
    id: &str,
    model: &str,
) -> Result<ModelSummary, ServiceError> {
    crate::catalogue::maybe_refresh(deps);
    let Ok(id) = ProviderId::parse(id) else {
        return Err(invalid("invalid provider id"));
    };
    let found = match models_for(deps, &id, true, ModelCapability::Chat).await {
        Some(models) => models.into_iter().find(|m| m.id == model),
        None => None,
    };
    match found {
        Some(mut m) => {
            m.default = false;
            Ok(m)
        }
        None => Err(ServiceError::NotFound("not in catalogue".into())),
    }
}


/// The SVG logo served as `file` (`<provider id>.svg`). Public: logos are shown before sign-in.
/// `None` for a name that is not a provider's logo, or a provider with none (yet).
pub async fn logo(deps: &VizierDependencies, file: &str) -> Option<Vec<u8>> {
    let id = file.strip_suffix(".svg").filter(|id| ProviderId::is_valid(id))?;
    crate::catalogue::refresh::logo(deps, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_capabilities_parse_and_anything_else_is_refused() {
        for (value, expected) in [
            ("speech", "speech"),
            ("transcription", "transcription"),
            ("image", "image"),
        ] {
            assert_eq!(parse_capability(value).map(|c| c.as_str()), Some(expected));
        }
        for bad in ["", "video", "Speech", " speech", "images"] {
            assert!(parse_capability(bad).is_none(), "{bad} parsed");
        }
        assert_eq!(UNKNOWN_CAPABILITY, "capability must be one of: speech, transcription, image");
    }

    /// FR-008/FR-023: the documented default is always visible, even when a refresh retired it.
    #[test]
    fn the_listing_injects_a_default_the_list_lost() {
        use crate::catalogue::media::{MediaCapability, MediaModel, listing};

        let models = vec![MediaModel {
            id: "someone/other".into(),
            name: "Other".into(),
            ..Default::default()
        }];
        let listed = listing(MediaCapability::Speech, &models);
        assert_eq!(listed[0].id, MediaCapability::Speech.default_model());
        assert!(listed[0].default && !listed[0].listed);
        assert_eq!(listed[1].id, "someone/other");
        assert!(!listed[1].default && listed[1].listed);

        // An empty list still shows the default, so the effective value is never invisible.
        let empty = listing(MediaCapability::Image, &[]);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].id, "bytedance-seed/seedream-4.5");
        assert!(empty[0].default && !empty[0].listed);
    }
    /// FR-034a.1-a.5, FR-034b: the five outcomes and the precedence that decides between them.
    #[test]
    fn entry_pricing_follows_the_precedence_the_data_model_fixes() {
        use crate::catalogue::data::CatalogueData;

        let seeded = Catalogue::new(crate::catalogue::seed::load_seed());
        let entry = |price: Option<Cost>, model: Option<&str>| ProfileEntry {
            arn: "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc".into(),
            model: model.map(str::to_string),
            price,
            ..Default::default()
        };
        let hand = Cost { input: 1.5, output: 6.0, cache_read: None, cache_write: None };

        // 1. The hand-entered figure wins and stops there, whatever `model` holds.
        for model in [None, Some("amazon.nova-lite-v1:0"), Some("gone-model")] {
            let priced = entry_pricing(&seeded, &entry(Some(hand.clone()), model));
            assert_eq!(priced, EntryPricing::Explicit(hand.clone()));
            assert_eq!(priced.state(), "explicit");
            assert_eq!(priced.cost(), Some(&hand));
            assert_eq!(priced.flag(), None);
            assert_eq!(priced.reason(), None);
        }

        // 3. A paired id the catalogue carries is priced from it, as it stands now.
        let from_catalogue = entry_pricing(&seeded, &entry(None, Some("amazon.nova-lite-v1:0")));
        assert!(matches!(from_catalogue, EntryPricing::FromCatalogue { .. }));
        assert_eq!(from_catalogue.state(), "from_catalogue");
        assert!(from_catalogue.cost().is_some());
        assert_eq!(from_catalogue.flag(), None);
        assert_eq!(from_catalogue.reason(), None);

        // 4. A gone id is reported with the id itself, never refused or re-pointed.
        let gone = entry_pricing(&seeded, &entry(None, Some("anthropic.retired-model-v1")));
        assert_eq!(
            gone,
            EntryPricing::NotResolved {
                model: "anthropic.retired-model-v1".into(),
                in_catalogue: false,
            }
        );
        assert_eq!(gone.state(), "not_resolved");
        assert_eq!(gone.flag(), Some("pricing not resolved"));
        assert!(gone.reason().unwrap().contains("anthropic.retired-model-v1"));
        assert_eq!(gone.cost(), None);

        // 5. Nothing paired — an id that is only whitespace is nothing paired too.
        for model in [None, Some("   ")] {
            let unset = entry_pricing(&seeded, &entry(None, model));
            assert_eq!(unset, EntryPricing::NotSet);
            assert_eq!(unset.state(), "not_set");
            assert_eq!(unset.flag(), Some("pricing not set"));
            assert!(unset.reason().is_some_and(|r| !r.is_empty()));
            assert_eq!(unset.cost(), None);
        }

        // 2. No Bedrock list wins over both `NotSet` and `NotResolved` — and the explicit price
        //    still wins over it, because row 1 comes first.
        let empty = Catalogue::new(CatalogueData::empty());
        for model in [None, Some("amazon.nova-lite-v1:0"), Some("gone-model")] {
            let no_catalogue = entry_pricing(&empty, &entry(None, model));
            assert_eq!(no_catalogue, EntryPricing::NoCatalogue);
            assert_eq!(no_catalogue.state(), "no_catalogue");
            assert_eq!(no_catalogue.flag(), Some("pricing not set"));
            assert!(no_catalogue.reason().is_some_and(|r| !r.is_empty()));
            assert_eq!(no_catalogue.cost(), None);
        }
        assert_eq!(
            entry_pricing(&empty, &entry(Some(hand.clone()), None)),
            EntryPricing::Explicit(hand)
        );

        // SC-021: the three absences are told apart by their reason alone.
        let reasons = [
            entry_pricing(&seeded, &entry(None, None)).reason().unwrap(),
            gone.reason().unwrap(),
            entry_pricing(&empty, &entry(None, Some("amazon.nova-lite-v1:0")))
                .reason()
                .unwrap(),
        ];
        for a in 0..reasons.len() {
            for b in a + 1..reasons.len() {
                assert_ne!(reasons[a], reasons[b], "two absences share wording");
            }
        }
    }

    /// T043 / FR-034a.1, FR-034a.4, SC-020: the catalogue is re-read, never copied into the
    /// entry. A refresh that renames or reprices a model relabels and reprices the entry that
    /// points at it, without rewriting the entry itself — and a hand-entered price survives it.
    #[test]
    fn a_catalogue_refresh_relabels_and_reprices_an_entry_without_rewriting_it() {
        use crate::catalogue::data::{
            CatalogueData, CatalogueModel, CatalogueProvider, Limits as CatalogueLimits,
        };
        use std::collections::BTreeMap;

        let model_id = "amazon.nova-lite-v1:0";
        let data_with = |name: &str, input: f64| {
            let mut data = CatalogueData::empty();
            data.providers.insert(
                ProviderId::AMAZON_BEDROCK,
                CatalogueProvider {
                    id: ProviderId::AMAZON_BEDROCK,
                    name: "Amazon Bedrock".into(),
                    env: vec![],
                    api: None,
                    npm: "ai-sdk".into(),
                    doc: None,
                    models: BTreeMap::from([(
                        model_id.to_string(),
                        CatalogueModel {
                            id: model_id.to_string(),
                            name: name.to_string(),
                            family: None,
                            caps: Default::default(),
                            limit: CatalogueLimits::default(),
                            cost: Some(Cost {
                                input,
                                output: input * 5.0,
                                cache_read: None,
                                cache_write: None,
                            }),
                            status: ModelStatus::Active,
                            release_date: None,
                            knowledge: None,
                            lab: None,
                            kind: None,
                            route: None,
                        },
                    )]),
                    dialect: Some(DialectKind::Bedrock),
                    kind: ProviderKind::Cloud,
                },
            );
            data
        };

        let catalogue = Catalogue::new(data_with("Nova Lite (old name)", 1.0));
        let entry = ProfileEntry {
            arn: "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc".into(),
            name: Some("Acme Prod — Claude".into()),
            model: Some(model_id.into()),
            ..Default::default()
        };
        let before = entry_pricing(&catalogue, &entry);
        assert!(matches!(&before, EntryPricing::FromCatalogue { cost, .. } if cost.input == 1.0));
        let label = |catalogue: &Catalogue| {
            catalogue
                .model(&ProviderId::AMAZON_BEDROCK_SSO, model_id)
                .expect("the model is listed")
                .name
        };
        assert_eq!(label(&catalogue), "Nova Lite (old name)");

        // The refresh: same id, new name, new rate. Nothing on the entry is touched to take it.
        let unchanged = entry.clone();
        catalogue.swap(data_with("Nova Lite (new name)", 2.0));
        let after = entry_pricing(&catalogue, &entry);
        assert!(
            matches!(&after, EntryPricing::FromCatalogue { cost, .. } if cost.input == 2.0),
            "{after:?}"
        );
        assert_eq!(label(&catalogue), "Nova Lite (new name)");
        assert_eq!(entry, unchanged, "the entry is re-read, never rewritten");
        // The dropdown relabels too: the same stored id now searches under its new name.
        assert!(pricing_models(&catalogue, Some("new name")).iter().any(|o| o.id == model_id));

        // A hand-entered price outlives a refresh: it wins and no lookup happens.
        let hand = Cost { input: 0.5, output: 3.0, cache_read: None, cache_write: None };
        let priced_by_hand = ProfileEntry { price: Some(hand.clone()), ..entry.clone() };
        assert_eq!(entry_pricing(&catalogue, &priced_by_hand), EntryPricing::Explicit(hand));
    }

    /// T043 / SC-021: the three absences are told apart by their reasons alone — each non-empty,
    /// each naming its own cause (the gone case with the missing id inside it) — and a fix
    /// clears the reason without touching anything else.
    #[test]
    fn every_absence_names_its_own_cause_and_a_fix_clears_it() {
        use crate::catalogue::data::CatalogueData;

        let seeded = Catalogue::new(seed::load_seed());
        let cold = Catalogue::new(CatalogueData::empty());
        let entry = |price: Option<Cost>, model: Option<&str>| ProfileEntry {
            arn: "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc".into(),
            name: Some("Acme Prod — Claude".into()),
            model: model.map(str::to_string),
            price,
            ..Default::default()
        };
        let gone_id = "anthropic.retired-model-v1";

        let unset = entry_pricing(&seeded, &entry(None, None));
        let gone = entry_pricing(&seeded, &entry(None, Some(gone_id)));
        // No catalogue wins over both absences, for an entry with no model and for one with a
        // valid model paired — it is checked before `model` is read.
        let absent = entry_pricing(&cold, &entry(None, None));
        let absent_paired = entry_pricing(&cold, &entry(None, Some("amazon.nova-lite-v1:0")));

        assert_eq!(unset.state(), "not_set");
        assert_eq!(gone.state(), "not_resolved");
        assert_eq!(absent.state(), "no_catalogue");
        assert_eq!(absent_paired.state(), "no_catalogue");
        assert_eq!(absent.reason(), absent_paired.reason());

        let (not_set_reason, gone_reason, no_catalogue_reason) = (
            unset.reason().expect("every absence carries a reason"),
            gone.reason().expect("every absence carries a reason"),
            absent.reason().expect("every absence carries a reason"),
        );
        assert!(!not_set_reason.is_empty() && !gone_reason.is_empty() && !no_catalogue_reason.is_empty());

        // Each names its own cause, and never one of the other two.
        let causes = ["no model is paired with this ARN", "no longer in the catalogue", "carries no Bedrock model list"];
        for reason in [&not_set_reason, &gone_reason, &no_catalogue_reason] {
            let own = causes.iter().filter(|cause| reason.contains(**cause)).count();
            assert_eq!(own, 1, "{reason:?} names {own} of the three causes");
        }
        assert!(not_set_reason.contains(causes[0]));
        assert!(gone_reason.contains(causes[1]));
        assert!(no_catalogue_reason.contains(causes[2]));
        // The gone case has the stored id inside the reason, so it can be re-picked.
        assert!(gone_reason.contains(gone_id), "{gone_reason}");
        assert!(!not_set_reason.contains(gone_id) && !no_catalogue_reason.contains(gone_id));
        // No two of the three share wording, and each keeps the way out.
        assert_ne!(not_set_reason, gone_reason);
        assert_ne!(not_set_reason, no_catalogue_reason);
        assert_ne!(gone_reason, no_catalogue_reason);
        for reason in [&not_set_reason, &gone_reason, &no_catalogue_reason] {
            assert!(
                reason.contains("enter a price by hand") || reason.contains("pick one"),
                "the way out is stated: {reason}"
            );
        }

        // Re-picking a model clears the reason: the entry is priced and nothing else moves.
        let repicked = entry(None, Some("amazon.nova-lite-v1:0"));
        let priced = entry_pricing(&seeded, &repicked);
        assert_eq!(priced.state(), "from_catalogue");
        assert_eq!(priced.flag(), None);
        assert_eq!(priced.reason(), None);
        assert_eq!(repicked.model.as_deref(), Some("amazon.nova-lite-v1:0"));
        assert_eq!(repicked.price, None);
        assert_eq!(repicked.name.as_deref(), Some("Acme Prod — Claude"));

        // Setting a price clears it too, even when the paired id is gone — and the absence of a
        // sibling entry is unaffected: one entry's fix is not another's.
        let hand = Cost { input: 2.0, output: 8.0, cache_read: None, cache_write: None };
        let by_hand = entry_pricing(&seeded, &entry(Some(hand.clone()), Some(gone_id)));
        assert_eq!(by_hand, EntryPricing::Explicit(hand));
        assert_eq!(by_hand.flag(), None);
        assert_eq!(by_hand.reason(), None);
        assert_eq!(entry_pricing(&seeded, &entry(None, None)), EntryPricing::NotSet);
    }

    /// T039: an id the catalogue still lists but carries no cost for is *not* "gone". Only the
    /// five wire states exist, so it stays `not_resolved`; the reason must name the real cause
    /// instead of repeating the contract's gone-case sentence.
    #[test]
    fn a_listed_model_with_no_cost_is_not_reported_as_gone() {
        use crate::catalogue::data::{
            Capabilities, CatalogueData, CatalogueModel, CatalogueProvider, Limits as CatalogueLimits,
        };
        use std::collections::BTreeMap;

        let id = "amazon.example-unpriced-v1:0";
        let mut data = CatalogueData::empty();
        data.providers.insert(
            ProviderId::AMAZON_BEDROCK,
            CatalogueProvider {
                id: ProviderId::AMAZON_BEDROCK,
                name: "Amazon Bedrock".into(),
                env: vec![],
                api: None,
                npm: "ai-sdk".into(),
                doc: None,
                models: BTreeMap::from([(
                    id.to_string(),
                    CatalogueModel {
                        id: id.to_string(),
                        name: "Unpriced".into(),
                        family: None,
                        caps: Capabilities::default(),
                        limit: CatalogueLimits::default(),
                        cost: None,
                        status: ModelStatus::Active,
                        release_date: None,
                        knowledge: None,
                        lab: None,
                        kind: None,
                        route: None,
                    },
                )]),
                dialect: Some(DialectKind::Bedrock),
                kind: ProviderKind::Cloud,
            },
        );
        let catalogue = Catalogue::new(data);
        let entry = ProfileEntry {
            arn: "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc".into(),
            model: Some(id.into()),
            ..Default::default()
        };

        let priced = entry_pricing(&catalogue, &entry);
        assert!(
            matches!(priced, EntryPricing::NotResolved { in_catalogue: true, .. }),
            "{priced:?}"
        );
        assert_eq!(priced.state(), "not_resolved");
        assert_eq!(priced.flag(), Some("pricing not resolved"));
        assert_eq!(priced.cost(), None, "unpriced, never zero");
        let reason = priced.reason().expect("an absence always has a reason");
        assert!(reason.contains(id), "the id is inside the reason: {reason}");
        assert!(
            !reason.contains("no longer in the catalogue"),
            "it is still listed, so the gone wording would be false: {reason}"
        );
        assert!(reason.contains("without a cost"), "{reason}");
        assert!(reason.contains("enter a price by hand"), "{reason}");

        // The same state, but the two causes never share wording.
        let gone = entry_pricing(
            &catalogue,
            &ProfileEntry { model: Some("amazon.withdrawn-v1:0".into()), ..entry.clone() },
        );
        assert!(matches!(gone, EntryPricing::NotResolved { in_catalogue: false, .. }));
        assert_ne!(gone.reason(), priced.reason());
    }

    /// T039: the settings row and the model list publish the entry's pricing from its current
    /// state, and the list puts entries first with the catalogue's own Bedrock models after them.
    /// No AWS call and no session: the entries are the connection's own row (contracts §5, §5a).
    #[tokio::test]
    async fn the_sso_model_list_puts_entries_first_with_their_pricing() {
        use crate::config::VizierConfig;
        use crate::schema::{ProviderCredentials, ProviderEntry};
        use crate::storage::provider::ProviderStorage;

        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let arn = "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc";
        let other = "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/def";
        deps.storage
            .upsert_provider(&ProviderEntry {
                id: ProviderId::AMAZON_BEDROCK_SSO,
                credentials: ProviderCredentials {
                    profiles: vec![
                        ProfileEntry {
                            arn: arn.into(),
                            name: Some("Acme Prod — Claude".into()),
                            model: Some("amazon.nova-lite-v1:0".into()),
                            ..Default::default()
                        },
                        ProfileEntry { arn: other.into(), ..Default::default() },
                    ],
                    ..Default::default()
                },
            })
            .await
            .unwrap();

        let models = models_for(&deps, &ProviderId::AMAZON_BEDROCK_SSO, true, ModelCapability::Chat)
            .await
            .expect("the SSO id lists models");

        // Entries first, each identified by its ARN and shown by its own name.
        assert_eq!(models[0].id, arn);
        assert_eq!(models[0].name, "Acme Prod — Claude");
        assert_eq!(models[0].origin.as_deref(), Some(INFERENCE_PROFILE_ORIGIN));
        assert_eq!(models[1].id, other);
        assert_eq!(models[1].name, "def", "no name falls back to the ARN's profile id");

        // The paired entry is priced from the catalogue and carries no label or reason.
        let paired = models[0].pricing.clone().expect("pricing is published");
        assert_eq!(paired.state, "from_catalogue");
        assert_eq!(paired.model.as_deref(), Some("amazon.nova-lite-v1:0"));
        assert!(paired.cost.is_some() && models[0].cost.is_some());
        assert_eq!(paired.flag, None);
        assert_eq!(paired.reason, None);

        // The unpaired one is unpriced, with a cause and the way out — never a bare label.
        let unpaired = models[1].pricing.clone().expect("pricing is published");
        assert_eq!(unpaired.state, "not_set");
        assert!(models[1].cost.is_none(), "unpriced, not zero");
        assert_eq!(unpaired.flag, Some("pricing not set"));
        let reason = unpaired.reason.expect("an absence always has a reason");
        assert!(reason.contains("no model is paired with this ARN"), "{reason}");
        assert!(reason.contains("enter a price by hand"), "{reason}");

        // Limits are the entry's own: unset stays unknown, never the paired model's values.
        assert_eq!(models[0].limit.context, None);
        assert_eq!(models[0].caps.tool_call, None);

        // Then the catalogue's Bedrock list, unchanged, and it keeps the default.
        assert!(models.len() > 100, "the catalogue's Bedrock models follow the entries");
        assert!(models.iter().skip(2).any(|m| m.id == "amazon.nova-lite-v1:0"));
        assert!(!models[0].default && !models[1].default);
        let defaults: Vec<&str> =
            models.iter().filter(|m| m.default).map(|m| m.id.as_str()).collect();
        assert_eq!(defaults, vec![models[2].id.as_str()], "the first catalogue model is the default");
    }

    #[tokio::test]
    async fn venice_image_models_are_listed_for_image_capability() {
        use crate::config::VizierConfig;

        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let models = models_for(&deps, &ProviderId::VENICE, false, ModelCapability::Image)
            .await
            .expect("Venice lists images");
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"venice-sd35"), "{ids:?}");
        assert!(ids.contains(&"seedream-v5-5-edit"), "{ids:?}");
        assert!(ids.contains(&"qwen-edit-uncensored"), "{ids:?}");
        assert!(models.len() > 50, "Venice publishes image and edit models");
        assert_eq!(models.iter().filter(|m| m.default).count(), 1);
        assert!(models.iter().find(|m| m.id == "venice-sd35").is_some_and(|m| m.name == "Venice SD35"));
        assert!(models.iter().find(|m| m.id == "seedream-v5-5-edit").is_some_and(|m| m.name == "Seedream V5.5 · Edit"));
        assert!(models.iter().find(|m| m.id == "seedream-v5-5").is_some_and(|m| m.name == "Seedream V5.5"));
        let chat = models_for(&deps, &ProviderId::VENICE, false, ModelCapability::Chat).await.unwrap();
        assert!(!chat.iter().any(|m| m.id == "venice-sd35"), "an image model is never a chat choice");
    }

    #[tokio::test]
    async fn validates_exact_current_chat_choices_and_rejects_unavailable_models() {
        use crate::config::VizierConfig;

        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let valid = crate::schema::ModelOverride {
            provider: "dummyplug".into(),
            model: "dummyplug".into(),
        };
        let resolved = validate_chat_model_override(&deps, &valid).await.unwrap();
        assert_eq!(resolved.0, ProviderId::DUMMYPLUG);
        assert_eq!(resolved.1, "dummyplug");

        for (provider, model) in [
            ("unknown", "dummyplug"),
            ("dummyplug", "missing"),
            ("dummyplug", "dummyplug/extra"),
            ("elevenlabs", "model"),
        ] {
            let error = validate_chat_model_override(
                &deps,
                &crate::schema::ModelOverride { provider: provider.into(), model: model.into() },
            )
            .await
            .unwrap_err();
            assert_eq!(error.status(), 422, "{provider}/{model}");
            assert_eq!(error.code(), Some("model_override_unavailable"));
        }
    }

    /// T061 (FR-033a, contracts `media-and-test.md` §2–§3): chat is the only list that
    /// offers the saved entries, and the two media capabilities offer their foundation-model
    /// families alone — no ARN, no chat model, the documented default first and marked.
    #[tokio::test]
    async fn chat_offers_the_entries_and_the_media_capabilities_offer_only_their_families() {
        use crate::config::VizierConfig;
        use crate::llm::media::bedrock::{DEFAULT_EMBEDDING_MODEL, DEFAULT_IMAGE_MODEL, EmbeddingFamily, ImageFamily};
        use crate::schema::{ProviderCredentials, ProviderEntry};
        use crate::storage::provider::ProviderStorage;

        let dir = tempfile::tempdir().unwrap();
        let deps = VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let arn = "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/abc";
        deps.storage
            .upsert_provider(&ProviderEntry {
                id: ProviderId::AMAZON_BEDROCK_SSO,
                credentials: ProviderCredentials {
                    profiles: vec![ProfileEntry { arn: arn.into(), ..Default::default() }],
                    ..Default::default()
                },
            })
            .await
            .unwrap();

        for id in [ProviderId::AMAZON_BEDROCK_SSO, ProviderId::AMAZON_BEDROCK] {
            let embedding = models_for(&deps, &id, true, ModelCapability::Embedding)
                .await
                .unwrap_or_else(|| panic!("{id} lists embeddings"));
            let ids: Vec<&str> = embedding.iter().map(|m| m.id.as_str()).collect();
            assert_eq!(ids, EmbeddingFamily::ALL, "{id}: exactly the embedding families");
            assert_eq!(embedding[0].id, DEFAULT_EMBEDDING_MODEL, "{id}: default first");
            assert!(embedding[0].default, "{id}: the documented default is marked");
            assert!(
                embedding.iter().all(|m| !m.id.contains("inference-profile")),
                "{id}: no ARN is offered for embeddings"
            );

            let image = models_for(&deps, &id, true, ModelCapability::Image)
                .await
                .unwrap_or_else(|| panic!("{id} lists images"));
            let ids: Vec<&str> = image.iter().map(|m| m.id.as_str()).collect();
            assert_eq!(ids, ImageFamily::ALL, "{id}: exactly the image families");
            assert_eq!(image[0].id, DEFAULT_IMAGE_MODEL, "{id}: default first");
            assert!(image[0].default, "{id}: the documented default is marked");
            assert!(
                image.iter().all(|m| !m.id.contains("inference-profile")),
                "{id}: no ARN is offered for images"
            );

            // Every model these lists offer is one the build accepts, so the picker can never name
            // a model that a call later refuses.
            assert!(EmbeddingFamily::ALL.iter().all(|m| EmbeddingFamily::detect(m).is_some()));
            assert!(ImageFamily::ALL.iter().all(|m| ImageFamily::detect(m).is_some()));
        }

        // Chat keeps the entries first and the catalogue's chat models after them.
        let chat = models_for(&deps, &ProviderId::AMAZON_BEDROCK_SSO, true, ModelCapability::Chat)
            .await
            .unwrap();
        assert_eq!(chat[0].id, arn, "the ARN entry stays listed for chat");
        assert!(chat.len() > 100, "the catalogue's models follow it");
        assert!(
            !chat.iter().any(|m| m.id == DEFAULT_EMBEDDING_MODEL || m.id == DEFAULT_IMAGE_MODEL),
            "a media default is not a chat model"
        );

        // An unknown capability is refused rather than read as chat, so a media picker is never
        // silently handed chat models.
        for bad in ["", "embeddings", "speech", "Chat"] {
            assert!(ModelCapability::parse(bad).is_none(), "{bad:?} parsed");
        }
        assert_eq!(ModelCapability::UNKNOWN, "capability must be one of: chat, embedding, image");
        assert_eq!(ModelCapability::default(), ModelCapability::Chat);
        for (value, expected) in [
            ("chat", ModelCapability::Chat),
            ("embedding", ModelCapability::Embedding),
            ("image", ModelCapability::Image),
        ] {
            assert_eq!(ModelCapability::parse(value), Some(expected));
            assert_eq!(expected.as_str(), value);
        }
    }

    /// T041 (FR-034a.1, FR-034c, contracts §5a): the pricing dropdown reads the `amazon-bedrock`
    /// row as loaded — name plus id, searchable by either — and nothing else.
    #[test]
    fn the_pricing_dropdown_reads_the_loaded_bedrock_row_by_name_and_id() {
        use crate::catalogue::data::CatalogueData;

        let catalogue = Catalogue::new(seed::load_seed());
        let options = pricing_models(&catalogue, None);
        let loaded = catalogue.models(&ProviderId::AMAZON_BEDROCK_SSO, true);

        // The one list, in its order, with both fields carried through: no copy, no re-sort.
        assert_eq!(options.len(), loaded.len());
        assert!(options.len() > 100, "the whole Bedrock row, the 203-model figure");
        for (option, model) in options.iter().zip(&loaded) {
            assert_eq!(option.id, model.id);
            assert_eq!(option.name, model.name);
            assert!(!option.id.is_empty() && !option.name.is_empty());
        }

        // The unfiltered list: a deprecated model stays offered (a profile may still run it)...
        let deprecated = "anthropic.claude-sonnet-4-5-20250929-v1:0";
        assert!(options.iter().any(|o| o.id == deprecated));
        assert!(
            !catalogue
                .models(&ProviderId::AMAZON_BEDROCK_SSO, false)
                .iter()
                .any(|m| m.id == deprecated),
            "the default picker list is the one that hides it"
        );
        // ...and no ARN entry is ever an option: an ARN cannot be paired with an ARN.
        assert!(options.iter().all(|o| !o.id.starts_with("arn:")));

        // Searchable by id and by display name, case-insensitively; a miss is empty, a blank
        // query is no query.
        let by_id = pricing_models(&catalogue, Some("NOVA-LITE"));
        assert!(by_id.iter().any(|o| o.id == "amazon.nova-lite-v1:0"));
        assert!(by_id.iter().all(|o| {
            o.id.to_lowercase().contains("nova-lite") || o.name.to_lowercase().contains("nova-lite")
        }));
        let by_name = pricing_models(&catalogue, Some("  Nova 2 Lite "));
        assert!(by_name.iter().any(|o| o.id == "amazon.nova-2-lite-v1:0"));
        assert!(pricing_models(&catalogue, Some("no-such-bedrock-model")).is_empty());
        assert_eq!(pricing_models(&catalogue, Some("   ")).len(), options.len());

        // No AWS call, by construction: the function takes the catalogue and nothing else (no
        // deps, no http, no session, not async), and a cold catalogue lists nothing rather than
        // erroring — the dropdown opens before the list or a sign-in exists.
        assert!(pricing_models(&Catalogue::new(CatalogueData::empty()), None).is_empty());
    }
}
