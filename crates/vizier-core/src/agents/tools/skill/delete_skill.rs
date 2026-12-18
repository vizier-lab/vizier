use crate::storage::VizierStorage;
use crate::schema::learning::{ChangeAction, ChangeKind};
use std::sync::Arc;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::agents::skill::{deindex_skill, global_scope, scope_for_agent};
use crate::agents::tools::{ToolCategory, ToolContext, VizierTool};
use crate::dependencies::VizierDependencies;
use crate::error::VizierError;
use crate::indexer::VizierIndexer;
use crate::schema::AgentId;
use crate::skill::scopes::SkillScope;
use crate::skill::source::SkillSource;

pub struct DeleteSkill {
    agent_id: AgentId,
    skills: Arc<dyn SkillSource>,
    indexer: Option<VizierIndexer>,
    storage: Arc<VizierStorage>,
}

impl DeleteSkill {
    pub fn new(agent_id: AgentId, deps: VizierDependencies, indexer: Option<VizierIndexer>) -> Self {
        Self {
            skills: deps.skills.clone(),
            storage: deps.storage.clone(),
            agent_id,
            indexer,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct DeleteSkillArgs {
    #[schemars(description = "slug of the skill to delete")]
    pub slug: String,
}

#[async_trait::async_trait]
impl VizierTool for DeleteSkill {
    type Input = DeleteSkillArgs;
    type Output = String;

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Skills)
    }

    fn name() -> String {
        "delete_skill".to_string()
    }

    fn description(&self) -> String {
        "delete a skill and all its resources".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        // The agent's own skill first, as `create_skill` writes there; then a global one.
        let scope = if self
            .skills
            .remove(&SkillScope::Agent(self.agent_id.clone()), &args.slug)
            .await?
        {
            scope_for_agent(&self.agent_id)
        } else if self.skills.remove(&SkillScope::Global, &args.slug).await? {
            global_scope().to_string()
        } else {
            return Err(VizierError(format!("Skill '{}' not found", args.slug)));
        };

        if let Some(indexer) = &self.indexer {
            let _ = deindex_skill(indexer, &scope, &args.slug).await;
        }
        crate::learning::changes::record(
            &self.storage,
            ctx,
            ChangeKind::Skill,
            ChangeAction::Deleted,
            &args.slug,
        )
        .await;

        Ok(format!("Skill '{}' deleted", args.slug))
    }
}
