//! Guesses a project's technologies from its top-level file names and its `package.json`.

use std::collections::HashSet;

use serde::Deserialize;
use serde::de::IgnoredAny;

const PACKAGES: &[(&str, &str)] = &[
    ("next", "Next.js"),
    ("react", "React"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("@angular/core", "Angular"),
    ("@nestjs/core", "NestJS"),
    ("express", "Express"),
    ("electron", "Electron"),
    ("vite", "Vite"),
];

const FILES: &[(&str, &str)] = &[
    ("src-tauri", "Tauri"),
    ("Cargo.toml", "Rust"),
    ("go.mod", "Go"),
    ("pyproject.toml", "Python"),
    ("requirements.txt", "Python"),
    ("setup.py", "Python"),
    ("pom.xml", "Maven"),
    ("gradlew", "Gradle"),
    ("build.gradle", "Gradle"),
    ("build.gradle.kts", "Gradle"),
    ("composer.json", "PHP"),
    ("Gemfile", "Ruby"),
    ("pubspec.yaml", "Dart"),
];

const EXTENSIONS: &[(&str, &str)] = &[(".sln", ".NET"), (".slnx", ".NET"), (".csproj", ".NET")];

const DOCKER_PREFIXES: &[&str] = &["Dockerfile", "docker-compose", "compose.y"];

type Packages = std::collections::HashMap<String, IgnoredAny>;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PackageJson {
    dependencies: Option<Packages>,
    dev_dependencies: Option<Packages>,
}

pub fn detect(file_names: &HashSet<String>, package_json: Option<&str>) -> Vec<String> {
    let mut found: Vec<&str> = Vec::new();

    if let Some(json) = package_json {
        // An invalid manifest still shows that this is a Node.js project.
        let manifest: PackageJson = serde_json::from_str(json).unwrap_or_default();
        let has = |package: &str| {
            [&manifest.dependencies, &manifest.dev_dependencies]
                .into_iter()
                .flatten()
                .any(|packages| packages.contains_key(package))
        };
        found.extend(
            PACKAGES
                .iter()
                .filter(|(package, _)| has(package))
                .map(|(_, label)| label),
        );
        let typescript = has("typescript") || file_names.contains("tsconfig.json");
        found.push(if typescript { "TypeScript" } else { "Node.js" });
    }

    found.extend(
        FILES
            .iter()
            .filter(|(file, _)| file_names.contains(*file))
            .map(|(_, label)| label),
    );
    found.extend(
        EXTENSIONS
            .iter()
            .filter(|(extension, _)| file_names.iter().any(|name| name.ends_with(extension)))
            .map(|(_, label)| label),
    );
    if file_names.iter().any(|name| {
        DOCKER_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
    }) {
        found.push("Docker");
    }

    let mut seen = HashSet::new();
    found.retain(|label| seen.insert(*label));
    found.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect_in(files: &[&str], package_json: Option<&str>) -> Vec<String> {
        detect(
            &files.iter().map(|&name| name.to_owned()).collect(),
            package_json,
        )
    }

    #[test]
    fn recognizes_a_next_js_project() {
        let json =
            r#"{"dependencies":{"next":"1","react":"1"},"devDependencies":{"typescript":"5"}}"#;
        assert_eq!(
            detect_in(&["package.json", "Dockerfile.k3s"], Some(json)),
            ["Next.js", "React", "TypeScript", "Docker"]
        );
    }

    #[test]
    fn each_technology_is_listed_once() {
        assert_eq!(
            detect_in(&["gradlew", "build.gradle", "App.sln", "App.csproj"], None),
            ["Gradle", ".NET"]
        );
    }

    #[test]
    fn a_broken_or_unusual_manifest_is_not_an_error() {
        assert_eq!(
            detect_in(&["package.json"], Some("{ not json")),
            ["Node.js"]
        );
        assert_eq!(
            detect_in(&["package.json"], Some(r#"{"dependencies":null}"#)),
            ["Node.js"]
        );
        assert!(detect_in(&["index.html"], None).is_empty());
    }
}
