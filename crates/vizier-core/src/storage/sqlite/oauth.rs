//! `OAuthStorage` over the shared SQL layer.

use anyhow::Result;

use crate::{
    encryption::fields::{open, seal},
    schema::oauth::OAuthPending,
    storage::{
        oauth::OAuthStorage,
        sql::{Connection, Row, params},
        sqlite::SqlStorage,
    },
};

const COLUMNS: &str = "state_hash, integration_id, agent_id, person, redirect_uri, \
     code_verifier, created_at, expires_at, used_at";

fn row_to_pending(row: &Row) -> crate::storage::sql::Result<OAuthPending> {
    Ok(OAuthPending {
        state_hash: row.get(0)?,
        integration_id: row.get(1)?,
        agent_id: row.get(2)?,
        person: row.get(3)?,
        redirect_uri: row.get(4)?,
        code_verifier: row.get(5)?,
        created_at: row.get(6)?,
        expires_at: row.get(7)?,
        used_at: row.get(8)?,
    })
}

fn open_pending(conn: &Connection, cipher: &crate::encryption::SecretCipher, mut pending: OAuthPending) -> Result<OAuthPending> {
    let _ = conn;
    pending.code_verifier = open(
        cipher,
        "oauth_pending",
        &pending.state_hash,
        "code_verifier",
        &pending.code_verifier,
    )?;
    Ok(pending)
}

#[async_trait::async_trait]
impl OAuthStorage for SqlStorage {
    async fn insert(&self, pending: &OAuthPending) -> Result<()> {
        let sealed = seal(
            &self.cipher,
            "oauth_pending",
            &pending.state_hash,
            "code_verifier",
            &pending.code_verifier,
        )?;
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        // At most one live row per integration: a new start replaces the old one.
        tx.execute(
            "DELETE FROM oauth_pending WHERE integration_id = ?1 AND used_at IS NULL",
            params![pending.integration_id],
        )?;
        tx.execute(
            "INSERT INTO oauth_pending (state_hash, integration_id, agent_id, person, redirect_uri, \
             code_verifier, created_at, expires_at, used_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                pending.state_hash,
                pending.integration_id,
                pending.agent_id,
                pending.person,
                pending.redirect_uri,
                sealed,
                pending.created_at,
                pending.expires_at,
                pending.used_at,
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    async fn take(&self, state_hash: &str, now_ms: i64) -> Result<Option<OAuthPending>> {
        let conn = self.conn.lock()?;
        let sql = format!(
            "UPDATE oauth_pending SET used_at = ?1 WHERE state_hash = ?2 AND used_at IS NULL \
             AND expires_at > ?1 RETURNING {COLUMNS}"
        );
        let rows = conn.query_all(&sql, params![now_ms, state_hash])?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let pending = row_to_pending(row)?;
        Ok(Some(open_pending(&conn, &self.cipher, pending)?))
    }

    async fn purge_before(&self, before_ms: i64) -> Result<usize> {
        let conn = self.conn.lock()?;
        Ok(conn.execute(
            "DELETE FROM oauth_pending WHERE expires_at < ?1",
            params![before_ms],
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        encryption::SecretCipher,
        storage::sqlite::{SqlStorage, init_integration_schema},
        tests_support::test_store,
    };

    fn storage() -> SqlStorage {
        let store = test_store(|| {
            let conn = rusqlite::Connection::open_in_memory().unwrap();
            conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
            init_integration_schema(&conn).unwrap();
            crate::storage::sql::SqlStore::sqlite(conn)
        });
        let storage = SqlStorage::with_secrets(
            store,
            SecretCipher::from_key_for_test([7; 32]),
            std::sync::Arc::new(crate::integrations::IntegrationKinds::builtin()),
        );
        {
            let conn = storage.conn.lock().unwrap();
            for id in ["i1", "i2"] {
                conn.execute(
                    "INSERT INTO integration (id, kind, family, name, settings, enabled, scope, created_at, updated_at) \
                     VALUES (?1, 'brave_search', 'addon', ?1, '{}', 1, 'owned', '2026-01-01T00:00:00+00:00', '2026-01-01T00:00:00+00:00')",
                    crate::storage::sql::params![id],
                )
                .unwrap();
            }
        }
        storage
    }

    fn pending(hash: &str, expires_at: i64) -> OAuthPending {
        OAuthPending {
            state_hash: hash.into(),
            integration_id: if hash == "new" { "i2".into() } else { "i1".into() },
            agent_id: "a1".into(),
            person: "p1".into(),
            redirect_uri: "http://127.0.0.1:9999/api/v1/integrations/oauth/callback".into(),
            code_verifier: "verifier-secret-abc".into(),
            created_at: 1_000,
            expires_at,
            used_at: None,
        }
    }

    #[tokio::test]
    async fn a_second_take_finds_nothing() {
        let s = storage();
        s.insert(&pending("h1", 2_000)).await.unwrap();
        let first = s.take("h1", 1_500).await.unwrap().unwrap();
        assert_eq!(first.code_verifier, "verifier-secret-abc");
        assert!(first.used_at.is_some());
        assert!(s.take("h1", 1_500).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn an_expired_row_is_not_taken() {
        let s = storage();
        s.insert(&pending("h1", 2_000)).await.unwrap();
        assert!(s.take("h1", 2_000).await.unwrap().is_none());
        assert!(s.take("h1", 2_001).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_purge_removes_only_old_rows() {
        let s = storage();
        s.insert(&pending("old", 1_000)).await.unwrap();
        s.insert(&pending("new", 9_000)).await.unwrap();
        assert_eq!(s.purge_before(5_000).await.unwrap(), 1);
        assert!(s.take("new", 4_000).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn the_stored_verifier_is_sealed() {
        let s = storage();
        s.insert(&pending("h1", 2_000)).await.unwrap();
        let stored: String = {
            let conn = s.conn.lock().unwrap();
            conn.query_row(
                "SELECT code_verifier FROM oauth_pending WHERE state_hash = 'h1'",
                [],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert!(!stored.contains("verifier-secret-abc"), "{stored}");
        assert!(stored.starts_with("enc:v1:"), "{stored}");
        assert_eq!(
            s.take("h1", 1_500).await.unwrap().unwrap().code_verifier,
            "verifier-secret-abc"
        );
    }
}
