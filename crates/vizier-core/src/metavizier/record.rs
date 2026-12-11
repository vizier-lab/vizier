//! Making a change and recording it as one piece of work.

use std::future::Future;

use tracing::Instrument;

use crate::{
    dependencies::VizierDependencies,
    error::VizierError,
    metavizier::Acting,
    schema::{
        AgentId,
        agent_change::{AgentChange, AgentChangeAction},
    },
    service::ServiceError,
    storage::agent_change::AgentChangeStorage,
};

/// What a change did, as its record keeps it.
#[derive(Debug, Clone)]
pub struct Done {
    pub agent_id: AgentId,
    pub agent_name: String,
    pub owner_id: Option<String>,
    pub action: AgentChangeAction,
    /// The integration's name, for the integration actions.
    pub target: Option<String>,
    /// Names of the settings changed, never their values.
    pub fields: Vec<String>,
}

/// Run `change`, then record what it did. Returns its result, and a warning when the change was
/// made but could not be recorded. A change that turned out to change nothing gives no [`Done`].
///
/// Both happen in a task of their own that this waits for. A tool call is cut off at its time
/// limit, and a change that went on without its record would be one nobody is told about.
pub async fn recorded<T, D, F>(
    deps: &VizierDependencies,
    acting: &Acting,
    change: F,
) -> Result<(T, Option<String>), VizierError>
where
    T: Send + 'static,
    D: Into<Option<Done>> + Send + 'static,
    F: Future<Output = Result<(T, D), ServiceError>> + Send + 'static,
{
    let (deps, acting) = (deps.clone(), acting.clone());
    let work = async move {
        let (result, done) = change.await?;
        let Some(done) = done.into() else {
            return Ok((result, None));
        };
        let row = AgentChange {
            id: uuid::Uuid::new_v4().to_string(),
            agent_id: done.agent_id,
            agent_name: done.agent_name,
            owner_id: done.owner_id,
            asked_by: acting.who.user_id,
            asked_by_name: acting.who.username,
            via_agent_id: acting.agent_id,
            via_agent_name: acting.agent_name,
            session: acting.session,
            action: done.action,
            target: done.target,
            fields: done.fields,
            at: crate::time::now(),
        };
        let warning = match deps.storage.record_agent_change(&row).await {
            Ok(()) => None,
            Err(e) => {
                tracing::error!(
                    agent_id = %row.agent_id,
                    via_agent_id = %row.via_agent_id,
                    action = row.action.as_str(),
                    "a change made for a person could not be recorded: {e:#}"
                );
                Some("the change was made, but it could not be added to the agent changes record".to_string())
            }
        };
        deps.notifications.agent_changed(&row).await;
        Ok::<_, ServiceError>((result, warning))
    };
    tokio::spawn(work.in_current_span())
        .await
        .map_err(|e| VizierError(format!("the change stopped unexpectedly: {e}")))?
        .map_err(|e| VizierError(e.message().to_string()))
}
