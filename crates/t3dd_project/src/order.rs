//! The start order of modules, total and reproducible (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md §3.7): the rank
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
pub(crate) fn start_order<S: AsRef<str>>(
    names: &[S],
    catalog: &ModuleCatalog,
) -> Result<Vec<String>, EngineError> {
    // The places of `names` in the order of the names: a requirement is found by halves.
    let mut by_name: Vec<usize> = (0..names.len()).collect();
    by_name.sort_unstable_by(|&left, &right| names[left].as_ref().cmp(names[right].as_ref()));
    let place_of = |wanted: &str| {
        by_name
            .binary_search_by(|&at| names[at].as_ref().cmp(wanted))
            .ok()
            .map(|found| by_name[found])
    };
    let requires: Vec<Vec<usize>> = names
        .iter()
        .map(|name| {
            catalog
                .module(name.as_ref())
                .map(|module| {
                    module
                        .requires
                        .iter()
                        .filter_map(|required| place_of(required))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    let ranks = ranks(&requires)
        .map_err(|cycle| cycle_error(cycle.iter().map(|&member| names[member].as_ref())))?;
    let mut ordered: Vec<(usize, &str)> = ranks
        .into_iter()
        .zip(names.iter().map(AsRef::as_ref))
        .collect();
    ordered.sort_unstable();
    Ok(ordered
        .into_iter()
        .map(|(_, name)| name.to_owned())
        .collect())
}

/// Refuses a catalogue whose modules require each other in a cycle, naming those of the
/// cycle only. The modules are in the order of their names: a requirement is found by
/// halves, nothing copied.
pub(crate) fn check_no_cycle(catalog: &ModuleCatalog) -> Result<(), EngineError> {
    let modules = catalog.modules();
    let requires: Vec<Vec<usize>> = modules
        .iter()
        .map(|module| {
            module
                .requires
                .iter()
                .filter_map(|required| {
                    modules
                        .binary_search_by(|known| known.name.as_str().cmp(required))
                        .ok()
                })
                .collect()
        })
        .collect();
    ranks(&requires)
        .map(|_| ())
        .map_err(|cycle| cycle_error(cycle.iter().map(|&member| modules[member].name.as_str())))
}

/// The error that names the modules of a cycle.
fn cycle_error<'n>(members: impl Iterator<Item = &'n str>) -> EngineError {
    let cycle: Vec<&str> = members.collect();
    fail(
        codes::CATALOG_INVALID,
        &CYCLE_TEMPLATE,
        vec![("modules", texts(&cycle))],
    )
}

/// The rank of each module of `requires`, which gives the places of the modules each
/// requires; a cycle gives its members.
fn ranks(requires: &[Vec<usize>]) -> Result<Vec<usize>, Vec<usize>> {
    let mut visits = vec![Visit::New; requires.len()];
    let mut path = Vec::new();
    (0..requires.len())
        .map(|at| rank(at, requires, &mut visits, &mut path))
        .collect()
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
        // The whole catalogue, without a list of its names: the first cycle met, its
        // members only.
        assert!(check_no_cycle(&catalog).err().is_some_and(|error| {
            error.code == codes::CATALOG_INVALID && !error.to_string().contains("inspector")
        }));
        assert!(check_no_cycle(&sample()).is_ok());
    }
}
