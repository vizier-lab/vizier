//! Creating an agent from a file, all or nothing. Every row is staged under the new ID before
//! the agent exists, schedules and triggers switched off; the agent is then created the way
//! any agent is; and only once it runs are the schedules and triggers switched on. A failure
//! before the agent exists purges what was staged; one after removes the agent.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, anyhow};

use crate::auth::Principal;
use crate::dependencies::VizierDependencies;
use crate::schema::learning::LearningEntry;
use crate::schema::{AgentConfig, Requester, Task, TaskSchedule, VizierChannelId, VizierSession};
use crate::schema::revision::{RevisionOrigin, RevisionTrigger};
use crate::skill::scopes::SkillScope;
use crate::storage::upload::UploadStorage;
use crate::storage::{
    custom_tool::{CustomToolActor, CustomToolStorage, NewVersion, SaveOutcome, VersionTrigger},
    learning::LearningStorage,
    memory::MemoryStorage,
    secret::SecretStorage,
    task::TaskStorage,
    trigger::TriggerStorage,
};

use super::archive::{AgentFile, JOURNAL_FILE};
use super::export::{ArtifactLine, JournalLine};
use super::strip::{fill_secrets, overlay};
use super::vizierfile::{FunctionDefinition, IntegrationRequirement, ScheduleDefinition, ScheduleSpec, SkillDefinition, TriggerDefinition};
use super::Part;

/// What the import brings, once every choice has been checked.
#[derive(Default)]
pub struct Decided {
    pub parts: Vec<Part>,
    pub skills: Vec<SkillDefinition>,
    pub functions: Vec<FunctionDefinition>,
    /// Each with its settings, keys filled in.
    pub integrations: Vec<(IntegrationRequirement, serde_json::Value)>,
    pub secrets: Vec<(String, String)>,
    pub schedules: Vec<(ScheduleDefinition, bool)>,
    pub triggers: Vec<(TriggerDefinition, bool)>,
}

impl std::fmt::Debug for Decided {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decided").field("parts", &self.parts).finish_non_exhaustive()
    }
}

/// What was staged, so it can be found again: to switch on, or to take away.
#[derive(Debug, Default)]
pub struct Staged {
    /// Uploads of the conversations' files.
    pub(super) uploads: Vec<String>,
    skills: Vec<String>,
    tasks: Vec<(Task, bool)>,
    triggers: Vec<(crate::schema::trigger::Trigger, bool)>,
    /// Collections made just for this import, removed when the import is undone.
    pub collections: Vec<crate::config::provider::ProviderId>,
}

/// Writes one part of the file under `agent_id`.
type PartWriter = for<'a> fn(&'a Stage<'a>, &'a mut AgentFile) -> futures::future::BoxFuture<'a, Result<()>>;

/// Each optional part's writer, in the order they are written.
const PART_WRITERS: &[(Part, PartWriter)] = &[
    (Part::Memories, |s, f| Box::pin(s.memories(f))),
    (Part::Journal, |s, f| Box::pin(s.journal(f))),
    (Part::Artifacts, |s, f| Box::pin(s.artifacts(f))),
];

pub struct Stage<'a> {
    pub deps: &'a VizierDependencies,
    pub who: &'a Principal,
    pub agent_id: &'a str,
    pub config: &'a AgentConfig,
}

impl Staged {
    /// Stores a picture the file holds inline as an upload, and returns its address.
    pub async fn picture(&mut self, deps: &VizierDependencies, who: &Principal, url: &str) -> Result<Option<String>> {
        let Some((name, bytes)) = super::picture::incoming(url) else { return Ok(None) };
        let record = deps.file_manager.upload(&name, bytes).await.context("saving the agent's picture")?;
        self.uploads.push(record.id.clone());
        deps.storage.set_upload_owner(&record.id, &who.user_id).await?;
        Ok(Some(record.url))
    }
}

impl Stage<'_> {
    fn requester(&self) -> Requester {
        Requester::User(self.who.user_id.clone())
    }

    /// Every row the import writes before the agent exists.
    pub async fn stage(&self, file: &mut AgentFile, decided: &Decided, staged: &mut Staged) -> Result<()> {
        for (part, write) in PART_WRITERS {
            if decided.parts.contains(part) {
                write(self, file).await.with_context(|| format!("importing {}", part.as_str()))?;
            }
        }
        if decided.parts.contains(&Part::History) {
            super::history::import(self.deps, self.who, self.agent_id, file, &mut staged.uploads).await.context("importing chat history")?;
        }
        self.skills(&decided.skills, staged).await.context("importing skills")?;
        self.functions(&decided.functions).await.context("importing functions")?;
        self.integrations(&decided.integrations).await?;
        for (name, value) in &decided.secrets {
            self.deps
                .storage
                .set_agent_secret(self.agent_id, name, value, &self.requester())
                .await
                .with_context(|| format!("saving the secret {name}"))?;
        }
        self.schedules(&decided.schedules, staged).await.context("importing schedules")?;
        self.triggers(&decided.triggers, staged).await.context("importing triggers")?;
        Ok(())
    }

    async fn memories(&self, file: &mut AgentFile) -> Result<()> {
        let mut documents = Vec::new();
        for name in file.names_under(Part::Memories.dir()) {
            let Some((bundle, path)) = name.strip_prefix(Part::Memories.dir()).and_then(|rest| rest.split_once('/')) else {
                continue;
            };
            let Some(path) = path.strip_suffix(".md") else { continue };
            let bytes = file.read(&name)?;
            // A bundle's index and log are rendered views, rebuilt from the documents.
            let leaf = path.rsplit('/').next().unwrap_or(path);
            if matches!(leaf, "index" | "log") && !bytes.starts_with(b"---") {
                continue;
            }
            documents.push((bundle.to_string(), path.to_string(), bytes));
        }
        let origin = RevisionOrigin {
            actor: crate::schema::revision::RevisionActor::User { user_id: self.who.user_id.clone(), username: self.who.username.clone() },
            trigger: RevisionTrigger::Import,
            dream_cycle: None,
            reflection: None,
        };
        self.deps.storage.import_agent_documents(self.agent_id, documents, &origin).await?;
        Ok(())
    }

    async fn journal(&self, file: &mut AgentFile) -> Result<()> {
        if !file.names_under(JOURNAL_FILE).iter().any(|n| n == JOURNAL_FILE) {
            return Ok(());
        }
        let text = String::from_utf8(file.read(JOURNAL_FILE)?).map_err(|_| anyhow!("{JOURNAL_FILE} is not text"))?;
        let now = crate::time::now();
        let mut entries = Vec::new();
        for (n, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let line: JournalLine = serde_json::from_str(line).with_context(|| format!("{JOURNAL_FILE} line {}", n + 1))?;
            entries.push(LearningEntry {
                id: uuid::Uuid::new_v4().to_string(),
                agent_id: self.agent_id.to_string(),
                // The chat it came from stayed on the other install.
                session: VizierSession(self.agent_id.to_string(), VizierChannelId::System, None),
                learned: line.learned,
                noticed: line.noticed,
                created_at: parse_time(&line.at).unwrap_or(now),
                reviewed_by: line.reviewed.then(|| "import".to_string()),
                reviewed_at: line.reviewed.then_some(now),
            });
        }
        self.deps.storage.learning_import_entries(&entries).await?;
        Ok(())
    }

    async fn artifacts(&self, file: &mut AgentFile) -> Result<()> {
        let folders: BTreeSet<String> = file
            .names_under(Part::Artifacts.dir())
            .iter()
            .filter_map(|n| n.strip_prefix(Part::Artifacts.dir())?.rsplit_once('/').map(|(dir, _)| dir.to_string()))
            .collect();
        let now = crate::time::now();
        for dir in folders {
            let base = format!("{}{dir}", Part::Artifacts.dir());
            let line: ArtifactLine = serde_json::from_slice(&file.read(&format!("{base}/artifact.json"))?)
                .with_context(|| format!("{base}/artifact.json"))?;
            let bytes = file.read(&format!("{base}/content"))?;
            self.deps
                .artifacts
                .import(
                    self.agent_id,
                    self.requester(),
                    &line.name,
                    &line.mime_type,
                    &bytes,
                    line.source_filename,
                    parse_time(&line.created_at).unwrap_or(now),
                    parse_time(&line.updated_at).unwrap_or(now),
                )
                .await
                .map_err(|e| anyhow!("the artifact '{}': {e}", line.name))?;
        }
        Ok(())
    }

    async fn skills(&self, skills: &[SkillDefinition], staged: &mut Staged) -> Result<()> {
        let scope = SkillScope::Agent(self.agent_id.to_string());
        for skill in skills {
            let dir = tempfile::tempdir()?;
            let root = dir.path().join(&skill.name);
            for (path, text) in &skill.files {
                super::archive::check_name(path).map_err(|_| anyhow!("the skill '{}' has an unsafe file name '{path}'", skill.name))?;
                let target = root.join(path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&target, text)?;
            }
            self.deps.skills.install(&scope, &skill.name, &root).await.map_err(|e| anyhow!("the skill '{}': {e}", skill.name))?;
            staged.skills.push(skill.name.clone());
        }
        Ok(())
    }

    async fn functions(&self, functions: &[FunctionDefinition]) -> Result<()> {
        let actor = CustomToolActor::Person { user_id: self.who.user_id.clone(), name: self.who.username.clone() };
        for function in functions {
            let version = NewVersion {
                definition: function.definition.clone(),
                trigger: VersionTrigger::Create,
                restored_from: None,
                reason: Some("Imported with the agent".into()),
            };
            let category = format!("{}, imported with the agent", function.definition.category);
            let name = &function.definition.name;
            match self.deps.storage.save_custom_tool_version(self.agent_id, None, None, version, &actor, Some(&category)).await? {
                SaveOutcome::Saved { tool, .. } => {
                    if !function.enabled {
                        self.deps.storage.set_custom_tool_enabled(self.agent_id, &tool.id, false, &actor).await?;
                    }
                }
                SaveOutcome::NameTaken => return Err(anyhow!("the file has two functions named '{name}'")),
                other => return Err(anyhow!("the function '{name}' could not be saved: {other:?}")),
            }
        }
        Ok(())
    }

    async fn integrations(&self, integrations: &[(IntegrationRequirement, serde_json::Value)]) -> Result<()> {
        use crate::integrations::service::{NewIntegration, create};
        let caller = crate::access::Caller::from(self.who);
        let actor = crate::integrations::service::Actor::Person(caller);
        for (requirement, settings) in integrations {
            let new = NewIntegration {
                kind: requirement.kind.clone(),
                name: requirement.name.clone(),
                settings: settings.clone(),
                enabled: requirement.enabled,
            };
            create(self.deps, &actor, self.agent_id, self.config, new)
                .await
                .map_err(|e| anyhow!("the integration '{}': {}", requirement.name, e))?;
        }
        Ok(())
    }

    async fn schedules(&self, schedules: &[(ScheduleDefinition, bool)], staged: &mut Staged) -> Result<()> {
        let now = crate::time::now();
        for (definition, on) in schedules {
            let schedule = match &definition.schedule {
                ScheduleSpec::Cron(cron) => TaskSchedule::CronTask(cron.clone()),
                ScheduleSpec::At(at) => TaskSchedule::OneTimeTask(
                    parse_time(at).ok_or_else(|| anyhow!("the schedule '{}' has an unreadable time '{at}'", definition.slug))?,
                ),
            };
            let task = Task {
                slug: definition.slug.clone(),
                requester: self.requester(),
                agent_id: self.agent_id.to_string(),
                title: definition.title.clone(),
                instruction: definition.instruction.clone(),
                // Off until the agent runs: the scheduler fires active tasks whether or not
                // their agent exists.
                is_active: false,
                schedule,
                last_executed_at: None,
                timestamp: now,
            };
            // A one-time schedule whose time has gone would fire at once: it comes in off.
            let passed = matches!(&task.schedule, TaskSchedule::OneTimeTask(at) if *at <= now);
            self.deps.storage.save_task(task.clone()).await?;
            staged.tasks.push((task, *on && !passed));
        }
        Ok(())
    }

    async fn triggers(&self, triggers: &[(TriggerDefinition, bool)], staged: &mut Staged) -> Result<()> {
        let now = crate::time::now();
        for (definition, on) in triggers {
            let kind = self
                .deps
                .triggers
                .kinds
                .get(&definition.kind)
                .ok_or_else(|| anyhow!("there is no trigger kind '{}' here", definition.kind))?;
            let mut settings = definition.settings.clone();
            // A new address and secret: the old ones belong to the other install.
            kind.prepare(&mut settings);
            let trigger = crate::schema::trigger::Trigger {
                id: format!("trg_{}", uuid::Uuid::new_v4().simple()),
                agent_id: self.agent_id.to_string(),
                slug: definition.slug.clone(),
                kind: definition.kind.clone(),
                title: definition.title.clone(),
                instruction: definition.instruction.clone(),
                settings,
                requester: Requester::User(self.who.username.clone()),
                // The owner, who is the importer.
                delivers_to: None,
                is_active: false,
                awaiting_approval: false,
                needs_attention: None,
                secret_held: true,
                overlap: definition.overlap,
                hourly_limit: definition.hourly_limit,
                cooldown_secs: definition.cooldown_secs,
                triage: definition.triage.clone(),
                summary_hours: definition.summary_hours,
                last_summary_at: None,
                created_at: now,
                last_fired_at: None,
            };
            kind.validate(&trigger.settings).map_err(|e| anyhow!("the trigger '{}': {e}", definition.slug))?;
            self.deps.storage.create_trigger(&trigger).await?;
            staged.triggers.push((trigger, *on));
        }
        Ok(())
    }
}

/// Switches on the schedules and triggers that were on, now that the agent runs.
pub async fn activate(deps: &VizierDependencies, staged: &Staged) -> Result<()> {
    let tasks: Vec<Task> = staged.tasks.iter().filter(|(_, on)| *on).map(|(t, _)| t.clone()).collect();
    let triggers: Vec<_> = staged.triggers.iter().filter(|(_, on)| *on).map(|(t, _)| t.clone()).collect();
    if tasks.is_empty() && triggers.is_empty() {
        return Ok(());
    }
    deps.storage.activate_imported(&tasks, &triggers).await?;
    Ok(())
}

/// Takes away everything staged under `agent_id`, for an agent that was never created.
pub async fn purge(deps: &VizierDependencies, agent_id: &str, staged: &Staged) {
    use crate::storage::agent::AgentStorage;
    if let Err(e) = deps.storage.purge_agent(agent_id).await {
        tracing::warn!(agent_id, "could not remove what a failed import staged: {e}");
    }
    deps.artifacts.delete_agent_files(agent_id).await;
    deps.ui_pages.delete_agent_blobs(agent_id).await;
    deps.session_files.delete_unused_uploads(&staged.uploads).await;
    let scope = SkillScope::Agent(agent_id.to_string());
    for slug in &staged.skills {
        if let Err(e) = deps.skills.remove(&scope, slug).await {
            tracing::warn!(agent_id, slug, "could not remove a skill a failed import staged: {e}");
        }
    }
    for id in &staged.collections {
        if let Err(e) = crate::storage::collection::CollectionStorage::delete_collection(&*deps.storage, id).await {
            tracing::warn!(collection = %id, "could not remove a collection a failed import made: {e}");
        }
    }
}

fn parse_time(text: &str) -> Option<crate::time::Timestamp> {
    chrono::DateTime::parse_from_rfc3339(text).ok().map(|t| t.with_timezone(&chrono::Local))
}

/// The settings to create an integration with: the file's, the person's changes over them, and
/// the keys they gave.
pub fn integration_settings(
    requirement: &IntegrationRequirement,
    changes: Option<&serde_json::Value>,
    keys: &BTreeMap<String, String>,
) -> serde_json::Value {
    let mut settings = requirement.settings.clone();
    if let Some(changes) = changes {
        overlay(&mut settings, changes);
    }
    fill_secrets(&mut settings, keys);
    settings
}
