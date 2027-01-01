//! The check of a pair before it plays again
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, A17.153): the
//! fingerprints of each type of component and of each resource of the simulation of the two worlds,
//! paused at the same step, and what their changes of players gave, compared in a lot of service. A
//! walk of both worlds, once per resume. What is not of the simulation may differ and is not
//! compared: a type `cosmetic`, a resource of the session or of each world.

use std::sync::Arc;

use t3dd_collections::ContentHash;
use t3dd_ecs::{ComponentFilter, IdentityKeys, World};

use super::errors;
use super::link::PairLink;
use crate::step::errors::of_world;
use crate::track::{FrameError, GroupCheck};

/// What an error calls the players, which are no component.
const PLAYERS: &str = "the players";

/// The check of a pair.
pub(super) struct PairCheck(pub(super) Arc<PairLink>);

/// The fingerprint of each type and of each resource of the simulation of `world`, sorted by stable
/// name.
pub(super) fn fingerprints(world: &World) -> Result<Vec<(&'static str, ContentHash)>, FrameError> {
    let mut out = Vec::new();
    fingerprints_into(world, &mut out)?;
    Ok(out)
}

/// `fingerprints`, in the room of `out`, which grows at the first call only.
pub(super) fn fingerprints_into(
    world: &World,
    out: &mut Vec<(&'static str, ContentHash)>,
) -> Result<(), FrameError> {
    let types = world.types();
    out.clear();
    out.resize(types.len(), ("", ContentHash::of(&[])));
    let written = world
        .fingerprint_components(&ComponentFilter::All, IdentityKeys::Layout, out)
        .map_err(|error| of_world(&error))?;
    out.truncate(written.written);
    out.retain(|(name, _)| {
        types
            .type_by_name(name)
            .and_then(|key| types.decl(key))
            .is_ok_and(|decl| !decl.cosmetic)
    });
    world
        .fingerprint_resources(out)
        .map_err(|error| of_world(&error))?;
    out.sort_unstable_by_key(|(name, _)| *name);
    Ok(())
}

/// The names of the types whose fingerprints differ, or that one of the two holds alone; both
/// lists are sorted by name.
pub(super) fn differing(
    left: &[(&'static str, ContentHash)],
    right: &[(&'static str, ContentHash)],
) -> Vec<&'static str> {
    let missing = |of: &[(&'static str, ContentHash)], name: &str| {
        of.binary_search_by_key(&name, |(held, _)| held).is_err()
    };
    let mut names: Vec<&'static str> = left
        .iter()
        .filter(|(name, hash)| {
            !right
                .binary_search_by_key(name, |(held, _)| *held)
                .is_ok_and(|at| right[at].1 == *hash)
        })
        .map(|(name, _)| *name)
        .collect();
    names.extend(
        right
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| missing(left, name)),
    );
    names
}

/// The names of the types by which `worlds` differ.
fn worlds_differ(worlds: &[&World]) -> Result<Vec<&'static str>, FrameError> {
    let [first, others @ ..] = worlds else {
        return Ok(Vec::new());
    };
    let first = fingerprints(first)?;
    let mut names = Vec::new();
    for other in others {
        names.extend(differing(&first, &fingerprints(other)?));
    }
    Ok(names)
}

impl GroupCheck for PairCheck {
    fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError> {
        let mut names = worlds_differ(worlds)?;
        if !self.0.same_players() {
            names.push(PLAYERS);
        }
        if names.is_empty() {
            return Ok(());
        }
        Err(errors::out_of_step(&names.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::differing;
    use t3dd_collections::ContentHash;

    /// Each type that differs is named once, those only one world holds included.
    #[test]
    fn every_differing_type_is_named_once() {
        let hash = |byte: u8| ContentHash::of(&[byte]);
        let left = [("a", hash(1)), ("b", hash(2)), ("c", hash(3))];
        let right = [("a", hash(1)), ("b", hash(9)), ("d", hash(4))];
        assert_eq!(differing(&left, &right), ["b", "c", "d"]);
        assert!(differing(&left, &left).is_empty());
    }
}
