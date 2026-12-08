//! The references to entities inside a value: found and rewritten through the reflection,
//! only for a type that can hold one somewhere (any other type pays nothing). Whether it can
//! is a fact of the freeze of the types (`FrozenTypes::may_hold_references`), read by the
//! sites that hold the freeze and kept by each column of a document from its birth. Both
//! walks are those of the components (`t3dd_ecs::each_entity_reference`,
//! `t3dd_ecs::map_entity_references`): one way to find a reference, one judgment of what to
//! enter.

use t3dd_base::RawHandle;
use t3dd_ecs::{EntityHandle, ReferenceJudgments, each_entity_reference, map_entity_references};
use t3dd_reflect::Reflect;

/// Calls `each` with every reference to an entity `value` holds and the path of its field
/// (`target`, `slots.target`; the items of a list share the path of the list), written into
/// `path`, a buffer kept by the caller, through the judged walk of the components: a part
/// that can hold no reference is not entered. The verdicts are kept in `judgments`, which
/// the caller keeps for the values it reads in one pass (the rows of a column).
pub(crate) fn each_handle_at(
    value: &dyn Reflect,
    (judgments, path): (&mut ReferenceJudgments, &mut String),
    each: &mut dyn FnMut(RawHandle, &str),
) {
    // A handle of an entity and a handle of a scene are the same word.
    each_entity_reference(value, judgments, path, &mut |held, field| {
        each(held.raw(), field);
    });
}

/// Rewrites every reference to an entity `value` holds by what `map` gives for it, through
/// the judged walk of the components (`t3dd_ecs::map_entity_references`): a part that can hold
/// no reference is not entered, a list of numbers costs one look at its description. `holds`
/// says whether a value of its type can hold one (`FrozenTypes::may_hold_references`, or the
/// fact its column keeps): when it cannot, nothing is walked. The one place of the crate that
/// renumbers the references of a value.
pub(crate) fn renumber(
    value: &mut dyn Reflect,
    holds: bool,
    map: &mut dyn FnMut(RawHandle) -> RawHandle,
) {
    if !holds {
        return;
    }
    #[cfg(test)]
    RENUMBERED.set(RENUMBERED.get().saturating_add(1));
    // A handle of an entity and a handle of a scene are the same word.
    map_entity_references(value, &mut |handle: EntityHandle| {
        EntityHandle::from_raw(map(handle.raw()))
    });
}

#[cfg(test)]
std::thread_local! {
    /// The values `renumber` walked on this thread: the walks a test counts.
    pub(crate) static RENUMBERED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}
