//! The programs a plugin needs on the machine that runs Vizier. Whether one is there is told by
//! looking for its file; its version only by running it, which waits for the approval.

use std::{path::PathBuf, process::Stdio, time::Duration};

use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

use super::manifest::{Manifest, Program, UsedFor};
use crate::process::{environment, no_window, tree};

const TIME: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProgramState {
    Found,
    /// It is there; whether its version fits is not checked yet.
    Unchecked,
    Missing,
    WrongVersion,
}

/// One program a plugin needs, as this machine has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ProgramCheck {
    pub name: String,
    /// The command looked for.
    pub command: String,
    pub state: ProgramState,
    /// The version found, once checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wanted: Option<String>,
    pub optional: bool,
    /// Needed to build it.
    pub build: bool,
    /// Needed whenever it runs.
    pub run: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// How its author says to install it on this system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
}

impl ProgramCheck {
    /// Whether the plugin can't do without it as it is.
    pub fn blocks(&self) -> bool {
        !self.optional && matches!(self.state, ProgramState::Missing | ProgramState::WrongVersion)
    }
}

/// The file `program` would start, looked for as the system does.
pub(super) fn find(program: &str) -> Option<PathBuf> {
    let extensions: Vec<String> = match cfg!(windows) {
        true => std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into()).split(';').map(str::to_lowercase).collect(),
        false => vec![],
    };
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|dir| dir.is_absolute()).find_map(|dir| {
        let plain = std::iter::once(dir.join(program)).filter(|_| !cfg!(windows) || program.contains('.'));
        let named = extensions.iter().map(|ext| dir.join(format!("{program}{ext}")));
        plain.chain(named).find(|path| can_run(path))
    })
}

#[cfg(unix)]
fn can_run(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|facts| facts.is_file() && facts.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn can_run(path: &std::path::Path) -> bool {
    path.is_file()
}

fn looked_at(program: &Program, state: ProgramState, version: Option<Version>) -> ProgramCheck {
    ProgramCheck {
        name: program.name.clone(),
        command: program.check[0].clone(),
        state,
        version: version.map(|v| v.to_string()),
        wanted: program.version.as_ref().map(ToString::to_string),
        optional: program.optional,
        build: program.used_for.contains(&UsedFor::Build),
        run: program.used_for.contains(&UsedFor::Run),
        why: program.why.clone(),
        help: program.help.clone(),
        install: program.install.get(std::env::consts::OS).cloned(),
    }
}

/// Which programs are there. Runs nothing, so it is safe for a package nobody approved.
pub fn look(manifest: &Manifest) -> Vec<ProgramCheck> {
    let state = |program: &Program| match (find(&program.check[0]), &program.version) {
        (None, _) => ProgramState::Missing,
        (Some(_), Some(_)) => ProgramState::Unchecked,
        (Some(_), None) => ProgramState::Found,
    };
    manifest.requires.programs.iter().map(|program| looked_at(program, state(program), None)).collect()
}

/// [`look`], asking each program for its version. Only for an approved package: what is asked is
/// a command its author wrote.
pub async fn check(manifest: &Manifest) -> Vec<ProgramCheck> {
    futures::future::join_all(manifest.requires.programs.iter().map(|program| async move {
        if find(&program.check[0]).is_none() {
            return looked_at(program, ProgramState::Missing, None);
        }
        let Some(wanted) = &program.version else { return looked_at(program, ProgramState::Found, None) };
        let version = version_of(&program.check).await;
        let fits = version.as_ref().is_some_and(|v| wanted.matches(&Version::new(v.major, v.minor, v.patch)));
        looked_at(program, if fits { ProgramState::Found } else { ProgramState::WrongVersion }, version)
    }))
    .await
}

async fn version_of(command: &[String]) -> Option<Version> {
    let mut run = Command::new(find(&command[0])?);
    environment::clean(&mut run);
    run.args(&command[1..]).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    run.kill_on_drop(true);
    no_window(&mut run);
    tree::isolate(&mut run);
    let child = run.spawn().ok()?;
    let _guard = tree::KillTreeOnDrop::arm(&child);
    let output = tokio::time::timeout(TIME, child.wait_with_output()).await.ok()?.ok()?;
    [output.stdout, output.stderr].iter().find_map(|text| version_in(&String::from_utf8_lossy(text)))
}

/// The first thing in `text` that looks like a version: `v20.11.0`, `Python 3.12`, `git 2.39.3 (…)`.
fn version_in(text: &str) -> Option<Version> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter(|word| word.contains('.')).find_map(|word| {
        let mut parts = word.trim_matches('.').split('.').map(|n| n.parse::<u64>().ok());
        let (major, minor) = (parts.next()??, parts.next()??);
        Some(Version::new(major, minor, parts.next().flatten().unwrap_or(0)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_found_as_programs_print_them() {
        for (text, wanted) in [
            ("v20.11.0\n", (20, 11, 0)),
            ("Python 3.12\n", (3, 12, 0)),
            ("git version 2.39.3 (Apple Git-146)", (2, 39, 3)),
            ("go version go1.22.1 darwin/arm64", (1, 22, 1)),
            ("openjdk 21.0.2.1 2024-01-16", (21, 0, 2)),
        ] {
            assert_eq!(version_in(text), Some(Version::new(wanted.0, wanted.1, wanted.2)), "{text}");
        }
        assert_eq!(version_in("no version here."), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn looking_runs_nothing_and_checking_reads_versions() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("ran");
        let manifest = Manifest::parse(&format!(
            "manifest: 1\nid: weather\nname: Weather\nversion: 1.0.0\nsummary: s\nvizier: '*'\nrun: {{ command: [sh] }}\ntools: {{}}\n\
             requires:\n  programs:\n\
             \x20   - {{ name: Shell, check: [sh, -c, 'touch {0}; echo 3.2.1'], version: '>=3' }}\n\
             \x20   - {{ name: Newer, check: [sh, -c, 'echo 3.2.1'], version: '>=4' }}\n\
             \x20   - {{ name: Nothing, check: [no-such-program-here], optional: true }}\n",
            mark.display()
        ))
        .unwrap();
        let states = |checks: Vec<ProgramCheck>| checks.iter().map(|c| c.state).collect::<Vec<_>>();
        use ProgramState::*;
        assert_eq!(states(look(&manifest)), [Unchecked, Unchecked, Missing]);
        assert!(!mark.exists(), "looking ran something");
        let checked = check(&manifest).await;
        assert_eq!(checked.iter().map(ProgramCheck::blocks).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(states(checked), [Found, WrongVersion, Missing]);
        assert!(mark.exists());
    }
}
