//! What happened to an app, pushed to every view of it.
//! Carried on `app.{id}.events`; each topic socket of the app relays what concerns its tab.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AppEvent {
    /// The app database changed: the page, a function or the driver wrote to `tables`.
    DataChanged { app_id: String, tables: Vec<String> },
    /// The app now runs `version`: a save, or a rollback.
    VersionSaved { app_id: String, version: u32 },
    DriverChanged { app_id: String, driver: Option<String> },
    BadgeChanged { app_id: String, badge: Option<i64> },
    LockChanged { app_id: String, locked: bool },
    /// The owner changed its name, icon or description.
    DetailsChanged { app_id: String },
    Removed { app_id: String },
}

impl AppEvent {
    pub fn app_id(&self) -> &str {
        match self {
            Self::DataChanged { app_id, .. }
            | Self::VersionSaved { app_id, .. }
            | Self::DriverChanged { app_id, .. }
            | Self::BadgeChanged { app_id, .. }
            | Self::LockChanged { app_id, .. }
            | Self::DetailsChanged { app_id }
            | Self::Removed { app_id } => app_id,
        }
    }
}
