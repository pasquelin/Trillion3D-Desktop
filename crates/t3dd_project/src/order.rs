//! The start order of modules, total and reproducible (docs/design/core.md §3.7): the rank
//! of a module is the length of the longest chain of `requires` down from it; modules start
//! by rising rank, then by name. Never the order of a hash table, never the clock. They stop
//! in the reverse order.

use t3dd_base::{EngineError, MessageTemplate};

use crate::catalog::ModuleCatalog;
use crate::codes;
use crate::error::{fail, texts};

static CYCLE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the modules {modules} require each other in a cycle",
    &["modules"],
    Some("export the catalogue again from a repository whose crate graph passes its checks"),
    Some("project.module.export_catalog"),
);

/// `names` in start order. Each module's `requires` come from `catalog`; a required module
/// outside `names` does not count. Modules that require each other in a cycle (one that
/// requires itself included) are refused, and the error names those of the cycle only.
pub(crate) fn start_order(
    names: &[String],
    catalog: &ModuleCatalog,
) -> Result<Vec<String>, EngineError> {
    let requires: Vec<Vec<usize>> = names
        .iter()
        .map(|name| {
            catalog
                .module(name)
                .map(|module| {
                    module
                        .requires
                        .iter()
                        .filter_map(|required| names.iter().position(|known| known == required))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    let mut visits = vec![Visit::New; names.len()];
    let mut path = Vec::new();
    let mut ordered: Vec<(usize, &String)> = Vec::with_capacity(names.len());
    for (at, name) in names.iter().enumerate() {
        let rank = rank(at, &requires, &mut visits, &mut path).map_err(|cycle| {
            let cycle: Vec<&str> = cycle.iter().map(|&member| names[member].as_str()).collect();
            fail(
                codes::CATALOG_INVALID,
                &CYCLE_TEMPLATE,
                vec![("modules", texts(&cycle))],
            )
        })?;
        ordered.push((rank, name));
    }
    ordered.sort_unstable();
    Ok(ordered.into_iter().map(|(_, name)| name.clone()).collect())
}

/// Where the walk of the requirements is with a module.
#[derive(Clone, Copy)]
enum Visit {
    /// Not met yet.
    New,
    /// On the path being walked: meeting it again closes a cycle.
    Open,
    /// Its rank known.
    Ranked(usize),
}

/// The rank of the module `at`: the length of the longest chain of requirements down from
/// it. `path` holds the modules being walked; a cycle gives its members, in the order they
/// require each other.
fn rank(
    at: usize,
    requires: &[Vec<usize>],
    visits: &mut [Visit],
    path: &mut Vec<usize>,
) -> Result<usize, Vec<usize>> {
    match visits[at] {
        Visit::Ranked(rank) => return Ok(rank),
        Visit::Open => {
            let from = path.iter().position(|&member| member == at).unwrap_or(0);
            return Err(path[from..].to_vec());
        }
        Visit::New => {}
    }
    visits[at] = Visit::Open;
    path.push(at);
    let mut found = 0;
    for &below in &requires[at] {
        found = found.max(rank(below, requires, visits, path)? + 1);
    }
    path.pop();
    visits[at] = Visit::Ranked(found);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::sample;

    #[test]
    fn start_order_by_rank_then_name() -> Result<(), EngineError> {
        let catalog = sample();
        let names: Vec<String> = ["sky", "scene", "inspector", "renderer", "link"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        assert_eq!(
            start_order(&names, &catalog)?,
            ["link", "renderer", "scene", "sky", "inspector"]
        );
        // The same order, whatever the order given.
        let mut reversed = names.clone();
        reversed.reverse();
        assert_eq!(
            start_order(&reversed, &catalog)?,
            start_order(&names, &catalog)?
        );
        Ok(())
    }

    #[test]
    fn cycle_refused_with_its_members_only() {
        let mut catalog = sample();
        for module in &mut catalog.modules {
            if module.name == "renderer" {
                module.requires = vec![String::from("sky")];
            }
        }
        // The inspector requires the sky, in the cycle, but is not in it.
        let names: Vec<String> = ["inspector", "renderer", "sky", "scene"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        let refused = start_order(&names, &catalog)
            .err()
            .map(|error| (error.code, error.to_string()));
        let Some((code, text)) = refused else {
            panic!("the cycle was not refused");
        };
        assert_eq!(code, codes::CATALOG_INVALID);
        assert!(
            text.contains("renderer, sky") || text.contains("sky, renderer"),
            "{text}"
        );
        assert!(
            !text.contains("inspector") && !text.contains("scene"),
            "{text}"
        );
        // A module that requires itself.
        for module in &mut catalog.modules {
            if module.name == "scene" {
                module.requires = vec![String::from("scene")];
            }
        }
        let alone = vec![String::from("scene")];
        assert!(
            start_order(&alone, &catalog)
                .err()
                .is_some_and(|error| error.to_string().contains("scene"))
        );
    }
}
