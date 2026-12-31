//! The built-in `metavizier` addon: an agent that manages other agents for the person asking.
//! What it may do is decided per call, from that person's access (`crate::metavizier`).

use serde_json::Value;

use crate::{
    agents::tools::{
        VizierToolSet,
        metavizier::{
            AddIntegration, ChangeIntegration, ConfirmDeletion, CreateAgent, GetAgent, ListAgentIntegrations,
            ListAgents, ListOptions, RemoveIntegration, ConnectAgentGlobalServer, RequestDeletion, UpdateAgent,
        },
    },
    integrations::kind::{AgentToolContext, Contribution, IntegrationKind, KindListing},
    metavizier::ID,
    schema::{Integration, IntegrationFamily},
};

pub struct MetavizierKind;

impl IntegrationKind for MetavizierKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn required_flag(&self) -> Option<&'static str> {
        Some("addon-metavizier")
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "Metavizier".into(),
            description: "Create and manage other agents for the person talking to this one".into(),
            icon: "metavizier".into(),
            fields: vec![],
        }
    }

    fn required_permission(&self) -> Option<&'static str> {
        Some(crate::access::perm::METAVIZIER)
    }

    // An agent that could add this would be handing out the power to manage agents.
    fn agents_may_install(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "This agent will be able to create, change and delete agents, and manage their integrations, on behalf of whoever is talking to it.\n\nIt can only do what that person could do themselves, and only for people whose role includes Metavizier. Deleting an agent always asks first.\n\nAdministrators: for someone who manages every agent, this means every agent on this server.",
        )
    }

    fn validate(&self, _name: &str, _settings: &Value) -> Result<(), String> {
        Ok(())
    }

    fn contribute(&self, _integration: &Integration, ctx: &AgentToolContext) -> Contribution {
        Contribution {
            native: VizierToolSet::new()
                .tool(ListAgents::new(ctx.deps.clone()))
                .tool(GetAgent::new(ctx.deps.clone()))
                .tool(ListOptions::new(ctx.deps.clone()))
                .tool(CreateAgent::new(ctx.deps.clone()))
                .tool(UpdateAgent::new(ctx.deps.clone()))
                .tool(RequestDeletion::new(ctx.deps.clone()))
                .tool(ConfirmDeletion::new(ctx.deps.clone()))
                .tool(ListAgentIntegrations::new(ctx.deps.clone()))
                .tool(AddIntegration::new(ctx.deps.clone()))
                .tool(ChangeIntegration::new(ctx.deps.clone()))
                .tool(RemoveIntegration::new(ctx.deps.clone()))
                .tool(ConnectAgentGlobalServer::new(ctx.deps.clone())),
            mcp: None,
            addon: Some("metavizier".into()),
            hooks: vec![],
        }
    }
}
