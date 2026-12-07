//! The references to entities inside a value: found and rewritten through the reflection,
//! only for a type that can hold one somewhere (any other type pays nothing). Whether it can
//! is a fact of the freeze of the types (`FrozenTypes::may_hold_references`), read by the
//! sites that hold the freeze and kept by each column of a document from its birth. A
//! reference is a value of the kind « reference to an entity », an `EntityHandle` or a
//! `RawHandle` (the same word): found so here and by the walk of the components that
//! renumbers them.

use t3dd_base::RawHandle;
use t3dd_ecs::{EntityHandle, map_entity_references};
use t3dd_reflect::{Reflect, TypeDesc, TypeKind, ValueKind, value_as};

/// Calls `each` with every reference to an entity `value` holds and the path of its field
/// (`target`, `slots.target`; the items of a list share the path of the list), written into
/// `path`, a buffer kept by the caller. A list whose items are plain values (numbers, texts)
/// costs one look at its description.
pub(crate) fn each_handle_at(
    value: &dyn Reflect,
    path: &mut String,
    each: &mut dyn FnMut(RawHandle, &str),
) {
    path.clear();
    handles_under(value, path, each);
}

/// The walk of `each_handle_at`, under the path `path`, which it gives back as it found it.
fn handles_under(value: &dyn Reflect, path: &mut String, each: &mut dyn FnMut(RawHandle, &str)) {
    let desc = value.type_desc();
    if desc.value_kind == ValueKind::EntityHandle {
        if let Some(handle) = entity_in(value) {
            each(handle, path);
        }
        return;
    }
    if desc.kind == TypeKind::Opaque {
        // A list or an optional value: its items share its path.
        if desc.item().is_some_and(|item| is_plain(item.type_desc())) {
            return;
        }
        let mut index = 0;
        while let Some(item) = value.field(index) {
            handles_under(item, path, each);
            index += 1;
        }
        return;
    }
    let named = match value.variant_rank() {
        Some(rank) => desc
            .variants
            .get(rank)
            .map_or(&[][..], |variant| variant.fields),
        None => desc.fields,
    };
    let base = path.len();
    for (index, field) in named.iter().enumerate() {
        let Some(inner) = value.field(index) else {
            continue;
        };
        if base > 0 {
            path.push('.');
        }
        path.push_str(field.name);
        handles_under(inner, path, each);
        path.truncate(base);
    }
}

/// The entity `value`, of the kind « reference to an entity », names: an `EntityHandle` or a
/// `RawHandle`, the same word.
fn entity_in(value: &dyn Reflect) -> Option<RawHandle> {
    value_as::<RawHandle>(value)
        .copied()
        .or_else(|| value_as::<EntityHandle>(value).map(|handle| handle.raw()))
}

/// Whether a value of `desc` is plain: no field, no variant, and no reference.
fn is_plain(desc: &'static TypeDesc) -> bool {
    desc.fields.is_empty() && desc.variants.is_empty() && desc.value_kind != ValueKind::EntityHandle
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
