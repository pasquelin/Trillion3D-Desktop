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
/// outside `names` does not count. Modules that require each other in a cycle are refused.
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
    let mut rank = vec![0_usize; names.len()];
    // A longest path has at most as many steps as there are modules: a rank still rising
    // after that many passes is a cycle.
    let mut settled = false;
    for _ in 0..=names.len() {
        let mut changed = false;
        for (module, required) in requires.iter().enumerate() {
            let wanted = required
                .iter()
                .map(|&below| rank[below] + 1)
                .max()
                .unwrap_or(0);
            if wanted > rank[module] {
                rank[module] = wanted;
                changed = true;
            }
        }
        if !changed {
            settled = true;
            break;
        }
    }
    if !settled {
        let cycle: Vec<&str> = names
            .iter()
            .zip(&rank)
            .filter(|(_, rank)| **rank >= names.len())
            .map(|(name, _)| name.as_str())
            .collect();
        return Err(fail(
            codes::CATALOG_INVALID,
            &CYCLE_TEMPLATE,
            vec![("modules", texts(&cycle))],
        ));
    }
    let mut ordered: Vec<(usize, &String)> = rank.into_iter().zip(names).collect();
    ordered.sort();
    Ok(ordered.into_iter().map(|(_, name)| name.clone()).collect())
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
    fn cycle_refused() {
        let mut catalog = sample();
        for module in &mut catalog.modules {
            if module.name == "renderer" {
                module.requires = vec![String::from("sky")];
            }
        }
        let names = vec![String::from("renderer"), String::from("sky")];
        assert_eq!(
            start_order(&names, &catalog).map_err(|error| error.code),
            Err(codes::CATALOG_INVALID)
        );
    }
}
