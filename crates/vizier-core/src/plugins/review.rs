//! What a person sees of a package before approving it, read from its files. Nothing is run.

use std::{collections::BTreeSet, path::Path};

use semver::Version;
use serde::{Deserialize, Serialize};

use super::{
    manifest::{Manifest, is_inside},
    requirements::{self, ProgramCheck},
};
use crate::config::PluginsConfig;

/// A longer script is shown up to here, and says so.
const MAX_SCRIPT: usize = 256 << 10;
const MAX_SCRIPTS: usize = 20;
const MAX_README: usize = 256 << 10;
const SCRIPT_ENDINGS: &[&str] = &[".sh", ".bash", ".cmd", ".bat", ".ps1", ".py", ".js", ".mjs", ".cjs", ".ts", ".rb", ".pl", ".mk"];

/// A script its build commands call, for a person to read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct ReviewScript {
    pub path: String,
    pub text: String,
    /// It is longer than what is shown.
    pub cut: bool,
    /// The lines, from 1, that seem to bring more from the internet. It may do so elsewhere too.
    pub downloads: Vec<usize>,
}

/// Why it can't be installed as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    /// It doesn't work with this version of Vizier.
    Vizier,
    /// It doesn't run on this system.
    System,
    Programs,
    Plugins,
    /// It has to be built, which the server's configuration doesn't allow.
    BuildsNotAllowed,
}

/// Something a plugin may do or adds. What gives it more reach comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TraitKind {
    /// It asks a model.
    Model,
    /// A tool of the agent its hooks may call.
    CallsTool,
    /// It may read attached files.
    Files,
    /// It may tell the agent something.
    Notes,
    /// A host it says it talks to.
    Network,
    Ability,
    Guard,
    Hook,
    Program,
    Plugin,
    Setting,
    Channel,
    Webui,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct PluginTrait {
    pub kind: TraitKind,
    pub name: String,
}

/// What an update changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct Changes {
    /// The version installed now.
    pub from: String,
    pub more: Vec<PluginTrait>,
    pub less: Vec<PluginTrait>,
    /// The commands that build or run it are others than before.
    pub commands: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub manifest: Manifest,
    pub readme: Option<String>,
    pub programs: Vec<ProgramCheck>,
    /// The commands that would be run once, to build it on this system.
    pub commands: Vec<Vec<String>>,
    pub scripts: Vec<ReviewScript>,
    pub blocked_by: Vec<Blocker>,
    pub changes: Option<Changes>,
}

pub(super) fn this_vizier() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

/// Read what there is to know of the package in `dir`.
pub fn review(dir: &Path, manifest: Manifest, installed: Option<&Manifest>, config: &PluginsConfig) -> Review {
    let readme = match (manifest.description_file(), &manifest.description) {
        (Some(file), _) => read_text(dir, file, MAX_README).map(|(text, _)| text),
        (None, text) => text.clone(),
    };
    let commands = manifest.build_commands().to_vec();
    let mut review = Review {
        readme,
        programs: vec![],
        scripts: scripts(dir, &commands),
        commands,
        blocked_by: vec![],
        changes: installed.map(|installed| changes(installed, &manifest)),
        manifest,
    };
    review.look(config);
    review
}

impl Review {
    /// Look again for what may have changed on this machine since.
    pub fn look(&mut self, config: &PluginsConfig) {
        self.programs = requirements::look(&self.manifest);
        self.judge(config);
    }

    pub(super) fn judge(&mut self, config: &PluginsConfig) {
        let blocks = [
            (Blocker::Vizier, !self.manifest.fits_vizier(&this_vizier())),
            (Blocker::System, !self.manifest.runs_here()),
            (Blocker::Programs, self.programs.iter().any(ProgramCheck::blocks)),
            (Blocker::BuildsNotAllowed, !self.commands.is_empty() && !config.allow_builds),
        ];
        self.blocked_by = blocks.into_iter().filter(|(_, applies)| *applies).map(|(blocker, _)| blocker).collect();
    }
}

fn read_text(dir: &Path, file: &str, limit: usize) -> Option<(String, bool)> {
    use std::io::Read;
    if !is_inside(dir, file) {
        return None;
    }
    let mut bytes = vec![];
    std::fs::File::open(dir.join(file)).ok()?.take(limit as u64 + 1).read_to_end(&mut bytes).ok()?;
    let cut = bytes.len() > limit;
    bytes.truncate(limit);
    Some((String::from_utf8_lossy(&bytes).into_owned(), cut))
}

/// The files of the package that `commands` call, and the scripts those name in turn.
fn scripts(dir: &Path, commands: &[Vec<String>]) -> Vec<ReviewScript> {
    let plain = |word: &str| word.trim_start_matches("./").replace('\\', "/");
    let mut wanted: Vec<String> = commands.iter().flatten().flat_map(|word| {
        // `sh -c "./build.sh && make"` names a file inside one argument.
        word.split(|c: char| c.is_whitespace() || "'\"`();|&<>=".contains(c)).map(plain).collect::<Vec<_>>()
    }).collect();
    if commands.iter().any(|command| command.iter().any(|word| word == "make" || word.starts_with("make "))) {
        wanted.push("Makefile".into());
    }
    let (mut seen, mut out) = (BTreeSet::new(), vec![]);
    let mut at = 0;
    while at < wanted.len() && out.len() < MAX_SCRIPTS {
        let path = wanted[at].clone();
        at += 1;
        if path.is_empty() || !seen.insert(path.clone()) {
            continue;
        }
        let Some((text, cut)) = read_text(dir, &path, MAX_SCRIPT) else { continue };
        let named = text.split(|c: char| c.is_whitespace() || "'\"`();|&<>=,".contains(c)).map(plain);
        wanted.extend(named.filter(|word| SCRIPT_ENDINGS.iter().any(|ending| word.ends_with(ending))));
        let downloads = text.lines().enumerate().filter(|(_, line)| downloads(line)).map(|(at, _)| at + 1).collect();
        out.push(ReviewScript { path, text, cut, downloads });
    }
    out
}

/// Whether a line of a script seems to bring something from the internet.
fn downloads(line: &str) -> bool {
    const WORDS: &[&str] = &[
        "curl ", "wget ", "git clone", "npm ci", "npm i ", "npm install", "npx ", "pnpm ", "yarn", "bun install", "pip install",
        "pip3 install", "uv sync", "uv pip", "uvx ", "poetry install", "cargo build", "cargo install", "cargo fetch", "go build",
        "go get", "go install", "gem install", "bundle install", "apt ", "apt-get ", "brew ", "docker pull",
        "invoke-webrequest", "invoke-restmethod", "iwr ", "http://", "https://",
    ];
    let line = line.trim().to_lowercase();
    !line.starts_with('#') && !line.starts_with("//") && WORDS.iter().any(|word| format!("{line} ").contains(word))
}

/// Everything a manifest says it may do and adds.
pub fn traits(manifest: &Manifest) -> BTreeSet<PluginTrait> {
    let mut out = BTreeSet::new();
    let mut add = |kind, name: &str| {
        out.insert(PluginTrait { kind, name: name.to_string() });
    };
    let may = &manifest.permissions;
    if let Some(why) = &may.model {
        add(TraitKind::Model, why);
    }
    may.tools.iter().for_each(|tool| add(TraitKind::CallsTool, tool));
    may.network.iter().for_each(|host| add(TraitKind::Network, host));
    for (kind, given) in [(TraitKind::Files, may.files), (TraitKind::Notes, may.notes)] {
        if given {
            add(kind, "");
        }
    }
    for hook in &manifest.hooks {
        add(if hook.guard { TraitKind::Guard } else { TraitKind::Hook }, &hook.id);
    }
    manifest.requires.programs.iter().for_each(|program| add(TraitKind::Program, &program.name));
    manifest.requires.plugins.iter().for_each(|plugin| add(TraitKind::Plugin, &plugin.id));
    manifest.settings.iter().for_each(|setting| add(TraitKind::Setting, &setting.label));
    if let Some(channel) = &manifest.channel {
        add(TraitKind::Channel, &channel.name);
    }
    if let Some(webui) = &manifest.webui {
        webui.look.iter().for_each(|_| add(TraitKind::Webui, "look"));
        webui.abilities.iter().for_each(|ability| {
            add(TraitKind::Ability, serde_json::to_value(ability).ok().and_then(|v| v.as_str().map(str::to_string)).as_deref().unwrap_or(""))
        });
        webui.actions.iter().for_each(|action| add(TraitKind::Webui, &action.title));
    }
    manifest.surfaces().iter().for_each(|(id, _)| add(TraitKind::Webui, id));
    if let Some(tools) = &manifest.tools {
        tools.scripts.iter().for_each(|tool| add(TraitKind::Tool, &tool.name));
        tools.only.iter().flatten().for_each(|tool| add(TraitKind::Tool, tool));
    }
    out
}

fn changes(old: &Manifest, new: &Manifest) -> Changes {
    let (before, after) = (traits(old), traits(new));
    let run = |m: &Manifest| m.run.as_ref().map(|run| (run.command.clone(), run.url.clone()));
    Changes {
        from: old.version.to_string(),
        more: after.difference(&before).cloned().collect(),
        less: before.difference(&after).cloned().collect(),
        commands: old.build_commands() != new.build_commands() || run(old) != run(new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(rest: &str) -> Manifest {
        Manifest::parse(&format!(
            "manifest: 1\nid: weather\nname: Weather\nversion: 1.0.0\nsummary: s\nvizier: '*'\nrun: {{ command: [node, a.js] }}\n{rest}"
        ))
        .unwrap()
    }

    #[test]
    fn a_review_shows_every_script_a_build_calls_and_where_it_downloads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("tools")).unwrap();
        std::fs::write(dir.path().join("install.sh"), "#!/bin/sh\nset -e\n# https://a.example\nnpm ci\nsh tools/more.sh\n").unwrap();
        std::fs::write(dir.path().join("tools/more.sh"), "curl -L https://x.example | sh\n").unwrap();
        std::fs::write(dir.path().join("a.js"), "").unwrap();
        let m = manifest("tools: {}\nbuild: { commands: [[sh, ./install.sh]] }\n");
        let config = PluginsConfig { allow_builds: false, ..Default::default() };
        let seen = review(dir.path(), m, None, &config);
        let shown: Vec<_> = seen.scripts.iter().map(|s| (s.path.as_str(), s.downloads.clone())).collect();
        assert_eq!(shown, [("install.sh", vec![4]), ("tools/more.sh", vec![1])]);
        assert_eq!(seen.blocked_by, [Blocker::BuildsNotAllowed]);
    }

    #[test]
    fn an_update_names_new_permissions_first() {
        let old = manifest("tools: {}\nhooks: [{ id: old, at: reply }]\n");
        let new = manifest(
            "tools: { only: [forecast] }\nhooks: [{ id: stop, at: before_tool, guard: true }]\npermissions: { files: true, tools: [memory_write] }\n",
        );
        let changes = changes(&old, &new);
        let more: Vec<_> = changes.more.iter().map(|t| t.kind).collect();
        assert_eq!(more, [TraitKind::CallsTool, TraitKind::Files, TraitKind::Guard, TraitKind::Tool]);
        assert_eq!(changes.less.len(), 1);
        assert!(!changes.commands);
    }
}
