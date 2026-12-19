//! Who may export and import agents, and the entry points the HTTP routes, the command line and
//! the desktop app all call, so every surface applies the same rules.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use super::{ServiceError, Services};
use crate::access::{AgentAction, perm};
use crate::agent_file::archive::ArchiveWriter;
use crate::agent_file::{ExportChoice, ExportSummary, Part};
use crate::auth::Principal;

/// A finished export, in a temp file removed when this is dropped.
pub struct Exported {
    pub file_name: String,
    /// `application/zip` for a `.vz`, `application/yaml` for a Vizierfile alone.
    pub content_type: &'static str,
    pub file: tempfile::NamedTempFile,
    /// What each part held; empty for a Vizierfile alone.
    pub parts: std::collections::BTreeMap<Part, crate::agent_file::PartSize>,
}

/// Whether `who` may include chat history: it is other people's words leaving the install,
/// which is what sharing conversations allows.
fn history_allowed(who: &Principal) -> bool {
    crate::access::require(who, perm::SHARE_CONVERSATIONS).is_ok()
}

/// Exporting is changing the agent's settings' business: its owner, and people whose role lets
/// them manage every agent. No share grant reaches it, and no other role limit applies, since
/// only names and definitions leave.
async fn exportable(s: &Services, who: &Principal, agent_id: &str) -> Result<crate::schema::AgentConfig, ServiceError> {
    let config = super::agents::load(s, agent_id).await?;
    crate::access::may(who, &config, AgentAction::EditConfig)?;
    Ok(config)
}

pub async fn summary(s: &Services, who: &Principal, agent_id: &str) -> Result<ExportSummary, ServiceError> {
    exportable(s, who, agent_id).await?;
    let deps = s.deps();
    let parts = crate::agent_file::export::sizes(deps, agent_id).await.map_err(internal)?;
    let schedules = crate::storage::task::TaskStorage::get_task_list(
        deps.storage.as_ref(),
        Some(agent_id.to_string()),
        None,
    )
    .await
    .map_err(internal)?
    .len() as u64;
    let triggers = crate::storage::trigger::TriggerStorage::list_triggers(deps.storage.as_ref(), Some(agent_id))
        .await
        .map_err(internal)?
        .len() as u64;
    let integrations = crate::storage::integration::IntegrationStorage::list_agent_integrations(deps.storage.as_ref(), agent_id)
        .await
        .map_err(internal)?
        .len() as u64;
    let secrets = crate::storage::secret::SecretStorage::list_agent_secrets(deps.storage.as_ref(), agent_id)
        .await
        .map_err(internal)?
        .len() as u64;
    let allowed = history_allowed(who);
    let other_authors = crate::agent_file::history::other_authors(deps, agent_id, &who.user_id)
        .await
        .map_err(internal)?;
    Ok(ExportSummary {
        parts,
        schedules,
        triggers,
        integrations,
        secrets,
        history_allowed: allowed,
        history_reason: (!allowed).then(|| "role_share_conversations".to_string()),
        other_authors,
    })
}

pub async fn export(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    choice: &ExportChoice,
) -> Result<Exported, ServiceError> {
    let config = exportable(s, who, agent_id).await?;
    if choice.has(Part::History) && !history_allowed(who) {
        return Err(ServiceError::Forbidden(
            "Your role doesn't let you share this agent's conversations, so chat history can't be exported".into(),
        ));
    }
    let deps = s.deps();
    let file = tempfile::NamedTempFile::new().map_err(internal)?;
    let file_name = choice.file_name(agent_id, &config.name);
    if choice.parts.is_empty() {
        let text = crate::agent_file::export::vizierfile(deps, agent_id, &config, choice)
            .await
            .and_then(|f| f.to_yaml())
            .map_err(internal)?;
        std::fs::write(file.path(), text).map_err(internal)?;
        return Ok(Exported { file_name, content_type: "application/yaml", file, parts: Default::default() });
    }
    let writer = ArchiveWriter::zip(file.reopen().map_err(internal)?);
    let manifest = crate::agent_file::export::write_archive(deps, agent_id, &config, choice, writer)
        .await
        .map_err(internal)?;
    Ok(Exported { file_name, content_type: "application/zip", file, parts: manifest.parts })
}

/// Writes the export as an unpacked folder, for the command line.
pub async fn export_unpacked(
    s: &Services,
    who: &Principal,
    agent_id: &str,
    choice: &ExportChoice,
    dir: &std::path::Path,
) -> Result<crate::agent_file::manifest::Manifest, ServiceError> {
    let config = exportable(s, who, agent_id).await?;
    if choice.has(Part::History) && !history_allowed(who) {
        return Err(ServiceError::Forbidden(
            "Your role doesn't let you share this agent's conversations, so chat history can't be exported".into(),
        ));
    }
    let writer = ArchiveWriter::folder(dir).map_err(|e| ServiceError::invalid(e.to_string()))?;
    crate::agent_file::export::write_archive(s.deps(), agent_id, &config, choice, writer)
        .await
        .map_err(internal)
}

/// Who a command-line request acts as: `as_user` by username, or the install's first
/// administrator. The command socket is reachable only by whoever runs the daemon.
pub async fn command_principal(s: &Services, as_user: Option<&str>) -> Result<Principal, ServiceError> {
    use crate::storage::user::UserStorage;
    let storage = &s.deps().storage;
    let user = match as_user {
        Some(name) => storage
            .get_user(name)
            .await
            .map_err(internal)?
            .ok_or_else(|| ServiceError::NotFound(format!("no user named '{name}'")))?,
        None => {
            let admin_roles: HashSet<String> = storage
                .list_roles()
                .await
                .map_err(internal)?
                .into_iter()
                .filter(|r| r.is_system)
                .map(|r| r.role_id)
                .collect();
            let mut admins: Vec<_> =
                storage.list_users().await.map_err(internal)?.into_iter().filter(|u| admin_roles.contains(&u.role_id)).collect();
            admins.sort_by_key(|u| u.created_at);
            admins
                .into_iter()
                .next()
                .ok_or_else(|| ServiceError::NotFound("this install has no administrator yet; pass --as <user>".into()))?
        }
    };
    s.principal_for(&user.user_id, crate::auth::AuthMethod::Jwt).await
}

/// `vizier agent export`, answered on the command socket.
pub async fn answer_export_command(
    s: &Services,
    command: crate::schema::AgentExportCommand,
) -> crate::schema::CommandResponse {
    use crate::schema::{AgentExportAnswer, CommandResponse};
    let run = async {
        let who = command_principal(s, command.as_user.as_deref()).await?;
        let parts = if command.unpacked {
            export_unpacked(s, &who, &command.agent_id, &command.choice, &command.output).await?.parts
        } else {
            let exported = export(s, &who, &command.agent_id, &command.choice).await?;
            // A copy, not a rename: the temp folder may be on another drive.
            std::fs::copy(exported.file.path(), &command.output).map_err(|e| {
                ServiceError::invalid(format!("can't write {}: {e}", command.output.display()))
            })?;
            exported.parts
        };
        let bytes = dir_size(&command.output);
        Ok::<_, ServiceError>(AgentExportAnswer { output: command.output.clone(), bytes, parts })
    };
    match run.await {
        Ok(answer) => match serde_json::to_string(&answer) {
            Ok(json) => CommandResponse::Ok(json),
            Err(e) => CommandResponse::Error(e.to_string()),
        },
        Err(e) => CommandResponse::Error(e.message().to_string()),
    }
}

fn dir_size(path: &std::path::Path) -> u64 {
    match std::fs::metadata(path) {
        Ok(m) if m.is_dir() => std::fs::read_dir(path)
            .map(|entries| entries.flatten().map(|e| dir_size(&e.path())).sum())
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// IDs an import is creating right now. A create or another import of the same ID is refused
/// until it is done, so neither can adopt the rows the import is staging.
static IMPORTING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

/// Whether an import is creating `agent_id` right now.
pub fn importing(agent_id: &str) -> bool {
    IMPORTING.lock().map(|set| set.contains(agent_id)).unwrap_or(false)
}

/// Holds `agent_id` for an import until dropped.
pub(crate) struct Reservation(String);

impl Reservation {
    pub(crate) fn take(agent_id: &str) -> Option<Reservation> {
        let mut set = IMPORTING.lock().ok()?;
        set.insert(agent_id.to_string()).then(|| Reservation(agent_id.to_string()))
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Ok(mut set) = IMPORTING.lock() {
            set.remove(&self.0);
        }
    }
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

/// `vizier agent import`, answered on the command socket.
pub async fn answer_import_command(
    _s: &Services,
    _command: crate::schema::AgentImportCommand,
) -> crate::schema::CommandResponse {
    crate::schema::CommandResponse::Error("unsupported command: agent import".into())
}
