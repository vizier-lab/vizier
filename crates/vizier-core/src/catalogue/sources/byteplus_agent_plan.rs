//! The chat models of BytePlus ModelArk's Agent Plan. models.dev has the pay-as-you-go
//! `byteplus` only, and the plan has its own endpoint, key and model names, so vizier lists them
//! itself. From the plan's overview and its OpenCode setup page (2026-12-29); thinking levels
//! from ModelArk's parameter table, and from models.dev for the models it leaves out.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use chrono::NaiveDate;

use crate::catalogue::data::{Capabilities, Limits, ProviderKind};
use crate::catalogue::source::{
    Authority, CatalogueSource, ModelFacts, ProviderConnection, SourceData, SourceId, SourceProvider,
};
use crate::config::provider::ProviderId;
use crate::llm::dialect::DialectKind;
use crate::llm::effort::{Effort, ReasoningOption};
use crate::llm::media::BYTEPLUS_AGENT_PLAN_BASE_URL;
use crate::schema::usage::UsageKind;

pub const NAME: &str = "BytePlus Agent Plan (subscription)";
pub const API_KEY_ENV: &str = "BYTEPLUS_AGENT_PLAN_API_KEY";

const AS_OF: (i32, u32, u32) = (2026, 12, 29);

const SEED_LEVELS: &[Effort] = &[Effort::Low, Effort::Medium, Effort::High];
const WIDE_LEVELS: &[Effort] = &[Effort::Low, Effort::High, Effort::Max];

struct Row {
    id: &'static str,
    name: &'static str,
    /// The maker, for the logo.
    lab: &'static str,
    context: u64,
    output: Option<u64>,
    /// Empty when it depends on the model the plan picks.
    input: &'static [&'static str],
    levels: &'static [Effort],
    can_switch_off: bool,
    released: Option<(i32, u32, u32)>,
}

const ROWS: &[Row] = &[
    Row {
        id: "ark-code-latest",
        name: "Auto (chosen in the BytePlus console)",
        lab: "bytedance-seed",
        context: 256_000,
        output: None,
        input: &[],
        levels: &[],
        can_switch_off: false,
        released: None,
    },
    Row {
        id: "seed-2.0-mini",
        name: "Seed 2.0 Mini",
        lab: "bytedance-seed",
        context: 256_000,
        output: Some(131_072),
        input: &["text", "image", "video", "audio"],
        levels: SEED_LEVELS,
        can_switch_off: true,
        released: Some((2026, 4, 28)),
    },
    Row {
        id: "seed-2.0-lite",
        name: "Seed 2.0 Lite",
        lab: "bytedance-seed",
        context: 256_000,
        output: Some(131_072),
        input: &["text", "image", "video", "audio"],
        levels: SEED_LEVELS,
        can_switch_off: true,
        released: Some((2026, 4, 28)),
    },
    Row {
        id: "dola-seed-2.1-turbo",
        name: "Seed 2.1 Turbo",
        lab: "bytedance-seed",
        context: 256_000,
        output: Some(262_144),
        input: &["text", "image", "video"],
        levels: SEED_LEVELS,
        can_switch_off: true,
        released: Some((2026, 6, 28)),
    },
    Row {
        id: "deepseek-v4.1-flash-economy",
        name: "DeepSeek V4.1 Flash Economy",
        lab: "deepseek",
        context: 1_024_000,
        output: Some(393_216),
        input: &["text", "image", "video"],
        levels: WIDE_LEVELS,
        can_switch_off: true,
        released: Some((2026, 12, 14)),
    },
    Row {
        id: "deepseek-v4.1-flash-1214",
        name: "DeepSeek V4.1 Flash 1214",
        lab: "deepseek",
        context: 1_024_000,
        output: Some(393_216),
        input: &["text", "image", "video"],
        levels: WIDE_LEVELS,
        can_switch_off: true,
        released: Some((2026, 12, 14)),
    },
    Row {
        id: "deepseek-v4-pro",
        name: "DeepSeek V4 Pro",
        lab: "deepseek",
        context: 1_024_000,
        output: Some(393_216),
        input: &["text"],
        levels: WIDE_LEVELS,
        can_switch_off: true,
        released: Some((2026, 8, 13)),
    },
    Row {
        id: "glm-5.4",
        name: "GLM-5.4",
        lab: "zhipuai",
        context: 1_024_000,
        output: Some(131_072),
        input: &["text", "image", "video"],
        levels: WIDE_LEVELS,
        can_switch_off: false,
        released: Some((2026, 11, 23)),
    },
];

impl Row {
    fn facts(&self) -> ModelFacts {
        let mut reasoning_options = vec![];
        if self.can_switch_off {
            reasoning_options.push(ReasoningOption::Toggle);
        }
        if !self.levels.is_empty() {
            reasoning_options.push(ReasoningOption::Effort {
                values: self.levels.to_vec(),
            });
        }
        ModelFacts {
            name: Some(self.name.into()),
            kind: Some(UsageKind::Text),
            caps: Capabilities {
                tool_call: Some(true),
                reasoning: Some(true),
                input: self.input.iter().map(|m| m.to_string()).collect(),
                output: vec!["text".into()],
                reasoning_options,
                interleaved: Some("reasoning_content".into()),
                ..Default::default()
            },
            limit: Limits {
                context: Some(self.context),
                input: None,
                output: self.output,
            },
            release_date: self
                .released
                .and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d)),
            lab: Some(self.lab.into()),
            ..Default::default()
        }
    }
}

fn provider() -> SourceProvider {
    SourceProvider {
        connection: Some(ProviderConnection {
            name: NAME.into(),
            env: vec![API_KEY_ENV.into()],
            api: Some(BYTEPLUS_AGENT_PLAN_BASE_URL.into()),
            npm: "@ai-sdk/openai-compatible".into(),
            doc: Some(
                "https://ai.byteplus.com/ark/region:ap-southeast-1/docs/agent-plan-personal-plan-overview".into(),
            ),
            dialect: Some(DialectKind::OpenAiChat),
            kind: ProviderKind::Cloud,
        }),
        models: ROWS.iter().map(|r| (r.id.to_string(), r.facts())).collect(),
        priced: BTreeMap::new(),
    }
}

pub struct ByteplusAgentPlan;

impl CatalogueSource for ByteplusAgentPlan {
    fn id(&self) -> SourceId {
        SourceId::BYTEPLUS_AGENT_PLAN
    }

    fn name(&self) -> &'static str {
        "BytePlus Agent Plan"
    }

    fn authority(&self, provider: &ProviderId) -> Authority {
        if *provider == ProviderId::BYTEPLUS_AGENT_PLAN {
            Authority::Curated
        } else {
            Authority::None
        }
    }

    fn data(&self) -> Arc<SourceData> {
        static DATA: LazyLock<Arc<SourceData>> = LazyLock::new(|| {
            let (y, m, d) = AS_OF;
            Arc::new(SourceData {
                fetched_at: NaiveDate::from_ymd_opt(y, m, d)
                    .map(crate::time::start_of_local_day)
                    .unwrap_or_else(crate::time::epoch),
                providers: BTreeMap::from([(ProviderId::BYTEPLUS_AGENT_PLAN, provider())]),
                ..SourceData::empty()
            })
        });
        DATA.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{Catalogue, aggregate::Query, seed::load_seed};
    use crate::llm::effort::Target;

    #[test]
    fn the_plan_lists_its_models_and_costs_nothing_per_call() {
        let c = Catalogue::standard(load_seed());
        let id = ProviderId::BYTEPLUS_AGENT_PLAN;
        assert_eq!(c.models(&id, false).len(), ROWS.len());
        let listing = c.providers(&[]).into_iter().filter(|p| p.id == id).collect::<Vec<_>>();
        assert_eq!(listing.len(), 1);
        assert_eq!(listing[0].model_count, ROWS.len());
        assert_eq!(listing[0].dialect, Some(DialectKind::OpenAiChat));
        for (model, kind) in [("glm-5.4", UsageKind::Text), ("skylark-embedding-vision", UsageKind::Embedding)] {
            let price = c.price(&id, &Query { model, kind, has_tokens: true, prefer: None });
            assert_eq!(price.source, SourceId::SUBSCRIPTION, "{model}");
        }
    }

    /// The plan names some models as their makers do, but has no price to lend.
    #[test]
    fn a_custom_provider_never_borrows_from_the_plan() {
        let c = Catalogue::standard(load_seed());
        let lent = c.find_model_by_id("deepseek-v4-pro", Some(DialectKind::OpenAiChat)).unwrap();
        assert!(lent.cost.is_some());
    }

    #[test]
    fn thinking_uses_the_switch_beside_the_level() {
        let c = Catalogue::standard(load_seed());
        let id = ProviderId::BYTEPLUS_AGENT_PLAN;
        let offered = |model: &str| {
            let m = c.model(&id, model).unwrap();
            Target { provider: &id, model, dialect: DialectKind::OpenAiChat, caps: &m.caps }.offered()
        };
        assert_eq!(offered("seed-2.0-lite"), [Effort::Off, Effort::Low, Effort::Medium, Effort::High]);
        assert_eq!(offered("glm-5.4"), [Effort::Low, Effort::High, Effort::Max]);
        assert!(offered("ark-code-latest").is_empty());
    }
}
