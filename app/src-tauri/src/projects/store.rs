//! One account's projects: what is open, who works where, what was accepted, asked, run and
//! proven. The files themselves are never kept here.
//!
//! Everything here blocks; callers on the async runtime use `spawn_blocking`.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{
    epoch_millis, new_id,
    policy::action::Kind,
    refuse,
    review::Reviewed,
    sha256,
};

/// Runs kept for each conversation, besides those that prove something.
const MAX_RUNS: u32 = 200;
/// What the reviewer decided, kept for each conversation.
const MAX_REVIEWS: u32 = 500;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS project (
    id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, name TEXT NOT NULL, folder TEXT NOT NULL,
    created_at INTEGER NOT NULL, removed_at INTEGER, UNIQUE (agent_id, folder));
CREATE TABLE IF NOT EXISTS project_worktree (
    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, name TEXT NOT NULL, branch TEXT NOT NULL,
    path TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS project_session (
    project_id TEXT NOT NULL, topic TEXT NOT NULL, worktree_id TEXT, spec TEXT,
    spec_proposed INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL, PRIMARY KEY (project_id, topic));
CREATE TABLE IF NOT EXISTS project_trust (
    project_id TEXT NOT NULL, file TEXT NOT NULL, content TEXT NOT NULL, accepted_at INTEGER NOT NULL,
    PRIMARY KEY (project_id, file));
CREATE TABLE IF NOT EXISTS project_approval (
    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, topic TEXT NOT NULL, call_key TEXT NOT NULL,
    call_id TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, reason TEXT NOT NULL, rule TEXT,
    state TEXT NOT NULL, created_at INTEGER NOT NULL, answered_at INTEGER, intent TEXT);
CREATE INDEX IF NOT EXISTS project_approval_topic ON project_approval (project_id, topic, state);
CREATE TABLE IF NOT EXISTS project_review (
    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, topic TEXT NOT NULL, call_key TEXT NOT NULL,
    call_id TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, outcome TEXT NOT NULL,
    reason TEXT NOT NULL, asked_in TEXT, run_id TEXT, created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS project_review_topic ON project_review (project_id, topic, created_at);
CREATE TABLE IF NOT EXISTS project_run (
    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, topic TEXT NOT NULL, by TEXT NOT NULL, command TEXT NOT NULL,
    cwd TEXT NOT NULL, state TEXT NOT NULL, exit_code INTEGER, output TEXT NOT NULL DEFAULT '',
    truncated INTEGER NOT NULL DEFAULT 0, duration_ms INTEGER, head TEXT, checks TEXT NOT NULL DEFAULT '[]',
    started_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS project_run_topic ON project_run (project_id, topic, started_at);
CREATE TABLE IF NOT EXISTS project_evidence (
    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, spec TEXT NOT NULL, requirement TEXT NOT NULL,
    kind TEXT NOT NULL, run_id TEXT, note TEXT, check_sha256 TEXT NOT NULL, files TEXT NOT NULL,
    created_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS project_evidence_spec ON project_evidence (project_id, spec);
";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    pub id: String,
    pub agent_id: String,
    pub name: String,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub id: String,
    pub name: String,
    pub branch: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub topic: String,
    pub worktree: Option<Worktree>,
    /// The spec it opened last.
    pub spec: Option<String>,
    pub spec_proposed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Approval {
    pub id: String,
    pub kind: Kind,
    pub target: String,
    /// What the agent says it is for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The call that asked.
    #[serde(skip)]
    pub call_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Agent,
    Person,
}

/// The requirement a command was the check of when it ran, and its files at that moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    pub spec: String,
    pub requirement: String,
    pub check_sha256: String,
    pub files: Files,
}

/// Path → SHA-256.
pub type Files = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Run {
    pub id: String,
    pub by: By,
    pub command: String,
    pub state: String,
    pub exit_code: Option<i32>,
    pub output: String,
    pub truncated: bool,
    pub duration_ms: Option<i64>,
    #[serde(skip)]
    pub topic: String,
    #[serde(skip)]
    pub cwd: String,
    #[serde(skip)]
    pub head: Option<String>,
    #[serde(skip)]
    pub checks: Vec<Checked>,
    #[serde(skip)]
    pub started_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EvidenceKind {
    Run,
    Confirmed,
    Question,
    /// The question was answered.
    Settled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub requirement: String,
    pub kind: EvidenceKind,
    pub run_id: Option<String>,
    pub note: Option<String>,
    pub check_sha256: String,
    pub files: Files,
    pub created_at: i64,
}

pub struct Store {
    db: Mutex<Connection>,
}

/// An enum's word in the database, the same as on the wire.
fn word<T: Serialize>(value: T) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn from_word<T: serde::de::DeserializeOwned>(word: String) -> rusqlite::Result<T> {
    serde_json::from_value(word.into()).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn from_json<T: serde::de::DeserializeOwned>(text: String) -> rusqlite::Result<T> {
    serde_json::from_str(&text).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

const PROJECT: &str = "id, agent_id, name, folder";
fn project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project { id: row.get(0)?, agent_id: row.get(1)?, name: row.get(2)?, folder: row.get(3)? })
}

const APPROVAL: &str = "id, kind, target, reason, rule, call_id, intent";
fn approval(row: &Row<'_>) -> rusqlite::Result<Approval> {
    Ok(Approval { id: row.get(0)?, kind: from_word(row.get(1)?)?, target: row.get(2)?, reason: row.get(3)?, rule: row.get(4)?, call_id: row.get(5)?, intent: row.get(6)? })
}

const REVIEW: &str = "id, call_id, kind, target, outcome, reason, asked_in, run_id";
fn reviewed(row: &Row<'_>) -> rusqlite::Result<Reviewed> {
    Ok(Reviewed { id: row.get(0)?, call_id: row.get(1)?, kind: from_word(row.get(2)?)?, target: row.get(3)?, outcome: from_word(row.get(4)?)?, reason: row.get(5)?, asked_in: row.get(6)?, run_id: row.get(7)? })
}

const RUN: &str = "id, by, command, state, exit_code, output, truncated, duration_ms, topic, cwd, head, checks, started_at";
fn run(row: &Row<'_>) -> rusqlite::Result<Run> {
    Ok(Run {
        id: row.get(0)?,
        by: from_word(row.get(1)?)?,
        command: row.get(2)?,
        state: row.get(3)?,
        exit_code: row.get(4)?,
        output: row.get(5)?,
        truncated: row.get(6)?,
        duration_ms: row.get(7)?,
        topic: row.get(8)?,
        cwd: row.get(9)?,
        head: row.get(10)?,
        checks: from_json(row.get(11)?)?,
        started_at: row.get(12)?,
    })
}

const SESSION: &str = "SELECT s.topic, s.spec, s.spec_proposed, w.id, w.name, w.branch, w.path FROM project_session s LEFT JOIN project_worktree w ON w.id = s.worktree_id WHERE s.project_id = ?1";
fn session(row: &Row<'_>) -> rusqlite::Result<Session> {
    let worktree = match row.get::<_, Option<String>>(3)? {
        Some(id) => Some(Worktree { id, name: row.get(4)?, branch: row.get(5)?, path: row.get::<_, String>(6)?.into() }),
        None => None,
    };
    Ok(Session { topic: row.get(0)?, spec: row.get(1)?, spec_proposed: row.get(2)?, worktree })
}

impl Store {
    pub fn open(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder).with_context(|| format!("can't create {}", folder.display()))?;
        let db = Connection::open(folder.join("projects.sqlite"))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.execute_batch(SCHEMA)?;
        // Databases from before approvals had an intent.
        if !db.prepare("SELECT 1 FROM pragma_table_info('project_approval') WHERE name = 'intent'")?.exists([])? {
            db.execute("ALTER TABLE project_approval ADD COLUMN intent TEXT", [])?;
        }
        // Whatever ran when the app ended did not outlive it.
        db.execute("UPDATE project_run SET state = 'interrupted' WHERE state = 'running'", [])?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn rows<T>(&self, sql: &str, args: impl rusqlite::Params, read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let db = self.db();
        let mut statement = db.prepare_cached(sql)?;
        Ok(statement.query_map(args, read)?.collect::<rusqlite::Result<_>>()?)
    }

    // ---- projects

    pub fn list(&self, agent_id: Option<&str>) -> Result<Vec<Project>> {
        self.rows(&format!("SELECT {PROJECT} FROM project WHERE removed_at IS NULL AND (?1 IS NULL OR agent_id = ?1) ORDER BY created_at"), [agent_id], project)
    }

    pub fn get(&self, id: &str) -> Result<Project> {
        self.rows(&format!("SELECT {PROJECT} FROM project WHERE id = ?1 AND removed_at IS NULL"), [id], project)?
            .pop()
            .ok_or_else(|| refuse("not_found", "This project is not open any more."))
    }

    /// Opens a folder for an agent. One that was closed comes back with its conversations.
    pub fn add(&self, agent_id: &str, folder: &str, name: &str) -> Result<Project> {
        self.db().execute(
            "INSERT INTO project (id, agent_id, name, folder, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (agent_id, folder) DO UPDATE SET removed_at = NULL, name = CASE WHEN removed_at IS NULL THEN name ELSE excluded.name END",
            params![new_id("p"), agent_id, name, folder, epoch_millis()],
        )?;
        self.rows(&format!("SELECT {PROJECT} FROM project WHERE agent_id = ?1 AND folder = ?2"), [agent_id, folder], project)?.pop().context("the project was not kept")
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<()> {
        self.db().execute("UPDATE project SET name = ?2 WHERE id = ?1", [id, name])?;
        Ok(())
    }

    pub fn close(&self, id: &str) -> Result<()> {
        let db = self.db();
        db.execute("UPDATE project SET removed_at = ?2 WHERE id = ?1", params![id, epoch_millis()])?;
        db.execute("UPDATE project_approval SET state = 'cancelled' WHERE project_id = ?1 AND state IN ('pending', 'allowed')", [id])?;
        Ok(())
    }

    // ---- conversations

    pub fn sessions(&self, project_id: &str) -> Result<Vec<Session>> {
        self.rows(&format!("{SESSION} ORDER BY s.created_at DESC"), [project_id], session)
    }

    pub fn session(&self, project_id: &str, topic: &str) -> Result<Option<Session>> {
        Ok(self.rows(&format!("{SESSION} AND s.topic = ?2"), [project_id, topic], session)?.pop())
    }

    /// False when it has started already.
    pub fn start_session(&self, project_id: &str, topic: &str, worktree_id: Option<&str>) -> Result<bool> {
        let made = self.db().execute(
            "INSERT OR IGNORE INTO project_session (project_id, topic, worktree_id, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![project_id, topic, worktree_id, epoch_millis()],
        )?;
        Ok(made > 0)
    }

    pub fn end_session(&self, project_id: &str, topic: &str) -> Result<()> {
        let mut db = self.db();
        let work = db.transaction()?;
        work.execute("DELETE FROM project_session WHERE project_id = ?1 AND topic = ?2", [project_id, topic])?;
        work.execute("DELETE FROM project_review WHERE project_id = ?1 AND topic = ?2", [project_id, topic])?;
        work.execute("UPDATE project_approval SET state = 'cancelled' WHERE project_id = ?1 AND topic = ?2 AND state IN ('pending', 'allowed')", [project_id, topic])?;
        work.execute(
            "DELETE FROM project_run WHERE project_id = ?1 AND topic = ?2 AND state != 'running' AND id NOT IN (SELECT run_id FROM project_evidence WHERE run_id IS NOT NULL)",
            [project_id, topic],
        )?;
        Ok(work.commit()?)
    }

    pub fn work_in(&self, project_id: &str, topic: &str, worktree_id: Option<&str>) -> Result<()> {
        self.db().execute("UPDATE project_session SET worktree_id = ?3 WHERE project_id = ?1 AND topic = ?2", params![project_id, topic, worktree_id])?;
        Ok(())
    }

    pub fn works_on(&self, project_id: &str, topic: &str, spec: &str) -> Result<()> {
        self.db().execute("UPDATE project_session SET spec = ?3 WHERE project_id = ?1 AND topic = ?2", [project_id, topic, spec])?;
        Ok(())
    }

    /// True the first time only.
    pub fn propose_spec(&self, project_id: &str, topic: &str) -> Result<bool> {
        Ok(self.db().execute("UPDATE project_session SET spec_proposed = 1 WHERE project_id = ?1 AND topic = ?2 AND spec_proposed = 0", [project_id, topic])? > 0)
    }

    pub fn worktrees(&self, project_id: &str) -> Result<Vec<Worktree>> {
        self.rows("SELECT id, name, branch, path FROM project_worktree WHERE project_id = ?1 ORDER BY created_at", [project_id], |row| {
            Ok(Worktree { id: row.get(0)?, name: row.get(1)?, branch: row.get(2)?, path: row.get::<_, String>(3)?.into() })
        })
    }

    pub fn add_worktree(&self, project_id: &str, name: &str, branch: &str, path: &Path) -> Result<Worktree> {
        let made = Worktree { id: new_id("w"), name: name.into(), branch: branch.into(), path: path.into() };
        self.db().execute(
            "INSERT INTO project_worktree (id, project_id, name, branch, path, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![made.id, project_id, name, branch, path.to_string_lossy(), epoch_millis()],
        )?;
        Ok(made)
    }

    // ---- accepted settings

    pub fn accepted(&self, project_id: &str, file: &str) -> Result<Option<String>> {
        Ok(self.db().query_row("SELECT content FROM project_trust WHERE project_id = ?1 AND file = ?2", [project_id, file], |row| row.get(0)).optional()?)
    }

    pub fn accept(&self, project_id: &str, file: &str, content: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO project_trust (project_id, file, content, accepted_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (project_id, file) DO UPDATE SET content = excluded.content, accepted_at = excluded.accepted_at",
            params![project_id, file, content, epoch_millis()],
        )?;
        Ok(())
    }

    // ---- approvals

    /// Asks once for one call: asked again while it waits, it is the same question.
    pub fn ask(&self, project_id: &str, topic: &str, call_key: &str, asked: &Approval) -> Result<Approval> {
        let db = self.db();
        let waiting = db
            .query_row(&format!("SELECT {APPROVAL} FROM project_approval WHERE project_id = ?1 AND topic = ?2 AND call_key = ?3 AND state = 'pending'"), [project_id, topic, call_key], approval)
            .optional()?;
        if let Some(mut waiting) = waiting {
            db.execute("UPDATE project_approval SET call_id = ?2 WHERE id = ?1", [&waiting.id, &asked.call_id])?;
            waiting.call_id = asked.call_id.clone();
            return Ok(waiting);
        }
        db.execute(
            "INSERT INTO project_approval (id, project_id, topic, call_key, call_id, kind, target, reason, rule, state, created_at, intent) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11)",
            params![asked.id, project_id, topic, call_key, asked.call_id, word(asked.kind), asked.target, asked.reason, asked.rule, epoch_millis(), asked.intent],
        )?;
        Ok(asked.clone())
    }

    pub fn pending(&self, project_id: &str, topic: &str) -> Result<Vec<Approval>> {
        self.rows(&format!("SELECT {APPROVAL} FROM project_approval WHERE project_id = ?1 AND topic = ?2 AND state = 'pending' ORDER BY created_at, rowid"), [project_id, topic], approval)
    }

    /// Records the person's answer. None when it was answered or cancelled already.
    pub fn answer(&self, project_id: &str, topic: &str, id: &str, allowed: bool) -> Result<Option<Approval>> {
        let db = self.db();
        let state = if allowed { "allowed" } else { "denied" };
        let answered = db.execute(
            "UPDATE project_approval SET state = ?4, answered_at = ?5 WHERE id = ?1 AND project_id = ?2 AND topic = ?3 AND state = 'pending'",
            params![id, project_id, topic, state, epoch_millis()],
        )?;
        if answered == 0 {
            return Ok(None);
        }
        Ok(Some(db.query_row(&format!("SELECT {APPROVAL} FROM project_approval WHERE id = ?1"), [id], approval)?))
    }

    /// Whether this very call is the person's to answer: they were asked about it and have not
    /// answered yet, or said no.
    pub fn is_theirs(&self, project_id: &str, topic: &str, call_key: &str) -> Result<bool> {
        Ok(self
            .db()
            .prepare_cached("SELECT 1 FROM project_approval WHERE project_id = ?1 AND topic = ?2 AND call_key = ?3 AND state IN ('pending', 'denied')")?
            .exists([project_id, topic, call_key])?)
    }

    /// Spends a yes given to this very call. It is good once.
    pub fn spend(&self, project_id: &str, topic: &str, call_key: &str) -> Result<bool> {
        let spent = self.db().execute(
            "UPDATE project_approval SET state = 'used' WHERE id = (SELECT id FROM project_approval WHERE project_id = ?1 AND topic = ?2 AND call_key = ?3 AND state = 'allowed' ORDER BY answered_at LIMIT 1)",
            [project_id, topic, call_key],
        )?;
        Ok(spent > 0)
    }

    // ---- reviews

    pub fn add_review(&self, project_id: &str, topic: &str, call_key: &str, made: &Reviewed) -> Result<()> {
        let db = self.db();
        db.execute(
            "INSERT INTO project_review (id, project_id, topic, call_key, call_id, kind, target, outcome, reason, asked_in, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![made.id, project_id, topic, call_key, made.call_id, word(made.kind), made.target, word(made.outcome), made.reason, made.asked_in, epoch_millis()],
        )?;
        db.execute(
            "DELETE FROM project_review WHERE project_id = ?1 AND topic = ?2 AND id NOT IN (SELECT id FROM project_review WHERE project_id = ?1 AND topic = ?2 ORDER BY created_at DESC, rowid DESC LIMIT ?3)",
            params![project_id, topic, MAX_REVIEWS],
        )?;
        Ok(())
    }

    pub fn reviews(&self, project_id: &str, topic: &str) -> Result<Vec<Reviewed>> {
        self.rows(&format!("SELECT {REVIEW} FROM project_review WHERE project_id = ?1 AND topic = ?2 ORDER BY created_at, rowid"), [project_id, topic], reviewed)
    }

    pub fn review_ran(&self, id: &str, run_id: &str) -> Result<()> {
        self.db().execute("UPDATE project_review SET run_id = ?2 WHERE id = ?1", [id, run_id])?;
        Ok(())
    }

    /// The person allows once what the reviewer refused: a yes for that very call, as if it had
    /// been asked. None when it was not refused, or was allowed already.
    pub fn overrule(&self, project_id: &str, topic: &str, id: &str) -> Result<Option<Reviewed>> {
        let mut db = self.db();
        let work = db.transaction()?;
        let changed = work.execute("UPDATE project_review SET outcome = 'overruled' WHERE id = ?1 AND project_id = ?2 AND topic = ?3 AND outcome = 'refused'", [id, project_id, topic])?;
        if changed == 0 {
            return Ok(None);
        }
        work.execute(
            "INSERT INTO project_approval (id, project_id, topic, call_key, call_id, kind, target, reason, state, created_at, answered_at)
             SELECT ?2, project_id, topic, call_key, call_id, kind, target, reason, 'allowed', ?3, ?3 FROM project_review WHERE id = ?1",
            params![id, new_id("a"), epoch_millis()],
        )?;
        let made = work.query_row(&format!("SELECT {REVIEW} FROM project_review WHERE id = ?1"), [id], reviewed)?;
        work.commit()?;
        Ok(Some(made))
    }

    // ---- runs

    pub fn add_run(&self, project_id: &str, run: &Run) -> Result<()> {
        let db = self.db();
        db.execute(
            "INSERT INTO project_run (id, project_id, topic, by, command, cwd, state, head, checks, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![run.id, project_id, run.topic, word(run.by), run.command, run.cwd, run.state, run.head, serde_json::to_string(&run.checks)?, run.started_at],
        )?;
        db.execute(
            "DELETE FROM project_run WHERE project_id = ?1 AND topic = ?2 AND state != 'running'
             AND id NOT IN (SELECT run_id FROM project_evidence WHERE run_id IS NOT NULL)
             AND id NOT IN (SELECT id FROM project_run WHERE project_id = ?1 AND topic = ?2 ORDER BY started_at DESC, rowid DESC LIMIT ?3)",
            params![project_id, run.topic, MAX_RUNS],
        )?;
        Ok(())
    }

    pub fn finish_run(&self, run: &Run) -> Result<()> {
        self.db().execute(
            "UPDATE project_run SET state = ?2, exit_code = ?3, output = ?4, truncated = ?5, duration_ms = ?6 WHERE id = ?1",
            params![run.id, run.state, run.exit_code, run.output, run.truncated, run.duration_ms],
        )?;
        Ok(())
    }

    pub fn runs(&self, project_id: &str, topic: &str) -> Result<Vec<Run>> {
        self.rows(&format!("SELECT {RUN} FROM project_run WHERE project_id = ?1 AND topic = ?2 ORDER BY started_at, rowid"), [project_id, topic], run)
    }

    pub fn run(&self, project_id: &str, id: &str) -> Result<Option<Run>> {
        Ok(self.rows(&format!("SELECT {RUN} FROM project_run WHERE project_id = ?1 AND id = ?2"), [project_id, id], run)?.pop())
    }

    /// The newest finished run of this folder that was a check of some requirement of `spec`.
    pub fn checks_of(&self, project_id: &str, cwd: &str) -> Result<Vec<Run>> {
        self.rows(&format!("SELECT {RUN} FROM project_run WHERE project_id = ?1 AND cwd = ?2 AND state = 'done' AND checks != '[]' ORDER BY started_at DESC, rowid DESC LIMIT 200"), [project_id, cwd], run)
    }

    // ---- evidence

    pub fn add_evidence(&self, project_id: &str, spec: &str, evidence: &Evidence) -> Result<()> {
        self.db().execute(
            "INSERT INTO project_evidence (id, project_id, spec, requirement, kind, run_id, note, check_sha256, files, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                new_id("e"),
                project_id,
                spec,
                evidence.requirement,
                word(evidence.kind),
                evidence.run_id,
                evidence.note,
                evidence.check_sha256,
                serde_json::to_string(&evidence.files)?,
                evidence.created_at
            ],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn evidence(&self, project_id: &str, spec: &str) -> Result<Vec<Evidence>> {
        self.rows(
            "SELECT requirement, kind, run_id, note, check_sha256, files, created_at FROM project_evidence WHERE project_id = ?1 AND spec = ?2 ORDER BY created_at DESC, rowid DESC",
            [project_id, spec],
            |row| {
                Ok(Evidence {
                    requirement: row.get(0)?,
                    kind: from_word(row.get(1)?)?,
                    run_id: row.get(2)?,
                    note: row.get(3)?,
                    check_sha256: row.get(4)?,
                    files: from_json(row.get(5)?)?,
                    created_at: row.get(6)?,
                })
            },
        )
    }
}

/// What one call is, so a yes to it is a yes to nothing else. The agent may say what it is for in
/// other words the next time, and it is still the same call.
pub fn call_key(tool: &str, args: &serde_json::Value, cwd: &Path) -> String {
    let mut args = args.clone();
    if let Some(args) = args.as_object_mut() {
        args.remove("intent");
    }
    sha256(format!("{tool}\n{}\n{args}", cwd.display()).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::review::Outcome;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    fn asking(id: &str) -> Approval {
        Approval { id: id.into(), kind: Kind::Shell, target: "ls".into(), intent: Some("Look".into()), reason: "x".into(), rule: None, call_id: "c".into() }
    }

    fn a_run(id: &str, at: i64) -> Run {
        Run {
            id: id.into(), by: By::Agent, command: "ls".into(), state: "running".into(), exit_code: None, output: String::new(), truncated: false, duration_ms: None, topic: "t".into(), cwd: "/p".into(), head: None, checks: vec![], started_at: at,
        }
    }

    #[test]
    fn an_older_database_gains_the_intent() {
        let dir = tempfile::tempdir().unwrap();
        let old = Connection::open(dir.path().join("projects.sqlite")).unwrap();
        old.execute_batch(&SCHEMA.replace(", intent TEXT", "")).unwrap();
        drop(old);
        for _ in 0..2 {
            let store = Store::open(dir.path()).unwrap();
            store.ask("p", "t", "k", &asking("a")).unwrap();
            assert_eq!(store.pending("p", "t").unwrap(), [asking("a")]);
        }
    }

    #[test]
    fn a_closed_project_comes_back_as_itself() {
        let (_dir, store) = store();
        let first = store.add("a", "/p", "One").unwrap();
        assert_eq!(store.add("a", "/p", "Two").unwrap(), first);
        assert_ne!(store.add("b", "/p", "One").unwrap().id, first.id);
        store.start_session(&first.id, "t", None).unwrap();
        store.close(&first.id).unwrap();
        assert!(store.get(&first.id).is_err());
        assert_eq!(store.list(Some("a")).unwrap(), []);
        let again = store.add("a", "/p", "Two").unwrap();
        assert_eq!((again.id.as_str(), again.name.as_str()), (first.id.as_str(), "Two"));
        assert_eq!(store.sessions(&again.id).unwrap().len(), 1);
    }

    #[test]
    fn a_yes_is_good_once_for_one_call_of_one_conversation() {
        let (_dir, store) = store();
        assert_eq!(store.ask("p", "t", "k", &asking("1")).unwrap().id, "1");
        assert_eq!(store.ask("p", "t", "k", &asking("2")).unwrap().id, "1", "the same question");
        assert!(!store.spend("p", "t", "k").unwrap());
        assert!(store.is_theirs("p", "t", "k").unwrap() && !store.is_theirs("p", "t", "other").unwrap());
        assert!(store.answer("p", "other", "1", true).unwrap().is_none());
        assert!(store.answer("p", "t", "1", true).unwrap().is_some());
        assert!(store.answer("p", "t", "1", false).unwrap().is_none(), "answered already");
        assert!(!store.spend("p", "t", "other").unwrap());
        assert!(!store.spend("p", "other", "k").unwrap());
        assert!(store.spend("p", "t", "k").unwrap());
        assert!(!store.spend("p", "t", "k").unwrap());
    }

    #[test]
    fn what_was_refused_can_be_allowed_once() {
        let (_dir, store) = store();
        let made = |id: &str, outcome| Reviewed { id: id.into(), call_id: "c".into(), kind: Kind::Shell, target: "ls".into(), outcome, reason: "x".into(), asked_in: None, run_id: None };
        store.add_review("p", "t", "k", &made("1", Outcome::Refused)).unwrap();
        store.add_review("p", "t", "k2", &made("2", Outcome::Allowed)).unwrap();
        assert!(store.overrule("p", "other", "1").unwrap().is_none());
        assert!(store.overrule("p", "t", "2").unwrap().is_none(), "it was never refused");
        assert_eq!(store.overrule("p", "t", "1").unwrap().unwrap().outcome, Outcome::Overruled);
        assert!(store.overrule("p", "t", "1").unwrap().is_none(), "once");
        assert!(!store.spend("p", "t", "k2").unwrap());
        assert!(store.spend("p", "t", "k").unwrap() && !store.spend("p", "t", "k").unwrap());
        store.end_session("p", "t").unwrap();
        assert_eq!(store.reviews("p", "t").unwrap(), []);
    }

    #[test]
    fn ending_a_conversation_cancels_what_it_asked() {
        let (_dir, store) = store();
        store.start_session("p", "t", None).unwrap();
        store.ask("p", "t", "k", &asking("1")).unwrap();
        store.end_session("p", "t").unwrap();
        assert_eq!(store.pending("p", "t").unwrap(), []);
        assert!(store.answer("p", "t", "1", true).unwrap().is_none());
    }

    #[test]
    fn old_runs_go_unless_they_prove_something() {
        let (dir, store) = store();
        for i in 0..i64::from(MAX_RUNS) + 5 {
            let mut run = a_run(&format!("r{i}"), i);
            store.add_run("p", &run).unwrap();
            run.state = "done".into();
            store.finish_run(&run).unwrap();
            if i == 0 {
                let proof = Evidence { requirement: "R1".into(), kind: EvidenceKind::Run, run_id: Some("r0".into()), note: None, check_sha256: String::new(), files: Files::new(), created_at: 1 };
                store.add_evidence("p", "s.md", &proof).unwrap();
            }
        }
        let kept = store.runs("p", "t").unwrap();
        assert_eq!((kept[0].id.as_str(), kept[1].id.as_str()), ("r0", "r5"));
        store.add_run("p", &a_run("last", 999)).unwrap();
        drop(store);
        assert_eq!(Store::open(dir.path()).unwrap().run("p", "last").unwrap().unwrap().state, "interrupted");
    }

    #[test]
    fn a_spec_is_proposed_once() {
        let (_dir, store) = store();
        store.start_session("p", "t", None).unwrap();
        assert!(store.propose_spec("p", "t").unwrap());
        assert!(!store.propose_spec("p", "t").unwrap());
    }
}
