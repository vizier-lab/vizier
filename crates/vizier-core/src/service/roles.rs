//! Roles and the permissions they grant. All of it needs `roles:manage`.

use std::collections::HashMap;

use chrono::{DateTime, Local};
use serde::Serialize;

use crate::{
    access,
    auth::Principal,
    service::{
        ServiceError, Services,
        page::{Listing, SortKey, SortOrder},
        users::fail,
    },
    storage::user::{AVAILABLE_PERMISSIONS, Retired, Role, UserStorage, retired},
};

const MANAGE: &str = "roles:manage";

/// The permissions to store: each in the catalogue, or `agents:shell_config`, kept as an old name
/// for `agents:shell` (#82). Any other retired name is refused with what replaced it.
fn check_permissions(permissions: Vec<String>) -> Result<Vec<String>, ServiceError> {
    let mut out: Vec<String> = Vec::with_capacity(permissions.len());
    for perm in permissions {
        let perm = match retired(&perm) {
            None if AVAILABLE_PERMISSIONS.contains(&perm.as_str()) => perm,
            None => return Err(ServiceError::invalid(format!("Invalid permission: {perm}"))),
            Some(Retired::Replaced(new)) if perm == "agents:shell_config" => new.to_string(),
            Some(Retired::Replaced(new)) => {
                return Err(ServiceError::invalid(format!("`{perm}` is replaced by `{new}`")));
            }
            Some(Retired::ManageAll) => {
                return Err(ServiceError::invalid(format!("`{perm}` is now part of `agents:manage_all`")));
            }
            Some(Retired::Owning) => {
                return Err(ServiceError::invalid(format!("`{perm}` is now part of owning an agent")));
            }
        };
        if !out.contains(&perm) {
            out.push(perm);
        }
    }
    Ok(out)
}

pub fn available_permissions(principal: &Principal) -> Result<Vec<String>, ServiceError> {
    access::require(principal, MANAGE)?;
    Ok(AVAILABLE_PERMISSIONS.iter().map(|p| p.to_string()).collect())
}

/// Every role with how many people hold it.
pub async fn list(services: &Services, principal: &Principal) -> Result<Vec<(Role, usize)>, ServiceError> {
    access::require(principal, MANAGE)?;
    let storage = &services.deps().storage;
    let people = match storage.list_users().await {
        Ok(users) => users.into_iter().fold(HashMap::<String, usize>::new(), |mut acc, u| {
            *acc.entry(u.role_id).or_default() += 1;
            acc
        }),
        Err(e) => {
            tracing::error!("Failed to count people per role: {e}");
            Default::default()
        }
    };
    let roles = storage.list_roles().await.map_err(|e| fail("Failed to list roles", e))?;
    Ok(roles
        .into_iter()
        .map(|r| {
            let n = people.get(&r.role_id).copied().unwrap_or(0);
            (r, n)
        })
        .collect())
}

pub async fn get(services: &Services, principal: &Principal, role_id: &str) -> Result<(Role, usize), ServiceError> {
    access::require(principal, MANAGE)?;
    let storage = &services.deps().storage;
    let role = match storage.get_role(role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => return Err(ServiceError::NotFound("Role not found".into())),
        Err(e) => return Err(fail("Failed to get role", e)),
    };
    let people = storage
        .list_users()
        .await
        .map(|users| users.iter().filter(|u| u.role_id == role.role_id).count())
        .unwrap_or(0);
    Ok((role, people))
}

pub async fn create(
    services: &Services,
    principal: &Principal,
    name: &str,
    permissions: Vec<String>,
) -> Result<Role, ServiceError> {
    access::require(principal, MANAGE)?;
    let permissions = check_permissions(permissions)?;
    services
        .deps()
        .storage
        .create_role(name, permissions, false)
        .await
        .map_err(|e| fail("Failed to create role", e))
}

async fn editable(services: &Services, role_id: &str, verb: &str) -> Result<Role, ServiceError> {
    let role = match services.deps().storage.get_role(role_id).await {
        Ok(Some(role)) => role,
        Ok(None) => return Err(ServiceError::NotFound("Role not found".into())),
        Err(e) => return Err(fail("Internal server error", e)),
    };
    if role.is_system {
        return Err(ServiceError::invalid(format!("Cannot {verb} system role")));
    }
    Ok(role)
}

pub async fn update(
    services: &Services,
    principal: &Principal,
    role_id: &str,
    name: &str,
    permissions: Vec<String>,
) -> Result<(), ServiceError> {
    access::require(principal, MANAGE)?;
    editable(services, role_id, "modify").await?;
    let permissions = check_permissions(permissions)?;
    services
        .deps()
        .storage
        .update_role(role_id, name, permissions)
        .await
        .map_err(|e| fail("Failed to update role", e))
}

pub async fn delete(services: &Services, principal: &Principal, role_id: &str) -> Result<(), ServiceError> {
    access::require(principal, MANAGE)?;
    editable(services, role_id, "delete").await?;
    let storage = &services.deps().storage;
    if let Ok(users) = storage.list_users().await {
        let n = users.iter().filter(|u| u.role_id == role_id).count();
        if n > 0 {
            return Err(ServiceError::invalid(format!(
                "Cannot delete role: {n} user(s) are assigned to it"
            )));
        }
    }
    storage
        .delete_role(role_id)
        .await
        .map_err(|e| fail("Failed to delete role", e))
}


#[derive(Debug, Serialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RoleResponse {
    pub role_id: String,
    pub name: String,
    pub permissions: Vec<String>,
    pub is_system: bool,
    pub created_at: DateTime<Local>,
}

impl From<Role> for RoleResponse {
    fn from(r: Role) -> Self {
        Self {
            role_id: r.role_id,
            name: r.name,
            permissions: r.permissions,
            is_system: r.is_system,
            created_at: r.created_at,
        }
    }
}

/// A role with how many people have it.
#[derive(Debug, Serialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RoleItem {
    #[serde(flatten)]
    pub role: RoleResponse,
    pub people: usize,
}

impl From<(Role, usize)> for RoleItem {
    fn from((role, people): (Role, usize)) -> Self {
        Self { role: role.into(), people }
    }
}

/// Filters `builtin` and `custom`; sorts `people` (most first) and `name`.
pub struct RoleListing;

impl Listing<RoleItem> for RoleListing {
    fn matches(&self, item: &RoleItem, q: &str) -> bool {
        item.role.name.to_lowercase().contains(q)
    }

    fn filter_keys(&self, _: &[RoleItem]) -> Vec<String> {
        vec!["builtin".into(), "custom".into()]
    }

    fn in_filter(&self, filter: &str, item: &RoleItem) -> bool {
        match filter {
            "builtin" => item.role.is_system,
            "custom" => !item.role.is_system,
            _ => false,
        }
    }

    fn sort_key(&self, item: &RoleItem, sort: &str) -> SortKey {
        match sort {
            "name" => SortKey::text(&item.role.name),
            _ => SortKey::Num(item.people as i64),
        }
    }

    fn sorts(&self) -> &'static [&'static str] {
        &["people", "name"]
    }

    fn default_order(&self, sort: &str) -> SortOrder {
        if sort == "name" { SortOrder::Asc } else { SortOrder::Desc }
    }
}

#[cfg(test)]
mod model_override_tests {
    use super::*;

    fn admin() -> Principal {
        let role = Role {
            role_id: "admin".into(),
            name: "admin".into(),
            permissions: vec![MANAGE.into()],
            is_system: false,
            created_at: crate::time::now(),
        };
        Principal {
            user_id: "admin".into(),
            username: "admin".into(),
            permissions: role.permissions.clone(),
            role,
            method: crate::auth::AuthMethod::Jwt,
        }
    }

    #[test]
    fn available_permissions_are_the_catalogue() {
        let permissions = available_permissions(&admin()).unwrap();
        assert_eq!(permissions, AVAILABLE_PERMISSIONS.iter().map(|p| p.to_string()).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn retired_names_are_refused_with_their_replacement_except_shell_config() {
        let dir = tempfile::tempdir().unwrap();
        let deps = crate::dependencies::VizierDependencies::new(crate::config::VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let services = Services::new(deps);
        let role = create(&services, &admin(), "Shell", vec!["agents:shell_config".into(), "agents:shell".into()])
            .await
            .unwrap();
        assert_eq!(role.permissions, vec!["agents:shell"]);
        for (perm, message) in [
            ("all_agents:secret", "`all_agents:secret` is replaced by `agents:secrets`"),
            ("owned_agents:edit", "`owned_agents:edit` is now part of owning an agent"),
            ("all_agents:delete", "`all_agents:delete` is now part of `agents:manage_all`"),
            ("share_conversations", "Invalid permission: share_conversations"),
        ] {
            let err = create(&services, &admin(), "Bad", vec![perm.to_string()]).await.unwrap_err();
            assert_eq!(err.message(), message);
        }
    }
}
