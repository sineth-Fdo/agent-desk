use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::text::{InvalidText, validate_description, validate_name};

/// A named group of projects that are used together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Only projects that are currently registered, in no particular order.
    pub project_ids: Vec<String>,
}

/// Everything the user can edit. It is saved as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct WorkspaceDetails {
    pub name: String,
    pub description: String,
    pub project_ids: Vec<String>,
}

impl WorkspaceDetails {
    pub fn validated(mut self) -> Result<Self, InvalidText> {
        self.name = validate_name(&self.name)?;
        self.description = validate_description(&self.description)?;
        self.project_ids.sort();
        self.project_ids.dedup();
        Ok(self)
    }
}
