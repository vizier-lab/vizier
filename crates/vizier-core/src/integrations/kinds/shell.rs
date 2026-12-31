//! The built-in `shell` addon (the addons redesign): run commands on this machine, from the home
//! directory of the user running Vizier.
//! Docker shells are not offered here yet; the environment is a plain local shell.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use serde_json::{Value, json};

use crate::{
    agents::{
        shell::VizierShell,
        tools::{VizierToolSet, shell::ShellExec},
    },
    config::shell::LocalShellConfig,
    integrations::kind::{
        AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing,
    },
    schema::{Integration, IntegrationFamily},
};

pub const ID: &str = "shell";
/// The name of the integration created for an agent.
pub const DEFAULT_NAME: &str = "Shell";

pub struct ShellKind;

impl IntegrationKind for ShellKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "Shell".into(),
            description: "Run commands on the machine running Vizier, starting in its home directory".into(),
            icon: "shell".into(),
            fields: vec![KindField::new("env", "Environment", FieldType::Secret)],
        }
    }

    fn required_permission(&self) -> Option<&'static str> {
        Some(crate::access::perm::SHELL)
    }

    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        if let Some(env) = settings.get("env").and_then(|v| v.as_str()) {
            parse_env(env)?;
        }
        Ok(())
    }

    /// The environment is one text of lines, so a line break would start another variable.
    fn check_secret_value(&self, value: &str) -> Result<(), String> {
        match value.contains(['\n', '\r']) {
            true => Err("it has a line break".into()),
            false => Ok(()),
        }
    }

    fn contribute(&self, integration: &Integration, _ctx: &AgentToolContext) -> Contribution {
        let env = integration
            .settings
            .get("env")
            .and_then(|v| v.as_str())
            .and_then(|text| parse_env(text).ok())
            .filter(|env| !env.is_empty());
        let shell = VizierShell::local(LocalShellConfig {
            path: home_dir().to_string_lossy().into_owned(),
            env,
        });
        Contribution {
            native: VizierToolSet::new().tool(ShellExec(Arc::new(shell))),
            mcp: None,
            addon: Some(ID.into()),
            hooks: vec![],
        }
    }
}

/// Where every command starts. A `path` saved by an older version is ignored. Without a known
/// home (a service account with none set), the process's own directory is used.
fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// `KEY=value` lines, as the form shows them. Blank lines and `#` comments are skipped; a line
/// without `=` is an error rather than a silent drop.
fn parse_env(text: &str) -> Result<HashMap<String, String>, String> {
    let mut env = HashMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {} is not KEY=value", index + 1));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("line {} has no name before =", index + 1));
        }
        env.insert(key.to_string(), value.trim().to_string());
    }
    Ok(env)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_needs_no_setup_and_reads_env_lines() {
        assert!(ShellKind.listing().fields.iter().all(|f| !f.required));
        assert!(ShellKind.validate("shell", &json!({})).is_ok());
        assert!(
            ShellKind
                .validate("shell", &json!({ "env": "A=1\nB=2" }))
                .is_ok()
        );
        assert!(
            ShellKind
                .validate("shell", &json!({ "env": "A=1\nnope" }))
                .is_err()
        );
        assert_eq!(
            parse_env("A=1\n# note\n\nB= 2 ").unwrap(),
            HashMap::from([("A".into(), "1".into()), ("B".into(), "2".into())])
        );
    }
}
