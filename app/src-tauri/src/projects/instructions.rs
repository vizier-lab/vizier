//! The project's own instructions for agents: `AGENTS.md`, else `CLAUDE.md`, at its top.

use std::path::Path;

const NAMES: &[&str] = &["AGENTS.md", "CLAUDE.md"];

pub struct Instructions {
    pub file: &'static str,
    pub text: String,
}

pub fn read(folder: &Path) -> Option<Instructions> {
    NAMES.iter().find_map(|file| {
        let bytes = std::fs::read(folder.join(file)).ok()?;
        Some(Instructions { file, text: String::from_utf8_lossy(&bytes).trim().to_string() })
    })
}
