//! The driver's staged change: small tools each add to the app's one staged change, and a save
//! turns it into one version. Bytes are stored as blobs when they are staged.

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use vizier_core::custom_tools::Problem;

use super::{
    manifest::{self, Manifest},
    store::{AppRecord, AppStore, Change, Saved, read_json, write_json},
};

/// The name, icon and description the driver staged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StagedDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The app's one staged change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Staged {
    /// The latest version when staging began; 0 for a draft.
    pub base_version: u32,
    /// `None` only for a draft with no page yet.
    pub page_sha256: Option<String>,
    pub manifest: Manifest,
    #[serde(default)]
    pub details: StagedDetails,
}

/// What saving the staged change did.
#[derive(Debug, Clone, PartialEq)]
pub enum StagedSave {
    Done(Saved),
    NothingStaged,
    /// A draft needs a page before its first version.
    NoPage,
    Invalid(Vec<Problem>),
}

impl AppStore {
    /// The app's staged change, if there is one.
    pub fn staged(&self, app_id: &str) -> Result<Option<Staged>> {
        read_json(&self.folder(app_id)?.join("staged.json"))
    }

    /// The staged change, or a new one that starts as a copy of the latest version.
    pub fn stage_base(&self, app: &AppRecord) -> Result<Staged> {
        if let Some(staged) = self.staged(&app.id)? {
            return Ok(staged);
        }
        let (page_sha256, manifest) = if app.latest_version == 0 {
            let mut draft = Manifest::draft();
            draft.name = app.name.clone();
            (None, draft)
        } else {
            let latest = self
                .version(&app.id, app.latest_version)?
                .ok_or_else(|| anyhow!("the latest version of app {} is missing", app.id))?;
            (Some(latest.page_sha256), latest.manifest)
        };
        Ok(Staged {
            base_version: app.latest_version,
            page_sha256,
            manifest,
            details: StagedDetails::default(),
        })
    }

    pub fn put_staged(&self, app_id: &str, staged: &Staged) -> Result<()> {
        write_json(&self.folder(app_id)?.join("staged.json"), staged)
    }

    /// Drop the staged change; whether there was one.
    pub fn discard_staged(&self, app_id: &str) -> Result<bool> {
        let path = self.folder(app_id)?.join("staged.json");
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Save the driver's staged change as a version. It stays staged unless it was saved.
    pub fn save_staged(&self, app_id: &str, summary: Option<String>) -> Result<StagedSave> {
        let Some(app) = self.get(app_id)? else {
            return Ok(StagedSave::Done(Saved::NotFound));
        };
        let Some(staged) = self.staged(app_id)? else {
            return Ok(StagedSave::NothingStaged);
        };
        let Some(page_sha256) = staged.page_sha256.clone() else {
            return Ok(StagedSave::NoPage);
        };
        let manifest = effective_manifest(&app, &staged);
        let problems = manifest::validate(&manifest, &self.applied_migrations(&app)?);
        if !problems.is_empty() {
            return Ok(StagedSave::Invalid(problems));
        }
        let saved = self.save(
            app_id,
            Change {
                expected_latest: staged.base_version,
                page_sha256,
                manifest,
                refuse_if_locked: true,
                summary,
            },
        )?;
        if matches!(saved, Saved::Added { .. }) {
            self.discard_staged(app_id)?;
        }
        Ok(StagedSave::Done(saved))
    }
}

/// The staged manifest with the name, icon and description the version will carry. The record
/// holds them, so a rename by the person is not undone by a change staged before it.
pub fn effective_manifest(app: &AppRecord, staged: &Staged) -> Manifest {
    let mut manifest = staged.manifest.clone();
    manifest.name = staged.details.name.clone().unwrap_or_else(|| app.name.clone());
    manifest.icon = staged.details.icon.clone().or_else(|| app.icon.clone());
    manifest.description = staged.details.description.clone().unwrap_or_else(|| app.description.clone());
    manifest
}
