//! Who may use an app and who may drive it (`specs/072-agent-apps` FR-002, FR-025, FR-026):
//! an app is its owner's alone, and only an agent the owner may chat with drives it.

use crate::{
    access::Caller,
    schema::{VizierChannelId, VizierSession},
    storage::{
        VizierStorage, agent::AgentStorage, app::AppRecord, user::{User, UserStorage},
    },
};

/// The owner's account as it is now, with what decides which agents they may use.
struct Owner {
    user: User,
    is_system: bool,
    permissions: Vec<String>,
}

impl Owner {
    fn caller(&self) -> Caller<'_> {
        Caller {
            user_id: &self.user.user_id,
            is_system: self.is_system,
            permissions: &self.permissions,
        }
    }
}

async fn owner(storage: &VizierStorage, user_id: &str) -> Option<Owner> {
    let user = storage.get_user_by_id(user_id).await.ok().flatten()?;
    let role = storage.get_role(&user.role_id).await.ok().flatten()?;
    Some(Owner {
        user,
        is_system: role.is_system,
        permissions: role.permissions,
    })
}

/// Whether the person may chat with the agent now, so it may drive their app. Read afresh, so
/// a removed permission applies to the next turn and the next call.
pub async fn may_drive(storage: &VizierStorage, owner_user_id: &str, agent_id: &str) -> bool {
    let Some(owner) = owner(storage, owner_user_id).await else {
        return false;
    };
    match storage.get_agent(agent_id).await {
        Ok(Some(config)) => owner.caller().views(&config),
        _ => false,
    }
}

/// The app's driver, when it has one its owner may still use.
pub async fn usable_driver(storage: &VizierStorage, app: &AppRecord) -> Option<String> {
    let driver = app.driver_agent_id.clone()?;
    may_drive(storage, &app.owner_user_id, &driver)
        .await
        .then_some(driver)
}

/// The app a session is a conversation of, when the session is the app's driver talking with
/// its owner. Anything else - another driver's old conversation, another person - is `None`.
pub async fn app_of_session(
    storage: &VizierStorage,
    session: &VizierSession,
    app: AppRecord,
) -> Option<AppRecord> {
    let VizierChannelId::App(username, app_id) = &session.1 else {
        return None;
    };
    if *app_id != app.id || app.driver_agent_id.as_deref() != Some(session.0.as_str()) {
        return None;
    }
    let user = storage.get_user(username).await.ok().flatten()?;
    if user.user_id != app.owner_user_id {
        return None;
    }
    may_drive(storage, &app.owner_user_id, &session.0)
        .await
        .then_some(app)
}
