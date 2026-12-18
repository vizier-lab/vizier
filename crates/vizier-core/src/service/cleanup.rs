//! Settings › Cleanup: the periods, when each cleanup runs next, and "Clean up now". All of it
//! needs `settings:cleanup`, since a run deletes everyone's conversations.

use super::{ServiceError, Services};
use crate::access::{Caller, perm};
use crate::auth::Principal;
use crate::cleanup::CleanupSource;
use crate::schema::cleanup::{
    CleanupCommand, CleanupPreview, CleanupReply, CleanupRun, CleanupSettings, CleanupStatus, CleanupTrigger,
};
use crate::transport::CleanupCommandError;

fn require(who: &Principal) -> Result<(), ServiceError> {
    let caller = Caller::from(who);
    if caller.is_system || caller.has(perm::SETTINGS_CLEANUP) {
        return Ok(());
    }
    Err(ServiceError::MissingPermission {
        permission: perm::SETTINGS_CLEANUP.into(),
        message: format!("Your role doesn't include {}", perm::SETTINGS_CLEANUP),
    })
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

fn nothing_to_clean() -> ServiceError {
    ServiceError::Invalid {
        status: 400,
        message: "Both cleanups are off; set a period to clean up".into(),
        code: Some("nothing_to_clean".into()),
    }
}

fn checked(settings: CleanupSettings) -> Result<CleanupSettings, ServiceError> {
    settings.validate().map_err(ServiceError::invalid)?;
    Ok(settings)
}

pub async fn get(s: &Services, who: &Principal) -> Result<CleanupStatus, ServiceError> {
    require(who)?;
    crate::cleanup::status(s.deps()).await.map_err(internal)
}

/// Save the periods from Settings, where the host keeps them. Turning a cleanup on, or changing
/// its period, starts its countdown from now.
pub async fn put(s: &Services, who: &Principal, settings: CleanupSettings) -> Result<CleanupStatus, ServiceError> {
    require(who)?;
    let deps = s.deps();
    if deps.cleanup_source != CleanupSource::Stored {
        return Err(ServiceError::Conflict {
            message: "Cleanup is set in the server's configuration file".into(),
            code: Some("managed_by_config".into()),
            data: None,
        });
    }
    let settings = checked(settings)?;
    crate::cleanup::save_stored_settings(deps, settings).await.map_err(internal)?;
    crate::cleanup::schedule::reconcile(&deps.storage, settings, crate::time::now())
        .await
        .map_err(internal)?;
    tracing::info!(user = %who.username, conversations = ?settings.conversations, files = ?settings.files, "cleanup settings changed");
    crate::cleanup::status(deps).await.map_err(internal)
}

/// What a run would remove: with `settings`, so the page can show unsaved values, or else with
/// the current ones.
pub async fn preview(
    s: &Services,
    who: &Principal,
    settings: Option<CleanupSettings>,
) -> Result<CleanupPreview, ServiceError> {
    require(who)?;
    let settings = match settings {
        Some(settings) => checked(settings)?,
        None => crate::cleanup::effective_settings(s.deps()).await.map_err(internal)?,
    };
    Ok(crate::cleanup::preview(s.deps(), settings).await)
}

/// Run a cleanup now, on the node that runs the scheduler, and wait for its result.
pub async fn run(
    s: &Services,
    who: &Principal,
    settings: Option<CleanupSettings>,
) -> Result<CleanupRun, ServiceError> {
    require(who)?;
    let settings = match settings {
        Some(settings) => checked(settings)?,
        None => crate::cleanup::effective_settings(s.deps()).await.map_err(internal)?,
    };
    if settings.is_off() {
        return Err(nothing_to_clean());
    }
    let command = CleanupCommand {
        trigger: CleanupTrigger::Webui,
        started_by: Some(who.username.clone()),
        settings: Some(settings),
    };
    match s.deps().transport.send_cleanup_command(command).await {
        Ok(CleanupReply::Done(run)) => Ok(*run),
        Ok(CleanupReply::InProgress) => Err(ServiceError::Conflict {
            message: "A cleanup is already running".into(),
            code: Some("in_progress".into()),
            data: None,
        }),
        Ok(CleanupReply::NothingToClean) => Err(nothing_to_clean()),
        Err(CleanupCommandError::NoScheduler) => {
            Err(ServiceError::Unavailable("cleanup is not running on any node".into()))
        }
        Err(CleanupCommandError::Failed(e)) => Err(ServiceError::Internal(e)),
    }
}
