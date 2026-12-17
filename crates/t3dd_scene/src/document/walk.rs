//! The references to entities inside a value: found and rewritten through the reflection,
//! only for a type that can hold one somewhere (any other type pays nothing). Whether it can
//! is a fact of the freeze of the types (`FrozenTypes::may_hold_references`), read by the
//! sites that hold the freeze and kept by each column of a document from its birth. Both
//! walks are those of the components (`t3dd_ecs::each_entity_reference`,
//! `t3dd_ecs::map_entity_references`): one way to find a reference, one judgment of what to
//! enter, one bound. Both refuse a value whose reference lies deeper than a path can name
//! (`ecs.reflect_path_too_long`): with fresh verdicts, the one that reads refuses exactly the values
//! the one that writes refuses.

use t3dd_base::{FieldPath, RawHandle};
use t3dd_ecs::{
    EcsError, EntityHandle, ReferenceJudgments, each_entity_reference, each_entity_reference_under,
    map_entity_references,
};
use t3dd_reflect::Reflect;

/// Calls `each` with every reference to an entity `value` holds and the path of its field
/// (`target`, `slots.target`; the items of a list share the path of the list), written into
/// `path`, a buffer kept by the caller, through the judged walk of the components: a part
/// that can hold no reference is not entered. The verdicts are kept in `judgments`, which
/// the caller keeps for the values it reads in one pass (the rows of a column). Refused for a
/// reference deeper than a path can name, the references met before it given.
pub(crate) fn each_handle_at(
    value: &dyn Reflect,
    (judgments, path): (&mut ReferenceJudgments, &mut String),
    each: &mut dyn FnMut(RawHandle, &str),
) -> Result<(), EcsError> {
    // A handle of an entity and a handle of a scene are the same word.
    each_entity_reference(value, judgments, path, &mut |held, field| {
        each(held.raw(), field);
    })
}

/// `each_handle_at` of `value`, a part written alone at `under` in the value that holds it:
/// the path down to it counted, so that a reference the walk of the whole value would refuse
/// is refused here, before the part is written (`t3dd_ecs::each_entity_reference_under`).
pub(crate) fn each_handle_under(
    value: &dyn Reflect,
    under: &FieldPath,
    walk: (&mut ReferenceJudgments, &mut String),
    each: &mut dyn FnMut(RawHandle, &str),
) -> Result<(), EcsError> {
    each_entity_reference_under(value, under, walk, &mut |held, field| {
        each(held.raw(), field);
    })
}

/// Rewrites every reference to an entity `value` holds by what `map` gives for it, through
/// the judged walk of the components (`t3dd_ecs::map_entity_references`): a part that can hold
/// no reference is not entered, a list of numbers costs one look at its description. `holds`
/// says whether a value of its type can hold one (`FrozenTypes::may_hold_references`, or the
/// fact its column keeps): when it cannot, nothing is walked. The one place of the crate that
/// renumbers the references of a value. Refused for a reference deeper than a path can name,
/// the references met before it rewritten: a caller that must change all or nothing reads the
/// value first (`each_handle_at`, with fresh verdicts).
pub(crate) fn renumber(
    value: &mut dyn Reflect,
    holds: bool,
    map: &mut dyn FnMut(RawHandle) -> RawHandle,
) -> Result<(), EcsError> {
    if !holds {
        return Ok(());
    }
    #[cfg(test)]
    RENUMBERED.set(RENUMBERED.get().saturating_add(1));
    // A handle of an entity and a handle of a scene are the same word.
    map_entity_references(value, &mut |handle: EntityHandle| {
        EntityHandle::from_raw(map(handle.raw()))
    })
}

/// `each_handle_at` over a value a document holds. Every such value came in through a walk of
/// its references that took it: read from a text by paths, which cannot write a reference
/// deeper than a path, or given whole to `Document::set_component`, which reads its
/// references first and refuses it; its type, frozen, holds no reference that the shape of
/// its types alone puts out of reach of a path (`ecs.md` amendment 42 point (g)); and a
/// document never makes a value deeper, it only copies and renumbers. So this walk is never
/// refused, and it gives every reference: what the index of who refers to whom and the
/// dangling references read. A refusal would be a fault of the document: said by
/// `unexpected_refusal`.
pub(crate) fn each_held_handle(
    value: &dyn Reflect,
    buffers: (&mut ReferenceJudgments, &mut String),
    each: &mut dyn FnMut(RawHandle, &str),
) {
    unexpected_refusal(each_handle_at(value, buffers, each));
}

/// Says a refusal of a walk of the references that the document holds cannot come (a value
/// of a document, or one read before with fresh verdicts): an internal fault, written to the
/// journal in every build, caught by the builds with assertions.
pub(crate) fn unexpected_refusal(walked: Result<(), EcsError>) {
    if let Err(error) = walked {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            "scene.internal_fault: a walk of the references of a value of a document was refused ({}); the references past it were left as they were",
            t3dd_base::HasErrorCode::code(&error).as_str()
        );
        debug_assert!(false, "a value of a document refused: {error}");
    }
}

/// `renumber` over a value a document holds, or a copy of one: never refused, for the reason
/// `each_held_handle` gives; every reference rewritten.
pub(crate) fn renumber_held(
    value: &mut dyn Reflect,
    holds: bool,
    map: &mut dyn FnMut(RawHandle) -> RawHandle,
) {
    unexpected_refusal(renumber(value, holds, map));
}

#[cfg(test)]
std::thread_local! {
    /// The values `renumber` walked on this thread: the walks a test counts.
    pub(crate) static RENUMBERED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}
