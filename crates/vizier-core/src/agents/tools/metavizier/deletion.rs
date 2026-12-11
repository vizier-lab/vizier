use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    access::{AgentAction, may},
    agents::tools::{ToolCategory, ToolContext, VizierTool},
    dependencies::VizierDependencies,
    error::VizierError,
    metavizier::{
        Acting, acting,
        deletion::{self, DeletionRequest, MAX_AGENTS, Unconfirmed},
        record::{Done, recorded},
        target,
    },
    questions::present::present,
    schema::{AgentId, agent_change::AgentChangeAction},
    service::Services,
    storage::question::QuestionStorage,
};

// --- metavizier_request_deletion -------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct RequestDeletionArgs {
    /// The ids of the agents to delete, 1 to 10.
    pub agent_ids: Vec<String>,
}

pub struct RequestDeletion {
    deps: VizierDependencies,
}

impl RequestDeletion {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }
}

#[async_trait::async_trait]
impl VizierTool for RequestDeletion {
    type Input = RequestDeletionArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_request_deletion".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn ends_turn() -> bool {
        true
    }

    fn description(&self) -> String {
        "Ask the person to confirm that these agents may be deleted. Nothing is deleted yet: they see a question naming each agent, and their answer is your next message. If they say yes, call metavizier_confirm_deletion with the `confirmation_id` in that same turn.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let mut ids: Vec<AgentId> = vec![];
        for id in args.agent_ids {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() || ids.len() > MAX_AGENTS {
            return Err(VizierError(format!("name 1 to {MAX_AGENTS} agents to delete")));
        }

        let (mut agents, mut refused) = (vec![], vec![]);
        for id in &ids {
            let checked = match target(&self.deps, &acting, id).await {
                Ok(config) => may(&acting.who, &config, AgentAction::Delete)
                    .map(|()| config)
                    .map_err(|e| e.message().to_string()),
                Err(e) => Err(e.0),
            };
            match checked {
                Ok(config) => agents.push((id.clone(), config.name)),
                Err(reason) => refused.push(format!("{id}: {reason}")),
            }
        }
        if !refused.is_empty() {
            return Err(VizierError(format!("nothing was asked. {}", refused.join("; "))));
        }
        let card = deletion::card(&agents)
            .ok_or_else(|| VizierError("these don't all fit on one question; ask about fewer agents at a time".into()))?;

        let (storage, questions) = (&self.deps.storage, &self.deps.questions);
        let set = present(storage, &self.deps.transport, questions, ctx, card).await?;
        let request = DeletionRequest {
            asked_by: acting.who.user_id,
            via_agent_id: acting.agent_id,
            session: acting.session,
            agent_ids: ids,
        };
        if let Err(e) = deletion::save(storage, &set.set_id, &request).await {
            // The card is up but a yes to it would do nothing, so take it away.
            if let Err(e) = storage.withdraw_question_set(&set.set_id).await {
                tracing::warn!(set_id = %set.set_id, "could not withdraw a deletion question: {e}");
            }
            return Err(e);
        }
        Ok(json!({ "status": "pending", "confirmation_id": set.set_id }))
    }
}

// --- metavizier_confirm_deletion -------------------------------------------------------------

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct ConfirmDeletionArgs {
    /// The `confirmation_id` metavizier_request_deletion gave. The person's answer names it as
    /// the question set's id.
    pub confirmation_id: String,
}

pub struct ConfirmDeletion {
    deps: VizierDependencies,
}

impl ConfirmDeletion {
    pub fn new(deps: VizierDependencies) -> Self {
        Self { deps }
    }

    /// Delete one agent, checked afresh. Returns a warning if its record could not be kept.
    async fn delete(&self, acting: &Acting, agent_id: &str) -> Result<Option<String>, VizierError> {
        let config = target(&self.deps, acting, agent_id).await?;
        let (services, who) = (Services::new(self.deps.clone()), acting.who.clone());
        let done = Done {
            agent_id: agent_id.to_string(),
            agent_name: config.name,
            owner_id: config.owner_id,
            action: AgentChangeAction::Deleted,
            target: None,
            fields: vec![],
        };
        let ((), warning) = recorded(&self.deps, acting, async move {
            crate::service::agents::delete(&services, &who, &done.agent_id, true).await?;
            Ok(((), done))
        })
        .await?;
        Ok(warning)
    }
}

#[async_trait::async_trait]
impl VizierTool for ConfirmDeletion {
    type Input = ConfirmDeletionArgs;
    type Output = Value;

    fn name() -> String {
        "metavizier_confirm_deletion".into()
    }

    fn category() -> Option<ToolCategory> {
        None
    }

    fn description(&self) -> String {
        "Delete the agents the person has just agreed to delete. Works only in the turn their own answer to metavizier_request_deletion opens, and once.".into()
    }

    async fn call(&self, args: Self::Input, ctx: &ToolContext) -> Result<Self::Output, VizierError> {
        let acting = acting(&self.deps, ctx).await?;
        let (storage, set_id) = (&self.deps.storage, &args.confirmation_id);
        let request = deletion::load(storage, set_id).await?;
        let set = storage
            .get_question_set(set_id)
            .await
            .map_err(|e| VizierError(format!("could not read the answer: {e}")))?;
        let agents = match deletion::confirmed(request, set.as_ref(), &acting, ctx.asker.answered(set_id).as_deref()) {
            Ok(agents) => agents,
            Err(why) => {
                if why == Unconfirmed::Kept {
                    deletion::forget(storage, set_id).await?;
                }
                return Err(VizierError(why.to_string()));
            }
        };
        deletion::forget(storage, set_id).await?;

        let (mut deleted, mut failed, mut warnings) = (vec![], vec![], vec![]);
        for agent_id in agents {
            match self.delete(&acting, &agent_id).await {
                Ok(warning) => {
                    warnings.extend(warning);
                    deleted.push(agent_id);
                }
                Err(reason) => failed.push(json!({ "agent_id": agent_id, "reason": reason.0 })),
            }
        }
        Ok(json!({ "deleted": deleted, "failed": failed, "warnings": warnings }))
    }
}
