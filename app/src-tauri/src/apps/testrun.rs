//! A test run: the staged change, or else the latest version, shown in the open app over a copy
//! of its database. It is a folder beside the app, so closing it, or opening another, leaves
//! nothing behind, and the person's data is never touched.

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};

use super::{
    database::{AppDatabase, MigrationError},
    manifest::Manifest,
    staged::effective_manifest,
    store::{AppStore, read_json, write_json},
};

/// The version a ticket names to open the test run; no app gets that far.
pub const TEST_VERSION: u32 = u32::MAX;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestRun {
    /// The version shown, or the one the staged change is on.
    pub version: u32,
    pub staged: bool,
    pub page_sha256: String,
    pub manifest: Manifest,
}

pub enum Opened {
    Run(TestRun),
    /// There is no page to show yet.
    NoPage,
    /// A staged migration does not apply to the data.
    MigrationFailed(String),
}

impl AppStore {
    fn test_folder(&self, app_id: &str) -> Result<std::path::PathBuf> {
        Ok(self.folder(app_id)?.join("test"))
    }

    pub fn test_open(&self, app_id: &str) -> Result<Opened> {
        let _held = self.staging_guard();
        let app = self.get(app_id)?.ok_or_else(|| anyhow!("app not found"))?;
        self.test_close(app_id)?;
        let run = match self.staged(app_id)? {
            Some(staged) => {
                let page = match &staged.page_sha256 {
                    Some(page) => Some(page.clone()),
                    None => self.version(app_id, staged.base_version)?.map(|v| v.page_sha256),
                };
                let Some(page_sha256) = page else {
                    return Ok(Opened::NoPage);
                };
                TestRun {
                    version: staged.base_version,
                    staged: true,
                    page_sha256,
                    manifest: effective_manifest(&app, &staged),
                }
            }
            None => {
                let Some(version) = self.version(app_id, app.latest_version)? else {
                    return Ok(Opened::NoPage);
                };
                TestRun {
                    version: version.version,
                    staged: false,
                    page_sha256: version.page_sha256,
                    manifest: version.manifest,
                }
            }
        };
        let folder = self.test_folder(app_id)?;
        std::fs::create_dir_all(&folder)?;
        self.database(app_id)?.snapshot_to(&folder.join("data.sqlite"))?;
        match AppDatabase::at(&folder).begin_migration(&run.manifest.migrations, run.version + 1) {
            Ok(pending) => pending.commit()?,
            Err(MigrationError::Other(e)) => return Err(e),
            Err(e) => {
                self.test_close(app_id)?;
                return Ok(Opened::MigrationFailed(e.to_string()));
            }
        }
        write_json(&folder.join("run.json"), &run)?;
        Ok(Opened::Run(run))
    }

    pub fn test_run(&self, app_id: &str) -> Result<Option<TestRun>> {
        read_json(&self.test_folder(app_id)?.join("run.json"))
    }

    /// The copy a test run reads and writes; `None` when none is open.
    pub fn test_database(&self, app_id: &str) -> Result<Option<AppDatabase>> {
        let folder = self.test_folder(app_id)?;
        Ok(folder.join("run.json").exists().then(|| AppDatabase::at(&folder)))
    }

    pub fn test_close(&self, app_id: &str) -> Result<()> {
        let folder = self.test_folder(app_id)?;
        if folder.exists() {
            std::fs::remove_dir_all(folder)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::{database::QueryMode, limits::DRIVER_QUERY};

    #[test]
    fn a_test_run_changes_only_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let store = AppStore::open(dir.path(), "acct").unwrap();
        let id = store.create("Habits", None, None).unwrap().id;
        assert!(matches!(store.test_open(&id).unwrap(), Opened::NoPage));
        let db = store.database(&id).unwrap();
        let run = |db: &AppDatabase, sql: &str| db.query(sql, &[], QueryMode::Write, DRIVER_QUERY);

        let mut staged = store.stage_base(&store.get(&id).unwrap().unwrap()).unwrap();
        staged.page_sha256 = Some(store.put_blob(&id, b"<p></p>").unwrap());
        staged.manifest.migrations.push(crate::apps::manifest::Migration {
            seq: 1,
            sql: "CREATE TABLE habit (name TEXT)".into(),
        });
        store.put_staged(&id, &staged).unwrap();

        let Opened::Run(opened) = store.test_open(&id).unwrap() else {
            panic!("no run");
        };
        assert!(opened.staged);
        let copy = store.test_database(&id).unwrap().unwrap();
        assert!(run(&copy, "INSERT INTO habit VALUES ('run')").is_ok());
        // The staged table is the copy's alone.
        assert!(run(&db, "SELECT * FROM habit").is_err());
        store.test_close(&id).unwrap();

        // Rows deleted in a test are still there afterwards.
        assert!(matches!(store.save_staged(&id, None).unwrap(), crate::apps::staged::StagedSave::Done(_)));
        assert!(run(&db, "INSERT INTO habit VALUES ('read')").is_ok());
        assert!(matches!(store.test_open(&id).unwrap(), Opened::Run(_)));
        assert!(run(&store.test_database(&id).unwrap().unwrap(), "DELETE FROM habit").is_ok());
        store.test_close(&id).unwrap();
        let rows = db.query("SELECT name FROM habit", &[], QueryMode::Read, DRIVER_QUERY).unwrap().rows;
        assert_eq!(rows.len(), 1);
        assert!(store.test_database(&id).unwrap().is_none());
        assert!(store.test_run(&id).unwrap().is_none());
    }
}
