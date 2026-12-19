use serde::Serialize;
use ts_rs::TS;

/// A registered directory. Everything except `id`, `name` and `path` is read from disk each time,
/// so it always describes the directory as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub status: ProjectStatus,
    /// The repository's top directory. Differs from `path` when the project is part of a larger one.
    pub git_root: Option<String>,
    pub technologies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ProjectStatus {
    Available,
    /// The directory was moved, deleted, or is on a disk that is not mounted.
    Missing,
    /// The directory exists, but this user cannot read it.
    Inaccessible,
}
