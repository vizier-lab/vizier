//! Who may export and import agents, and the entry points the HTTP routes, the command line and
//! the desktop app all call, so every surface applies the same rules.

use std::collections::HashSet;

use super::{ServiceError, Services};
use crate::access::{AgentAction, perm};
use crate::agent_file::archive::ArchiveWriter;
use crate::agent_file::import::{Decided, Stage, Staged};
use crate::agent_file::inspect::Limits;
use crate::agent_file::{ExportChoice, ExportItem, ExportSelection, ExportSummary, ImportChoices, ImportPlan, IntegrationChoice, Part, Pick, RequirementState, SecretChoice};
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
    let config = exportable(s, who, agent_id).await?;
    let deps = s.deps();
    let parts = crate::agent_file::export::sizes(deps, agent_id).await.map_err(internal)?;
    let mut schedule_items: Vec<ExportItem> =
        crate::storage::task::TaskStorage::get_task_list(deps.storage.as_ref(), Some(agent_id.to_string()), None)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|task| ExportItem {
                schedule: Some(crate::agent_file::export::spec_of(&task.schedule)),
                id: task.slug,
                name: task.title,
                enabled: task.is_active,
                kind: None,
                family: None,
            })
            .collect();
    schedule_items.sort_by(by_name);
    let mut trigger_items: Vec<ExportItem> =
        crate::storage::trigger::TriggerStorage::list_triggers(deps.storage.as_ref(), Some(agent_id))
            .await
            .map_err(internal)?
            .into_iter()
            .map(|trigger| ExportItem {
                id: trigger.slug,
                name: trigger.title,
                enabled: trigger.is_active,
                kind: Some(trigger.kind),
                family: None,
                schedule: None,
            })
            .collect();
    trigger_items.sort_by(by_name);
    let mut integration_items: Vec<ExportItem> =
        crate::storage::integration::IntegrationStorage::list_agent_integrations(deps.storage.as_ref(), agent_id)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|integration| ExportItem {
                id: integration.id,
                name: integration.name,
                enabled: integration.enabled,
                kind: Some(integration.kind),
                family: Some(integration.family),
                schedule: None,
            })
            .collect();
    integration_items.sort_by(|a, b| a.family.map(|f| f as u8).cmp(&b.family.map(|f| f as u8)).then_with(|| by_name(a, b)));
    let everything = ExportChoice { settings: Some(true), schedules: Pick::All, triggers: Pick::All, ..Default::default() };
    let everything_file = crate::agent_file::export::vizierfile(deps, agent_id, &config, &everything)
        .await
        .map_err(internal)?;
    let definition_bytes = everything_file
        .to_yaml()
        .map_err(internal)?
        .len() as u64;
    let collections: Vec<String> = everything_file
        .requires
        .collections
        .iter()
        .map(|c| c.name.clone())
        .collect();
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
        schedules: schedule_items.len() as u64,
        triggers: trigger_items.len() as u64,
        integrations: integration_items.len() as u64,
        secrets,
        collections,
        history_allowed: allowed,
        history_reason: (!allowed).then(|| "role_share_conversations".to_string()),
        other_authors,
        definition_bytes,
        integration_items,
        schedule_items,
        trigger_items,
    })
}

fn by_name(a: &ExportItem, b: &ExportItem) -> std::cmp::Ordering {
    (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id))
}

/// The Vizierfile an export starts from; a picked item that is gone is refused by name.
async fn definition_file(
    s: &Services,
    agent_id: &str,
    config: &crate::schema::AgentConfig,
    choice: &ExportChoice,
) -> Result<crate::agent_file::vizierfile::Vizierfile, ServiceError> {
    crate::agent_file::export::vizierfile(s.deps(), agent_id, config, choice).await.map_err(|e| {
        match e.downcast_ref::<crate::agent_file::ItemsGone>() {
            Some(gone) => ServiceError::Conflict {
                message: format!("Nothing was exported: {gone}"),
                code: Some("export_items_gone".into()),
                data: Some(serde_json::json!({ "items": gone.0 })),
            },
            None => internal(e),
        }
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
    let definition = definition_file(s, agent_id, &config, choice).await?;
    let archive = choice.is_archive(definition.requires.integrations.len());
    let file_name = crate::agent_file::file_name(agent_id, &config.name, archive);
    let file = tempfile::NamedTempFile::new().map_err(internal)?;
    if !archive {
        std::fs::write(file.path(), definition.to_yaml().map_err(internal)?).map_err(internal)?;
        return Ok(Exported { file_name, content_type: "application/yaml", file, parts: Default::default() });
    }
    let writer = ArchiveWriter::zip(file.reopen().map_err(internal)?);
    let manifest = crate::agent_file::export::write_archive(deps, agent_id, &definition, choice, writer)
        .await
        .map_err(not_written)?;
    Ok(Exported { file_name, content_type: "application/zip", file, parts: manifest.parts })
}

fn not_written(e: anyhow::Error) -> ServiceError {
    match e.downcast_ref::<crate::agent_file::archive::TooLarge>() {
        Some(too_large) => ServiceError::invalid(too_large.to_string()),
        None => internal(e),
    }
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
    let definition = definition_file(s, agent_id, &config, choice).await?;
    let writer = ArchiveWriter::folder(dir).map_err(|e| ServiceError::invalid(e.to_string()))?;
    crate::agent_file::export::write_archive(s.deps(), agent_id, &definition, choice, writer)
        .await
        .map_err(not_written)
}

fn file_unreadable(e: crate::agent_file::archive::FileError) -> ServiceError {
    ServiceError::Unprocessable {
        code: "file_unreadable".into(),
        message: e.to_string(),
        data: serde_json::json!({ "reason": e.reason() }),
    }
}

fn refused(code: &str, field: String, message: String) -> ServiceError {
    ServiceError::Unprocessable { code: code.into(), message, data: serde_json::json!({ "field": field }) }
}

fn import_failed(message: String) -> ServiceError {
    ServiceError::Invalid { status: 502, message, code: Some("import_failed".into()) }
}

fn open(path: &std::path::Path) -> Result<crate::agent_file::archive::AgentFile, ServiceError> {
    crate::agent_file::archive::AgentFile::open(path).map_err(file_unreadable)
}

/// What importing the file at `path` would do. Nothing is written.
pub async fn inspect(s: &Services, who: &Principal, path: &std::path::Path) -> Result<ImportPlan, ServiceError> {
    crate::access::require(who, perm::CREATE)?;
    let file = open(path)?;
    let plan = crate::agent_file::inspect::plan(s.deps(), who, &file).await.map_err(internal)?;
    Ok(plan)
}

/// Checks every choice against the file, the role and this install, and settles what comes.
fn decide(
    deps: &crate::dependencies::VizierDependencies,
    who: &Principal,
    config: &crate::schema::AgentConfig,
    file: &crate::agent_file::archive::AgentFile,
    choices: &ImportChoices,
    limits: &Limits,
) -> Result<Decided, ServiceError> {
    let vf = &file.vizierfile;
    let held = file.parts();
    if let Some(missing) = choices.parts.iter().find(|p| !held.get(p).is_some_and(|size| size.count > 0)) {
        return Err(refused("invalid", "parts".into(), format!("The file holds no {}", missing.as_str())));
    }
    let mut decided = Decided {
        parts: choices.parts.clone(),
        skills: vf.skills.clone(),
        functions: if limits.functions() { vf.functions.clone() } else { vec![] },
        ..Default::default()
    };

    let kept_functions: HashSet<String> = decided.functions.iter().map(|f| f.definition.name.clone()).collect();
    let allowed_triggers: HashSet<&str> =
        vf.triggers.iter().flatten().filter(|t| limits.trigger_blocked(deps, &t.kind).is_none()).map(|t| t.slug.as_str()).collect();
    // A requirement used only by what can't come along isn't asked for, as inspect shows it.
    let used = |used_by: &[String]| used_by.is_empty() || used_by.iter().any(|u| kept_functions.contains(u) || allowed_triggers.contains(u.as_str()));
    let caller = crate::access::Caller::from(who);

    for requirement in &vf.requires.integrations {
        let requirement = &limits.with_usable_references(deps, requirement);
        let field = format!("requirements.{}", requirement.name);
        let choice = choices.integrations.get(&requirement.name);
        if matches!(choice, Some(IntegrationChoice::Removed)) || !used(&requirement.used_by) {
            continue;
        }
        if let Some(reason) = limits.integration_blocked(deps, requirement) {
            if choice.is_some() {
                return Err(refused("not_allowed", field, format!("{} can't be added here ({reason})", requirement.name)));
            }
            continue;
        }
        let empty = Default::default();
        let (keys, changes) = match choice {
            Some(IntegrationChoice::Keep { keys, settings }) => (keys, settings.as_ref()),
            _ => (&empty, None),
        };
        let keys: std::collections::BTreeMap<String, String> =
            keys.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
        let settings = crate::agent_file::import::integration_settings(requirement, changes, &keys);
        if let Some(missing) = crate::agent_file::inspect::still_missing(deps, requirement, &settings).first() {
            if requirement.needed {
                return Err(refused(
                    "requirement_unmet",
                    format!("{field}.{missing}"),
                    format!("{} needs {missing}", requirement.name),
                ));
            }
            continue;
        }
        // Asked before anything is written, so what the kind won't take is answered on its row.
        if let Some(kind) = deps.integration_kinds.get(&requirement.kind)
            && let Err(reason) = kind.validate(&requirement.name, &settings)
        {
            return Err(refused("invalid", field, format!("{}: {reason}", requirement.name)));
        }
        if let Some(kind) = deps.integration_kinds.get(&requirement.kind)
            && let Err(reason) = crate::integrations::references::check(
                &crate::integrations::service::Actor::Person(caller),
                crate::integrations::references::Target::Agent(config),
                kind.as_ref(),
                None,
                &settings,
            )
        {
            return Err(refused("invalid", field, format!("{}: {reason}", requirement.name)));
        }
        decided.integrations.push((requirement.clone(), settings));
    }

    let kept_integrations: HashSet<String> = decided.integrations.iter().map(|(r, _)| r.name.clone()).collect();
    for requirement in &vf.requires.secrets {
        let field = format!("requirements.{}", requirement.name);
        match choices.secrets.get(&requirement.name) {
            Some(SecretChoice::Removed) => continue,
            Some(SecretChoice::Set { .. }) if !limits.secrets() => {
                return Err(refused("not_allowed", field, format!("Your role can't give {} a secret", requirement.name)));
            }
            Some(SecretChoice::Set { value }) if !value.is_empty() => {
                decided.secrets.push((requirement.name.clone(), value.clone()));
            }
            _ => {
                // Asked for only when something that comes along reads it.
                let read = used(&requirement.used_by) || requirement.used_by.iter().any(|u| kept_integrations.contains(u));
                if requirement.needed && read && limits.secrets() {
                    return Err(refused("requirement_unmet", field, format!("{} needs a value", requirement.name)));
                }
            }
        }
    }

    for schedule in vf.schedules.iter().flatten() {
        if let Some(on) = choices.schedules.get(&schedule.slug) {
            decided.schedules.push((schedule.clone(), *on));
        }
    }
    for trigger in vf.triggers.iter().flatten() {
        let Some(on) = choices.triggers.get(&trigger.slug) else { continue };
        if let Some(reason) = limits.trigger_blocked(deps, &trigger.kind) {
            return Err(refused(
                "not_allowed",
                format!("triggers.{}", trigger.slug),
                format!("The trigger {} can't be added here ({reason})", trigger.slug),
            ));
        }
        decided.triggers.push((trigger.clone(), *on));
    }
    Ok(decided)
}

/// Creates an agent from the file at `path`, all or nothing.
pub async fn import(
    s: &Services,
    who: &Principal,
    path: &std::path::Path,
    choices: ImportChoices,
) -> Result<super::agents::AgentSaved, ServiceError> {
    use crate::storage::agent::AgentStorage;
    crate::access::require(who, perm::CREATE)?;
    let mut file = open(path)?;
    let mut created: Vec<crate::config::provider::ProviderId> = Vec::new();
    let result = import_resolved(s, who, &mut file, choices, &mut created).await;
    if result.is_err() {
        for id in &created {
            if let Err(e) = crate::storage::collection::CollectionStorage::delete_collection(
                &*s.deps().storage,
                id,
            )
            .await
            {
                tracing::warn!(collection = %id, "could not remove a collection after a failed import: {e}");
            }
        }
    }
    result
}

async fn import_resolved(
    s: &Services,
    who: &Principal,
    file: &mut crate::agent_file::archive::AgentFile,
    choices: ImportChoices,
    created: &mut Vec<crate::config::provider::ProviderId>,
) -> Result<super::agents::AgentSaved, ServiceError> {
    let deps = s.deps();
    use crate::storage::agent::AgentStorage;
    let resolved = resolve_collections_for_import(deps, who, &file.vizierfile, &choices, created).await?;
    crate::agent_file::collections::rewrite_to_real(&mut file.vizierfile, &resolved)
        .map_err(|e| refused("invalid", "collections".into(), e.to_string()))?;
    let mut agent_body = choices.agent.clone();
    crate::agent_file::collections::rewrite_agent_request(&mut agent_body, &resolved)
        .map_err(|e| refused("invalid", "collections".into(), e.to_string()))?;
    let (agent_id, mut config) = super::agents::prepare_create(who, agent_body)?;
    super::model_limits::check_agent_changes(deps, None, who, &config).await?;
    super::files::check_picture(s, who, config.avatar_url.as_deref(), None).await?;
    let taken = || ServiceError::Conflict {
        message: format!("An agent with the ID '{agent_id}' already exists"),
        code: Some("id_taken".into()),
        data: Some(serde_json::json!({ "field": "agent.agent_id" })),
    };
    if deps.storage.get_agent(&agent_id).await.map_err(internal)?.is_some() {
        return Err(taken());
    }
    if crate::agent_file::inspect::model_state(deps, &config.provider).await != RequirementState::Met {
        return Err(refused("requirement_unmet", "agent.provider".into(), format!("{} isn't connected here", config.provider)));
    }
    let limits = Limits::of(deps, who, &config).await.map_err(internal)?;
    let decided = decide(deps, who, &config, file, &choices, &limits)?;
    let Some(_reservation) = Reservation::take(deps, &agent_id) else {
        return Err(super::agents::id_being_imported(&agent_id));
    };

    let mut staged = Staged::default();
    staged.collections = created.clone();
    if let Some(url) = config.avatar_url.clone() {
        match staged.picture(deps, who, &url).await {
            Ok(Some(stored)) => config.avatar_url = Some(stored),
            Ok(None) => {}
            Err(e) => {
                crate::agent_file::import::purge(deps, &agent_id, &staged).await;
                return Err(import_failed(format!("{e:#}")));
            }
        }
    }
    let stage = Stage { deps, who, agent_id: &agent_id, config: &config };
    if let Err(e) = stage.stage(&mut *file, &decided, &mut staged).await {
        crate::agent_file::import::purge(deps, &agent_id, &staged).await;
        return Err(import_failed(format!("{e:#}")));
    }
    let summary = match deps.agents.create(&agent_id, config.clone()).await {
        Ok(summary) => summary,
        Err(e) => {
            crate::agent_file::import::purge(deps, &agent_id, &staged).await;
            return Err(import_failed(super::agents::command_error(e).message().to_string()));
        }
    };
    if let Err(e) = crate::agent_file::import::activate(deps, &staged).await {
        if let Err(removed) = deps.agents.delete(&agent_id, true).await {
            tracing::warn!(agent_id, "could not remove an agent whose import failed: {removed}");
        }
        crate::agent_file::import::purge(deps, &agent_id, &staged).await;
        return Err(import_failed(format!("switching on its schedules and triggers: {e:#}")));
    }
    Ok(super::agents::saved_with_warnings(s, &config, summary).await)
}

async fn resolve_collections_for_import(
    deps: &crate::dependencies::VizierDependencies,
    who: &Principal,
    vf: &crate::agent_file::vizierfile::Vizierfile,
    choices: &ImportChoices,
    created: &mut Vec<crate::config::provider::ProviderId>,
) -> Result<
    std::collections::HashMap<
        crate::config::provider::ProviderId,
        crate::agent_file::collections::ResolvedCollection,
    >,
    ServiceError,
> {
    use crate::storage::collection::CollectionStorage;
    let existing = deps.storage.list_collections().await.unwrap_or_default();
    let allowed = crate::model_access::for_person(&deps.storage, &who.user_id)
        .await
        .unwrap_or_else(|_| crate::model_access::Allowed::Only(Vec::new()));
    let can_create = who.permissions.iter().any(|p| p == "settings:providers")
        || who.role.permissions.iter().any(|p| p == "settings:providers");
    let selected_triggers: Vec<crate::agent_file::vizierfile::TriggerDefinition> = vf
        .triggers
        .clone()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| choices.triggers.contains_key(&t.slug))
        .collect();
    let mut resolved = std::collections::HashMap::new();
    for req in &vf.requires.collections {
        if !crate::agent_file::collections::agent_uses_collection(
            &choices.agent,
            &selected_triggers,
            &req.r#ref,
        ) {
            continue;
        }
        let existing_match = existing
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(&req.name));
        if let Some(collection) = existing_match {
            let mut map = std::collections::HashMap::new();
            for file_model in &req.models {
                let found = collection.models.iter().find(|m| {
                    m.name.eq_ignore_ascii_case(&file_model.name) && m.kind == file_model.kind
                });
                match found {
                    Some(m) => {
                        map.insert(file_model.id.clone(), m.id.clone());
                    }
                    None => {
                        return Err(refused(
                            "requirement_unmet",
                            format!("collections.{}", req.name),
                            format!(
                                "collection '{}' already exists here without the model '{}'",
                                collection.name, file_model.name
                            ),
                        ));
                    }
                }
            }
            if !allowed.permits(&collection.id) {
                return Err(refused(
                    "requirement_unmet",
                    format!("collections.{}", req.name),
                    "role_models".to_string(),
                ));
            }
            resolved.insert(
                req.r#ref.clone(),
                crate::agent_file::collections::ResolvedCollection {
                    id: collection.id.clone(),
                    models: map,
                },
            );
            continue;
        }
        if !can_create {
            return Err(refused(
                "requirement_unmet",
                format!("collections.{}", req.name),
                "role_providers".to_string(),
            ));
        }
        if matches!(allowed, crate::model_access::Allowed::Only(_)) {
            return Err(refused(
                "requirement_unmet",
                format!("collections.{}", req.name),
                "role_models".to_string(),
            ));
        }
        let (models, map) = crate::agent_file::collections::created_models(req);
        let collection = super::collections::create_from_import(deps, who, &req.name, models)
            .await
            .map_err(|e| {
                refused(
                    "requirement_unmet",
                    format!("collections.{}", req.name),
                    e.message().to_string(),
                )
            })?;
        created.push(collection.id.clone());
        resolved.insert(
            req.r#ref.clone(),
            crate::agent_file::collections::ResolvedCollection {
                id: collection.id,
                models: map,
            },
        );
    }
    Ok(resolved)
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

/// Whether an import is creating `agent_id` on this install right now. A create or another
/// import of the same ID is refused until it is done, so neither can adopt the rows it stages.
pub fn importing(deps: &crate::dependencies::VizierDependencies, agent_id: &str) -> bool {
    deps.agent_imports.lock().map(|set| set.contains(agent_id)).unwrap_or(false)
}

/// Holds `agent_id` for an import until dropped.
pub(crate) struct Reservation(crate::agent_file::Imports, String);

impl Reservation {
    pub(crate) fn take(deps: &crate::dependencies::VizierDependencies, agent_id: &str) -> Option<Reservation> {
        let mut set = deps.agent_imports.lock().ok()?;
        set.insert(agent_id.to_string()).then(|| Reservation(deps.agent_imports.clone(), agent_id.to_string()))
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Ok(mut set) = self.0.lock() {
            set.remove(&self.1);
        }
    }
}

fn internal(e: impl std::fmt::Display) -> ServiceError {
    ServiceError::Internal(e.to_string())
}

/// An export's choice as a request names it: comma-separated parts, and `1` for schedules or
/// triggers. Shared by REST's query string and gRPC's fields, so both refuse alike.
pub fn export_choice(parts: Option<&str>, schedules: Option<&str>, triggers: Option<&str>) -> Result<ExportChoice, ServiceError> {
    let parts = chosen_parts(parts.unwrap_or("").split(',').filter(|p| !p.trim().is_empty()))?;
    let on = |flag: Option<&str>| matches!(flag, Some("1" | "true" | "yes"));
    Ok(ExportChoice { parts, schedules: on(schedules).into(), triggers: on(triggers).into(), ..Default::default() })
}

fn chosen_parts<'a>(names: impl Iterator<Item = &'a str>) -> Result<Vec<Part>, ServiceError> {
    let mut parts = Vec::new();
    for name in names {
        let part = Part::parse(name).ok_or_else(|| ServiceError::invalid(format!("unknown part '{name}'")))?;
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    Ok(parts)
}

/// An export's choice as a request lists it, item by item.
pub fn export_selection(selection: ExportSelection) -> Result<ExportChoice, ServiceError> {
    Ok(ExportChoice {
        parts: chosen_parts(selection.parts.iter().map(String::as_str))?,
        settings: Some(selection.settings),
        integrations: Pick::only(selection.integrations),
        schedules: Pick::only(selection.schedules),
        triggers: Pick::only(selection.triggers),
    })
}

/// An import's choices as sent beside the file: JSON, and required for a create.
pub fn import_choices(choices: Option<&str>) -> Result<ImportChoices, ServiceError> {
    match choices.map(serde_json::from_str) {
        Some(Ok(choices)) => Ok(choices),
        Some(Err(e)) => Err(ServiceError::invalid(format!("the choices aren't readable: {e}"))),
        None => Err(ServiceError::invalid("the upload needs a 'choices' part")),
    }
}

/// `vizier agent import`, answered on the command socket.
pub async fn answer_import_command(
    s: &Services,
    command: crate::schema::AgentImportCommand,
) -> crate::schema::CommandResponse {
    use crate::schema::{AgentImportAnswer, CommandResponse};
    let run = async {
        let who = command_principal(s, command.as_user.as_deref()).await?;
        let mut plan = inspect(s, &who, &command.path).await?;
        if let Some(id) = &command.options.id {
            plan.agent.agent_id = id.clone();
        }
        let choices = command_choices(s.deps(), &plan, &command.options)?;
        if command.dry_run {
            let missing = command_missing(s.deps(), &plan, &choices);
            plan.agent = choices.agent;
            let preview = crate::agent_file::ImportPreview { plan: serde_json::to_value(&plan).map_err(internal)?, missing };
            return serde_json::to_string(&preview).map_err(internal);
        }
        let saved = import(s, &who, &command.path, choices).await?;
        let answer = AgentImportAnswer {
            agent_id: saved.summary.agent_id.clone(),
            name: saved.summary.name.clone(),
            warnings: saved.warnings.iter().map(|w| w.message.clone()).collect(),
        };
        serde_json::to_string(&answer).map_err(internal)
    };
    match run.await {
        Ok(json) => CommandResponse::Ok(json),
        Err(e) => CommandResponse::Error(match &e {
            ServiceError::Unprocessable { data, .. } | ServiceError::Conflict { data: Some(data), .. } => match data.get("field").and_then(|f| f.as_str()) {
                Some(field) => format!("{} ({field})", e.message()),
                None => e.message().to_string(),
            },
            _ => e.message().to_string(),
        }),
    }
}

/// The command's options over the file's plan, as the import page would send them.
fn command_choices(
    deps: &crate::dependencies::VizierDependencies,
    plan: &ImportPlan,
    options: &crate::agent_file::ImportOptions,
) -> Result<ImportChoices, ServiceError> {
    let mut agent = plan.agent.clone();
    if let Some(name) = &options.name {
        agent.name = name.clone();
    }
    if let Some(model) = &options.model {
        let (provider, model) =
            model.split_once('/').ok_or_else(|| ServiceError::invalid(format!("--model takes provider/model, not '{model}'")))?;
        agent.provider = crate::config::provider::ProviderId::new(provider).map_err(|e| ServiceError::invalid(e.to_string()))?;
        agent.model = model.to_string();
    }
    let dropped = |name: &str| options.drop.iter().any(|d| d == name);
    let on = |slug: &str, active: bool| active && !options.off.iter().any(|o| o == slug);
    let kept = |r: &crate::agent_file::PlannedIntegration| {
        let name = &r.requirement.name;
        if dropped(name) {
            return Ok((name.clone(), IntegrationChoice::Removed));
        }
        let given = options.keys.get(name).cloned().unwrap_or_default();
        Ok::<_, ServiceError>((name.clone(), entered(deps, &r.requirement, given)?))
    };
    Ok(ImportChoices {
        agent,
        parts: plan.parts.iter().filter(|(p, size)| size.count > 0 && !options.skip_parts.contains(p)).map(|(p, _)| *p).collect(),
        schedules: if options.schedules { plan.schedules.iter().map(|s| (s.slug.clone(), on(&s.slug, s.active))).collect() } else { Default::default() },
        triggers: if options.triggers { plan.triggers.iter().map(|t| (t.slug.clone(), on(&t.slug, t.active))).collect() } else { Default::default() },
        integrations: plan
            .integrations
            .iter()
            .map(kept)
            .collect::<Result<_, _>>()?,
        secrets: plan
            .secrets
            .iter()
            .filter_map(|r| {
                let name = &r.requirement.name;
                if dropped(name) {
                    Some((name.clone(), SecretChoice::Removed))
                } else {
                    options.secrets.get(name).map(|value| (name.clone(), SecretChoice::Set { value: value.clone() }))
                }
            })
            .collect(),
    })
}

/// What the command line gave for one integration, as its kind holds each: text as it is, the
/// rest read as JSON. A name the kind doesn't have, or a value that doesn't fit, is refused.
fn entered(
    deps: &crate::dependencies::VizierDependencies,
    requirement: &crate::agent_file::vizierfile::IntegrationRequirement,
    given: std::collections::BTreeMap<String, String>,
) -> Result<IntegrationChoice, ServiceError> {
    use crate::integrations::kind::FieldType;
    use serde_json::Value;
    let Some(kind) = deps.integration_kinds.get(&requirement.kind) else {
        return Ok(IntegrationChoice::Keep { keys: given, settings: None });
    };
    let fields = kind.listing().fields;
    let (mut keys, mut settings) = (std::collections::BTreeMap::new(), serde_json::Map::new());
    for (path, value) in given {
        let refuse = |why: &str| ServiceError::invalid(format!("--integration {}.{path}: {why}", requirement.name));
        let (key, inside) = path.split_once('.').map_or((path.as_str(), None), |(key, name)| (key, Some(name)));
        let field = fields.iter().find(|f| f.key == key).ok_or_else(|| refuse(&format!("it has no setting '{key}'")))?;
        if (field.field_type == FieldType::SecretMap) != inside.is_some_and(|name| !name.is_empty()) {
            return Err(refuse(if inside.is_some() { "that setting has no names in it" } else { "name the one to set, as KEY.NAME" }));
        }
        let read = || serde_json::from_str::<Value>(&value).ok();
        let typed = match field.field_type {
            FieldType::Secret | FieldType::SecretMap | FieldType::String | FieldType::Code | FieldType::Model => None,
            FieldType::Select => {
                if !field.options.iter().any(|option| *option == value) {
                    return Err(refuse(&format!("it is one of {}", field.options.join(", "))));
                }
                None
            }
            FieldType::Bool => Some(read().filter(Value::is_boolean).ok_or_else(|| refuse("it is true or false"))?),
            FieldType::Number => {
                Some(read().filter(|v| v.is_i64() || v.is_u64()).ok_or_else(|| refuse("it is a whole number"))?)
            }
            FieldType::StringList => Some(
                read()
                    .filter(|v| v.as_array().is_some_and(|list| list.iter().all(Value::is_string)))
                    .ok_or_else(|| refuse(r#"it is a list, as ["one", "two"]"#))?,
            ),
        };
        match typed {
            Some(typed) => {
                settings.insert(key.to_string(), typed);
            }
            None => {
                keys.insert(path, value);
            }
        }
    }
    Ok(IntegrationChoice::Keep { keys, settings: (!settings.is_empty()).then_some(Value::Object(settings)) })
}

/// Everything a dry run would be refused for, by name: `model`, `<integration>.<path>`, `<secret>`.
fn command_missing(deps: &crate::dependencies::VizierDependencies, plan: &ImportPlan, choices: &ImportChoices) -> Vec<String> {
    let mut missing = Vec::new();
    if plan.model.state_is_unconnected() && choices.agent.provider == plan.agent.provider {
        missing.push("model".to_string());
    }
    for r in &plan.integrations {
        let name = &r.requirement.name;
        let Some(IntegrationChoice::Keep { keys, settings }) = choices.integrations.get(name) else { continue };
        if r.requirement.needed {
            let settings = crate::agent_file::import::integration_settings(&r.requirement, settings.as_ref(), keys);
            let needs = crate::agent_file::inspect::still_missing(deps, &r.requirement, &settings);
            missing.extend(needs.into_iter().map(|path| format!("{name}.{path}")));
        }
    }
    // One only a dropped connection uses isn't asked for.
    let dropped = |name: &String| matches!(choices.integrations.get(name), Some(IntegrationChoice::Removed));
    for r in &plan.secrets {
        let name = &r.requirement.name;
        let used_by = &r.requirement.used_by;
        let unread = !used_by.is_empty() && used_by.iter().all(dropped);
        if r.requirement.needed && !unread && !choices.secrets.contains_key(name) {
            missing.push(name.clone());
        }
    }
    missing
}
