//! The contract of the reflection is a datum (docs/design/ecs.md §3.14): descriptors written
//! by hand pass the tests of the reader, of the writer and of the fingerprint of the shape.
//! A writer built on the walk alone gives events that the reader turns back into the same
//! value.

use t3dd_base::{AssetId, ColorSpace, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{
    CellCoords, FieldDesc, NumericRange, Reflect, ReflectReader, Reflected, TypeDesc, TypeKind,
    Unit, UnknownFields, ValueEvent as E, ValueKind, ValueVisitor, VariantDesc, shape_hash,
};

use crate::Outcome;
use crate::kinds::kinds_sample;
use crate::reader::spawn_expected;
use crate::types::{Kinds, Spawn};

/// An event that owns its text.
#[derive(Clone, Debug, PartialEq)]
enum Owned {
    TableStart,
    TableEnd,
    Key(&'static str),
    ListStart,
    ListEnd,
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(String),
    Null,
}

impl Owned {
    fn event(&self) -> E<'_> {
        match self {
            Self::TableStart => E::TableStart,
            Self::TableEnd => E::TableEnd,
            Self::Key(key) => E::Key(key),
            Self::ListStart => E::ListStart,
            Self::ListEnd => E::ListEnd,
            Self::Int(value) => E::Int(*value),
            Self::Float(value) => E::Float(*value),
            Self::Bool(value) => E::Bool(*value),
            Self::Text(value) => E::Text(value),
            Self::Null => E::Null,
        }
    }
}

/// What closes each composite the walk opened.
enum Opened {
    /// A wrapper: nothing to close.
    Wrapper,
    /// A table or a list.
    One(Owned),
    /// The table of a variant, and what is inside it.
    Two(Owned, Owned),
    /// An enumeration whose variant is not given yet.
    Pending,
}

/// A writer of events built on the walk and the descriptors alone, in the shapes the reader
/// reads.
#[derive(Default)]
struct Recorder {
    events: Vec<Owned>,
    opened: Vec<Opened>,
}

impl Recorder {
    fn text(&mut self, text: impl ToString) {
        self.events.push(Owned::Text(text.to_string()));
    }
}

impl ValueVisitor for Recorder {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        let opened = match desc.kind {
            TypeKind::Enum => Opened::Pending,
            _ if desc.is_wrapper() => Opened::Wrapper,
            TypeKind::Tuple => {
                self.events.push(Owned::ListStart);
                Opened::One(Owned::ListEnd)
            }
            _ => {
                self.events.push(Owned::TableStart);
                Opened::One(Owned::TableEnd)
            }
        };
        self.opened.push(opened);
    }
    fn variant(&mut self, variant: &'static VariantDesc, _rank: usize) {
        let opened = if variant.fields.is_empty() {
            self.events.push(Owned::Text(variant.name.to_owned()));
            Opened::Wrapper
        } else {
            self.events.push(Owned::TableStart);
            self.events.push(Owned::Key(variant.name));
            if variant.is_wrapper() {
                Opened::One(Owned::TableEnd)
            } else if variant.kind == TypeKind::Tuple {
                self.events.push(Owned::ListStart);
                Opened::Two(Owned::ListEnd, Owned::TableEnd)
            } else {
                self.events.push(Owned::TableStart);
                Opened::Two(Owned::TableEnd, Owned::TableEnd)
            }
        };
        if let Some(last) = self.opened.last_mut() {
            *last = opened;
        }
    }
    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        // A field by rank is named by its rank, which no named field is.
        let named = !field.name.bytes().all(|byte| byte.is_ascii_digit());
        if named {
            self.events.push(Owned::Key(field.name));
        }
    }
    fn end_composite(&mut self) {
        match self.opened.pop() {
            Some(Opened::One(close)) => self.events.push(close),
            Some(Opened::Two(inner, outer)) => {
                self.events.push(inner);
                self.events.push(outer);
            }
            _ => {}
        }
    }
    fn begin_list(&mut self, _count: usize) {
        self.events.push(Owned::ListStart);
    }
    fn end_list(&mut self) {
        self.events.push(Owned::ListEnd);
    }
    fn none(&mut self) {
        self.events.push(Owned::Null);
    }
    fn bool(&mut self, value: bool) {
        self.events.push(Owned::Bool(value));
    }
    fn signed(&mut self, value: i64, _bits: u8) {
        self.events.push(Owned::Int(value));
    }
    fn unsigned(&mut self, value: u64, _bits: u8) {
        match i64::try_from(value) {
            Ok(value) => self.events.push(Owned::Int(value)),
            Err(_) => self.text(value),
        }
    }
    fn float(&mut self, value: f64, _bits: u8) {
        self.events.push(Owned::Float(value));
    }
    fn text(&mut self, value: &str) {
        self.text(value);
    }
    fn name(&mut self, value: &str) {
        self.text(value);
    }
    fn stable_id(&mut self, value: StableId) {
        self.text(value);
    }
    fn entity(&mut self, value: RawHandle) {
        self.text(value);
    }
    fn world_position(&mut self, value: [f64; 3]) {
        self.events.push(Owned::ListStart);
        self.events.extend(value.map(Owned::Float));
        self.events.push(Owned::ListEnd);
    }
    fn asset_ref(&mut self, value: AssetId) {
        self.text(value);
    }
    fn rate(&mut self, value: Rate) {
        self.text(value);
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        let drop_frame = format.is_some_and(|format| format.drop_frame);
        let mut out = [0u8; t3dd_base::TIMECODE_TEXT_BYTES];
        let len = value.write_text(drop_frame, &mut out);
        self.text(String::from_utf8_lossy(&out[..len]));
    }
    fn cell_key(&mut self, value: CellCoords) {
        self.text(value);
    }
    fn text_key(&mut self, value: &str) {
        self.text(value);
    }
}

/// Writes `value` by the walk, then reads it back into `target` by the reader.
fn write_then_read(value: &dyn Reflect, target: &mut dyn Reflect) -> Outcome {
    let mut recorder = Recorder::default();
    value.visit(&mut recorder);
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse);
    for event in &recorder.events {
        reader.push(event.event(), t3dd_reflect::TextSpan::NONE)?;
    }
    reader.finish()?;
    Ok(())
}

#[test]
fn handwritten_desc_passes_reader_tests() -> Outcome {
    // Reader and writer agree on every shape and every kind, by the descriptors alone.
    let spawn = spawn_expected();
    let mut back = Spawn::default();
    write_then_read(&spawn, &mut back)?;
    assert_eq!(back, spawn);
    let kinds = kinds_sample()?;
    let mut back = Kinds::default();
    write_then_read(&kinds, &mut back)?;
    assert_eq!(back, kinds);
    for shape in [
        crate::types::Shape::Empty,
        crate::types::Shape::Circle(1.5),
        crate::types::Shape::Segment(1.0, 2.0),
    ] {
        let mut back = crate::types::Shape::Sphere { radius: 9.0 };
        write_then_read(&shape, &mut back)?;
        assert_eq!(back, shape);
    }
    // The fingerprint written by hand is the one the constructors compute.
    let desc = Spawn::TYPE_DESC;
    assert_eq!(
        desc.shape_hash,
        shape_hash(desc.kind, desc.value_kind, desc.fields, desc.variants)
    );
    assert_eq!(desc.version, 2);
    assert_eq!(desc.aliases, ["test.old_spawn"]);
    Ok(())
}

/// The fingerprint of a structure of one field.
fn one_field(field: &'static [FieldDesc]) -> u64 {
    shape_hash(TypeKind::Struct, ValueKind::Composite, field, &[])
}

const BASE: &[FieldDesc] = &[FieldDesc::of::<f32>("speed").with_unit(Unit::MeterPerSecond)];
const RENAMED: &[FieldDesc] = &[FieldDesc::of::<f32>("pace").with_unit(Unit::MeterPerSecond)];
const ALIASED: &[FieldDesc] = &[FieldDesc::of::<f32>("speed")
    .with_aliases(&["pace"])
    .with_unit(Unit::MeterPerSecond)];
const RETYPED: &[FieldDesc] = &[FieldDesc::of::<f64>("speed").with_unit(Unit::MeterPerSecond)];
const REUNITED: &[FieldDesc] = &[FieldDesc::of::<f32>("speed").with_unit(Unit::Meter)];
const RECOLORED: &[FieldDesc] = &[FieldDesc::of::<f32>("speed")
    .with_unit(Unit::MeterPerSecond)
    .with_color_space(ColorSpace::Srgb)];
const BOUNDED: &[FieldDesc] = &[FieldDesc::of::<f32>("speed")
    .with_unit(Unit::MeterPerSecond)
    .with_range(NumericRange::Float { min: 0.0, max: 1.0 })
    .with_length(1, 2)
    .with_pattern("^x$")];

#[test]
fn the_shape_changes_with_names_kinds_and_units_only() {
    let base = one_field(BASE);
    assert_eq!(base, one_field(BASE));
    for changed in [RENAMED, ALIASED, RETYPED, REUNITED, RECOLORED] {
        assert_ne!(one_field(changed), base, "{:?}", changed[0]);
    }
    // Bounds, patterns and texts are never dangerous for a document.
    assert_eq!(one_field(BOUNDED), base);
    // The shape of a container follows the kind of its item.
    assert_ne!(
        <Vec<f32>>::TYPE_DESC.shape_hash,
        <Vec<f64>>::TYPE_DESC.shape_hash
    );
    assert_ne!(
        <[u8; 2]>::TYPE_DESC.shape_hash,
        <[u8; 3]>::TYPE_DESC.shape_hash
    );
    // A variant counts like a field.
    const ONE: &[VariantDesc] = &[VariantDesc::unit("a")];
    const OTHER: &[VariantDesc] = &[VariantDesc::unit("b")];
    assert_ne!(
        shape_hash(TypeKind::Enum, ValueKind::Composite, &[], ONE),
        shape_hash(TypeKind::Enum, ValueKind::Composite, &[], OTHER)
    );
}
