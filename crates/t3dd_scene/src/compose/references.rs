//! The references to entities inside a value, rewritten for a resolved object: a value of a
//! composition names the objects of its document by their origin identities, which an
//! instance sees through its chain (docs/design/scene.md §3.9). Only a type that can hold a
//! reference somewhere is walked: any other pays nothing.

use t3dd_base::RawHandle;
use t3dd_reflect::{Reflect, ReflectError, TypeDesc, TypeKind, ValueKind};

/// Whether a value of `root` can hold a reference to an entity, at any depth; `seen` is a
/// buffer of the walk, kept by the caller.
pub(crate) fn holds_references(root: &'static TypeDesc, seen: &mut Vec<&'static TypeDesc>) -> bool {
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

/// Rewrites every reference to an entity `value` holds by what `map` gives for it; the first
/// refusal of `map` stops the walk.
pub(crate) fn rewrite_references<E: From<ReflectError>>(
    value: &mut dyn Reflect,
    map: &mut dyn FnMut(RawHandle) -> Result<RawHandle, E>,
) -> Result<(), E> {
    let desc = value.type_desc();
    if desc.value_kind == ValueKind::EntityHandle {
        let mut found = None;
        value.visit(&mut OneHandle(&mut found));
        if let Some(handle) = found {
            value.set_from(&map(handle)?)?;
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
            rewrite_references(field, map)?;
        }
    }
    Ok(())
}

/// The visitor that reads the handle of a reference.
struct OneHandle<'f>(&'f mut Option<RawHandle>);

impl t3dd_reflect::ValueVisitor for OneHandle<'_> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {}
    fn variant(&mut self, _variant: &'static t3dd_reflect::VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static t3dd_reflect::FieldDesc, _rank: usize) {}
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
    fn stable_id(&mut self, _value: t3dd_base::StableId) {}
    fn entity(&mut self, value: RawHandle) {
        *self.0 = Some(value);
    }
    fn world_position(&mut self, _value: [f64; 3]) {}
    fn asset_ref(&mut self, _value: t3dd_base::AssetId) {}
    fn rate(&mut self, _value: t3dd_base::Rate) {}
    fn timecode(
        &mut self,
        _value: t3dd_base::Timecode,
        _format: Option<t3dd_base::TimecodeFormat>,
    ) {
    }
    fn cell_key(&mut self, _value: t3dd_reflect::CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}
