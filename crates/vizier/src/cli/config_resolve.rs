//! Where the server's config and workspace come from. The
//! engine takes a config with an explicit workspace; deciding which file and which directory
//! is the binary's job.

use std::{
    env::current_dir,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use vizier_core::config::VizierConfig;

/// Looked for in the working directory.
const DEFAULT_CONFIG_PATH: &str = ".vizier.yaml";

/// The config, from the first of: `path` (`-c`), `$VIZIER_CONFIG`, `./.vizier.yaml`. With
/// none, the built-in defaults (`${ENV}` expanded) on `$VIZIER_DATA_DIR`, else `$HOME/.vizier`,
/// created if missing.
pub fn resolve(path: Option<PathBuf>) -> Result<VizierConfig> {
    let resolved_path: Option<PathBuf> = match path {
        Some(p) => Some(p),
        None => std::env::var("VIZIER_CONFIG")
            .ok()
            .map(PathBuf::from)
            .or_else(default_config_candidate),
    };

    match resolved_path {
        Some(p) => VizierConfig::from_path(&p),
        None => {
            tracing::info!("no config file found, using built-in defaults");
            let workspace = resolve_default_workspace()?;
            let mut config = VizierConfig::default();
            let given = std::env::var("VIZIER_JWT_SECRET").ok();
            if let Some(secret) = kept_jwt_secret(given.as_deref(), Path::new(&workspace))
                && let Some(http) = config.channels.http.as_mut()
            {
                http.jwt_secret = secret;
            }
            let mut config = config.expand_env()?;
            config.workspace = workspace;
            Ok(config)
        }
    }
}

/// The secret `docker-entrypoint.sh` generated for this workspace, when none is `given`. A command
/// run with `docker exec` does not go through the entrypoint, so it has to find the secret itself.
fn kept_jwt_secret(given: Option<&str>, workspace: &Path) -> Option<String> {
    if given.is_some_and(|secret| !secret.is_empty()) {
        return None;
    }
    let kept = fs::read_to_string(workspace.join(".runtime").join("jwt.key")).ok()?;
    let kept = kept.trim();
    (!kept.is_empty()).then(|| kept.to_string())
}

fn default_config_candidate() -> Option<PathBuf> {
    let candidate = current_dir().ok()?.join(DEFAULT_CONFIG_PATH);
    if candidate.exists() {
        Some(candidate)
    } else {
        None
    }
}

fn resolve_default_workspace() -> Result<String> {
    let data_dir = std::env::var("VIZIER_DATA_DIR")
        .ok()
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".vizier")))
        .context("could not determine workspace: VIZIER_DATA_DIR unset and $HOME unknown")?;
    fs::create_dir_all(&data_dir)
        .with_context(|| format!("failed to create workspace at {}", data_dir.display()))?;
    Ok(data_dir.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kept_secret_is_used_only_when_none_is_given() {
        let workspace = std::env::temp_dir().join(format!("vizier-kept-secret-{}", std::process::id()));
        fs::create_dir_all(&workspace).unwrap();
        assert_eq!(kept_jwt_secret(None, &workspace), None);

        fs::create_dir(workspace.join(".runtime")).unwrap();
        fs::write(workspace.join(".runtime/jwt.key"), "kept\n").unwrap();
        assert_eq!(kept_jwt_secret(None, &workspace).as_deref(), Some("kept"));
        assert_eq!(kept_jwt_secret(Some(""), &workspace).as_deref(), Some("kept"));
        assert_eq!(kept_jwt_secret(Some("mine"), &workspace), None);

        fs::remove_dir_all(&workspace).unwrap();
    }
}
