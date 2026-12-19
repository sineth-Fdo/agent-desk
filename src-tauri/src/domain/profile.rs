use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::text::{InvalidText, validate_name};

/// A selection of a workspace's services that are started together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Profile {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    /// Preselected when the workspace is started. At most one per workspace.
    pub is_default: bool,
    /// Only services whose project is registered and in the workspace.
    pub service_ids: Vec<String>,
}

/// Everything the user can edit. It is saved as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ProfileDetails {
    pub name: String,
    pub is_default: bool,
    pub service_ids: Vec<String>,
}

impl ProfileDetails {
    pub fn validated(mut self) -> Result<Self, InvalidText> {
        self.name = validate_name(&self.name)?;
        self.service_ids.sort();
        self.service_ids.dedup();
        Ok(self)
    }
}
