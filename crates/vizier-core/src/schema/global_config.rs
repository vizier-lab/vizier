use serde::{Deserialize, Serialize};

use crate::config::shell::ShellConfig;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(tag = "type", content = "data")]
pub enum GlobalConfigValue {
    Shell(ShellConfig),
    /// The cleanup periods, where the host keeps them in the database (the desktop app).
    Cleanup(crate::schema::cleanup::CleanupSettings),
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct GlobalConfigEntry {
    pub key: String,
    pub value: GlobalConfigValue,
}
