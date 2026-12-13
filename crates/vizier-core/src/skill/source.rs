//! Where installed skills are kept.
//!
//! A single node keeps them in the workspace, as it always has ([`DiskSkills`]). A cluster keeps
//! them in the blob store under `skills/global/{slug}/…` and `skills/agent/{agent_id}/{slug}/…`
//! ([`BlobSkills`]); each node mirrors those prefixes into `{workspace}/.cache/skills/` and reads
//! the mirror, so discovery, resource reads and the binary/traversal refusals stay the plain
//! folder code they are on one node. The mirror is only a cache: a write reaches the blob store
//! before anyone is told, and a `skill.changed` event makes every node mirror that skill again.
//!
//! Built-in skills are in the binary and never pass through here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use serde::{Deserialize, Serialize};

use crate::{
    VizierError,
    schema::AgentId,
    skill::{SkillManager, scopes::{RESOURCE_SKIP_DIRS, SkillScope, SkillScopes}},
    storage::blob::{BlobKey, BlobStore},
    transport::VizierTransport,
    utils::build_path,
};

/// A skill was written or removed in the blob store. Carried on `skill.changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillChanged {
    /// The agent whose own skill changed; `None` for a global skill.
    pub agent_id: Option<AgentId>,
    pub slug: String,
}

impl SkillChanged {
    pub fn scope(&self) -> SkillScope {
        match &self.agent_id {
            Some(id) => SkillScope::Agent(id.clone()),
            None => SkillScope::Global,
        }
    }

    fn new(scope: &SkillScope, slug: &str) -> Self {
        let agent_id = match scope {
            SkillScope::Agent(id) => Some(id.clone()),
            SkillScope::Global => None,
        };
        Self { agent_id, slug: slug.to_string() }
    }
}

/// Where a node reads installed skills from, and how a change to one is made durable.
///
/// Reads always go through the folder [`SkillSource::dir`] names; writes made in that folder are
/// handed to [`SkillSource::save`], and removals go through [`SkillSource::remove`].
#[async_trait::async_trait]
pub trait SkillSource: Send + Sync {
    /// The folder this node reads (and edits in place) one scope's skills from.
    fn dir(&self, scope: &SkillScope) -> PathBuf;

    /// Bring this node's copy of `scope` up to date before it is read.
    async fn refresh(&self, scope: &SkillScope) -> crate::Result<()>;

    /// Make what was just written to `dir(scope)/slug` the skill every node sees.
    async fn save(&self, scope: &SkillScope, slug: &str) -> crate::Result<()>;

    /// Install the skill folder `from` (prepared outside [`SkillSource::dir`]) as `slug`,
    /// replacing any skill of that name.
    async fn install(&self, scope: &SkillScope, slug: &str, from: &Path) -> crate::Result<()>;

    /// Remove a skill. `false` when there was none.
    async fn remove(&self, scope: &SkillScope, slug: &str) -> crate::Result<bool>;
}

/// The manager over one scope's folder of `source`.
pub fn manager(source: &dyn SkillSource, scope: &SkillScope) -> SkillManager {
    let agent_id = match scope {
        SkillScope::Agent(id) => Some(id.clone()),
        SkillScope::Global => None,
    };
    SkillManager::at(source.dir(scope), agent_id)
}

/// The scopes of a turn, brought up to date first. A refresh that fails is logged and the copy
/// this node has is read: a stale skill list is better than none.
pub async fn scopes(source: &dyn SkillSource, agent_id: &AgentId) -> SkillScopes {
    for scope in [SkillScope::Agent(agent_id.clone()), SkillScope::Global] {
        if let Err(e) = source.refresh(&scope).await {
            tracing::warn!(scope = scope.label(), "could not refresh skills: {e}");
        }
    }
    SkillScopes::of(source, agent_id)
}

/// The source the configuration calls for: the blob store's when files live in S3 (a cluster),
/// the workspace's otherwise. A blob source is prepared (first upload, first mirror) and starts
/// following `skill.changed` before this returns; neither failing stops startup.
pub async fn open(
    config: &crate::config::VizierConfig,
    blobs: Arc<dyn BlobStore>,
    transport: &VizierTransport,
) -> Arc<dyn SkillSource> {
    match &config.objects {
        crate::config::storage::ObjectsConfig::S3(_) => {
            let source = Arc::new(BlobSkills::new(blobs, transport.clone(), &config.workspace));
            source.start().await;
            source as Arc<dyn SkillSource>
        }
        crate::config::storage::ObjectsConfig::Local => Arc::new(DiskSkills::new(&config.workspace)),
    }
}

// Disk ----------------------------------------------------------------------------------------

/// Skills in the workspace: `skills/` and `agents/{id}/skills/`. One node, nothing to mirror.
#[derive(Clone)]
pub struct DiskSkills {
    workspace: String,
}

impl DiskSkills {
    pub fn new(workspace: &str) -> Self {
        Self { workspace: workspace.to_string() }
    }
}

#[async_trait::async_trait]
impl SkillSource for DiskSkills {
    fn dir(&self, scope: &SkillScope) -> PathBuf {
        match scope {
            SkillScope::Global => build_path(&self.workspace, &["skills"]),
            SkillScope::Agent(id) => build_path(&self.workspace, &["agents", id, "skills"]),
        }
    }

    async fn refresh(&self, _scope: &SkillScope) -> crate::Result<()> {
        Ok(())
    }

    async fn save(&self, _scope: &SkillScope, _slug: &str) -> crate::Result<()> {
        Ok(())
    }

    async fn install(&self, scope: &SkillScope, slug: &str, from: &Path) -> crate::Result<()> {
        let dest = self.dir(scope).join(checked_slug(slug)?);
        let from = from.to_path_buf();
        blocking(move || {
            if dest.exists() {
                std::fs::remove_dir_all(&dest)
                    .map_err(|e| VizierError(format!("Failed to remove existing skill: {e}")))?;
            }
            crate::skill::install::copy_dir_all(&from, &dest)
        })
        .await
    }

    async fn remove(&self, scope: &SkillScope, slug: &str) -> crate::Result<bool> {
        let slug = checked_slug(slug)?.to_string();
        let manager = manager(self, scope);
        blocking(move || manager.delete_skill(&slug)).await
    }
}

// Blob ----------------------------------------------------------------------------------------

/// The marker the one-time upload writes last, so an interrupted upload is finished next start.
const UPLOADED_MARKER: &str = "skills/.uploaded";

/// Skills in the blob store, mirrored into `{workspace}/.cache/skills/{global,agent/{id}}/`.
pub struct BlobSkills {
    blobs: Arc<dyn BlobStore>,
    transport: VizierTransport,
    workspace: PathBuf,
    cache: PathBuf,
    /// Scopes mirrored since start (`"*"` once everything was). Later changes arrive as events.
    fresh: Mutex<HashSet<String>>,
    /// One mirror or upload at a time, so two never interleave writes in the same folder.
    lock: tokio::sync::Mutex<()>,
}

const ALL_FRESH: &str = "*";

impl BlobSkills {
    pub fn new(blobs: Arc<dyn BlobStore>, transport: VizierTransport, workspace: &str) -> Self {
        Self {
            blobs,
            transport,
            workspace: PathBuf::from(workspace),
            cache: build_path(workspace, &[".cache", "skills"]),
            fresh: Mutex::new(HashSet::new()),
            lock: tokio::sync::Mutex::new(()),
        }
    }

    /// The first upload, the first mirror, then follow `skill.changed` in the background. The
    /// subscription is taken first, so a change made while mirroring is not missed.
    pub async fn start(self: &Arc<Self>) {
        let mut changes = self.transport.subscribe_skill_changes();
        if let Err(e) = self.upload_workspace_once().await {
            tracing::error!("could not upload the workspace's skills to the blob store; retrying on the next start: {e}");
        }
        if let Err(e) = self.mirror_all().await {
            tracing::warn!("could not mirror skills from the blob store; retrying when they are read: {e}");
        }
        // Weak, so the listener ends with the dependencies that own this source.
        let this = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                let event = changes.recv().await;
                let Some(source) = this.upgrade() else { break };
                match event {
                    Ok(change) => {
                        if let Err(e) = source.mirror_skill(&change.scope(), &change.slug).await {
                            tracing::warn!(skill = %change.slug, "could not mirror a changed skill: {e}");
                            source.forget(&change.scope());
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(lost)) => {
                        tracing::warn!(lost, "fell behind on skill changes; mirroring every skill again");
                        source.forget_all();
                        if let Err(e) = source.mirror_all().await {
                            tracing::warn!("could not mirror skills from the blob store: {e}");
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    fn scope_key(scope: &SkillScope) -> String {
        match scope {
            SkillScope::Global => "global".into(),
            SkillScope::Agent(id) => format!("agent/{id}"),
        }
    }

    fn prefix(scope: &SkillScope) -> crate::Result<BlobKey> {
        key(&format!("skills/{}", Self::scope_key(scope)))
    }

    fn forget(&self, scope: &SkillScope) {
        if let Ok(mut fresh) = self.fresh.lock() {
            fresh.remove(ALL_FRESH);
            fresh.remove(&Self::scope_key(scope));
        }
    }

    fn forget_all(&self) {
        if let Ok(mut fresh) = self.fresh.lock() {
            fresh.clear();
        }
    }

    fn is_fresh(&self, scope: &SkillScope) -> bool {
        self.fresh
            .lock()
            .map(|fresh| fresh.contains(ALL_FRESH) || fresh.contains(&Self::scope_key(scope)))
            .unwrap_or(false)
    }

    fn mark_fresh(&self, key: String) {
        if let Ok(mut fresh) = self.fresh.lock() {
            fresh.insert(key);
        }
    }

    /// Mirror every scope.
    pub async fn mirror_all(&self) -> crate::Result<()> {
        let _guard = self.lock.lock().await;
        self.mirror_tree(&key("skills/global")?, &self.cache.join("global")).await?;
        self.mirror_tree(&key("skills/agent")?, &self.cache.join("agent")).await?;
        self.mark_fresh(ALL_FRESH.into());
        Ok(())
    }

    /// Mirror one skill, as a `skill.changed` asks.
    pub async fn mirror_skill(&self, scope: &SkillScope, slug: &str) -> crate::Result<()> {
        let slug = checked_slug(slug)?;
        let _guard = self.lock.lock().await;
        self.mirror_tree(&Self::prefix(scope)?.join(slug).map_err(blob_err)?, &self.dir(scope).join(slug))
            .await
    }

    /// Make `dir` hold exactly the objects under `prefix`: write what differs, delete what the
    /// store no longer has. A key that would leave `dir` is refused, never written.
    async fn mirror_tree(&self, prefix: &BlobKey, dir: &Path) -> crate::Result<()> {
        let listed = self.blobs.list(prefix).await.map_err(blob_err)?;
        let mut keep = HashSet::new();
        for meta in listed {
            let Some(relative) = meta.key.strip_prefix(prefix) else { continue };
            if let Err(e) = crate::skill::validate_resource_path(relative) {
                tracing::warn!(key = %meta.key, "skipping a skill object that would leave its folder: {e}");
                continue;
            }
            let path = dir.join(relative);
            let Some(bytes) = self.blobs.get(&meta.key).await.map_err(blob_err)? else {
                // Deleted between the listing and the read: the next event mirrors it again.
                continue;
            };
            let unchanged = matches!(tokio::fs::read(&path).await, Ok(existing) if existing == bytes.as_ref());
            if !unchanged {
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .map_err(|e| VizierError(format!("cannot create {}: {e}", parent.display())))?;
                }
                tokio::fs::write(&path, &bytes)
                    .await
                    .map_err(|e| VizierError(format!("cannot write {}: {e}", path.display())))?;
            }
            keep.insert(path);
        }
        let dir = dir.to_path_buf();
        blocking(move || {
            prune(&dir, &keep);
            Ok(())
        })
        .await
    }

    /// Put the files of `from` under `target`, then delete the objects there `from` does not have.
    async fn upload_folder(&self, from: &Path, target: &BlobKey) -> crate::Result<()> {
        let root = from.to_path_buf();
        let files = blocking(move || Ok(skill_files(&root))).await?;
        let mut written = HashSet::new();
        for (relative, path) in files {
            let object = target.join(&relative).map_err(blob_err)?;
            let bytes = tokio::fs::read(&path)
                .await
                .map_err(|e| VizierError(format!("cannot read {}: {e}", path.display())))?;
            self.blobs.put(&object, Bytes::from(bytes)).await.map_err(blob_err)?;
            written.insert(object);
        }
        for meta in self.blobs.list(target).await.map_err(blob_err)? {
            if !written.contains(&meta.key) {
                self.blobs.delete(&meta.key).await.map_err(blob_err)?;
            }
        }
        Ok(())
    }

    /// On the first cluster start, put the workspace's own skill folders (`skills/` and every
    /// `agents/{id}/skills/`) in the blob store. A skill already in the store is left alone, so a
    /// retry never overwrites what the cluster wrote since; the marker goes last, so a failure
    /// part-way is finished on the next start.
    pub async fn upload_workspace_once(&self) -> crate::Result<()> {
        let marker = key(UPLOADED_MARKER)?;
        if self.blobs.head(&marker).await.map_err(blob_err)?.is_some() {
            return Ok(());
        }
        let _guard = self.lock.lock().await;
        let mut folders = vec![(SkillScope::Global, self.workspace.join("skills"))];
        let agents = self.workspace.join("agents");
        let agent_ids = blocking(move || Ok(subfolders(&agents))).await?;
        for id in agent_ids {
            let dir = self.workspace.join("agents").join(&id).join("skills");
            folders.push((SkillScope::Agent(id), dir));
        }
        let mut uploaded = 0usize;
        for (scope, dir) in folders {
            let probe = dir.clone();
            for slug in blocking(move || Ok(subfolders(&probe))).await? {
                let target = match Self::prefix(&scope).and_then(|p| p.join(&slug).map_err(blob_err)) {
                    Ok(target) => target,
                    Err(e) => {
                        tracing::warn!(skill = %slug, "skipping a skill folder the blob store cannot name: {e}");
                        continue;
                    }
                };
                if !self.blobs.list(&target).await.map_err(blob_err)?.is_empty() {
                    continue;
                }
                self.upload_folder(&dir.join(&slug), &target).await?;
                uploaded += 1;
            }
        }
        self.blobs.put(&marker, Bytes::from_static(b"1")).await.map_err(blob_err)?;
        tracing::info!(uploaded, "the workspace's skills are in the blob store");
        Ok(())
    }

    fn announce(&self, scope: &SkillScope, slug: &str) {
        self.transport.publish_skill_change(SkillChanged::new(scope, slug));
    }
}

#[async_trait::async_trait]
impl SkillSource for BlobSkills {
    fn dir(&self, scope: &SkillScope) -> PathBuf {
        match scope {
            SkillScope::Global => self.cache.join("global"),
            SkillScope::Agent(id) => self.cache.join("agent").join(id),
        }
    }

    async fn refresh(&self, scope: &SkillScope) -> crate::Result<()> {
        if self.is_fresh(scope) {
            return Ok(());
        }
        let _guard = self.lock.lock().await;
        if self.is_fresh(scope) {
            return Ok(());
        }
        self.mirror_tree(&Self::prefix(scope)?, &self.dir(scope)).await?;
        self.mark_fresh(Self::scope_key(scope));
        Ok(())
    }

    async fn save(&self, scope: &SkillScope, slug: &str) -> crate::Result<()> {
        let slug = checked_slug(slug)?;
        let target = Self::prefix(scope)?.join(slug).map_err(blob_err)?;
        let uploaded = {
            let _guard = self.lock.lock().await;
            self.upload_folder(&self.dir(scope).join(slug), &target).await
        };
        if let Err(e) = uploaded {
            // The edit never reached the store, so it must not linger here as if it had.
            if let Err(restore) = self.mirror_skill(scope, slug).await {
                tracing::warn!(skill = %slug, "could not restore a skill after a failed save: {restore}");
            }
            return Err(e);
        }
        self.announce(scope, slug);
        Ok(())
    }

    async fn install(&self, scope: &SkillScope, slug: &str, from: &Path) -> crate::Result<()> {
        let slug = checked_slug(slug)?;
        let target = Self::prefix(scope)?.join(slug).map_err(blob_err)?;
        {
            let _guard = self.lock.lock().await;
            self.upload_folder(from, &target).await?;
        }
        self.mirror_skill(scope, slug).await?;
        self.announce(scope, slug);
        Ok(())
    }

    async fn remove(&self, scope: &SkillScope, slug: &str) -> crate::Result<bool> {
        let slug = checked_slug(slug)?;
        let target = Self::prefix(scope)?.join(slug).map_err(blob_err)?;
        let local = self.dir(scope).join(slug);
        let existed = {
            let _guard = self.lock.lock().await;
            let in_store = !self.blobs.list(&target).await.map_err(blob_err)?.is_empty();
            self.blobs.delete_prefix(&target).await.map_err(blob_err)?;
            let on_disk = local.exists();
            if on_disk {
                tokio::fs::remove_dir_all(&local)
                    .await
                    .map_err(|e| VizierError(format!("Failed to delete skill: {e}")))?;
            }
            in_store || on_disk
        };
        if existed {
            self.announce(scope, slug);
        }
        Ok(existed)
    }
}

// Helpers -------------------------------------------------------------------------------------

fn key(raw: &str) -> crate::Result<BlobKey> {
    BlobKey::new(raw).map_err(blob_err)
}

fn blob_err(e: anyhow::Error) -> VizierError {
    VizierError(format!("skill blob store: {e:#}"))
}

/// A slug is one folder name: no separators, nothing relative.
fn checked_slug(slug: &str) -> crate::Result<&str> {
    if slug.is_empty() || slug == "." || slug == ".." || slug.contains(['/', '\\', '\0']) {
        return Err(VizierError(format!("invalid skill name '{slug}'")));
    }
    Ok(slug)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> crate::Result<T> + Send + 'static,
) -> crate::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| VizierError(format!("skill file work stopped: {e}")))?
}

/// The names of the folders directly in `dir`; none when it is missing.
fn subfolders(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| !name.starts_with('.'))
        .collect()
}

/// Every file of a skill folder as (`a/b.md`, path). Build and dependency folders are not skill
/// content, and a symbolic link is never followed out of the folder.
fn skill_files(root: &Path) -> Vec<(String, PathBuf)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let name = entry.file_name();
                if RESOURCE_SKIP_DIRS.iter().any(|skip| name == *skip) {
                    continue;
                }
                walk(root, &path, out);
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(root)
            {
                out.push((relative.to_string_lossy().replace('\\', "/"), path));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// Delete every file under `dir` not in `keep`, then the folders left empty.
fn prune(dir: &Path, keep: &HashSet<PathBuf>) {
    fn walk(dir: &Path, keep: &HashSet<PathBuf>) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        let mut empty = true;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir {
                if walk(&path, keep) {
                    let _ = std::fs::remove_dir(&path);
                } else {
                    empty = false;
                }
            } else if keep.contains(&path) {
                empty = false;
            } else if let Err(e) = std::fs::remove_file(&path) {
                tracing::warn!(path = %path.display(), "could not remove a stale skill file: {e}");
                empty = false;
            }
        }
        empty
    }
    if walk(dir, keep) && dir.exists() {
        let _ = std::fs::remove_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::blob::LocalBlobStore;
    use std::time::Duration;

    /// Two nodes of one cluster: one bus, one blob store (the local backend standing in for S3),
    /// each with its own workspace.
    struct Cluster {
        _dir: tempfile::TempDir,
        root: PathBuf,
        blobs: Arc<dyn BlobStore>,
        bus: vizier_schema::Bus,
    }

    impl Cluster {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().to_path_buf();
            let blobs: Arc<dyn BlobStore> = Arc::new(LocalBlobStore::new(root.join("bucket")));
            Self { _dir: dir, root, blobs, bus: vizier_schema::InProcess::new().bus() }
        }

        fn workspace(&self, name: &str) -> PathBuf {
            self.root.join(name)
        }

        async fn node(&self, name: &str) -> Arc<BlobSkills> {
            let transport = VizierTransport::on_bus(self.bus.clone());
            let source = Arc::new(BlobSkills::new(
                self.blobs.clone(),
                transport,
                self.workspace(name).to_str().unwrap(),
            ));
            source.start().await;
            source
        }
    }

    fn write_skill(dir: &Path, slug: &str, description: &str) {
        let dir = dir.join(slug);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {slug}\ndescription: {description}\n---\n\nbody of {slug}\n"),
        )
        .unwrap();
    }

    /// Wait for a condition another node's event makes true.
    async fn eventually(mut check: impl FnMut() -> bool) {
        for _ in 0..200 {
            if check() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the change never arrived");
    }

    fn agent() -> AgentId {
        "scribe".to_string()
    }

    #[tokio::test]
    async fn an_install_on_one_node_is_discovered_by_another_after_skill_changed() {
        let cluster = Cluster::new();
        let a = cluster.node("a").await;
        let b = cluster.node("b").await;

        let staged = tempfile::tempdir().unwrap();
        write_skill(staged.path(), "triage", "sort the inbox");
        std::fs::write(staged.path().join("triage/notes.md"), "read me").unwrap();
        a.install(&SkillScope::Global, "triage", &staged.path().join("triage")).await.unwrap();
        assert!(
            cluster.blobs.head(&key("skills/global/triage/SKILL.md").unwrap()).await.unwrap().is_some(),
            "the blob store holds it"
        );

        eventually(|| SkillScopes::of(b.as_ref(), &agent()).find("triage").is_some()).await;
        let found = scopes(b.as_ref(), &agent()).await.find("triage").unwrap();
        assert_eq!(found.skill.description, "sort the inbox");
        assert_eq!(found.read_resource("notes.md").unwrap().as_deref(), Some("read me"));
        assert!(found.dir.starts_with(cluster.workspace("b").join(".cache/skills")));
    }

    #[tokio::test]
    async fn an_edit_in_place_reaches_the_other_node_and_an_agent_skill_stays_its_own() {
        let cluster = Cluster::new();
        let a = cluster.node("a").await;
        let b = cluster.node("b").await;
        let scope = SkillScope::Agent(agent());

        write_skill(&a.dir(&scope), "standup", "agent standup");
        a.save(&scope, "standup").await.unwrap();

        eventually(|| SkillScopes::of(b.as_ref(), &agent()).find("standup").is_some()).await;
        let found = SkillScopes::of(b.as_ref(), &agent()).find("standup").unwrap();
        assert_eq!(found.scope, scope);
        assert!(
            SkillScopes::of(b.as_ref(), &"other".to_string()).find("standup").is_none(),
            "another agent does not see it"
        );
    }

    #[tokio::test]
    async fn a_removal_disappears_from_every_node() {
        let cluster = Cluster::new();
        let a = cluster.node("a").await;
        let b = cluster.node("b").await;
        let staged = tempfile::tempdir().unwrap();
        write_skill(staged.path(), "triage", "t");
        a.install(&SkillScope::Global, "triage", &staged.path().join("triage")).await.unwrap();
        eventually(|| SkillScopes::of(b.as_ref(), &agent()).find("triage").is_some()).await;

        assert!(b.remove(&SkillScope::Global, "triage").await.unwrap());
        assert!(cluster.blobs.list(&key("skills/global/triage").unwrap()).await.unwrap().is_empty());
        // The mirror deletes the files before their folder, so wait for both.
        let cached = a.dir(&SkillScope::Global).join("triage");
        eventually(|| {
            SkillScopes::of(a.as_ref(), &agent()).find("triage").is_none() && !cached.exists()
        })
        .await;
        assert!(!b.remove(&SkillScope::Global, "triage").await.unwrap(), "a second removal finds nothing");
    }

    #[tokio::test]
    async fn a_binary_resource_is_still_refused_after_the_mirror() {
        let cluster = Cluster::new();
        let a = cluster.node("a").await;
        let b = cluster.node("b").await;
        let staged = tempfile::tempdir().unwrap();
        write_skill(staged.path(), "triage", "t");
        std::fs::write(staged.path().join("triage/blob.bin"), [0u8, 1, 2, 3]).unwrap();
        a.install(&SkillScope::Global, "triage", &staged.path().join("triage")).await.unwrap();

        eventually(|| SkillScopes::of(b.as_ref(), &agent()).find("triage").is_some()).await;
        let found = SkillScopes::of(b.as_ref(), &agent()).find("triage").unwrap();
        let err = found.read_resource("blob.bin").unwrap_err();
        assert!(err.to_string().contains("binary_resource"), "{err}");
        assert!(!found.resources().paths.contains(&"blob.bin".to_string()));
    }

    #[tokio::test]
    async fn a_path_that_leaves_the_skill_folder_is_still_refused() {
        let cluster = Cluster::new();
        let a = cluster.node("a").await;
        let staged = tempfile::tempdir().unwrap();
        write_skill(staged.path(), "triage", "t");
        a.install(&SkillScope::Global, "triage", &staged.path().join("triage")).await.unwrap();

        let found = scopes(a.as_ref(), &agent()).await.find("triage").unwrap();
        assert!(found.read_resource("../other/SKILL.md").is_err());
        assert!(found.read_resource("/etc/hosts").is_err());
        assert!(a.remove(&SkillScope::Global, "../triage").await.is_err(), "a slug is one folder");
        assert!(a.install(&SkillScope::Global, "..", staged.path()).await.is_err());
    }

    #[tokio::test]
    async fn the_workspace_skills_are_uploaded_once_and_never_overwrite_the_cluster() {
        let cluster = Cluster::new();
        let workspace = cluster.workspace("a");
        write_skill(&workspace.join("skills"), "triage", "from disk");
        write_skill(&workspace.join("agents/scribe/skills"), "standup", "agent from disk");
        // The cluster already has its own `triage`: a retry must not replace it.
        cluster
            .blobs
            .put(
                &key("skills/global/triage/SKILL.md").unwrap(),
                Bytes::from_static(b"---\nname: triage\ndescription: from the cluster\n---\n\nbody\n"),
            )
            .await
            .unwrap();

        let a = cluster.node("a").await;
        let found = scopes(a.as_ref(), &agent()).await;
        assert_eq!(found.find("triage").unwrap().skill.description, "from the cluster");
        assert_eq!(found.find("standup").unwrap().skill.description, "agent from disk");
        assert!(cluster.blobs.head(&key(UPLOADED_MARKER).unwrap()).await.unwrap().is_some());

        // Once marked, a later start uploads nothing more.
        write_skill(&workspace.join("skills"), "late", "added after");
        a.upload_workspace_once().await.unwrap();
        assert!(cluster.blobs.list(&key("skills/global/late").unwrap()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_disk_source_reads_and_writes_the_workspace_as_before() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_str().unwrap();
        let disk = DiskSkills::new(workspace);
        assert_eq!(disk.dir(&SkillScope::Global), SkillManager::new(workspace).skills_dir());
        assert_eq!(
            disk.dir(&SkillScope::Agent(agent())),
            SkillManager::for_agent(workspace, &agent()).skills_dir()
        );
        let staged = tempfile::tempdir().unwrap();
        write_skill(staged.path(), "triage", "t");
        disk.install(&SkillScope::Global, "triage", &staged.path().join("triage")).await.unwrap();
        assert!(scopes(&disk, &agent()).await.find("triage").is_some());
        assert!(disk.remove(&SkillScope::Global, "triage").await.unwrap());
        assert!(!disk.remove(&SkillScope::Global, "triage").await.unwrap());
    }
}
