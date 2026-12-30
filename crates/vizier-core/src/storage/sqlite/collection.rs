use anyhow::{Context, Result};

use crate::config::provider::ProviderId;
use crate::schema::Collection;
use crate::storage::{collection::CollectionStorage, sql::params, sqlite::SqlStorage};

#[async_trait::async_trait]
impl CollectionStorage for SqlStorage {
    async fn list_collections(&self) -> Result<Vec<Collection>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT id, data FROM model_collection ORDER BY id")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        drop(stmt);
        drop(conn);

        let mut collections = Vec::with_capacity(rows.len());
        for (id, data) in rows {
            match serde_json::from_str::<Collection>(&data) {
                Ok(collection) => collections.push(collection),
                Err(e) => tracing::warn!("skipping unreadable collection '{id}': {e}"),
            }
        }
        Ok(collections)
    }

    async fn get_collection(&self, id: &ProviderId) -> Result<Option<Collection>> {
        let conn = self.conn.lock()?;
        let data: Option<String> = conn
            .query_row(
                "SELECT data FROM model_collection WHERE id = ?1",
                params![id.as_str()],
                |row| row.get(0),
            )
            .map(Some)
            .or_else(|e| match e {
                crate::storage::sql::Error::QueryReturnedNoRows => Ok(None),
                e => Err(e),
            })?;
        drop(conn);
        data.map(|d| serde_json::from_str::<Collection>(&d).with_context(|| format!("collection '{id}'")))
            .transpose()
    }

    async fn upsert_collection(&self, collection: &Collection) -> Result<()> {
        let data = serde_json::to_string(collection)?;
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO model_collection (id, data) VALUES (?1, ?2) \
             ON CONFLICT (id) DO UPDATE SET data = excluded.data",
            params![collection.id.as_str(), data],
        )?;
        Ok(())
    }

    async fn delete_collection(&self, id: &ProviderId) -> Result<()> {
        let conn = self.conn.lock()?;
        let deleted = conn.execute(
            "DELETE FROM model_collection WHERE id = ?1",
            params![id.as_str()],
        )?;
        if deleted == 0 {
            return Err(anyhow::anyhow!("Collection '{id}' not found"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{CollectionKind, CollectionModel, RealModel, new_collection_id, new_model_id};

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::tests_support::test_store(|| {
            let conn = rusqlite::Connection::open_in_memory().unwrap();
            SqlStorage::init_schema(&conn).unwrap();
            crate::storage::sql::SqlStore::sqlite(conn)
        });
        let storage = SqlStorage::new(store);
        (storage, dir)
    }

    fn sample() -> Collection {
        let now = crate::time::now();
        Collection {
            id: new_collection_id(),
            name: "Team models".into(),
            models: vec![CollectionModel {
                id: new_model_id(),
                name: "Everyday".into(),
                kind: CollectionKind::Chat,
                steps: vec![RealModel::new(ProviderId::new_static("openai"), "gpt-5")],
                rules: vec![],
                reader: None,
            }],
            created_at: now,
            updated_at: now,
        }
    }

    #[tokio::test]
    async fn collections_round_trip_and_delete() {
        let (s, _dir) = setup();
        let collection = sample();
        s.upsert_collection(&collection).await.unwrap();
        assert_eq!(s.get_collection(&collection.id).await.unwrap().unwrap(), collection);
        assert_eq!(s.list_collections().await.unwrap(), vec![collection.clone()]);

        let mut renamed = collection.clone();
        renamed.name = "Our models".into();
        renamed.updated_at = crate::time::now();
        s.upsert_collection(&renamed).await.unwrap();
        assert_eq!(s.get_collection(&collection.id).await.unwrap().unwrap().name, "Our models");

        s.delete_collection(&collection.id).await.unwrap();
        assert!(s.get_collection(&collection.id).await.unwrap().is_none());
        assert!(s.delete_collection(&collection.id).await.is_err());
    }

    crate::postgres_tests!(collections_round_trip_and_delete);
}
