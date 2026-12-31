use std::sync::Arc;

use crate::dependencies::VizierDependencies;
use crate::collections::{pauses::ModelPauses, reader::{self, Reading}, route::{self, RuleChoice, RuleContext}};
use crate::llm::failure::Cause;
use crate::llm::media::{
    self,
    bedrock::BedrockImages,
    huggingface::HuggingFaceImages,
    hyperbolic::HyperbolicImages,
    openai_shaped::{ImageApi, ImageSizing, OpenAiImages},
    venice::VeniceImages,
};
use crate::agents::agent::model::usage::UsageScope;
use crate::config::provider::ProviderId;
use crate::schema::agent::{ImageGenProvider, ImageGenToolSettings};
use crate::schema::{CollectionKind, RealModel, RuleWhen};
use crate::schema::usage::{MediaUnits, UsageKind};
use crate::usage::record::{MediaMeter, Measured, Reported};
use crate::{Result, VizierError};
use crate::storage::{agent::AgentStorage, collection::CollectionStorage, user::UserStorage};

/// A generated image and what the provider said it used.
pub struct GeneratedImage {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub reported: Reported,
}

/// The answer of one `image_generate` call, with who drew it and why when a rule or a fallback
/// decided.
pub struct DetailedImage {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub drawn_by: Option<RealModel>,
    pub because: Option<String>,
}

/// An image an agent passed in to steer generation: the bytes and the media type the session
/// file recorded for them.
#[derive(Clone)]
pub struct ReferenceImage {
    pub mime: String,
    pub data: Vec<u8>,
}

#[async_trait::async_trait]
pub trait VizierImageGenModel: Send + Sync {
    /// A text-only request when `references` is empty; an edit or variation when it is not.
    async fn generate(
        &self,
        prompt: &str,
        size: Option<&str>,
        references: &[ReferenceImage],
    ) -> Result<(Vec<u8>, String)>;

    /// [`Self::generate`] with the provider's own usage figures; a client that reads them from
    /// its response overrides this.
    async fn generate_reported(
        &self,
        prompt: &str,
        size: Option<&str>,
        references: &[ReferenceImage],
    ) -> Result<GeneratedImage> {
        let (bytes, mime) = self.generate(prompt, size, references).await?;
        Ok(GeneratedImage {
            bytes,
            mime,
            reported: Reported::default(),
        })
    }
}

enum Mode {
    Single(
        Arc<dyn VizierImageGenModel>,
        MediaMeter,
        Option<ProviderId>,
        VizierDependencies,
        String,
    ),
    Collection {
        agent_id: String,
        deps: VizierDependencies,
        settings: ImageGenToolSettings,
    },
}

pub struct VizierImageGen {
    mode: Mode,
}

fn build_image_model(
    provider: ImageGenProvider,
    endpoint: media::openai_shaped::Endpoint,
) -> Result<Arc<dyn VizierImageGenModel>> {
    Ok(match provider {
        ImageGenProvider::Openai => Arc::new(OpenAiImages {
            endpoint,
            api: ImageApi::Generations(ImageSizing::Size),
        }),
        ImageGenProvider::Openrouter => Arc::new(OpenAiImages {
            endpoint,
            api: ImageApi::OpenRouter,
        }),
        ImageGenProvider::Xai => Arc::new(OpenAiImages {
            endpoint,
            api: ImageApi::Generations(ImageSizing::AspectRatio("1:1")),
        }),
        ImageGenProvider::Huggingface => Arc::new(HuggingFaceImages(endpoint)),
        ImageGenProvider::Hyperbolic => Arc::new(HyperbolicImages(endpoint)),
        ImageGenProvider::Bedrock => Arc::new(BedrockImages::new(endpoint)?),
        ImageGenProvider::Venice => Arc::new(VeniceImages(endpoint)),
        ImageGenProvider::Together => Arc::new(OpenAiImages {
            endpoint,
            api: ImageApi::Together,
        }),
        ImageGenProvider::ByteplusAgentPlan => Arc::new(OpenAiImages {
            endpoint,
            api: ImageApi::Seedream,
        }),
        ImageGenProvider::Dummyplug => Arc::new(media::dummyplug::DummyplugImages),
    })
}

impl VizierImageGen {
    pub async fn new(
        settings: &ImageGenToolSettings,
        deps: &VizierDependencies,
        agent_id: &str,
    ) -> Result<Self> {
        if settings.collection.is_some() {
            return Ok(Self {
                mode: Mode::Collection {
                    agent_id: agent_id.to_string(),
                    deps: deps.clone(),
                    settings: settings.clone(),
                },
            });
        }
        let provider = &settings.provider;
        let model = settings
            .model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| provider.default_model().into());
        let Some(id) = provider.credentials() else {
            let meter = MediaMeter::new(
                agent_id,
                crate::usage::record::provider_name(provider),
                model,
                true,
                deps.storage.clone(),
            );
            return Ok(Self {
                mode: Mode::Single(
                    Arc::new(media::dummyplug::DummyplugImages),
                    meter,
                    None,
                    deps.clone(),
                    agent_id.to_string(),
                ),
            });
        };
        let meter = MediaMeter::new(agent_id, id.to_string(), model.clone(), false, deps.storage.clone());
        let endpoint = media::endpoint(deps, &id, model).await?;
        let model = build_image_model(provider.clone(), endpoint)?;
        Ok(Self {
            mode: Mode::Single(model, meter, Some(id), deps.clone(), agent_id.to_string()),
        })
    }

    pub async fn generate(
        &self,
        prompt: &str,
        size: Option<&str>,
        references: &[ReferenceImage],
        scope: &UsageScope,
    ) -> Result<(Vec<u8>, String)> {
        let out = self.generate_detailed(prompt, size, references, scope).await?;
        Ok((out.bytes, out.mime))
    }

    pub async fn generate_detailed(
        &self,
        prompt: &str,
        size: Option<&str>,
        references: &[ReferenceImage],
        scope: &UsageScope,
    ) -> Result<DetailedImage> {
        let started = std::time::Instant::now();
        let (bytes, mime) = match &self.mode {
            Mode::Single(model, meter, provider, deps, agent_id) => {
                if let Some(provider) = provider {
                    self.check_role(deps, agent_id, provider).await?;
                }
                let out = model.generate_reported(prompt, size, references).await?;
                meter.record(
                    scope,
                    UsageKind::Image,
                    out.reported,
                    Measured {
                        units: MediaUnits { images: 1, ..Default::default() },
                        input_tokens: None,
                        variant: size.filter(|s| !s.trim().is_empty()).map(str::to_string),
                    },
                    started.elapsed(),
                );
                (out.bytes, out.mime)
            }
            Mode::Collection { agent_id, deps, settings } => {
                return self.generate_collection(agent_id, deps, settings, prompt, size, references, scope).await;
            }
        };
        Ok(DetailedImage { bytes, mime, drawn_by: None, because: None })
    }

    #[allow(clippy::too_many_arguments)]
    async fn generate_collection(
        &self,
        agent_id: &str,
        deps: &VizierDependencies,
        settings: &ImageGenToolSettings,
        prompt: &str,
        size: Option<&str>,
        references: &[ReferenceImage],
        scope: &UsageScope,
    ) -> Result<DetailedImage> {
        let chosen = settings.collection.as_ref().expect("collection mode has one");
        let collection = deps
            .storage
            .get_collection(&chosen.id)
            .await
            .map_err(|e| VizierError(e.to_string()))?
            .ok_or_else(|| VizierError(format!("the collection \"{}\" no longer exists", chosen.id)))?;
        let model_def = collection
            .models
            .iter()
            .find(|m| m.id == chosen.model)
            .ok_or_else(|| VizierError(format!("the collection model \"{}\" no longer exists in \"{}\"", chosen.model, collection.name)))?;
        if model_def.kind != CollectionKind::Image {
            return Err(VizierError(format!("\"{}\" is not an image model", model_def.name)));
        }
        self.check_role(deps, agent_id, &chosen.id).await?;
        let config = deps.storage.get_agent(agent_id).await.ok().flatten();

        struct Candidate {
            spec: RealModel,
            provider: ImageGenProvider,
            model: Arc<dyn VizierImageGenModel>,
        }
        let mut all_reals: Vec<RealModel> = model_def.steps.clone();
        for rule in &model_def.rules {
            if !all_reals.contains(&rule.r#use) {
                all_reals.push(rule.r#use.clone());
            }
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        for spec in &all_reals {
            let Some(provider) = ImageGenProvider::for_provider(&spec.provider) else {
                continue;
            };
            let model = if provider == ImageGenProvider::Dummyplug {
                Arc::new(media::dummyplug::DummyplugImages) as Arc<dyn VizierImageGenModel>
            } else {
                let endpoint = match media::endpoint(deps, &spec.provider, spec.model.clone()).await {
                    Ok(endpoint) => endpoint,
                    Err(_) => continue,
                };
                match build_image_model(provider.clone(), endpoint) {
                    Ok(model) => model,
                    Err(_) => continue,
                }
            };
            candidates.push(Candidate { spec: spec.clone(), provider, model });
        }
        if candidates.is_empty() {
            return Err(VizierError(format!("no model in collection model \"{}\" could be built", model_def.name)));
        }
        let index_of = |real: &RealModel| candidates.iter().position(|c| c.spec == *real);
        let has_references = !references.is_empty();
        let reference_count = references.len();
        let accepts_references = |candidate: &Candidate| {
            !has_references
                || candidate
                    .provider
                    .reference_limit(&candidate.spec.model)
                    .is_none_or(|limit| reference_count <= limit)
        };
        let paused = deps.model_pauses.clone();
        let reader_config = config.clone();
        let has_reader_config = reader_config.is_some();
        let reader_real = model_def.reader.clone();
        let deps_for_reader = deps.clone();
        let prompt_for_reader = prompt.to_string();
        let choice = route::choose_rule(
            RuleContext {
                rules: &model_def.rules,
                has_images: false,
                has_references,
                chat_tokens: 0,
                usual_window: None,
                checkpoint_threshold: 0.0,
                last: None,
            },
            |real| {
                let index = index_of(real).ok_or(Cause::NotConnected)?;
                let candidate = &candidates[index];
                if !accepts_references(candidate) {
                    return Err(Cause::NoReferences);
                }
                Ok(())
            },
            |real| paused.is_paused(&real.provider, &real.model),
            |real| index_of(real).is_some(),
            move |topics| {
                let deps = deps_for_reader.clone();
                let reader = reader_real.clone();
                let prompt = prompt_for_reader.clone();
                async move {
                    if !has_reader_config {
                        return None;
                    }
                    let reader = reader?;
                    let no_retry = crate::schema::agent::CompletionRetryConfig {
                        max_attempts: 1,
                        ..Default::default()
                    };
                    let overrides = crate::llm::resolve::ModelOverrides {
                        effort: Some(crate::llm::effort::Effort::Off),
                        ..Default::default()
                    };
                    let mut resolved = crate::llm::resolve::resolve(&deps, &reader.provider, &reader.model, &overrides).await.ok()?;
                    crate::llm::resolve::fill_from_provider(&mut resolved, &deps.http, overrides.effort).await;
                    let chat = crate::llm::build(resolved, deps.http.clone(), no_retry);
                    let request = reader::build_request(&topics, &prompt, &[], false);
                    let deadline = Some(tokio::time::Instant::now() + std::time::Duration::from_secs(5));
                    let response = chat.complete_until_failure(request, deadline, false).await.ok()?;
                    Some(reader::parse(&response.text(), topics.len(), false))
                }
            },
        )
        .await;
        let (first, mut chosen_by_rule) = match choice {
            RuleChoice::Rule { real, .. } => (Some(real), true),
            RuleChoice::FollowUp { real, .. } => (Some(real), false),
            RuleChoice::None => (None, false),
        };
        let arrangement = route::arrange(
            first.as_ref(),
            &model_def.steps,
            |real| {
                let index = index_of(real).ok_or(Cause::NotConnected)?;
                if !accepts_references(&candidates[index]) {
                    return Err(Cause::NoReferences);
                }
                Ok(())
            },
            |real| deps.model_pauses.is_paused(&real.provider, &real.model),
        );
        let order = arrangement.candidates;
        if let Some(first_order) = order.first()
            && first_order != &model_def.steps[0]
            && arrangement.skipped.is_empty()
        {
            chosen_by_rule = true;
        }
        let mut failures: Vec<(RealModel, Cause)> = arrangement.skipped.clone();
        let mut to_pause: Vec<(ProviderId, String)> = Vec::new();
        let mut moved_from: Option<(RealModel, Cause)> = arrangement.skipped.first().cloned();
        for (i, spec) in order.iter().enumerate() {
            let Some(index) = index_of(spec) else { continue };
            let candidate = &candidates[index];
            if !accepts_references(candidate) {
                failures.push((candidate.spec.clone(), Cause::NoReferences));
                continue;
            }
            let another_left = order[i + 1..].iter().any(|r| {
                index_of(r).is_some_and(|next| accepts_references(&candidates[next]))
            });
            let effective_size = match size {
                Some(value) if !is_wxh(value) && !candidate.provider.understands_size_tiers() => None,
                other => other,
            };
            let started = std::time::Instant::now();
            let call = candidate.model.generate_reported(prompt, effective_size, references);
            let out = if another_left {
                match tokio::time::timeout(std::time::Duration::from_secs(300), call).await {
                    Ok(result) => result,
                    Err(_) => Err(VizierError("image generation: no answer within 300s".into())),
                }
            } else {
                call.await
            };
            match out {
                Ok(out) => {
                    for (p, m) in &to_pause {
                        deps.model_pauses.pause(p, m);
                    }
                    let meter = MediaMeter::new(
                        agent_id,
                        candidate.spec.provider.to_string(),
                        candidate.spec.model.clone(),
                        false,
                        deps.storage.clone(),
                    );
                    meter.record(
                        scope,
                        UsageKind::Image,
                        out.reported,
                        Measured {
                            units: MediaUnits { images: 1, ..Default::default() },
                            input_tokens: None,
                            variant: effective_size.filter(|s| !s.trim().is_empty()).map(str::to_string),
                        },
                        started.elapsed(),
                    );
                    let decided = chosen_by_rule || moved_from.is_some();
                    let because = match &moved_from {
                        Some((from, cause)) => Some(format!(
                            "fallback from {}/{}: {}",
                            from.provider,
                            from.model,
                            cause.as_str()
                        )),
                        None if chosen_by_rule => Some("a rule picked it".to_string()),
                        None => None,
                    };
                    return Ok(DetailedImage {
                        bytes: out.bytes,
                        mime: out.mime,
                        drawn_by: decided.then_some(candidate.spec.clone()),
                        because,
                    });
                }
                Err(err) => {
                    let cause = image_cause(&err);
                    if cause.pause {
                        to_pause.push((candidate.spec.provider.clone(), candidate.spec.model.clone()));
                    }
                    failures.push((candidate.spec.clone(), cause.cause));
                    if cause.move_on && another_left {
                        moved_from = Some((candidate.spec.clone(), cause.cause));
                        continue;
                    }
                    return Err(err);
                }
            }
        }
        Err(VizierError("no image model in the collection answered".into()))
    }

    async fn check_role(
        &self,
        deps: &VizierDependencies,
        agent_id: &str,
        provider: &ProviderId,
    ) -> Result<()> {
        let Some(config) = deps.storage.get_agent(agent_id).await.ok().flatten() else {
            return Ok(());
        };
        let allowed = crate::model_access::for_agent(&deps.storage, &config)
            .await
            .unwrap_or_else(|_| crate::model_access::Allowed::Only(Vec::new()));
        if allowed.permits(provider) {
            Ok(())
        } else {
            Err(VizierError(format!(
                "the model \"{provider}\" {}",
                crate::schema::MODEL_NOT_ALLOWED
            )))
        }
    }
}

fn is_wxh(size: &str) -> bool {
    let Some((w, h)) = size.split_once('x') else { return false };
    w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok()
}

struct ImageFailure {
    cause: Cause,
    move_on: bool,
    pause: bool,
}

fn has_status(text: &str, code: u16) -> bool {
    let needle = code.to_string();
    text.match_indices(&needle).any(|(start, _)| {
        let before = text[..start].chars().next_back();
        let after = text[start + needle.len()..].chars().next();
        let boundary_before = before.is_none_or(|c| !c.is_ascii_alphanumeric());
        let boundary_after = after.is_none_or(|c| !c.is_ascii_alphanumeric());
        boundary_before && boundary_after
    })
}

fn image_cause(err: &VizierError) -> ImageFailure {
    let text = err.to_string().to_ascii_lowercase();
    let moderation = [
        "moderation", "safety", "content policy", "content_policy",
        "content filter", "content_filter", "flagged", "blocked",
    ];
    if moderation.iter().any(|word| text.contains(word)) {
        return ImageFailure { cause: Cause::Refused, move_on: false, pause: false };
    }
    let size = text.contains("size");
    if size && (has_status(&text, 400) || text.contains("invalid")) {
        return ImageFailure { cause: Cause::BadSize, move_on: true, pause: false };
    }
    if has_status(&text, 402) || text.contains("insufficient credit") || text.contains("billing") || text.contains("quota") {
        return ImageFailure { cause: Cause::NoCredit, move_on: true, pause: true };
    }
    if has_status(&text, 401) || has_status(&text, 403) || text.contains("incorrect api key") || text.contains("unauthorized") {
        return ImageFailure { cause: Cause::KeyRejected, move_on: true, pause: true };
    }
    if has_status(&text, 404) || text.contains("model not found") || text.contains("no such model") {
        return ImageFailure { cause: Cause::Missing, move_on: true, pause: true };
    }
    if has_status(&text, 429) || text.contains("rate limit") {
        return ImageFailure { cause: Cause::RateLimited, move_on: true, pause: true };
    }
    if text.contains("context length") || text.contains("too many tokens") || text.contains("too long") {
        return ImageFailure { cause: Cause::TooLong, move_on: true, pause: false };
    }
    if has_status(&text, 400) || has_status(&text, 422) || text.contains("bad request") {
        return ImageFailure { cause: Cause::RequestError, move_on: false, pause: false };
    }
    if text.contains("no image") || text.contains("missing image data") {
        return ImageFailure { cause: Cause::Unavailable, move_on: true, pause: true };
    }
    ImageFailure { cause: Cause::Unavailable, move_on: true, pause: true }
}
