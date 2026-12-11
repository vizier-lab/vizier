//! The signed-in person's rail arrangement: the order of their agent and app tiles and their
//! folders. It always acts on the caller's own row; no id of another person is ever accepted.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{
    auth::Principal,
    service::{ServiceError, Services, users::fail},
    storage::rail::{RailArrangement, RailEntry, RailStorage},
};

/// Entries in one section, and tiles in one folder.
const MAX_ENTRIES: usize = 1000;
/// The whole saved document, as JSON.
const MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RailResponse {
    /// What the person saved, or `null` if they never did.
    pub arrangement: Option<RailArrangement>,
}

/// The sections to replace. A section left out keeps what is stored.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct RailUpdate {
    pub agents: Option<Vec<RailEntry>>,
    pub apps: Option<Vec<RailEntry>>,
}

fn invalid(message: impl Into<String>) -> ServiceError {
    ServiceError::Invalid { status: 422, message: message.into(), code: Some("rail_invalid".into()) }
}

fn tile_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
}

fn folder_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// One section against the rules: a tile once, folders with an id, none empty, sizes bounded.
fn check_section(name: &str, entries: &[RailEntry]) -> Result<(), ServiceError> {
    if entries.len() > MAX_ENTRIES {
        return Err(invalid(format!("The {name} section has too many entries.")));
    }
    let mut tiles = HashSet::new();
    let mut folders = HashSet::new();
    let mut place = |id: &str| -> Result<(), ServiceError> {
        if !tile_id_ok(id) {
            return Err(invalid(format!("A tile id in {name} is empty, too long or has control characters.")));
        }
        if !tiles.insert(id.to_string()) {
            return Err(invalid(format!("Tile {id} appears twice in {name}.")));
        }
        Ok(())
    };
    for entry in entries {
        match entry {
            RailEntry::Tile { id } => place(id)?,
            RailEntry::Folder { id, tiles } => {
                if !folder_id_ok(id) {
                    return Err(invalid(format!("Folder id {id:?} in {name} is not valid.")));
                }
                if !folders.insert(id.clone()) {
                    return Err(invalid(format!("Folder {id} appears twice in {name}.")));
                }
                if tiles.is_empty() {
                    return Err(invalid(format!("Folder {id} is empty.")));
                }
                if tiles.len() > MAX_ENTRIES {
                    return Err(invalid(format!("Folder {id} has too many tiles.")));
                }
                for tile in tiles {
                    place(tile)?;
                }
            }
        }
    }
    Ok(())
}

/// What a body asks for, checked before anything is stored.
pub fn validate(update: &RailUpdate) -> Result<(), ServiceError> {
    if update.agents.is_none() && update.apps.is_none() {
        return Err(ServiceError::Invalid {
            status: 422,
            message: "Name the agents or the apps section to save.".into(),
            code: Some("rail_empty_update".into()),
        });
    }
    if let Some(agents) = &update.agents {
        check_section("agents", agents)?;
    }
    if let Some(apps) = &update.apps {
        check_section("apps", apps)?;
    }
    let size = serde_json::to_vec(&(&update.agents, &update.apps)).map_or(0, |bytes| bytes.len());
    if size > MAX_BYTES {
        return Err(invalid("The rail is too large."));
    }
    Ok(())
}

pub async fn get(services: &Services, principal: &Principal) -> Result<RailResponse, ServiceError> {
    let arrangement = services
        .deps()
        .storage
        .get_rail(&principal.user_id)
        .await
        .map_err(|e| fail("Failed to read the rail", e))?;
    Ok(RailResponse { arrangement })
}

pub async fn update(
    services: &Services,
    principal: &Principal,
    body: RailUpdate,
) -> Result<RailResponse, ServiceError> {
    validate(&body)?;
    let arrangement = services
        .deps()
        .storage
        .update_rail(&principal.user_id, body.agents, body.apps)
        .await
        .map_err(|e| fail("Failed to save the rail", e))?;
    Ok(RailResponse { arrangement: Some(arrangement) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(id: &str) -> RailEntry {
        RailEntry::Tile { id: id.into() }
    }

    fn folder(id: &str, tiles: &[&str]) -> RailEntry {
        RailEntry::Folder { id: id.into(), tiles: tiles.iter().map(|t| t.to_string()).collect() }
    }

    fn agents(entries: Vec<RailEntry>) -> RailUpdate {
        RailUpdate { agents: Some(entries), apps: None }
    }

    fn refused(update: &RailUpdate) -> (String, String) {
        match validate(update) {
            Err(ServiceError::Invalid { code, message, .. }) => (code.unwrap_or_default(), message),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_body_naming_no_section_is_refused() {
        assert_eq!(refused(&RailUpdate { agents: None, apps: None }).0, "rail_empty_update");
    }

    #[test]
    fn an_empty_section_is_valid() {
        assert!(validate(&agents(vec![])).is_ok());
    }

    #[test]
    fn a_folder_of_one_tile_and_unknown_ids_are_valid() {
        assert!(validate(&agents(vec![tile("whoever"), folder("f_1", &["solo"])])).is_ok());
    }

    #[test]
    fn an_empty_folder_is_refused() {
        let (code, message) = refused(&agents(vec![folder("f_1", &[])]));
        assert_eq!(code, "rail_invalid");
        assert_eq!(message, "Folder f_1 is empty.");
    }

    #[test]
    fn a_tile_twice_is_refused_even_across_a_folder() {
        let (_, message) = refused(&agents(vec![tile("nancy"), folder("f_1", &["orion", "nancy"])]));
        assert_eq!(message, "Tile nancy appears twice in agents.");
    }

    #[test]
    fn a_folder_twice_is_refused() {
        let (_, message) = refused(&agents(vec![folder("f_1", &["a"]), folder("f_1", &["b"])]));
        assert_eq!(message, "Folder f_1 appears twice in agents.");
    }

    #[test]
    fn bad_ids_are_refused() {
        assert_eq!(refused(&agents(vec![tile("")])).0, "rail_invalid");
        assert_eq!(refused(&agents(vec![tile(&"x".repeat(129))])).0, "rail_invalid");
        assert_eq!(refused(&agents(vec![tile("a\nb")])).0, "rail_invalid");
        assert_eq!(refused(&agents(vec![folder("has space", &["a"])])).0, "rail_invalid");
        assert_eq!(refused(&agents(vec![folder(&"f".repeat(65), &["a"])])).0, "rail_invalid");
    }

    #[test]
    fn a_section_over_the_limit_is_refused() {
        let many = (0..=MAX_ENTRIES).map(|i| tile(&format!("t{i}"))).collect();
        assert_eq!(refused(&agents(many)).0, "rail_invalid");
    }

    #[test]
    fn a_body_over_the_size_limit_is_refused() {
        let wide: Vec<RailEntry> = (0..5)
            .map(|f| RailEntry::Folder {
                id: format!("f_{f}"),
                tiles: (0..500).map(|i| format!("{f}-{i}-{}", "x".repeat(120))).collect(),
            })
            .collect();
        let (_, message) = refused(&RailUpdate { agents: Some(wide), apps: None });
        assert_eq!(message, "The rail is too large.");
    }

    #[test]
    fn the_same_tile_in_agents_and_apps_is_fine() {
        let update = RailUpdate { agents: Some(vec![tile("x")]), apps: Some(vec![tile("x")]) };
        assert!(validate(&update).is_ok());
    }
}
