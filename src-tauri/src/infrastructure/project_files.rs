//! Reads project directories. Nothing here writes to a project or runs anything in it.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::domain::env_file::{self, InvalidLine};
use crate::domain::project::ProjectStatus;
use crate::domain::technology;

/// Enough for any real project, and a limit on the work for an unusual directory.
const MAX_ENTRIES: usize = 10_000;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("the path is not absolute")]
    NotAbsolute,
    #[error("the path contains characters that AgentDesk cannot store")]
    NotUnicode,
    #[error("the path does not exist")]
    NotFound,
    #[error("the path is not a directory")]
    NotADirectory,
    #[error("the path is inside a .git directory")]
    InsideGitDirectory,
    #[error("the directory cannot be read: {0}")]
    Inaccessible(io::Error),
}

impl From<io::Error> for PathError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::NotADirectory => Self::NotADirectory,
            _ => Self::Inaccessible(error),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Inspection {
    pub status: ProjectStatus,
    pub git_root: Option<String>,
    pub technologies: Vec<String>,
}

/// Checks that `path` is a readable directory and returns its real location, so the same
/// directory cannot be registered twice through a symlink or `..`.
pub fn resolve_directory(path: &str) -> Result<String, PathError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(PathError::NotAbsolute);
    }
    let path = path.canonicalize()?;
    if path.components().any(|part| part.as_os_str() == ".git") {
        return Err(PathError::InsideGitDirectory);
    }
    fs::read_dir(&path)?;
    to_text(path)
}

/// Paths are stored as text. One that is not valid Unicode is refused, because converting it would
/// silently turn it into a different path.
pub fn to_text(path: PathBuf) -> Result<String, PathError> {
    path.into_os_string()
        .into_string()
        .map_err(|_| PathError::NotUnicode)
}

#[derive(Debug, thiserror::Error)]
pub enum InsideError {
    #[error("it does not exist")]
    NotFound,
    #[error("it is not a directory")]
    NotADirectory,
    #[error("it is not a file")]
    NotAFile,
    #[error("it leads out of the project")]
    Outside,
    #[error("it cannot be read")]
    Unreadable,
    /// Names the last valid variable instead of showing the line, which can contain a secret.
    #[error("the line after {0} is not a valid variable")]
    InvalidLine(String),
}

impl From<io::Error> for InsideError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::NotADirectory => Self::NotADirectory,
            _ => Self::Unreadable,
        }
    }
}

/// The real location of a directory in a project. Symlinks may not lead out of the project.
pub fn resolve_inside(project: &Path, relative: &str) -> Result<PathBuf, InsideError> {
    let path = real_path_inside(project, relative)?;
    if path.is_dir() {
        Ok(path)
    } else {
        Err(InsideError::NotADirectory)
    }
}

fn real_path_inside(project: &Path, relative: &str) -> Result<PathBuf, InsideError> {
    let project = project.canonicalize()?;
    let path = project.join(relative).canonicalize()?;
    if path.starts_with(&project) {
        Ok(path)
    } else {
        Err(InsideError::Outside)
    }
}

/// Reads an environment file in the project. `inherited` looks up variables that it refers to.
pub fn read_env_file(
    project: &Path,
    relative: &str,
    inherited: impl Fn(&str) -> Option<String>,
) -> Result<Vec<(String, String)>, InsideError> {
    let path = real_path_inside(project, relative)?;
    if !path.is_file() {
        return Err(InsideError::NotAFile);
    }
    let mut text = String::new();
    File::open(&path)?
        .take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut text)?;
    env_file::parse(&text, inherited).map_err(|InvalidLine { after }| {
        InsideError::InvalidLine(after.unwrap_or_else(|| "the start".to_owned()))
    })
}

pub fn inspect(path: &Path) -> Inspection {
    match top_level_names(path) {
        Ok(names) => Inspection {
            status: ProjectStatus::Available,
            git_root: git_root(path).map(|root| root.display().to_string()),
            technologies: technology::detect(&names, read_manifest(path).as_deref()),
        },
        Err(error) => Inspection {
            status: match error.kind() {
                ErrorKind::NotFound | ErrorKind::NotADirectory => ProjectStatus::Missing,
                _ => ProjectStatus::Inaccessible,
            },
            git_root: None,
            technologies: Vec::new(),
        },
    }
}

fn top_level_names(path: &Path) -> io::Result<HashSet<String>> {
    Ok(fs::read_dir(path)?
        .take(MAX_ENTRIES)
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect())
}

fn read_manifest(directory: &Path) -> Option<String> {
    let path = directory.join("package.json");
    // Opening a named pipe would block until something writes to it.
    if !fs::metadata(&path).ok()?.is_file() {
        return None;
    }
    let mut json = Vec::new();
    File::open(&path)
        .ok()?
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut json)
        .ok()?;
    Some(String::from_utf8_lossy(&json).into_owned())
}

/// Finds the repository that contains `path`, as Git does, without running Git.
fn git_root(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|directory| {
            let git = directory.join(".git");
            // In a worktree or submodule, `.git` is a file that names the real location.
            git.is_file() || git.join("HEAD").is_file()
        })
        .map(Path::to_owned)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn symlinks_and_dots_resolve_to_one_path() {
        let directory = tempfile::tempdir().unwrap();
        let real = directory.path().canonicalize().unwrap().join("app");
        fs::create_dir(&real).unwrap();
        symlink(&real, directory.path().join("link")).unwrap();
        for path in ["app", "link", "app/../app/"] {
            let given = directory.path().join(path);
            assert_eq!(
                resolve_directory(given.to_str().unwrap()).unwrap(),
                real.to_str().unwrap()
            );
        }
    }

    #[test]
    fn unusable_paths_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("file");
        fs::write(&file, "").unwrap();
        let resolve = |path: &Path| resolve_directory(path.to_str().unwrap());

        assert!(matches!(
            resolve(Path::new("relative")),
            Err(PathError::NotAbsolute)
        ));
        assert!(matches!(resolve_directory(""), Err(PathError::NotAbsolute)));
        assert!(matches!(
            resolve(&directory.path().join("absent")),
            Err(PathError::NotFound)
        ));
        assert!(matches!(resolve(&file), Err(PathError::NotADirectory)));
        assert!(matches!(
            resolve(&file.join("below")),
            Err(PathError::NotADirectory)
        ));
        assert!(matches!(
            resolve_directory("/tmp\0/x"),
            Err(PathError::Inaccessible(_))
        ));
    }

    #[test]
    fn git_internals_are_not_a_project() {
        let directory = tempfile::tempdir().unwrap();
        let hooks = directory.path().join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        for path in [hooks.as_path(), hooks.parent().unwrap()] {
            assert!(matches!(
                resolve_directory(path.to_str().unwrap()),
                Err(PathError::InsideGitDirectory)
            ));
        }
        fs::create_dir(directory.path().join("app.git")).unwrap();
        assert!(resolve_directory(directory.path().join("app.git").to_str().unwrap()).is_ok());
    }

    #[test]
    fn an_unreadable_directory_is_reported() {
        let directory = tempfile::tempdir().unwrap();
        let locked = directory.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&locked).is_ok() {
            return; // Running as root, which can read everything.
        }
        assert!(matches!(
            resolve_directory(locked.to_str().unwrap()),
            Err(PathError::Inaccessible(_))
        ));
        assert_eq!(inspect(&locked).status, ProjectStatus::Inaccessible);
    }

    #[test]
    fn finds_the_repository_around_a_project() {
        let directory = tempfile::tempdir().unwrap();
        let repository = directory.path().join("repo");
        let package = repository.join("packages/app");
        fs::create_dir_all(&package).unwrap();
        assert_eq!(git_root(&package), None);

        // An empty .git directory is not a repository.
        fs::create_dir(repository.join(".git")).unwrap();
        assert_eq!(git_root(&package), None);

        fs::write(repository.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(git_root(&package), Some(repository.clone()));
        assert_eq!(git_root(&repository), Some(repository));

        fs::write(package.join(".git"), "gitdir: /elsewhere\n").unwrap();
        assert_eq!(git_root(&package), Some(package));
    }

    #[test]
    fn paths_in_a_project_cannot_lead_out_of_it() {
        let directory = tempfile::tempdir().unwrap();
        let project = directory.path().join("app");
        fs::create_dir_all(project.join("web")).unwrap();
        fs::write(directory.path().join("secret.env"), "A=1").unwrap();
        symlink(directory.path(), project.join("link")).unwrap();

        let real = project.canonicalize().unwrap();
        assert_eq!(resolve_inside(&project, "").unwrap(), real);
        assert_eq!(resolve_inside(&project, "web").unwrap(), real.join("web"));
        for outside in ["link", "..", "/"] {
            let result = resolve_inside(&project, outside);
            assert!(matches!(result, Err(InsideError::Outside)), "{outside}");
        }
        assert!(matches!(
            read_env_file(&project, "link/secret.env", |_| None),
            Err(InsideError::Outside)
        ));
        assert!(matches!(
            resolve_inside(&project, "absent"),
            Err(InsideError::NotFound)
        ));
        assert!(matches!(
            read_env_file(&project, "web", |_| None),
            Err(InsideError::NotAFile)
        ));
    }

    #[test]
    fn env_files_are_read_without_revealing_their_contents_in_errors() {
        let directory = tempfile::tempdir().unwrap();
        let write = |text: &str| fs::write(directory.path().join(".env"), text).unwrap();
        write("\u{feff}A=1\n# comment\nexport B='two words'\n");
        let variables = read_env_file(directory.path(), ".env", |_| None).unwrap();
        assert_eq!(
            variables,
            [("A", "1"), ("B", "two words")].map(|(k, v)| (k.to_owned(), v.to_owned()))
        );

        write("A=1\nhunter2 is the password\n");
        let error = read_env_file(directory.path(), ".env", |_| None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the line after A is not a valid variable"
        );
    }

    #[test]
    fn a_missing_directory_is_a_status_and_not_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let inspection = inspect(&directory.path().join("gone"));
        assert_eq!(inspection.status, ProjectStatus::Missing);
        assert!(inspection.technologies.is_empty());
    }
}
