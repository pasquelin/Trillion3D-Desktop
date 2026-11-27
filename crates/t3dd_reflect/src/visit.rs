//! The one walk of a value, field by field in the order of declaration, with the stable
//! names: what every writer (the scene, the settings, the commands, the network) is built
//! on.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};

use crate::cell::CellCoords;
use crate::desc::{FieldDesc, TypeDesc, VariantDesc};

/// What a walk of a value calls, in order. A structure or a tuple gives
/// `begin_composite`, then for each field `field` and its value, then `end_composite`; an
/// enumeration gives `begin_composite`, `variant`, the fields of the variant, then
/// `end_composite`; a list gives `begin_list`, its items, then `end_list`; an empty
/// optional value gives `none`, a full one its value alone. Each scalar kind has its method.
pub trait ValueVisitor {
    /// A structure, a tuple or an enumeration begins.
    fn begin_composite(&mut self, desc: &'static TypeDesc);
    /// The current variant of the enumeration just begun.
    fn variant(&mut self, variant: &'static VariantDesc, rank: usize);
    /// The next value is the field `field`, at `rank`.
    fn field(&mut self, field: &'static FieldDesc, rank: usize);
    /// The composite ends.
    fn end_composite(&mut self);
    /// A list of `count` items begins.
    fn begin_list(&mut self, count: usize);
    /// The list ends.
    fn end_list(&mut self);
    /// An empty optional value.
    fn none(&mut self);
    /// A boolean.
    fn bool(&mut self, value: bool);
    /// A signed integer of `bits`.
    fn signed(&mut self, value: i64, bits: u8);
    /// An unsigned integer of `bits`.
    fn unsigned(&mut self, value: u64, bits: u8);
    /// A float of `bits`, widened exactly to 64 bits.
    fn float(&mut self, value: f64, bits: u8);
    /// A text.
    fn text(&mut self, value: &str);
    /// An interned name, by its text.
    fn name(&mut self, value: &str);
    /// A stable identity.
    fn stable_id(&mut self, value: StableId);
    /// A reference to an entity.
    fn entity(&mut self, value: RawHandle);
    /// A position in the world.
    fn world_position(&mut self, value: [f64; t3dd_math::AXES]);
    /// The identity of an asset.
    fn asset_ref(&mut self, value: AssetId);
    /// A rational rate.
    fn rate(&mut self, value: Rate);
    /// A time code, with its format when the field says where it comes from.
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>);
    /// The key of a cell.
    fn cell_key(&mut self, value: CellCoords);
    /// A key of text.
    fn text_key(&mut self, value: &str);
}
