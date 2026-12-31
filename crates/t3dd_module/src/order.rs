//! The order of the modules present (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7): the rank of a module is the
//! length of the longest path of `requires` up to it; the start goes by rank, then by name;
//! the stop goes the reverse way. Never the order of a hash table, never the clock: the same
//! at each launch.

use t3dd_base::EngineError;

use crate::codes;
use crate::contract::PresentModule;

/// A module present, at its place in the order.
#[derive(Debug)]
pub(crate) struct Placed {
    /// The module.
    pub(crate) present: &'static PresentModule,
    /// The length of the longest path of `requires` up to it.
    pub(crate) rank: u32,
    /// The modules it requires, by their places in the order.
    pub(crate) requires: Vec<usize>,
}

/// What the walk of the requirements knows of a module.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// Not reached yet.
    Unseen,
    /// On the path being walked: reaching it again is a loop.
    OnPath,
    /// Its rank is known.
    Ranked(u32),
}

/// The modules `present` in the order of the start: rank, then name.
///
/// # Errors
///
/// A module given twice (`module.declared_twice`, the module named); a module requires a
/// module not present (`module.requires_unknown`), or the modules require one another in a loop
/// (`module.requires_cycle`); each names the modules.
pub(crate) fn place(present: &[&'static PresentModule]) -> Result<Vec<Placed>, EngineError> {
    // A module given twice, side by side once the names are sorted: one sort, at the launch.
    // The empty name is left to its own refusal (`module.name_empty`), however many give it.
    let mut names: Vec<&str> = present
        .iter()
        .map(|module| module.name.0)
        .filter(|name| !name.is_empty())
        .collect();
    names.sort_unstable();
    if let Some((twice, _)) = names
        .iter()
        .zip(names.iter().skip(1))
        .find(|(name, next)| name == next)
    {
        return Err(EngineError::new(
            codes::DECLARED_TWICE,
            t3dd_base::message!(
                "the module {module} is given twice in the modules present",
                module = *twice;
                hint = "give each module once in the modules present"
            ),
        ));
    }
    // The requirements by the place of each module in `present`.
    let mut needed: Vec<Vec<usize>> = Vec::with_capacity(present.len());
    for module in present {
        let mut indices = Vec::with_capacity(module.requires.len());
        for name in module.requires {
            let Some(at) = present.iter().position(|other| other.name.0 == *name) else {
                return Err(EngineError::new(
                    codes::REQUIRES_UNKNOWN,
                    t3dd_base::message!(
                        "the module {module} requires the module {required}, which this program does not hold",
                        module = module.name.0,
                        required = *name;
                        hint = "take the module {required} in the project, or remove it from the requirements of {module}"
                    ),
                ));
            };
            indices.push(at);
        }
        needed.push(indices);
    }
    let mut walk = vec![Walk::Unseen; present.len()];
    let mut ranks = Vec::with_capacity(present.len());
    for start in 0..present.len() {
        ranks.push(rank_of(start, present, &needed, &mut walk)?);
    }
    let mut order: Vec<usize> = (0..present.len()).collect();
    order.sort_by_key(|&at| (ranks[at], present[at].name.0));
    // The place of each module in the order, by its place in `present`.
    let mut place_of = vec![0; present.len()];
    for (place, &at) in order.iter().enumerate() {
        place_of[at] = place;
    }
    Ok(order
        .iter()
        .map(|&at| {
            let mut requires: Vec<usize> =
                needed[at].iter().map(|&other| place_of[other]).collect();
            requires.sort_unstable();
            requires.dedup();
            Placed {
                present: present[at],
                rank: ranks[at],
                requires,
            }
        })
        .collect())
}

/// The rank of the module at `at`, walked depth first: one more than the highest rank of what
/// it requires, 0 when it requires nothing.
fn rank_of(
    at: usize,
    present: &[&'static PresentModule],
    needed: &[Vec<usize>],
    walk: &mut [Walk],
) -> Result<u32, EngineError> {
    match walk[at] {
        Walk::Ranked(rank) => return Ok(rank),
        Walk::OnPath => {
            return Err(EngineError::new(
                codes::REQUIRES_CYCLE,
                t3dd_base::message!(
                    "the module {module} requires itself through the modules it requires",
                    module = present[at].name.0;
                    hint = "remove one requirement of the loop that goes through {module}"
                ),
            ));
        }
        Walk::Unseen => {}
    }
    walk[at] = Walk::OnPath;
    let mut rank = 0;
    for &required in &needed[at] {
        rank = rank.max(rank_of(required, present, needed, walk)?.saturating_add(1));
    }
    walk[at] = Walk::Ranked(rank);
    Ok(rank)
}
