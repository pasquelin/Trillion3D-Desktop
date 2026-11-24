//! The references to entities inside a value: found and rewritten through the reflection,
//! only for a type that holds one somewhere (any other type pays nothing).

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{
    CellCoords, FieldDesc, Reflect, ReflectError, TypeDesc, TypeKind, ValueKind, ValueVisitor,
    VariantDesc,
};

/// Whether a value of `root` can hold a reference to an entity, at any depth; `seen` is a
/// buffer of the walk, kept by the caller.
pub(crate) fn holds_entities(root: &'static TypeDesc, seen: &mut Vec<&'static TypeDesc>) -> bool {
    seen.clear();
    seen.push(root);
    let mut at = 0;
    while let Some(&desc) = seen.get(at) {
        at += 1;
        if desc.value_kind == ValueKind::EntityHandle {
            return true;
        }
        let fields = desc
            .fields
            .iter()
            .chain(desc.variants.iter().flat_map(|variant| variant.fields));
        for field in fields {
            if field.value_kind == ValueKind::EntityHandle
                || field.item_kind == ValueKind::EntityHandle
            {
                return true;
            }
            let inner = field.type_desc();
            if !seen.iter().any(|known| core::ptr::eq(*known, inner)) {
                seen.push(inner);
            }
        }
    }
    false
}

/// Calls `each` with every reference to an entity `value` holds, in the order of its walk.
pub(crate) fn each_handle(value: &dyn Reflect, each: &mut dyn FnMut(RawHandle)) {
    value.visit(&mut Handles { each });
}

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

/// Rewrites every reference to an entity `value` holds by what `map` gives for it.
pub(crate) fn map_handles(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(RawHandle) -> RawHandle,
) -> Result<(), ReflectError> {
    let desc = value.type_desc();
    if desc.value_kind == ValueKind::EntityHandle {
        let mut found = None;
        each_handle(value, &mut |handle| found = Some(handle));
        if let Some(handle) = found {
            value.set_from(&map(handle))?;
        }
        return Ok(());
    }
    let count = match desc.kind {
        TypeKind::Struct | TypeKind::Tuple => desc.fields.len(),
        TypeKind::Enum => value
            .variant_rank()
            .and_then(|rank| desc.variants.get(rank))
            .map_or(0, |variant| variant.fields.len()),
        TypeKind::Opaque => value.item_count(),
    };
    for index in 0..count {
        if let Some(field) = value.field_mut(index) {
            map_handles(field, map)?;
        }
    }
    Ok(())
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
    fn world_position(&mut self, _value: [f64; 3]) {}
    fn asset_ref(&mut self, _value: AssetId) {}
    fn rate(&mut self, _value: Rate) {}
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {}
    fn cell_key(&mut self, _value: CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}

/// The visitor that gives the references of a walk.
struct Handles<'f> {
    each: &'f mut dyn FnMut(RawHandle),
}

impl ValueVisitor for Handles<'_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {}
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static FieldDesc, _rank: usize) {}
    fn end_composite(&mut self) {}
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
        (self.each)(value);
    }
    fn world_position(&mut self, _value: [f64; 3]) {}
    fn asset_ref(&mut self, _value: AssetId) {}
    fn rate(&mut self, _value: Rate) {}
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {}
    fn cell_key(&mut self, _value: CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}
