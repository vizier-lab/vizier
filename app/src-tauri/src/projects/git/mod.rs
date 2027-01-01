//! Git, through the program on this computer. Without it, or outside a repository, a project
//! still works: it only has no branch and no changes. Blocks.

pub mod status;
pub mod worktree;

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::Serialize;

use self::status::{Changed, Status};
use super::{path::is_secret, refuse, sha256, walk::is_binary};

const TIMEOUT: Duration = Duration::from_secs(20);
/// Making a worktree writes a whole checkout.
const CHECKOUT_TIMEOUT: Duration = Duration::from_secs(300);
pub const MAX_DIFF_BYTES: usize = 512 * 1024;
/// What a repository with no commit yet is compared with.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

pub struct Git<'a> {
    pub dir: &'a Path,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub subject: String,
}

/// Git's own words for a refusal, without its prefix.
fn said(stderr: &str) -> String {
    let text = stderr.trim();
    text.strip_prefix("fatal: ").or_else(|| text.strip_prefix("error: ")).unwrap_or(text).to_string()
}

impl<'a> Git<'a> {
    pub fn new(dir: &'a Path) -> Self {
        Self { dir }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.dir);
        // A repository's own config can name programs for git to run while it only looks.
        command.args(["-c", "core.quotepath=off", "-c", "color.ui=false", "-c", "core.fsmonitor=false"]);
        command.args(args).env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C").env("GIT_OPTIONAL_LOCKS", "0");
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            command.env_remove(name);
        }
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::projects::sys::no_window(&mut command);
        command
    }

    fn finish(mut command: Command, limit: Duration) -> Result<String> {
        let mut child = command.spawn().map_err(|_| refuse("git_unavailable", "Git is not installed on this computer."))?;
        let mut stdout = child.stdout.take().context("git has no output")?;
        let mut stderr = child.stderr.take().context("git has no output")?;
        // Both are read while it runs: a full pipe would hold git up for good.
        let out = std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        });
        let err = std::thread::spawn(move || {
            let mut bytes = vec![];
            let _ = stderr.read_to_end(&mut bytes);
            bytes
        });
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if started.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                return Err(refuse("git_failed", "Git took too long to answer."));
            }
            std::thread::sleep(Duration::from_millis(3));
        };
        let out = out.join().unwrap_or_default();
        let err = err.join().unwrap_or_default();
        if !status.success() {
            return Err(refuse("git_failed", said(&String::from_utf8_lossy(&err))));
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    pub fn run(&self, args: &[&str]) -> Result<String> {
        Self::finish(self.command(args), TIMEOUT)
    }

    fn checkout(&self, args: &[&str]) -> Result<String> {
        let mut command = self.command(args);
        command.env("GIT_OPTIONAL_LOCKS", "1");
        Self::finish(command, CHECKOUT_TIMEOUT)
    }

    /// Where the folder is inside its repository, ending in `/`; empty at its top. None outside one.
    pub fn prefix(&self) -> Option<String> {
        self.run(&["rev-parse", "--show-prefix"]).ok().map(|out| out.trim_end_matches('\n').to_string())
    }

    /// The branch, the commit and what differs from it, in this folder. None outside a repository.
    pub fn status(&self) -> Option<Status> {
        let prefix = self.prefix()?;
        let out = self.run(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all", "--no-renames", "--", "."]).ok()?;
        Some(status::parse(&out, &prefix))
    }

    /// The branch checked out in this folder.
    pub fn current(&self) -> Option<String> {
        self.run(&["symbolic-ref", "--short", "-q", "HEAD"]).ok().map(|out| out.trim().to_string()).filter(|b| !b.is_empty())
    }

    fn base(&self) -> &'static str {
        if self.run(&["rev-parse", "--verify", "-q", "HEAD"]).is_ok() { "HEAD" } else { EMPTY_TREE }
    }

    pub fn changed(&self, status: &Status) -> Vec<Changed> {
        if status.files.is_empty() {
            return vec![];
        }
        let counts = self.run(&["diff", "--no-ext-diff", "--no-textconv", "--numstat", "-z", "--no-renames", "--relative", self.base(), "--", "."]).unwrap_or_default();
        status::counted(status, &counts, self.dir)
    }

    /// One file against the last commit: the hunks alone, without git's header.
    pub fn file_diff(&self, rel: &str, around: u8) -> Result<String> {
        let tracked = self.run(&["ls-files", "--error-unmatch", "--", rel]).is_ok();
        let unified = format!("-U{around}");
        // Named even when it is gone from the index: it may have been deleted there.
        let diff = self.run(&["diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--relative", &unified, self.base(), "--", rel])?;
        if !diff.is_empty() || tracked {
            return Ok(diff.find("\n@@").map(|at| cut(&diff[at + 1..])).unwrap_or_default());
        }
        let Ok(bytes) = std::fs::read(self.dir.join(rel)) else { return Ok(String::new()) };
        if bytes.is_empty() || is_binary(&bytes) {
            return Ok(String::new());
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let mut out = format!("@@ -0,0 +1,{} @@\n", lines.len());
        for line in lines {
            out.push('+');
            out.push_str(line);
            out.push('\n');
        }
        Ok(cut(&out))
    }

    /// Everything that differs, without files that may hold credentials.
    pub fn diff(&self, rel: Option<&str>) -> Result<(String, Vec<String>)> {
        let status = self.status().ok_or_else(|| refuse("no_git", "The project is not a git repository."))?;
        let (mut out, mut left_out) = (String::new(), vec![]);
        for file in status.files.iter().filter(|f| rel.is_none_or(|rel| rel.is_empty() || f.path == rel || f.path.starts_with(&format!("{rel}/")))) {
            if is_secret(file.path.rsplit('/').next().unwrap_or_default()) {
                left_out.push(file.path.clone());
                continue;
            }
            let diff = self.file_diff(&file.path, 3)?;
            out.push_str(&format!("--- {}\n{diff}\n", file.path));
            if out.len() > MAX_DIFF_BYTES {
                break;
            }
        }
        Ok((cut(&out), left_out))
    }

    pub fn log(&self, count: usize, rel: Option<&str>) -> Result<Vec<Commit>> {
        let count = format!("-n{}", count.clamp(1, 50));
        let out = self.run(&["log", &count, "--format=%h%x1f%an%x1f%aI%x1f%s", "--", rel.filter(|r| !r.is_empty()).unwrap_or(".")])?;
        Ok(out
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(4, '\u{1f}').map(str::to_string);
                Some(Commit { hash: parts.next()?, author: parts.next()?, date: parts.next()?, subject: parts.next()? })
            })
            .collect())
    }

    pub fn branches(&self) -> Result<Vec<String>> {
        Ok(self.run(&["for-each-ref", "refs/heads", "--sort=-committerdate", "--format=%(refname:short)"])?.lines().map(str::to_string).collect())
    }

    fn checked_name(&self, name: &str) -> Result<()> {
        if name.starts_with('-') || self.run(&["check-ref-format", "--branch", name]).is_err() {
            return Err(refuse("bad_branch", format!("“{name}” can’t be a branch’s name.")));
        }
        Ok(())
    }

    /// Switches this folder. Git refuses, and nothing changes, where that would lose something.
    pub fn switch(&self, name: &str, create: bool) -> Result<()> {
        self.checked_name(name)?;
        let done = if create { self.checkout(&["switch", "-c", name]) } else { self.checkout(&["switch", "--no-guess", name]) };
        done.map(drop).map_err(|e| {
            let text = e.to_string();
            match text.contains("would be overwritten") {
                true => refuse("local_changes", "Changes that are not committed would be lost. Commit them first, or work in a folder of its own."),
                false => e,
            }
        })
    }

    /// What every tracked file holds, but the ones under `apart`, as one hash. Written beside the
    /// repository, not into it.
    pub fn tracked_digest(&self, apart: &str) -> Result<String> {
        let index = self.run(&["rev-parse", "--path-format=absolute", "--git-path", "index"])?;
        let objects = self.run(&["rev-parse", "--path-format=absolute", "--git-path", "objects"])?;
        let scratch = Scratch::new()?;
        let own = scratch.0.join("index");
        if std::fs::copy(index.trim(), &own).is_err() {
            return Ok(sha256(b""));
        }
        let store = scratch.0.join("objects");
        std::fs::create_dir_all(&store)?;
        let with = |args: &[&str]| {
            let mut command = self.command(args);
            command.env("GIT_INDEX_FILE", &own).env("GIT_OBJECT_DIRECTORY", &store).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.trim());
            Self::finish(command, TIMEOUT)
        };
        with(&["add", "-u", "--", "."])?;
        with(&["rm", "-r", "-q", "-f", "--cached", "--ignore-unmatch", "--", apart])?;
        Ok(with(&["write-tree"])?.trim().to_string())
    }
}

/// A folder of our own that goes with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(super::new_id("vizier-git-"));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cut(text: &str) -> String {
    let text = text.trim_end_matches('\n');
    if text.len() <= MAX_DIFF_BYTES {
        return text.to_string();
    }
    let end = text[..text.floor_char_boundary(MAX_DIFF_BYTES)].rfind('\n').unwrap_or(0);
    text[..end].to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A repository with one commit of `notes.txt`.
    pub fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "one\ntwo\n").unwrap();
        // Git for Windows checks files out with CRLF unless told not to.
        let config = [["user.email", "t@example.com"], ["user.name", "T"], ["commit.gpgsign", "false"], ["core.autocrlf", "false"]];
        Git::new(dir.path()).run(&["init", "-q", "-b", "main"]).unwrap();
        for [key, value] in config {
            let args = ["config", key, value];
            Git::new(dir.path()).run(&args).unwrap();
        }
        commit(dir.path());
        dir
    }

    pub fn commit(dir: &Path) {
        Git::new(dir).run(&["add", "-A"]).unwrap();
        Git::new(dir).run(&["commit", "-qm", "x"]).unwrap();
    }

    #[test]
    fn what_changed() {
        let dir = repo();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/gone.rs"), "a\nb\n").unwrap();
        commit(dir.path());
        let git = Git::new(dir.path());
        std::fs::write(dir.path().join("notes.txt"), "ONE\ntwo\nthree\n").unwrap();
        std::fs::write(dir.path().join("a b ü.txt"), "x\ny").unwrap();
        std::fs::remove_file(dir.path().join("src/gone.rs")).unwrap();
        let status = git.status().unwrap();
        assert_eq!(status.branch.as_deref(), Some("main"));
        let changed: Vec<_> = git.changed(&status).into_iter().map(|c| (c.path, c.kind, c.added, c.removed)).collect();
        assert_eq!(changed, [("a b ü.txt".into(), "add", 2, 0), ("notes.txt".into(), "mod", 2, 1), ("src/gone.rs".into(), "del", 0, 2)]);
        assert_eq!(git.file_diff("notes.txt", 0).unwrap(), "@@ -1 +1 @@\n-one\n+ONE\n@@ -2,0 +3 @@ two\n+three");
        assert_eq!(git.file_diff("a b ü.txt", 3).unwrap(), "@@ -0,0 +1,2 @@\n+x\n+y");
        assert!(git.file_diff("src/gone.rs", 3).unwrap().contains("-a\n-b"));

        // In a folder of the repository, its own paths and nobody else's.
        let inner = dir.path().join("src");
        let git = Git::new(&inner);
        let status = git.status().unwrap();
        assert_eq!(git.changed(&status).into_iter().map(|c| (c.path, c.removed)).collect::<Vec<_>>(), [("gone.rs".to_string(), 2)]);
    }

    #[test]
    fn before_the_first_commit_and_outside_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Git::new(dir.path()).status().is_none());
        Git::new(dir.path()).run(&["init", "-q", "-b", "main"]).unwrap();
        std::fs::write(dir.path().join("a"), "x\n").unwrap();
        let git = Git::new(dir.path());
        let status = git.status().unwrap();
        assert_eq!((status.branch.as_deref(), git.changed(&status)[0].added), (Some("main"), 1));
    }

    #[test]
    fn a_diff_leaves_credentials_out() {
        let dir = repo();
        std::fs::write(dir.path().join(".env"), "TOKEN=hunter2hunter2").unwrap();
        std::fs::write(dir.path().join("b"), "x").unwrap();
        let (text, left_out) = Git::new(dir.path()).diff(None).unwrap();
        assert!(text.contains("+x") && !text.contains("hunter2"));
        assert_eq!(left_out, [".env"]);
    }

    #[test]
    fn switching_never_loses_a_change() {
        let dir = repo();
        let git = Git::new(dir.path());
        git.switch("other", true).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "committed there\n").unwrap();
        commit(dir.path());
        git.switch("main", false).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "not committed\n").unwrap();
        let refused = git.switch("other", false).unwrap_err();
        assert_eq!(refused.downcast_ref::<crate::projects::Refused>().unwrap().status, "local_changes");
        assert_eq!(git.status().unwrap().branch.as_deref(), Some("main"));
        assert!(git.switch("--orphan", true).is_err() && git.switch("a b", true).is_err());
    }

    #[test]
    fn the_digest_follows_what_files_hold_and_writes_nothing() {
        let dir = repo();
        let git = Git::new(dir.path());
        let objects = || git.run(&["count-objects"]).unwrap();
        let (first, before) = (git.tracked_digest("specs").unwrap(), objects());
        std::fs::write(dir.path().join("notes.txt"), "changed\n").unwrap();
        let second = git.tracked_digest("specs").unwrap();
        assert_ne!(first, second);
        assert_eq!(objects(), before);
        assert!(!git.run(&["diff", "--cached", "--name-only"]).unwrap().contains("notes"));
        commit(dir.path());
        assert_eq!(git.tracked_digest("specs").unwrap(), second, "committing changes no file");
    }
}
