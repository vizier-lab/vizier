use crate::time::Timestamp;
use crate::storage::sql::{OptionalExtension, params, params_from_iter};
use anyhow::Result;
use chrono::{DateTime, Local};
use uuid::Uuid;

use crate::storage::{
    sqlite::SqlStorage,
    user::{ApiKey, ProfileChange, ProfilePatch, Role, User, UserProfile, UserStorage, Visit},
};

fn role_from_row(data: String, models: Option<String>) -> Result<Role> {
    let mut role: Role = serde_json::from_str(&data)?;
    if let Some(models) = models {
        role.models = serde_json::from_str(&models)?;
    }
    Ok(role)
}

/// What a change of a profile and the deletion of its account both lock.
pub(super) fn profile_key(user_id: &str) -> String {
    format!("user_profile:{user_id}")
}

fn read_profile(conn: &crate::storage::sql::Connection, user_id: &str) -> Result<Option<UserProfile>> {
    let data = conn
        .query_row("SELECT data FROM user_profile WHERE user_id = ?1", params![user_id], |row| {
            row.get::<_, String>(0)
        })
        .optional()?;
    Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
}

fn write_profile(conn: &crate::storage::sql::Connection, user_id: &str, profile: &UserProfile) -> Result<()> {
    conn.execute(
        "INSERT INTO user_profile (user_id, data) VALUES (?1, ?2) \
         ON CONFLICT (user_id) DO UPDATE SET data = excluded.data",
        params![user_id, serde_json::to_string(profile)?],
    )?;
    Ok(())
}

fn parse_time(text: Option<String>) -> Option<Timestamp> {
    text.and_then(|t| DateTime::parse_from_rfc3339(&t).ok())
        .map(|t| t.with_timezone(&Local))
}

fn read_visit(conn: &crate::storage::sql::Connection, user_id: &str) -> Result<Visit> {
    let mut stmt =
        conn.prepare(r#"SELECT last_seen_at, previous_visit_at FROM "user" WHERE user_id = ?1"#)?;
    let mut rows = stmt.query_map(params![user_id], |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
        ))
    })?;
    Ok(match rows.next() {
        Some(row) => {
            let (last, previous) = row?;
            Visit {
                last_seen_at: parse_time(last),
                previous_visit_at: parse_time(previous),
            }
        }
        None => Visit::default(),
    })
}

#[async_trait::async_trait]
impl UserStorage for SqlStorage {
    async fn get_user(&self, username: &str) -> Result<Option<User>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(r#"SELECT data FROM "user" WHERE username = ?1"#)?;
        let mut rows = stmt.query_map(params![username], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn get_user_by_id(&self, user_id: &str) -> Result<Option<User>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(r#"SELECT data FROM "user" WHERE user_id = ?1"#)?;
        let mut rows = stmt.query_map(params![user_id], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        role_id: &str,
    ) -> Result<User> {
        let user = User {
            user_id: Uuid::new_v4().to_string(),
            username: username.to_string(),
            password_hash: password_hash.to_string(),
            role_id: role_id.to_string(),
            created_at: crate::time::now(),
        };

        let data = serde_json::to_string(&user)?;
        let conn = self.conn.lock()?;
        conn.execute(
            r#"INSERT INTO "user" (user_id, username, data) VALUES (?1, ?2, ?3)"#,
            params![user.user_id, user.username, data],
        )?;

        Ok(user)
    }

    async fn update_user(
        &self,
        user_id: &str,
        username: Option<&str>,
        role_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let data: String = {
            let mut stmt = conn.prepare(r#"SELECT data FROM "user" WHERE user_id = ?1"#)?;
            let mut rows = stmt.query_map(params![user_id], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?;
            match rows.next() {
                Some(Ok(d)) => d,
                _ => return Err(anyhow::anyhow!("User not found")),
            }
        };

        let mut user: User = serde_json::from_str(&data)?;
        if let Some(username) = username {
            user.username = username.to_string();
        }
        if let Some(role_id) = role_id {
            user.role_id = role_id.to_string();
        }

        let new_data = serde_json::to_string(&user)?;
        conn.execute(
            r#"UPDATE "user" SET data = ?1 WHERE user_id = ?2"#,
            params![new_data, user_id],
        )?;
        Ok(())
    }

    async fn delete_user(&self, user_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        // One transaction: the person's shares go, they leave other shares'
        // audiences, and the account goes, or nothing changes.
        let tx = conn.unchecked_transaction()?;
        conn.execute(
            "DELETE FROM shared_snapshot_audience WHERE share_id IN
                (SELECT share_id FROM shared_snapshot WHERE creator_id = ?1)",
            params![user_id],
        )?;
        conn.execute("DELETE FROM shared_snapshot WHERE creator_id = ?1", params![user_id])?;
        conn.execute("DELETE FROM shared_snapshot_audience WHERE user_id = ?1", params![user_id])?;
        // Spec 069 FR-013: their platform accounts read as unregistered from now on.
        conn.execute("DELETE FROM platform_link WHERE user_id = ?1", params![user_id])?;
        conn.execute("DELETE FROM upload_owner WHERE user_id = ?1", params![user_id])?;
        conn.execute("DELETE FROM platform_link_event WHERE user_id = ?1", params![user_id])?;
        conn.lock_key(&profile_key(user_id))?;
        conn.execute("DELETE FROM user_profile WHERE user_id = ?1", params![user_id])?;
        let deleted = conn.execute(r#"DELETE FROM "user" WHERE user_id = ?1"#, params![user_id])?;
        if deleted == 0 {
            return Err(anyhow::anyhow!("User not found"));
        }
        tx.commit()?;
        Ok(())
    }

    async fn list_users(&self) -> Result<Vec<User>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(r#"SELECT data FROM "user""#)?;
        let users = stmt
            .query_map([], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<User>(&data).ok())
            .collect();
        Ok(users)
    }

    async fn update_password(&self, user_id: &str, password_hash: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        let data: String = {
            let mut stmt = conn.prepare(r#"SELECT data FROM "user" WHERE user_id = ?1"#)?;
            let mut rows = stmt.query_map(params![user_id], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?;
            match rows.next() {
                Some(Ok(d)) => d,
                _ => return Err(anyhow::anyhow!("User not found")),
            }
        };

        let mut user: User = serde_json::from_str(&data)?;
        user.password_hash = password_hash.to_string();

        let new_data = serde_json::to_string(&user)?;
        conn.execute(
            r#"UPDATE "user" SET data = ?1 WHERE user_id = ?2"#,
            params![new_data, user_id],
        )?;
        Ok(())
    }

    async fn record_visit(&self, user_id: &str, now: Timestamp) -> Result<Visit> {
        let conn = self.conn.lock()?;
        let visit = read_visit(&conn, user_id)?.seen_at(now);
        conn.execute(
            r#"UPDATE "user" SET last_seen_at = ?1, previous_visit_at = ?2 WHERE user_id = ?3"#,
            params![
                visit.last_seen_at.map(crate::time::stored),
                visit.previous_visit_at.map(crate::time::stored),
                user_id
            ],
        )?;
        Ok(visit)
    }

    async fn get_visit(&self, user_id: &str) -> Result<Visit> {
        read_visit(&self.conn.lock()?, user_id)
    }

    async fn user_exists(&self) -> Result<bool> {
        let conn = self.conn.lock()?;
        let count: i64 = conn.query_row(r#"SELECT COUNT(*) FROM "user""#, [], |row| row.get(0))?;
        Ok(count > 0)
    }

    async fn create_role(
        &self,
        name: &str,
        permissions: Vec<String>,
        is_system: bool,
    ) -> Result<Role> {
        let role = Role {
            role_id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            permissions,
            is_system,
            created_at: crate::time::now(),
            models: None,
        };

        let data = serde_json::to_string(&role)?;
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO role (role_id, is_system, data) VALUES (?1, ?2, ?3)",
            params![role.role_id, role.is_system as i32, data],
        )?;

        Ok(role)
    }

    async fn get_role(&self, role_id: &str) -> Result<Option<Role>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data, models FROM role WHERE role_id = ?1")?;
        let mut rows = stmt.query_map(params![role_id], |row| {
            let data: String = row.get(0)?;
            let models: Option<String> = row.get(1)?;
            Ok((data, models))
        })?;

        match rows.next() {
            Some(Ok((data, models))) => Ok(Some(role_from_row(data, models)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn list_roles(&self) -> Result<Vec<Role>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data, models FROM role")?;
        let rows = stmt.query_map([], |row| {
            let data: String = row.get(0)?;
            let models: Option<String> = row.get(1)?;
            Ok((data, models))
        })?;
        let mut roles = Vec::new();
        for row in rows {
            let (data, models) = row?;
            if let Ok(role) = role_from_row(data, models) {
                roles.push(role);
            }
        }
        Ok(roles)
    }

    async fn update_role(&self, role_id: &str, name: &str, permissions: Vec<String>) -> Result<()> {
        let conn = self.conn.lock()?;
        let (data, models): (String, Option<String>) = {
            let mut stmt = conn.prepare("SELECT data, models FROM role WHERE role_id = ?1")?;
            let mut rows = stmt.query_map(params![role_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?;
            match rows.next() {
                Some(Ok(d)) => d,
                _ => return Err(anyhow::anyhow!("Role not found")),
            }
        };

        let mut role = role_from_row(data, models)?;
        role.name = name.to_string();
        role.permissions = permissions;

        let new_data = serde_json::to_string(&role)?;
        let models_json = role
            .models
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        conn.execute(
            "UPDATE role SET data = ?1, models = ?2 WHERE role_id = ?3",
            params![new_data, models_json, role_id],
        )?;
        Ok(())
    }

    async fn update_role_models(
        &self,
        role_id: &str,
        models: Option<Vec<crate::config::provider::ProviderId>>,
    ) -> Result<()> {
        let conn = self.conn.lock()?;
        let (data, existing_models): (String, Option<String>) = {
            let mut stmt = conn.prepare("SELECT data, models FROM role WHERE role_id = ?1")?;
            let mut rows = stmt.query_map(params![role_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?;
            match rows.next() {
                Some(Ok(d)) => d,
                _ => return Err(anyhow::anyhow!("Role not found")),
            }
        };
        let mut role = role_from_row(data, existing_models)?;
        role.models = models.clone();
        let new_data = serde_json::to_string(&role)?;
        let models_json = models.as_ref().map(serde_json::to_string).transpose()?;
        conn.execute(
            "UPDATE role SET data = ?1, models = ?2 WHERE role_id = ?3",
            params![new_data, models_json, role_id],
        )?;
        Ok(())
    }

    async fn delete_role(&self, role_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        let deleted = conn.execute("DELETE FROM role WHERE role_id = ?1", params![role_id])?;
        if deleted == 0 {
            return Err(anyhow::anyhow!("Role not found"));
        }
        Ok(())
    }

    async fn get_system_role(&self) -> Result<Option<Role>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM role WHERE is_system = 1 LIMIT 1")?;
        let mut rows = stmt.query_map([], |row| {
            let data: String = row.get(0)?;
            Ok(data)
        })?;

        match rows.next() {
            Some(Ok(data)) => Ok(Some(serde_json::from_str(&data)?)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    async fn get_user_profile(&self, user_id: &str) -> Result<Option<UserProfile>> {
        read_profile(&self.conn.lock()?, user_id)
    }

    async fn upsert_user_profile(&self, user_id: &str, profile: &UserProfile) -> Result<()> {
        write_profile(&self.conn.lock()?, user_id, profile)
    }

    async fn change_user_profile(&self, user_id: &str, patch: ProfilePatch) -> Result<ProfileChange> {
        let conn = self.conn.lock()?;
        let tx = conn.unchecked_transaction()?;
        tx.lock_key(&profile_key(user_id))?;
        let accounts: i64 = tx.query_row(
            r#"SELECT COUNT(*) FROM "user" WHERE user_id = ?1"#,
            params![user_id],
            |row| row.get(0),
        )?;
        if accounts == 0 {
            return Err(anyhow::anyhow!("User not found"));
        }
        let before = read_profile(&tx, user_id)?.unwrap_or_else(|| UserProfile::blank(user_id));
        let mut after = before.clone();
        after.user_id = user_id.to_string();
        after.apply(patch);
        write_profile(&tx, user_id, &after)?;
        tx.commit()?;
        Ok(ProfileChange { before, after })
    }

    async fn people(&self, ids: Option<&[String]>) -> Result<Vec<(User, Option<UserProfile>)>> {
        if ids.is_some_and(|ids| ids.is_empty()) {
            return Ok(vec![]);
        }
        let ids = ids.unwrap_or_default();
        let mut sql = String::from(
            r#"SELECT u.data, p.data FROM "user" u LEFT JOIN user_profile p ON p.user_id = u.user_id"#,
        );
        if !ids.is_empty() {
            let marks: Vec<String> = (1..=ids.len()).map(|n| format!("?{n}")).collect();
            sql.push_str(&format!(" WHERE u.user_id IN ({})", marks.join(", ")));
        }
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(ids.iter()), |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?
            .collect::<crate::storage::sql::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(user, profile)| {
                let profile = profile.map(|data| serde_json::from_str(&data)).transpose()?;
                Ok((serde_json::from_str(&user)?, profile))
            })
            .collect()
    }

    async fn create_api_key(
        &self,
        user_id: &str,
        name: &str,
        key_hash: &str,
        prefix: &str,
        expires_at: Option<Timestamp>,
        capabilities: Option<Vec<String>>,
    ) -> Result<ApiKey> {
        let api_key = ApiKey {
            prefix: Some(prefix.to_string()),
            capabilities,
            id: Uuid::new_v4().to_string(),
            user_id: user_id.to_string(),
            name: name.to_string(),
            key_hash: key_hash.to_string(),
            expires_at,
            created_at: crate::time::now(),
            last_used_at: None,
        };

        let data = serde_json::to_string(&api_key)?;
        let conn = self.conn.lock()?;
        conn.execute(
            "INSERT INTO api_key (id, user_id, key_hash, data) VALUES (?1, ?2, ?3, ?4)",
            params![api_key.id, api_key.user_id, api_key.key_hash, data],
        )?;

        Ok(api_key)
    }

    async fn get_api_key_by_hash(&self, key_hash: &str) -> Result<Option<ApiKey>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM api_key WHERE key_hash = ?1")?;
        let now = crate::time::now();
        let keys: Vec<ApiKey> = stmt
            .query_map(params![key_hash], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<ApiKey>(&data).ok())
            .filter(|k| k.expires_at.is_none_or(|exp| exp > now))
            .collect();

        Ok(keys.into_iter().next())
    }

    async fn list_api_keys(&self, user_id: &str) -> Result<Vec<ApiKey>> {
        let conn = self.conn.lock()?;
        let mut stmt = conn.prepare("SELECT data FROM api_key WHERE user_id = ?1")?;
        let keys = stmt
            .query_map(params![user_id], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?
            .filter_map(|r| r.ok())
            .filter_map(|data| serde_json::from_str::<ApiKey>(&data).ok())
            .collect();
        Ok(keys)
    }

    async fn delete_api_key(&self, key_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        conn.execute("DELETE FROM api_key WHERE id = ?1", params![key_id])?;
        Ok(())
    }

    async fn update_api_key_last_used(&self, key_id: &str) -> Result<()> {
        let conn = self.conn.lock()?;
        let data: String = {
            let mut stmt = conn.prepare("SELECT data FROM api_key WHERE id = ?1")?;
            let mut rows = stmt.query_map(params![key_id], |row| {
                let data: String = row.get(0)?;
                Ok(data)
            })?;
            match rows.next() {
                Some(Ok(d)) => d,
                _ => return Err(anyhow::anyhow!("API key not found")),
            }
        };

        let mut api_key: ApiKey = serde_json::from_str(&data)?;
        api_key.last_used_at = Some(crate::time::now());

        let new_data = serde_json::to_string(&api_key)?;
        conn.execute(
            "UPDATE api_key SET data = ?1 WHERE id = ?2",
            params![new_data, key_id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::sql::SqlStore;

    fn setup() -> (SqlStorage, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::tests_support::test_store(|| {
            let conn = rusqlite::Connection::open_in_memory().unwrap();
            SqlStorage::init_schema(&conn).unwrap();
            SqlStore::sqlite(conn)
        });
        let storage = SqlStorage::new(
            store,
        );
        (storage, dir)
    }

    #[tokio::test]
    async fn users_roles_and_visits_round_trip() {
        let (s, _dir) = setup();
        assert!(!s.user_exists().await.unwrap());
        let role = s
            .create_role("admin", vec!["*".into()], true)
            .await
            .unwrap();
        assert_eq!(
            s.get_system_role().await.unwrap().unwrap().role_id,
            role.role_id
        );

        let user = s.create_user("ana", "hash", &role.role_id).await.unwrap();
        assert!(s.user_exists().await.unwrap());
        assert!(
            s.create_user("ana", "other", &role.role_id).await.is_err(),
            "usernames are unique"
        );
        s.update_user(&user.user_id, Some("ana2"), None)
            .await
            .unwrap();
        s.update_password(&user.user_id, "hash2").await.unwrap();
        let got = s.get_user_by_id(&user.user_id).await.unwrap().unwrap();
        assert_eq!(got.username, "ana2");
        assert_eq!(got.password_hash, "hash2");
        assert_eq!(s.list_users().await.unwrap().len(), 1);

        assert_eq!(s.get_visit(&user.user_id).await.unwrap().last_seen_at, None);
        let now = crate::time::now();
        let visit = s.record_visit(&user.user_id, now).await.unwrap();
        let stored = s.get_visit(&user.user_id).await.unwrap();
        assert_eq!(
            stored.last_seen_at.map(|t| t.timestamp_millis()),
            visit.last_seen_at.map(|t| t.timestamp_millis())
        );

        s.delete_user(&user.user_id).await.unwrap();
        assert!(s.get_user_by_id(&user.user_id).await.unwrap().is_none());
        assert!(s.delete_user(&user.user_id).await.is_err());
    }

    #[tokio::test]
    async fn profiles_upsert_and_api_keys_resolve_by_hash() {
        let (s, _dir) = setup();
        let mut profile = UserProfile {
            user_id: "u1".into(),
            discord_id: Some("d1".into()),
            discord_username: None,
            telegram_id: None,
            telegram_username: None,
            ..Default::default()
        };
        s.upsert_user_profile("u1", &profile).await.unwrap();
        profile.alias = vec!["annie".into()];
        s.upsert_user_profile("u1", &profile).await.unwrap();
        assert_eq!(
            s.get_user_profile("u1").await.unwrap().unwrap().alias,
            vec!["annie".to_string()]
        );

        let key = s
            .create_api_key("u1", "ci", "hash-1", "vz_1", None, None)
            .await
            .unwrap();
        assert_eq!(
            s.get_api_key_by_hash("hash-1").await.unwrap().unwrap().id,
            key.id
        );
        s.update_api_key_last_used(&key.id).await.unwrap();
        assert!(
            s.list_api_keys("u1").await.unwrap()[0]
                .last_used_at
                .is_some()
        );
        s.delete_api_key(&key.id).await.unwrap();
        assert!(s.list_api_keys("u1").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn profile_changes_keep_each_other_and_go_with_the_account() {
        let (s, _dir) = setup();
        let ana = s.create_user("ana", "hash", "r").await.unwrap();
        let bob = s.create_user("bob", "hash", "r").await.unwrap();
        let name = ProfilePatch { display_name: Some(Some("Ana".into())), ..Default::default() };
        let bio = ProfilePatch { bio: Some(Some("Hi.".into())), ..Default::default() };
        let (a, b) = tokio::join!(s.change_user_profile(&ana.user_id, name), s.change_user_profile(&ana.user_id, bio));
        a.unwrap();
        b.unwrap();
        let got = s.get_user_profile(&ana.user_id).await.unwrap().unwrap();
        assert_eq!((got.display_name.as_deref(), got.bio.as_deref()), (Some("Ana"), Some("Hi.")));

        let clear = ProfilePatch { bio: Some(None), ..Default::default() };
        let change = s.change_user_profile(&ana.user_id, clear).await.unwrap();
        assert_eq!(change.before.bio.as_deref(), Some("Hi."));
        assert_eq!((change.after.display_name.as_deref(), change.after.bio), (Some("Ana"), None));

        let found = s.people(Some(&[ana.user_id.clone(), "nobody".into()])).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.as_ref().unwrap().display_name.as_deref(), Some("Ana"));
        assert!(s.people(Some(&[])).await.unwrap().is_empty());
        let everyone = s.people(None).await.unwrap();
        assert!(everyone.iter().any(|(u, p)| u.user_id == bob.user_id && p.is_none()));

        s.delete_user(&ana.user_id).await.unwrap();
        assert!(s.get_user_profile(&ana.user_id).await.unwrap().is_none());
        assert!(s.change_user_profile(&ana.user_id, ProfilePatch::default()).await.is_err());
        assert!(s.get_user_profile(&ana.user_id).await.unwrap().is_none());
    }

    crate::postgres_tests!(
        users_roles_and_visits_round_trip,
        profile_changes_keep_each_other_and_go_with_the_account,
        profiles_upsert_and_api_keys_resolve_by_hash,
    );
}
