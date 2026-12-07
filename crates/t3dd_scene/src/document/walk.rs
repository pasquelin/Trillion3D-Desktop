//! The references to entities inside a value: found and rewritten through the reflection,
//! only for a type that can hold one somewhere (any other type pays nothing). Whether it can
//! is a fact of the freeze of the types (`FrozenTypes::may_hold_references`), read by the
//! sites that hold the freeze and kept by each column of a document from its birth.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_ecs::{EntityHandle, map_entity_references};
use t3dd_reflect::{CellCoords, FieldDesc, Reflect, TypeDesc, ValueVisitor, VariantDesc};

use crate::format::WORLD_AXES;

/// Calls `each` with every reference to an entity `value` holds and the path of its field
/// (`target`, `slots.target`; the items of a list share the path of the list), written into
/// `path`, a buffer kept by the caller, with `depths`.
pub(crate) fn each_handle_at(
    value: &dyn Reflect,
    (path, depths): (&mut String, &mut Vec<usize>),
    each: &mut dyn FnMut(RawHandle, &str),
) {
    path.clear();
    depths.clear();
    value.visit(&mut PathHandles { each, path, depths });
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

/// The visitor that gives the references of a walk with the path of their field.
struct PathHandles<'f> {
    each: &'f mut dyn FnMut(RawHandle, &str),
    path: &'f mut String,
    /// The length of the path at the start of each composite open.
    depths: &'f mut Vec<usize>,
}

impl ValueVisitor for PathHandles<'_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.depths.push(self.path.len());
    }
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        let base = self.depths.last().copied().unwrap_or(0);
        self.path.truncate(base);
        if base > 0 {
            self.path.push('.');
        }
        self.path.push_str(field.name);
    }
    fn end_composite(&mut self) {
        let base = self.depths.pop().unwrap_or(0);
        self.path.truncate(base);
    }
    fn begin_list(&mut self, _count: usize) {}
    fn end_list(&mut self) {}
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {}
    fn signed(&mut self, _value: i64, _bits: u8) {}
    fn unsigned(&mut self, _value: u64, _bits: u8) {}
    fn float(&mut self, _value: f64, _bits: u8) {}
    fn text(&mut self, _value: &str) {}
    fn name(&mut self, _value: &str) {}
    fn stable_id(&mut self, _value: StableId) {}
    fn entity(&mut self, value: RawHandle) {
        (self.each)(value, self.path);
    }
    fn world_position(&mut self, _value: [f64; WORLD_AXES]) {}
    fn asset_ref(&mut self, _value: AssetId) {}
    fn rate(&mut self, _value: Rate) {}
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {}
    fn cell_key(&mut self, _value: CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}
