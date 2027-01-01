//! People: sign-in checks, the current user, password changes, and user management.
//! Messages are the HTTP API's, word for word.

use chrono::{DateTime, Local};
use serde::Serialize;

use crate::{
    access,
    auth::{AuthMethod, Principal, password},
    service::{
        ServiceError, Services,
        page::{Listing, SortKey, SortOrder},
    },
    storage::{
        share::ShareStorage,
        user::{Look, Role, User, UserProfile, UserStorage},
    },
};

/// Logs `e` and returns an internal error carrying only `message`.
pub(crate) fn fail(message: &str, e: impl std::fmt::Display) -> ServiceError {
    tracing::error!("{message}: {e}");
    ServiceError::Internal(message.to_string())
}

fn not_found(message: &str) -> ServiceError {
    ServiceError::NotFound(message.to_string())
}

fn bad(message: impl Into<String>) -> ServiceError {
    ServiceError::invalid(message)
}

/// Checks a username and password and returns the person with their role. A user without a
/// password (the desktop owner) never verifies.
pub async fn verify_credentials(
    services: &Services,
    username: &str,
    password_in: &str,
) -> Result<(User, Role), ServiceError> {
    let storage = &services.deps().storage;
    let user = match storage.get_user(username).await {
        Ok(Some(user)) => user,
        Ok(None) => return Err(ServiceError::Unauthorized("Invalid username or password".into())),
        Err(e) => return Err(fail("Internal server error", e)),
    };
    if !password::verify(password_in, &user.password_hash) {
        return Err(ServiceError::Unauthorized("Invalid username or password".into()));
    }
    let role = match storage.get_role(&user.role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => return Err(ServiceError::Internal("User role not found".into())),
        Err(e) => return Err(fail("Internal server error", e)),
    };
    Ok((user, role))
}

pub struct CurrentUser {
    pub role_name: String,
    pub has_password: bool,
    pub profile: UserProfile,
}

pub async fn current(services: &Services, principal: &Principal) -> CurrentUser {
    let storage = &services.deps().storage;
    let role_name = storage
        .get_role(&principal.role.role_id)
        .await
        .ok()
        .flatten()
        .map(|r| r.name)
        .unwrap_or_default();
    let has_password = storage
        .get_user_by_id(&principal.user_id)
        .await
        .ok()
        .flatten()
        .is_some_and(|u| password::has_password(&u));
    let profile = match super::profile::get(services, principal).await {
        Ok(profile) => profile,
        Err(_) => UserProfile::blank(&principal.user_id),
    };
    CurrentUser { role_name, has_password, profile }
}

/// Changes the caller's own password. Needs `settings:password`. The desktop app's window is
/// already the owner of the workspace and its files, so it may leave `current_password` empty:
/// that is how a forgotten password is replaced. Any other caller, a browser
/// signed in over web access included, must give the current one.
pub async fn change_password(
    services: &Services,
    principal: &Principal,
    current_password: &str,
    new_password: &str,
) -> Result<(), ServiceError> {
    access::require(principal, "settings:password")?;
    let storage = &services.deps().storage;
    let current_user = match storage.get_user(&principal.username).await {
        Ok(Some(u)) => u,
        _ => return Err(ServiceError::Internal("Failed to get user data".into())),
    };
    let desktop_reset = principal.method == AuthMethod::Desktop && current_password.is_empty();
    if !desktop_reset && !password::verify(current_password, &current_user.password_hash) {
        return Err(ServiceError::Unauthorized("Current password is incorrect".into()));
    }
    let hash = password::hash(new_password).map_err(|e| fail("Failed to process new password", e.0))?;
    storage
        .update_password(&principal.user_id, &hash)
        .await
        .map_err(|e| fail("Failed to update password", e))
}

/// Every user with their role's name. Needs `users:manage`.
pub async fn list(services: &Services, principal: &Principal) -> Result<Vec<UserResponse>, ServiceError> {
    access::require(principal, "users:manage")?;
    let storage = &services.deps().storage;
    let people = storage.people(None).await.map_err(|e| fail("Failed to list users", e))?;
    let roles = storage.list_roles().await.map_err(|e| fail("Failed to list users", e))?;
    Ok(people
        .into_iter()
        .map(|(user, profile)| {
            let role_name = roles.iter().find(|r| r.role_id == user.role_id).map(|r| r.name.clone());
            UserResponse::new(user, role_name, profile)
        })
        .collect())
}

pub async fn create(
    services: &Services,
    principal: &Principal,
    username: &str,
    password_in: &str,
    role_id: Option<String>,
) -> Result<(User, Option<String>), ServiceError> {
    access::require(principal, "users:manage")?;
    let storage = &services.deps().storage;
    let role_id = match role_id {
        Some(role_id) => match storage.get_role(&role_id).await {
            Ok(Some(role)) => {
                refuse_second_superadmin(&role)?;
                role_id
            }
            Ok(None) => return Err(bad("Role not found")),
            Err(e) => return Err(fail("Internal server error", e)),
        },
        None => {
            let roles = storage.list_roles().await.map_err(|e| fail("Internal server error", e))?;
            match roles.into_iter().find(|r| !r.is_system && r.name == "user") {
                Some(role) => role.role_id,
                None => {
                    storage
                        .create_role(
                            "user",
                            vec![
                                "agents:view".to_string(),
                                "settings:password".to_string(),
                                "settings:api_keys".to_string(),
                            ],
                            false,
                        )
                        .await
                        .map_err(|e| fail("Internal server error", e))?
                        .role_id
                }
            }
        }
    };
    let hash = password::hash(password_in).map_err(|e| fail("Failed to process password", e.0))?;
    let user = storage
        .create_user(username, &hash, &role_id)
        .await
        .map_err(|e| fail("Failed to create user", e))?;
    super::profile::welcome(storage, &user.user_id).await;
    let role_name = storage.get_role(&user.role_id).await.ok().flatten().map(|r| r.name);
    Ok((user, role_name))
}

/// The system role belongs to the one person who set up the install. Its holder cannot be
/// changed or deleted, so nobody else may be given it.
fn refuse_second_superadmin(role: &Role) -> Result<(), ServiceError> {
    if role.is_system {
        return Err(bad(format!("Only one person can hold the {} role", role.name)));
    }
    Ok(())
}

pub async fn update(
    services: &Services,
    principal: &Principal,
    user_id: &str,
    username: Option<&str>,
    role_id: Option<&str>,
    new_password: Option<&str>,
) -> Result<(), ServiceError> {
    access::require(principal, "users:manage")?;
    let storage = &services.deps().storage;
    let existing = match storage.get_user_by_id(user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => return Err(not_found("User not found")),
        Err(e) => return Err(fail("Internal server error", e)),
    };
    let system_role = storage.get_system_role().await.ok().flatten();
    if let Some(system_role) = &system_role
        && existing.role_id == system_role.role_id
        && (username.is_some() || role_id.is_some())
    {
        return Err(bad("Cannot modify system user's username or role"));
    }
    if let Some(role_id) = role_id {
        match storage.get_role(role_id).await {
            Ok(Some(role)) => refuse_second_superadmin(&role)?,
            Ok(None) => return Err(bad("Role not found")),
            Err(e) => return Err(fail("Internal server error", e)),
        }
    }
    storage
        .update_user(user_id, username, role_id)
        .await
        .map_err(|e| fail("Failed to update user", e))?;
    if let Some(new_password) = new_password {
        let hash = password::hash(new_password).map_err(|e| fail("Failed to process password", e.0))?;
        storage
            .update_password(user_id, &hash)
            .await
            .map_err(|e| fail("Failed to update password", e))?;
    }
    if username.is_some() || role_id.is_some() {
        super::people::changed(services, user_id);
    }
    Ok(())
}

pub async fn delete(services: &Services, principal: &Principal, user_id: &str) -> Result<(), ServiceError> {
    access::require(principal, "users:manage")?;
    let storage = &services.deps().storage;
    let user = match storage.get_user_by_id(user_id).await {
        Ok(Some(user)) => user,
        Ok(None) => return Err(not_found("User not found")),
        Err(e) => return Err(fail("Internal server error", e)),
    };
    let system_role = storage.get_system_role().await.ok().flatten();
    if let Some(system_role) = &system_role
        && user.role_id == system_role.role_id
    {
        return Err(bad("Cannot delete system user"));
    }
    let photo = storage.get_user_profile(user_id).await.ok().flatten().and_then(|p| p.photo);
    // `delete_user` also removes the person's shares and their place in other audiences, in
    // the same transaction.
    storage
        .delete_user(user_id)
        .await
        .map_err(|e| fail("Failed to delete user", e))?;
    if let Some(photo) = photo {
        super::profile_photo::discard(services, &photo).await;
    }
    remove_agent_shares(services, user_id).await;
    super::people::changed(services, user_id);
    Ok(())
}

/// Takes a deleted person off every agent shared with them. A failure is logged and does not
/// undo the delete: an account that no longer exists cannot sign in to use a leftover share.
async fn remove_agent_shares(services: &Services, user_id: &str) {
    use crate::storage::agent::AgentStorage;
    let storage = &services.deps().storage;
    let agents = match storage.list_agents().await {
        Ok(agents) => agents,
        Err(e) => {
            tracing::error!("Failed to list agents to remove a deleted user's shares: {e}");
            return;
        }
    };
    for (agent_id, mut config) in agents {
        let before = config.shared_to.len();
        config.shared_to.retain(|share| share.user_id != user_id);
        if config.shared_to.len() != before
            && let Err(e) = storage.update_agent(&agent_id, &config).await
        {
            tracing::error!(agent_id, "Failed to remove a deleted user's share: {e}");
        }
    }
}


#[derive(Debug, Serialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct UserResponse {
    pub user_id: String,
    pub username: String,
    pub role_id: String,
    pub role_name: Option<String>,
    pub created_at: DateTime<Local>,
    /// The display name, or the username without one.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// The address of the photo shown instead of the drawn face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
}

impl UserResponse {
    pub fn new(user: User, role_name: Option<String>, profile: Option<UserProfile>) -> Self {
        let profile = profile.unwrap_or_default();
        Self {
            name: profile.display_name.unwrap_or_else(|| user.username.clone()),
            look: profile.look,
            photo: profile.photo.as_deref().map(super::people::photo_url),
            user_id: user.user_id,
            username: user.username,
            role_id: user.role_id,
            role_name,
            created_at: user.created_at,
        }
    }
}

/// Filters `role:<name>`, one per role someone has; sorts `created` (newest first) and `username`.
pub struct UserListing;

fn role_of(user: &UserResponse) -> &str {
    user.role_name.as_deref().unwrap_or(&user.role_id)
}

impl Listing<UserResponse> for UserListing {
    fn matches(&self, item: &UserResponse, q: &str) -> bool {
        item.username.to_lowercase().contains(q) || item.name.to_lowercase().contains(q)
    }

    fn filter_keys(&self, items: &[UserResponse]) -> Vec<String> {
        let mut roles: Vec<String> = items.iter().map(|u| format!("role:{}", role_of(u))).collect();
        roles.sort();
        roles.dedup();
        roles
    }

    fn in_filter(&self, filter: &str, item: &UserResponse) -> bool {
        filter.strip_prefix("role:").is_some_and(|role| role == role_of(item))
    }

    fn sort_key(&self, item: &UserResponse, sort: &str) -> SortKey {
        match sort {
            "username" => SortKey::text(&item.username),
            _ => SortKey::Num(item.created_at.timestamp_millis()),
        }
    }

    fn sorts(&self) -> &'static [&'static str] {
        &["created", "username"]
    }

    fn default_order(&self, sort: &str) -> SortOrder {
        if sort == "username" { SortOrder::Asc } else { SortOrder::Desc }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::VizierConfig;

    async fn services() -> (Services, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let deps = crate::dependencies::VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        (Services::new(deps), dir)
    }

    #[tokio::test]
    async fn only_one_person_holds_the_superadmin_role() {
        let (s, _dir) = services().await;
        let (root, system) = crate::service::setup::first_user(&s, "root", "password1").await.unwrap();
        let admin = Principal {
            user_id: root.user_id.clone(),
            username: root.username.clone(),
            role: system.clone(),
            permissions: system.permissions.clone(),
            method: AuthMethod::Jwt,
        };

        let err = create(&s, &admin, "second", "password1", Some(system.role_id.clone()))
            .await
            .unwrap_err();
        assert_eq!(err.status(), 400);

        let (bob, _) = create(&s, &admin, "bob", "password1", None).await.unwrap();
        let err = update(&s, &admin, &bob.user_id, None, Some(&system.role_id), None)
            .await
            .unwrap_err();
        assert_eq!(err.status(), 400);

        let holders = s.deps().storage.list_users().await.unwrap();
        assert_eq!(holders.iter().filter(|u| u.role_id == system.role_id).count(), 1);
    }
}
