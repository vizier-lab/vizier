use anyhow::Result;

use crate::{
    encryption::{
        ProtectMode,
        fields::{decrypt_global_secret, protect_global_secret},
    },
    schema::{InstallAction, InstallEvent, InstallEventDraft, InstallSubject, Requester},
    storage::{
        global_secret::GlobalSecretStorage,
        secret::{SecretOutcome, SecretRecord, SecretWrite},
        sql::{OptionalExtension, params},
        sqlite::{
            SqlStorage,
            install_integration::{LOCK, list_events, record_install},
            integration::parse_time,
        },
    },
    utils::mask_secret,
};

#[async_trait::async_trait]
impl GlobalSecretStorage for SqlStorage {
    async fn set_global_secret(&self, name: &str, value: &str, by: &str) -> Result<SecretWrite> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let now = crate::time::stored_now();
        let created_at: Option<String> = tx
            .query_row("SELECT created_at FROM global_secret WHERE name = ?1", [name], |row| row.get(0))
            .optional()?;
        let (outcome, action) = match created_at {
            Some(_) => (SecretOutcome::Replaced, InstallAction::Edited),
            None => (SecretOutcome::Created, InstallAction::Created),
        };
        let created_at = created_at.unwrap_or_else(|| now.clone());
        let (stored, _) = protect_global_secret(&self.cipher, name, value, ProtectMode::Write)?;
        tx.execute(
            "INSERT INTO global_secret (name, value, created_at, updated_at, updated_by) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(name) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, \
             updated_by = excluded.updated_by",
            params![name, stored, created_at, now, by],
        )?;
        record_install(&tx, InstallSubject::Secret, name, name, &InstallEventDraft::new(by, action))?;
        tx.commit()?;
        Ok(SecretWrite {
            outcome,
            record: SecretRecord {
                name: name.to_string(),
                masked: mask_secret(value),
                created_at: parse_time(&created_at),
                updated_at: parse_time(&now),
                updated_by: Requester::User(by.to_string()),
            },
        })
    }

    async fn get_global_secret(&self, name: &str) -> Result<Option<String>> {
        let stored: Option<String> = self
            .conn
            .lock()?
            .query_row("SELECT value FROM global_secret WHERE name = ?1", [name], |row| row.get(0))
            .optional()?;
        stored.map(|stored| decrypt_global_secret(&self.cipher, name, &stored)).transpose()
    }

    async fn list_global_secrets(&self) -> Result<Vec<SecretRecord>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT name, value, created_at, updated_at, updated_by FROM global_secret ORDER BY name")?;
        let rows: Vec<(String, String, String, String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?
            .collect::<crate::storage::sql::Result<_>>()?;
        rows.into_iter()
            .map(|(name, stored, created_at, updated_at, updated_by)| {
                Ok(SecretRecord {
                    masked: mask_secret(&decrypt_global_secret(&self.cipher, &name, &stored)?),
                    name,
                    created_at: parse_time(&created_at),
                    updated_at: parse_time(&updated_at),
                    updated_by: Requester::User(updated_by),
                })
            })
            .collect()
    }

    async fn delete_global_secret(&self, name: &str, by: &str) -> Result<bool> {
        let conn = self.conn.lock()?;
        let tx = conn.transaction()?;
        tx.lock_key(LOCK)?;
        let deleted = tx.execute("DELETE FROM global_secret WHERE name = ?1", [name])? > 0;
        if deleted {
            let event = InstallEventDraft::new(by, InstallAction::Deleted);
            record_install(&tx, InstallSubject::Secret, name, name, &event)?;
        }
        tx.commit()?;
        Ok(deleted)
    }

    async fn list_global_secret_events(&self, limit: usize) -> Result<Vec<InstallEvent>> {
        list_events(&self.conn.lock()?, "subject = 'secret'", None, limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        encryption::storage_tests::{assert_files_do_not_contain, file_backed, flush, raw_rows, raw_value},
        storage::install_integration::InstallIntegrationStorage,
    };

    const VALUE: &str = "global-secret-abc123";

    #[tokio::test]
    async fn global_secret_refs_round_trip_and_record_who_changed_them() {
        let s = file_backed().storage;
        let first = s.set_global_secret("SHARED", "one", "root").await.unwrap();
        assert_eq!(first.outcome, SecretOutcome::Created);
        let before = s.install_revision().await.unwrap();
        let second = s.set_global_secret("SHARED", VALUE, "sam").await.unwrap();
        assert_eq!(second.outcome, SecretOutcome::Replaced);
        assert!(s.install_revision().await.unwrap() > before, "agents see that something changed");
        assert_eq!(s.get_global_secret("SHARED").await.unwrap().as_deref(), Some(VALUE));
        assert_eq!(s.get_global_secret("OTHER").await.unwrap(), None);

        s.set_global_secret("ALSO", "x", "root").await.unwrap();
        let listed = s.list_global_secrets().await.unwrap();
        assert_eq!(listed.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["ALSO", "SHARED"]);
        assert_eq!(listed[1].updated_by, Requester::User("sam".into()));
        assert_eq!(listed[1].created_at, first.record.created_at);
        assert!(!listed[1].masked.contains(VALUE));

        assert!(s.delete_global_secret("SHARED", "root").await.unwrap());
        assert!(!s.delete_global_secret("SHARED", "root").await.unwrap());
        assert_eq!(s.get_global_secret("SHARED").await.unwrap(), None);
    }

    #[tokio::test]
    async fn global_secret_refs_are_stored_encrypted_with_a_change_log_of_their_own() {
        let h = file_backed();
        let s = &h.storage;
        s.set_global_secret("SHARED", VALUE, "root").await.unwrap();
        s.set_kind_on("shell", "Shell", false, "root").await.unwrap();
        s.delete_global_secret("SHARED", "sam").await.unwrap();

        let events = s.list_global_secret_events(10).await.unwrap();
        let seen: Vec<_> = events.iter().map(|e| (e.action, e.subject_name.as_str(), e.actor.as_str())).collect();
        assert_eq!(seen, [(InstallAction::Deleted, "SHARED", "sam"), (InstallAction::Created, "SHARED", "root")]);
        assert!(!format!("{events:?}").contains(VALUE));
        // Whoever reads the connections' log may not know the secrets' names.
        assert_eq!(s.list_install_events(None, 10).await.unwrap().len(), 1);

        s.set_global_secret("SHARED", VALUE, "root").await.unwrap();
        let stored = raw_value(s, "SELECT value FROM global_secret", &[]);
        assert!(!stored.contains(VALUE));
        assert!(raw_rows(s, "SELECT CAST(subject_name AS TEXT) FROM install_integration_event").iter().all(|n| n != VALUE));
        if !crate::tests_support::testing_postgres() {
            flush(s);
            assert_files_do_not_contain(h.dir.path(), &[VALUE]);
        }
        // A value moved to another name is not that name's.
        s.conn.lock().unwrap().execute("UPDATE global_secret SET name = 'MOVED'", []).unwrap();
        assert!(s.get_global_secret("MOVED").await.is_err());
        assert!(s.list_global_secrets().await.is_err());
    }

    crate::postgres_tests!(
        global_secret_refs_round_trip_and_record_who_changed_them,
        global_secret_refs_are_stored_encrypted_with_a_change_log_of_their_own,
    );
}
