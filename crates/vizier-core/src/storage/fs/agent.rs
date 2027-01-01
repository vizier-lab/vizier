use anyhow::Result;

use crate::{
    schema::{AgentConfig, RevisionOrigin},
    storage::{agent::AgentStorage, fs::FileSystemStorage},
    utils::build_path,
};

const AGENTS_PATH: &str = "agents";

#[async_trait::async_trait]
impl AgentStorage for FileSystemStorage {
    async fn list_agents(&self) -> Result<Vec<(String, AgentConfig)>> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH]);

        if !dir.exists() {
            return Ok(vec![]);
        }

        let mut agents = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json") {
                let raw = std::fs::read_to_string(&path)?;
                if let Ok(config) = serde_json::from_str::<AgentConfig>(&raw) {
                    let agent_id = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_string();
                    agents.push((agent_id, config));
                }
            }
        }

        Ok(agents)
    }

    async fn agents_in_common(
        &self,
        a: &crate::storage::agent::AgentViewer,
        b: &crate::storage::agent::AgentViewer,
    ) -> Result<Vec<(String, String)>> {
        let theirs = self.agents_visible_to(&b.user_id, b.all).await?;
        Ok(self
            .agents_visible_to(&a.user_id, a.all)
            .await?
            .into_iter()
            .filter(|(id, _)| theirs.iter().any(|(other, _)| other == id))
            .map(|(id, config)| (id, config.name))
            .collect())
    }

    async fn get_agent(&self, agent_id: &str) -> Result<Option<AgentConfig>> {
        let path = build_path(&self.workspace, &[AGENTS_PATH, &format!("{}.json", agent_id)]);

        if !path.exists() {
            return Ok(None);
        }

        let raw = std::fs::read_to_string(&path)?;
        let config = serde_json::from_str::<AgentConfig>(&raw)?;
        Ok(Some(config))
    }

    async fn create_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH]);
        let _ = std::fs::create_dir_all(&dir)?;

        let path = dir.join(format!("{}.json", agent_id));

        if path.exists() {
            return Err(anyhow::anyhow!("Agent '{}' already exists", agent_id));
        }

        std::fs::write(path, serde_json::to_string_pretty(config)?)?;
        Ok(())
    }

    async fn update_agent(&self, agent_id: &str, config: &AgentConfig) -> Result<()> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH]);
        let path = dir.join(format!("{}.json", agent_id));

        if !path.exists() {
            return Err(anyhow::anyhow!("Agent '{}' not found", agent_id));
        }

        std::fs::write(path, serde_json::to_string_pretty(config)?)?;
        Ok(())
    }

    // The file store is read only by the migration to SQL, which imports nothing.
    async fn purge_agent(&self, _agent_id: &str) -> Result<()> {
        Ok(())
    }

    async fn delete_agent(&self, agent_id: &str) -> Result<()> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH]);
        let path = dir.join(format!("{}.json", agent_id));

        if !path.exists() {
            return Err(anyhow::anyhow!("Agent '{}' not found", agent_id));
        }

        std::fs::remove_file(path)?;
        Ok(())
    }

    async fn get_agent_core(&self, agent_id: &str) -> Result<Option<String>> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH, agent_id]);
        let path = dir.join("CORE.md");
        if !path.exists() {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(&path)?))
    }

    async fn set_agent_core(
        &self,
        agent_id: &str,
        core: &str,
        _origin: &RevisionOrigin,
    ) -> Result<()> {
        let dir = build_path(&self.workspace, &[AGENTS_PATH, agent_id]);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("CORE.md"), core)?;
        Ok(())
    }
}
