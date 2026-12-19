//! Order of services that depend on each other.

use std::collections::{HashMap, HashSet};

/// For each service, the services it depends on.
pub type Dependencies = HashMap<String, Vec<String>>;

/// The services on a cycle, each depending on the next one. The first is repeated at the end.
#[derive(Debug, PartialEq, Eq)]
pub struct Cycle(pub Vec<String>);

/// Returns `wanted` and everything it depends on, with each service after its dependencies.
pub fn start_order(
    dependencies: &Dependencies,
    wanted: impl IntoIterator<Item = String>,
) -> Result<Vec<String>, Cycle> {
    let mut order = Vec::new();
    let mut done = HashSet::new();
    for id in wanted {
        visit(dependencies, &id, &mut Vec::new(), &mut done, &mut order)?;
    }
    Ok(order)
}

fn visit(
    dependencies: &Dependencies,
    id: &str,
    path: &mut Vec<String>,
    done: &mut HashSet<String>,
    order: &mut Vec<String>,
) -> Result<(), Cycle> {
    if done.contains(id) {
        return Ok(());
    }
    let start = path.iter().position(|visited| visited == id);
    path.push(id.to_owned());
    if let Some(start) = start {
        return Err(Cycle(path.split_off(start)));
    }
    for dependency in dependencies.get(id).into_iter().flatten() {
        visit(dependencies, dependency, path, done, order)?;
    }
    path.pop();
    done.insert(id.to_owned());
    order.push(id.to_owned());
    Ok(())
}

/// Splits `ids` into groups to stop one after another, so that no service loses a dependency while
/// it is still running.
pub fn stop_order(dependencies: &Dependencies, ids: Vec<String>) -> Vec<Vec<String>> {
    let mut remaining = ids;
    let mut groups = Vec::new();
    while !remaining.is_empty() {
        let needed: HashSet<&String> = remaining
            .iter()
            .filter_map(|id| dependencies.get(id))
            .flatten()
            .collect();
        let (later, now): (Vec<_>, Vec<_>) = remaining
            .iter()
            .cloned()
            .partition(|id| needed.contains(id));
        if now.is_empty() {
            // A cycle cannot be saved. If there is one anyway, stopping must still work.
            groups.push(later);
            break;
        }
        groups.push(now);
        remaining = later;
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(edges: &[(&str, &[&str])]) -> Dependencies {
        edges
            .iter()
            .map(|(id, on)| ((*id).into(), on.iter().map(|id| (*id).into()).collect()))
            .collect()
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).into()).collect()
    }

    #[test]
    fn starting_includes_dependencies_first_and_once() {
        let graph = graph(&[
            ("web", &["api", "auth"]),
            ("api", &["db"]),
            ("auth", &["db"]),
        ]);
        let order = start_order(&graph, ids(&["web", "db"])).unwrap();
        assert_eq!(order, ids(&["db", "api", "auth", "web"]));
        assert_eq!(
            start_order(&graph, ids(&["auth"])).unwrap(),
            ids(&["db", "auth"])
        );
    }

    #[test]
    fn a_cycle_is_found_and_named() {
        let graph = graph(&[("a", &["b"]), ("b", &["c"]), ("c", &["b"])]);
        assert_eq!(
            start_order(&graph, ids(&["a"])),
            Err(Cycle(ids(&["b", "c", "b"])))
        );
    }

    #[test]
    fn stopping_goes_from_dependents_to_dependencies() {
        let graph = graph(&[("web", &["api"]), ("api", &["db"]), ("docs", &[])]);
        assert_eq!(
            stop_order(&graph, ids(&["db", "web", "api", "docs"])),
            [ids(&["web", "docs"]), ids(&["api"]), ids(&["db"])]
        );
        let cycle = super::tests::graph(&[("a", &["b"]), ("b", &["a"])]);
        assert_eq!(stop_order(&cycle, ids(&["a", "b"])), [ids(&["a", "b"])]);
    }
}
