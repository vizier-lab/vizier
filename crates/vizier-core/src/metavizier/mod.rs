//! Managing agents for the person asking (the Metavizier addon).
//!
//! An agent has no access of its own here. Every call starts with [`acting`], which turns "who
//! is asking in this turn" into that person's [`Principal`], read afresh. The tools then call the
//! same services a person's own click does, so there is no second set of rules.

pub mod deletion;
pub mod record;

use crate::{
    access::{can_view_agent, perm},
    agents::tools::ToolContext,
    auth::{AuthMethod, Principal},
    dependencies::VizierDependencies,
    error::VizierError,
    schema::{AgentConfig, AgentId},
    service::Services,
    storage::{agent::AgentStorage, integration::IntegrationStorage},
};

/// The addon's id, and the category its tools are listed under.
pub const ID: &str = "metavizier";

/// An agent acting for a person, for one tool call.
#[derive(Debug, Clone)]
pub struct Acting {
    pub who: Principal,
    /// The agent doing it.
    pub agent_id: AgentId,
    pub agent_name: String,
    /// The conversation it was asked in.
    pub session: String,
}

impl Acting {
    /// Whether the person's role has `permission`.
    pub fn holds(&self, permission: &str) -> bool {
        crate::access::require(&self.who, permission).is_ok()
    }

    /// [`Acting::holds`], as a refusal that names what is missing.
    pub fn needs(&self, permission: &str) -> Result<(), VizierError> {
        if self.holds(permission) {
            Ok(())
        } else {
            Err(VizierError(format!("the role of the person asking doesn't include {permission}")))
        }
    }
}

/// The person this call is made for, or why there is none.
///
/// Nothing is remembered from an earlier call: a turn keeps the tools it started with, so the
/// addon, the role and the share may all have been taken away since.
pub async fn acting(deps: &VizierDependencies, ctx: &ToolContext) -> Result<Acting, VizierError> {
    let user_id = ctx.asker.person().map_err(|reason| VizierError(reason.to_string()))?;

    let agent_id = &ctx.session.0;
    let failed = |e: anyhow::Error| VizierError(format!("could not check this request: {e}"));
    let on = deps
        .storage
        .list_agent_integrations(agent_id)
        .await
        .map_err(failed)?
        .iter()
        .any(|integration| integration.kind == ID && integration.enabled);
    if !on {
        return Err(VizierError("metavizier is turned off for this agent".into()));
    }

    let who = Services::new(deps.clone())
        .resolve(&user_id, AuthMethod::OnBehalf { agent_id: agent_id.clone() })
        .await
        .map_err(|e| VizierError(format!("could not establish who is asking: {e}")))?;
    let agent = deps
        .storage
        .get_agent(agent_id)
        .await
        .map_err(failed)?
        .filter(|agent| can_view_agent(&who, agent))
        .ok_or_else(|| VizierError("the person asking can no longer use this agent".into()))?;
    let acting = Acting {
        who,
        agent_id: agent_id.clone(),
        agent_name: agent.name,
        session: ctx.session.to_slug(),
    };
    acting.needs(perm::METAVIZIER)?;
    Ok(acting)
}

/// The agent a call is about. One the person cannot see reads exactly like one that does not
/// exist, so nobody learns of an agent by guessing ids.
pub async fn target(
    deps: &VizierDependencies,
    acting: &Acting,
    agent_id: &str,
) -> Result<AgentConfig, VizierError> {
    if agent_id == acting.agent_id {
        return Err(VizierError(
            "an agent cannot manage itself; the person can do that on the agent's own page".into(),
        ));
    }
    deps.storage
        .get_agent(agent_id)
        .await
        .map_err(|e| VizierError(format!("could not read the agent: {e}")))?
        .filter(|agent| can_view_agent(&acting.who, agent))
        .ok_or_else(|| VizierError(format!("no agent '{agent_id}'")))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
