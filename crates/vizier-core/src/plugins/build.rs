//! Making an approved package ready on this node: unpacked from the blob store into a folder of
//! its own, and built there by the commands a person approved.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use tokio::{io::BufReader, process::Command};

use super::{
    manifest::Manifest,
    output::Output,
    package,
};
use crate::{
    error::VizierError,
    process::{environment, no_window, tree},
    storage::blob::BlobStore,
};

const TIME: Duration = Duration::from_secs(600);

/// The plugin folders of this node.
#[derive(Clone)]
pub struct Folders {
    root: PathBuf,
}

impl Folders {
    pub fn new(workspace: &str) -> Self {
        Self { root: Path::new(workspace).join("plugins") }
    }

    pub fn of(&self, plugin: &str, fingerprint: &str) -> PathBuf {
        self.root.join(plugin).join(fingerprint)
    }

    /// Where an install works before anything is approved.
    pub fn staging(&self, install: &str) -> PathBuf {
        self.root.join(".staging").join(install)
    }

    /// Beside the folder, not in it: a package can't claim to be ready.
    fn mark(&self, plugin: &str, fingerprint: &str) -> PathBuf {
        self.root.join(plugin).join(format!("{fingerprint}.ready"))
    }

    pub fn is_ready(&self, plugin: &str, fingerprint: &str) -> bool {
        self.mark(plugin, fingerprint).is_file() && self.of(plugin, fingerprint).is_dir()
    }

    pub async fn remove(&self, plugin: &str, fingerprint: &str) {
        let _ = tokio::fs::remove_file(self.mark(plugin, fingerprint)).await;
        let _ = tokio::fs::remove_dir_all(self.of(plugin, fingerprint)).await;
    }

    pub async fn clear_staging(&self) {
        let _ = tokio::fs::remove_dir_all(self.root.join(".staging")).await;
    }

    /// Delete every prepared version but the ones `keep` says yes to.
    pub async fn sweep(&self, keep: impl Fn(&str, &str) -> bool) {
        let Ok(mut plugins) = tokio::fs::read_dir(&self.root).await else { return };
        while let Ok(Some(plugin)) = plugins.next_entry().await {
            let id = plugin.file_name().to_string_lossy().into_owned();
            if id.starts_with('.') {
                continue;
            }
            let Ok(mut versions) = tokio::fs::read_dir(plugin.path()).await else { continue };
            while let Ok(Some(version)) = versions.next_entry().await {
                let name = version.file_name().to_string_lossy().into_owned();
                let fingerprint = name.trim_end_matches(".ready");
                if !keep(&id, fingerprint) {
                    self.remove(&id, fingerprint).await;
                }
            }
            // Only an empty one goes.
            let _ = tokio::fs::remove_dir(plugin.path()).await;
        }
    }
}

/// How long building it may take.
pub fn timeout(manifest: &Manifest) -> Duration {
    manifest.build.as_ref().and_then(|build| build.timeout).unwrap_or(TIME)
}

/// The folder of an approved version, prepared if it isn't yet. A failure leaves nothing that
/// looks ready.
pub async fn prepare(
    folders: &Folders,
    blobs: &Arc<dyn BlobStore>,
    manifest: &Manifest,
    fingerprint: &str,
    allow_builds: bool,
    output: &Output,
) -> crate::Result<PathBuf> {
    let dir = folders.of(&manifest.id, fingerprint);
    if folders.is_ready(&manifest.id, fingerprint) {
        return Ok(dir);
    }
    if !manifest.build_commands().is_empty() && !allow_builds {
        return Err(VizierError("it has to be built on this server, which its configuration doesn't allow".into()));
    }
    folders.remove(&manifest.id, fingerprint).await;
    let failed = |e: std::io::Error| VizierError(format!("its folder can't be written: {e}"));
    let parent = dir.parent().unwrap_or(&dir).to_path_buf();
    tokio::fs::create_dir_all(&parent).await.map_err(failed)?;

    let key = package::blob_key(&manifest.id, fingerprint)?;
    let packed = blobs.get(&key).await.map_err(|e| VizierError(format!("{e:#}")))?.ok_or_else(|| VizierError("its package is no longer stored; install it again".into()))?;
    let archive = tempfile::NamedTempFile::new_in(&parent).map_err(failed)?;
    tokio::fs::write(archive.path(), packed).await.map_err(failed)?;
    let (to, approved) = (dir.clone(), fingerprint.to_string());
    tokio::task::spawn_blocking(move || package::unpack_approved(archive.path(), &to, &approved))
        .await
        .map_err(|e| VizierError(e.to_string()))?
        .map_err(|e| VizierError(e.to_string()))?;

    let time = timeout(manifest);
    let built = tokio::time::timeout(time, async {
        for command in manifest.build_commands() {
            run(command, &dir, output).await?;
        }
        Ok(())
    });
    match built.await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(VizierError(format!("the build took longer than {}", humantime(time)))),
    }
    tokio::fs::write(folders.mark(&manifest.id, fingerprint), b"").await.map_err(failed)?;
    Ok(dir)
}

fn humantime(time: Duration) -> String {
    match time.as_secs() {
        seconds if seconds >= 120 => format!("{} minutes", seconds / 60),
        1 => "a second".into(),
        seconds => format!("{seconds} seconds"),
    }
}

/// A command of a plugin, in its folder and with nothing of Vizier's own environment. A program
/// given with a path (`./run.sh`) is the package's; a plain name is looked for on the system.
pub(super) fn command(words: &[String], dir: &Path) -> Command {
    let program = &words[0];
    let mut command = match program.contains(['/', '\\']) && Path::new(program).is_relative() {
        true => Command::new(dir.join(program)),
        false => Command::new(super::requirements::find(program).unwrap_or_else(|| program.into())),
    };
    environment::clean(&mut command);
    command.args(&words[1..]).current_dir(dir).env("VIZIER_PLUGIN_DIR", dir).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.kill_on_drop(true);
    no_window(&mut command);
    tree::isolate(&mut command);
    tree::bind_to_parent(&mut command);
    command
}

/// Run one command to its end. Dropping this ends it, with everything it started.
async fn run(words: &[String], dir: &Path, output: &Output) -> crate::Result<()> {
    output.line(&format!("$ {}", words.join(" ")));
    let mut command = command(words, dir);
    let mut child = command
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| VizierError(format!("`{}` can't be started: {e}", words[0])))?;
    tree::bind_child_to_job(&child);
    // Kept armed to the end: whatever a build leaves running is stopped too.
    let _guard = tree::KillTreeOnDrop::arm(&child);
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let reading = async {
        tokio::join!(
            async { if let Some(out) = out { output.clone().follow(BufReader::new(out)).await } },
            async { if let Some(err) = err { output.clone().follow(BufReader::new(err)).await } },
        )
    };
    tokio::pin!(reading);
    let status = tokio::select! {
        status = child.wait() => {
            // Something it left behind may hold the output open for good.
            let _ = tokio::time::timeout(Duration::from_secs(1), &mut reading).await;
            status
        }
        _ = &mut reading => child.wait().await,
    };
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(VizierError(match status.code() {
            Some(code) => format!("`{}` ended with code {code}", words.join(" ")),
            None => format!("`{}` was stopped", words.join(" ")),
        })),
        Err(e) => Err(VizierError(e.to_string())),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::storage::blob::LocalBlobStore;

    struct Bench {
        _dir: tempfile::TempDir,
        folders: Folders,
        blobs: Arc<dyn BlobStore>,
        manifest: Manifest,
        fingerprint: String,
    }

    async fn bench(build: &str, script: &str) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let text = format!(
            "manifest: 1\nid: weather\nname: Weather\nversion: 1.0.0\nsummary: s\nvizier: '*'\nrun: {{ command: [sh] }}\ntools: {{}}\nbuild: {build}\n"
        );
        std::fs::write(source.join(super::super::manifest::FILE), text).unwrap();
        std::fs::write(source.join("install.sh"), script).unwrap();
        let blobs: Arc<dyn BlobStore> = Arc::new(LocalBlobStore::new(dir.path().join("blobs")));
        let fingerprint = package::fingerprint(&source).unwrap();
        let packed = dir.path().join("packed");
        package::pack(&source, &packed).unwrap();
        blobs.put(&package::blob_key("weather", &fingerprint).unwrap(), std::fs::read(packed).unwrap().into()).await.unwrap();
        Bench {
            folders: Folders::new(&dir.path().join("workspace").to_string_lossy()),
            manifest: Manifest::read(&source).unwrap(),
            _dir: dir,
            blobs,
            fingerprint,
        }
    }

    impl Bench {
        async fn prepare(&self, allow: bool) -> (Result<PathBuf, String>, String) {
            let output = Output::new(10_000);
            let done = prepare(&self.folders, &self.blobs, &self.manifest, &self.fingerprint, allow, &output).await;
            (done.map_err(|e| e.to_string()), output.snapshot().1)
        }
    }

    #[tokio::test]
    async fn a_package_is_built_once_without_viziers_environment() {
        let bench = bench("{ commands: [[sh, ./install.sh]] }", "echo built >> made\necho \"key is [$VIZIER_ENCRYPTION_KEY]\"\n").await;
        assert!(bench.prepare(false).await.0.unwrap_err().contains("doesn't allow"));
        let (dir, output) = bench.prepare(true).await;
        assert!(output.contains("$ sh ./install.sh\nkey is []\n"), "{output}");
        let made = dir.unwrap().join("made");
        bench.prepare(true).await.0.unwrap();
        assert_eq!(std::fs::read_to_string(made).unwrap(), "built\n", "it was built twice");
        bench.folders.sweep(|_, _| false).await;
        assert!(!bench.folders.is_ready("weather", &bench.fingerprint));
    }

    #[tokio::test]
    async fn a_build_that_fails_or_hangs_is_not_ready_and_leaves_nothing_running() {
        let failing = bench("{ commands: [[sh, ./install.sh]] }", "echo no compiler >&2\nexit 3\n").await;
        let (done, output) = failing.prepare(true).await;
        assert!(done.unwrap_err().contains("code 3") && output.contains("no compiler"));
        assert!(!failing.folders.is_ready("weather", &failing.fingerprint));

        let hanging = bench("{ commands: [[sh, ./install.sh]], timeout: 1s }", "sleep 60 & echo $! > pid\nwait\n").await;
        assert!(hanging.prepare(true).await.0.unwrap_err().contains("longer than a second"));
        let pid = std::fs::read_to_string(hanging.folders.of("weather", &hanging.fingerprint).join("pid")).unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let alive = unsafe { libc::kill(pid.trim().parse().unwrap(), 0) } == 0;
        assert!(!alive, "the build's child is still running");
    }
}
