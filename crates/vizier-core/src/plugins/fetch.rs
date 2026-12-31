//! Bringing a package here: from a Git repository, an archive or a folder. Nothing in it is run.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::{io::AsyncWriteExt, process::Command};

use super::package::{self, PackageError};
use crate::process::{environment, no_window, tree};

const TIME: Duration = Duration::from_secs(300);
/// An archive larger than this is not downloaded to the end.
const MAX_ARCHIVE_BYTES: u64 = package::MAX_BYTES;

/// Where a plugin comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum PluginSource {
    /// A Git repository, at a branch, tag or commit, or as it stands.
    Git {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        /// The folder of the repository the plugin is in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subfolder: Option<String>,
        /// The name of the global secret to sign in with.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secret: Option<String>,
    },
    /// A zip or .tar.gz at an address.
    Archive {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subfolder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secret: Option<String>,
    },
    /// A zip or .tar.gz someone uploaded, by its file name.
    Upload { file: String },
    /// A folder on the machine running Vizier, copied.
    Folder { path: String },
    /// A folder on the machine running Vizier, used in place while its author works on it.
    Link { path: String },
}

impl PluginSource {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Git { .. } => "git",
            Self::Archive { .. } => "archive",
            Self::Upload { .. } => "upload",
            Self::Folder { .. } => "folder",
            Self::Link { .. } => "link",
        }
    }

    pub fn secret(&self) -> Option<&str> {
        match self {
            Self::Git { secret, .. } | Self::Archive { secret, .. } => secret.as_deref(),
            _ => None,
        }
    }

    fn subfolder(&self) -> Option<&str> {
        match self {
            Self::Git { subfolder, .. } | Self::Archive { subfolder, .. } => subfolder.as_deref(),
            _ => None,
        }
    }

    /// Refuse what could never be fetched, before anything is.
    pub fn check(&self) -> Result<(), FetchError> {
        if let Self::Git { url, .. } | Self::Archive { url, .. } = self {
            check_url(url, matches!(self, Self::Git { .. }))?;
        }
        if let Self::Git { reference: Some(reference), .. } = self
            && (reference.starts_with('-') || reference.contains(char::is_whitespace) || reference.is_empty())
        {
            return Err(FetchError::Refused(format!("{reference:?} isn't a branch, tag or commit")));
        }
        if let Some(folder) = self.subfolder()
            && crate::agent_file::archive::check_name(folder).is_err()
        {
            return Err(FetchError::Refused(format!("{folder:?} isn't a folder inside the package")));
        }
        if let Self::Folder { path } | Self::Link { path } = self
            && !Path::new(path).is_absolute()
        {
            return Err(FetchError::Refused("give the folder's whole path".into()));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub enum FetchError {
    /// An address with a password in it would be stored and shown.
    CredentialsInUrl,
    Refused(String),
    Unsafe(String),
    Failed(String),
}

impl FetchError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::CredentialsInUrl => "credentials_in_url",
            Self::Refused(_) => "bad_source",
            Self::Unsafe(_) => "unsafe_package",
            Self::Failed(_) => "fetch_failed",
        }
    }
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CredentialsInUrl => {
                write!(f, "take the user name and password out of the address, and choose a global secret to sign in with")
            }
            Self::Refused(what) | Self::Unsafe(what) | Self::Failed(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for FetchError {}

impl From<PackageError> for FetchError {
    fn from(e: PackageError) -> Self {
        match e {
            PackageError::Unsafe(_) => Self::Unsafe(e.to_string()),
            PackageError::Io(_) => Self::Failed(e.to_string()),
        }
    }
}

impl From<std::io::Error> for FetchError {
    fn from(e: std::io::Error) -> Self {
        Self::Failed(e.to_string())
    }
}

fn check_url(url: &str, git: bool) -> Result<(), FetchError> {
    let refused = || FetchError::Refused("give an address that starts with https:// or http://".into());
    // `git@host:path` is how people copy an SSH address. Its user name is no secret.
    if git && !url.contains("://") && url.split_once(':').is_some_and(|(host, _)| host.contains('@')) && !url.starts_with('-') {
        return Ok(());
    }
    let parsed = url::Url::parse(url).map_err(|_| refused())?;
    let allowed: &[&str] = if git { &["https", "http", "ssh"] } else { &["https", "http"] };
    // `file://` works only where the maintainers of this code test it.
    if !allowed.contains(&parsed.scheme()) && !(cfg!(test) && parsed.scheme() == "file") {
        return Err(refused());
    }
    if parsed.password().is_some() || (!parsed.username().is_empty() && parsed.scheme() != "ssh") {
        return Err(FetchError::CredentialsInUrl);
    }
    Ok(())
}

/// What was brought.
#[derive(Debug)]
pub struct Fetched {
    /// The commit, for a Git repository.
    pub commit: Option<String>,
}

/// Bring the package of `source` into `to`, which must not exist yet. `work` is an empty folder
/// for what is only needed meanwhile. `secret` is the value of the secret the source names, and
/// `upload` the file it names.
pub async fn fetch(
    source: &PluginSource,
    secret: Option<&str>,
    upload: Option<PathBuf>,
    work: &Path,
    to: &Path,
) -> Result<Fetched, FetchError> {
    source.check()?;
    let mut commit = None;
    let from = match source {
        PluginSource::Git { url, reference, .. } => {
            let repo = work.join("repo");
            commit = Some(clone(url, reference.as_deref(), secret, &repo).await?);
            repo
        }
        PluginSource::Archive { url, .. } => {
            let archive = work.join("archive");
            download(url, secret, &archive).await?;
            unpacked(archive, work.join("unpacked")).await?
        }
        PluginSource::Upload { .. } => {
            let archive = upload.ok_or_else(|| FetchError::Failed("the uploaded file is gone; upload it again".into()))?;
            unpacked(archive, work.join("unpacked")).await?
        }
        PluginSource::Folder { path } | PluginSource::Link { path } => PathBuf::from(path),
    };
    let from = match source.subfolder() {
        Some(folder) => from.join(folder),
        None => from,
    };
    if !from.is_dir() {
        return Err(FetchError::Refused("that folder isn't there".into()));
    }
    let to = to.to_path_buf();
    blocking(move || package::copy(&from, &to)).await?;
    Ok(Fetched { commit })
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, PackageError> + Send + 'static,
) -> Result<T, FetchError> {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => Ok(done?),
        Err(e) => Err(FetchError::Failed(e.to_string())),
    }
}

async fn unpacked(archive: PathBuf, to: PathBuf) -> Result<PathBuf, FetchError> {
    let into = to.clone();
    blocking(move || package::unpack(&archive, &into)).await?;
    Ok(to)
}

async fn download(url: &str, secret: Option<&str>, to: &Path) -> Result<(), FetchError> {
    let failed = |e: reqwest::Error| FetchError::Failed(format!("the archive can't be downloaded: {}", e.without_url()));
    let client = reqwest::Client::builder().timeout(TIME).build().map_err(failed)?;
    let mut request = client.get(url);
    if let Some(secret) = secret {
        request = request.bearer_auth(secret);
    }
    let response = request.send().await.map_err(failed)?;
    if !response.status().is_success() {
        return Err(FetchError::Failed(format!("the address answered {}", response.status())));
    }
    let mut file = tokio::fs::File::create(to).await?;
    let (mut bytes, mut stream) = (0, response.bytes_stream());
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(failed)?;
        bytes += chunk.len() as u64;
        if bytes > MAX_ARCHIVE_BYTES {
            return Err(FetchError::Unsafe(format!("the archive is larger than {} MB", MAX_ARCHIVE_BYTES >> 20)));
        }
        file.write_all(&chunk).await?;
    }
    Ok(file.flush().await?)
}

/// Fetch `reference`, or the repository's own default, and nothing else, into `repo`. Returns the
/// commit.
async fn clone(url: &str, reference: Option<&str>, secret: Option<&str>, repo: &Path) -> Result<String, FetchError> {
    tokio::fs::create_dir_all(repo).await?;
    git(repo, secret, &["init", "--quiet"]).await?;
    let wanted = reference.unwrap_or("HEAD");
    git(repo, secret, &["fetch", "--quiet", "--depth", "1", "--no-tags", "--", url, wanted]).await?;
    git(repo, secret, &["checkout", "--quiet", "--detach", "FETCH_HEAD"]).await?;
    git(repo, secret, &["rev-parse", "HEAD"]).await
}

/// Reads the password from the environment, so that no command line ever shows it.
const ASK_PASSWORD: &str = "!f() { test \"$1\" = get && printf 'username=x-access-token\\npassword=%s\\n' \"$VIZIER_GIT_PASSWORD\"; }; f";

async fn git(repo: &Path, secret: Option<&str>, args: &[&str]) -> Result<String, FetchError> {
    let mut command = Command::new("git");
    environment::clean(&mut command);
    // Nothing the person who runs Vizier configured applies, a repository's own settings can't
    // run anything, and git never asks at a terminal.
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")
        .args(["-c", "core.hooksPath=/dev/null", "-c", "core.symlinks=false", "-c", "credential.helper="])
        .args(["-c", "protocol.ext.allow=never", "-c", "submodule.recurse=false", "-c", "core.autocrlf=false"]);
    if let Some(secret) = secret {
        command.env("VIZIER_GIT_PASSWORD", secret);
        command.args(["-c", &format!("credential.helper={ASK_PASSWORD}")]);
    }
    command.args(args).current_dir(repo).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    no_window(&mut command);
    tree::isolate(&mut command);
    let child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            FetchError::Failed("git isn't installed on this machine: https://git-scm.com/downloads".into())
        }
        _ => FetchError::Failed(format!("git can't be started: {e}")),
    })?;
    let guard = tree::KillTreeOnDrop::arm(&child);
    let output = tokio::time::timeout(TIME, child.wait_with_output())
        .await
        .map_err(|_| FetchError::Failed("git took too long".into()))??;
    guard.disarm();
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
    let mut said = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if let Some(secret) = secret {
        said = said.replace(secret, crate::integrations::MASK);
    }
    Err(FetchError::Failed(format!("git: {said}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_source(url: &str) -> PluginSource {
        PluginSource::Git { url: url.into(), reference: None, subfolder: None, secret: None }
    }

    #[test]
    fn a_source_is_refused_before_anything_is_fetched() {
        for (url, code) in [
            ("https://ann:token@example.com/p.git", "credentials_in_url"),
            ("https://token@example.com/p.git", "credentials_in_url"),
            ("ext::sh -c evil", "bad_source"),
            ("--upload-pack=evil", "bad_source"),
            ("-oProxyCommand=x@y:z", "bad_source"),
            ("/srv/repo", "bad_source"),
        ] {
            assert_eq!(git_source(url).check().unwrap_err().code(), code, "{url}");
        }
        for url in ["https://example.com/p.git", "git@example.com:a/p.git", "ssh://git@example.com/p.git"] {
            git_source(url).check().unwrap();
        }
        let at = |reference: &str, subfolder: &str| PluginSource::Git {
            url: "https://example.com/p.git".into(),
            reference: Some(reference.into()),
            subfolder: Some(subfolder.into()),
            secret: None,
        };
        at("v1.4.0", "plugins/guard").check().unwrap();
        assert!(at("--exec=evil", "a").check().is_err());
        assert!(at("main", "../../etc").check().is_err());
        assert!(PluginSource::Folder { path: "here".into() }.check().is_err());
    }

    async fn run(dir: &Path, args: &[&str]) {
        let args = [&["-c", "user.name=t", "-c", "user.email=t@example.com"], args].concat();
        git(dir, None, &args).await.unwrap();
    }

    #[tokio::test]
    async fn a_repository_is_brought_at_the_commit_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("origin");
        std::fs::create_dir_all(repo.join("plugins/one")).unwrap();
        std::fs::write(repo.join("plugins/one/a.txt"), "first").unwrap();
        run(&repo, &["init", "--quiet", "-b", "main"]).await;
        run(&repo, &["add", "."]).await;
        run(&repo, &["commit", "--quiet", "-m", "one"]).await;
        run(&repo, &["tag", "v1"]).await;
        std::fs::write(repo.join("plugins/one/a.txt"), "second").unwrap();
        run(&repo, &["commit", "--quiet", "-am", "two"]).await;

        let url = url::Url::from_file_path(&repo).unwrap().to_string();
        let bring = |reference: Option<&'static str>, name: &'static str| {
            let source = PluginSource::Git {
                url: url.clone(),
                reference: reference.map(str::to_string),
                subfolder: Some("plugins/one".into()),
                secret: None,
            };
            let (work, to) = (dir.path().join(format!("{name}-work")), dir.path().join(name));
            async move {
                std::fs::create_dir_all(&work).unwrap();
                let fetched = fetch(&source, None, None, &work, &to).await?;
                Ok::<_, FetchError>((std::fs::read_to_string(to.join("a.txt")).unwrap(), fetched.commit.unwrap()))
            }
        };
        let (tagged, at_tag) = bring(Some("v1"), "tagged").await.unwrap();
        let (newest, at_head) = bring(None, "newest").await.unwrap();
        assert_eq!((tagged.as_str(), newest.as_str()), ("first", "second"));
        assert!(at_tag.len() == 40 && at_tag != at_head);
        let missing = bring(Some("nowhere"), "missing").await.unwrap_err();
        assert_eq!(missing.code(), "fetch_failed");
    }

    #[tokio::test]
    async fn an_uploaded_archive_and_a_folder_are_copied() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a.txt"), "x").unwrap();
        package::pack(&from, &dir.path().join("a.tar.gz")).unwrap();
        let folder = PluginSource::Folder { path: from.to_string_lossy().into_owned() };
        fetch(&folder, None, None, dir.path(), &dir.path().join("one")).await.unwrap();
        let upload = PluginSource::Upload { file: "a.tar.gz".into() };
        fetch(&upload, None, Some(dir.path().join("a.tar.gz")), dir.path(), &dir.path().join("two")).await.unwrap();
        let print = |name: &str| package::fingerprint(&dir.path().join(name)).unwrap();
        assert_eq!(print("one"), print("two"));
    }
}
