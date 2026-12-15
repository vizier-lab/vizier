//! The durable "needs a person" mark on an integration: one helper writes it, notifies once per
//! distinct reason, and clears it.

use anyhow::Result;

use crate::{
    dependencies::VizierDependencies,
    schema::AttentionReason,
    storage::{integration::IntegrationStorage, oauth::OAuthStorage},
};

/// Mark the integration as needing attention. Records one notification when the reason differs
/// from the stored one, and drops its cached access token.
pub async fn set(
    deps: &VizierDependencies,
    integration_id: &str,
    reason: AttentionReason,
) -> Result<()> {
    let Some(integration) = deps.storage.get_integration(integration_id).await? else {
        return Ok(());
    };
    let previous = deps
        .storage
        .set_integration_attention(integration_id, Some(reason.as_str()))
        .await?;
    deps.token_cache.drop(integration_id);
    if previous.as_deref() != Some(reason.as_str()) {
        deps.notifications
            .integration_attention(
                &integration.id,
                &integration.name,
                integration.family,
                reason,
                &integration.agents,
                crate::time::now(),
            )
            .await;
    }
    Ok(())
}

/// Clear the mark; the next successful connection or call leaves no attention behind.
pub async fn clear(deps: &VizierDependencies, integration_id: &str) -> Result<()> {
    deps.storage.set_integration_attention(integration_id, None).await?;
    deps.token_cache.drop(integration_id);
    Ok(())
}

/// A connection that was replaced by a callback also drops any dead pending flow.
pub async fn purge_pending(deps: &VizierDependencies, before_ms: i64) -> Result<usize> {
    deps.storage.purge_before(before_ms).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        config::VizierConfig,
        schema::{EventAction, EventDraft, Integration, IntegrationFamily, Requester},
        storage::agent::AgentStorage,
    };

    async fn deps() -> (VizierDependencies, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        };
        (VizierDependencies::new(config).await.unwrap(), dir)
    }

    async fn integration(deps: &VizierDependencies) -> String {
        deps.storage
            .create_agent("a", &crate::tests_support::agent_config("a"))
            .await
            .unwrap();
        let id = "i1".to_string();
        let integration = Integration {
            id: id.clone(),
            kind: "mcp".into(),
            family: IntegrationFamily::Mcp,
            name: "Test".into(),
            settings: json!({"transport": "http", "uri": "http://x"}),
            enabled: true,
            attention: None,
            creator: None,
            agents: vec![],
            created_at: crate::time::now(),
            updated_at: crate::time::now(),
        };
        deps.storage
            .save_integration(
                &integration,
                Some("a"),
                &[EventDraft::new(Requester::User("p".into()), EventAction::Created)],
            )
            .await
            .unwrap();
        id
    }

    async fn notifications(deps: &VizierDependencies) -> usize {
        let conn = deps.sql.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM notification", [], |row| row.get::<_, i64>(0))
            .unwrap() as usize
    }

    #[tokio::test]
    async fn one_notification_per_distinct_reason_and_none_on_clear() {
        let (deps, _dir) = deps().await;
        let id = integration(&deps).await;
        let before = notifications(&deps).await;
        set(&deps, &id, AttentionReason::InvalidGrant).await.unwrap();
        let one = notifications(&deps).await;
        assert_eq!(one, before + 1);
        set(&deps, &id, AttentionReason::InvalidGrant).await.unwrap();
        assert_eq!(notifications(&deps).await, one, "same reason twice notifies once");
        set(&deps, &id, AttentionReason::ConsentRequired).await.unwrap();
        assert_eq!(notifications(&deps).await, one + 1, "a different reason notifies again");
        clear(&deps, &id).await.unwrap();
        assert_eq!(notifications(&deps).await, one + 1, "clearing notifies nobody");
        assert!(deps.storage.get_integration(&id).await.unwrap().unwrap().attention.is_none());
    }

    #[tokio::test]
    async fn the_mark_survives_a_reload() {
        let (deps, _dir) = deps().await;
        let id = integration(&deps).await;
        set(&deps, &id, AttentionReason::InvalidGrant).await.unwrap();
        let reloaded = deps.storage.get_integration(&id).await.unwrap().unwrap();
        assert_eq!(reloaded.attention.as_deref(), Some("invalid_grant"));
        assert!(AttentionReason::parse("invalid_grant").is_some());
    }
}
