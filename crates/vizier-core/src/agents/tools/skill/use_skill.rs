use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::agents::tools::{ToolCategory, ToolContext, VizierTool};
use crate::dependencies::VizierDependencies;
use crate::error::VizierError;
use crate::schema::AgentId;

use super::scopes;

/// Load a skill's instructions, from whichever scope holds it: the agent's own skills first, then
/// the global ones.
pub struct UseSkill {
    skills: std::sync::Arc<dyn crate::skill::source::SkillSource>,
}

impl UseSkill {
    pub fn new(_agent_id: AgentId, deps: VizierDependencies) -> Self {
        Self { skills: deps.skills.clone() }
    }
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct UseSkillArgs {
    #[schemars(description = "slug of the skill to use")]
    pub slug: String,
}

#[async_trait::async_trait]
impl VizierTool for UseSkill {
    type Input = UseSkillArgs;
    type Output = String;

    fn category() -> Option<ToolCategory> {
        Some(ToolCategory::Skills)
    }

    fn name() -> String {
        "use_skill".to_string()
    }

    fn description(&self) -> String {
        "load a skill's full instructions/content into context. Call list_skills or \
         get_skill_details first if you're not sure which skill to use."
            .into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let Some(scoped) = scopes(ctx, self.skills.as_ref()).await.find(&args.slug) else {
            return Err(VizierError(format!("Skill '{}' not found", args.slug)));
        };
        Ok(scoped.skill.content)
    }
}
