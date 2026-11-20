//! The contract of the reflection is a datum (docs/design/ecs.md §3.14): descriptors written
//! by hand pass the tests of the reader, of the writer and of the fingerprint of the shape.
//! A writer built on the walk alone gives events that the reader turns back into the same
//! value.

use t3dd_base::{
    AssetId, ColorSpace, NameKey, Rate, RawHandle, StableId, Timecode, TimecodeFormat,
};
use t3dd_reflect::{
    CellCoords, FieldDesc, NameRule, NumericRange, Reflect, ReflectReader, Reflected,
    TimecodeFormatSource, TypeDesc, TypeKind, Unit, UnknownFields, ValueEvent as E, ValueKind,
    ValueVisitor, VariantDesc, shape_hash,
};

use crate::Outcome;
use crate::kinds::kinds_sample;
use crate::reader::spawn_expected;
use crate::trace::timecode_text;
use crate::types::{FILM, Kinds, Limit, Shape, Spawn};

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
    fn push_text(&mut self, text: impl ToString) {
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
            Err(_) => self.push_text(value),
        }
    }
    fn float(&mut self, value: f64, _bits: u8) {
        self.events.push(Owned::Float(value));
    }
    fn text(&mut self, value: &str) {
        self.push_text(value);
    }
    fn name(&mut self, value: &str) {
        self.push_text(value);
    }
    fn stable_id(&mut self, value: StableId) {
        self.push_text(value);
    }
    fn entity(&mut self, value: RawHandle) {
        self.push_text(value);
    }
    fn world_position(&mut self, value: [f64; 3]) {
        self.events.push(Owned::ListStart);
        self.events.extend(value.map(Owned::Float));
        self.events.push(Owned::ListEnd);
    }
    fn asset_ref(&mut self, value: AssetId) {
        self.push_text(value);
    }
    fn rate(&mut self, value: Rate) {
        self.push_text(value);
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        self.events.push(Owned::Text(timecode_text(value, format)));
    }
    fn cell_key(&mut self, value: CellCoords) {
        self.push_text(value);
    }
    fn text_key(&mut self, value: &str) {
        self.push_text(value);
    }
}

/// Writes `value` by the walk, then reads it back into `target` by the reader.
fn write_then_read(value: &dyn Reflect, target: &mut dyn Reflect) -> Outcome {
    let mut recorder = Recorder::default();
    value.visit(&mut recorder);
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse, NameRule::Intern);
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
    for shape in [Shape::Empty, Shape::Circle(1.5), Shape::Segment(1.0, 2.0)] {
        let mut back = Shape::Sphere { radius: 9.0 };
        write_then_read(&shape, &mut back)?;
        assert_eq!(back, shape);
    }
    // An empty optional value goes and comes back empty, over a full one; inside a
    // wrapper too.
    let empty = Spawn {
        lift: None,
        ..spawn_expected()
    };
    let mut back = Spawn {
        lift: Some(3.0),
        ..Spawn::default()
    };
    write_then_read(&empty, &mut back)?;
    assert_eq!(back, empty);
    let mut back = Limit(Some(4));
    write_then_read(&Limit(None), &mut back)?;
    assert_eq!(back, Limit(None));
    let mut back = Limit(None);
    write_then_read(&Limit(Some(9)), &mut back)?;
    assert_eq!(back, Limit(Some(9)));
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
/// The same field, declared apart.
const BASE_AGAIN: &[FieldDesc] = &[FieldDesc::of::<f32>("speed").with_unit(Unit::MeterPerSecond)];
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

/// A list of texts, and the same list of keys of text.
const TEXTS: &[FieldDesc] = &[FieldDesc::of::<Vec<String>>("lines")];
const KEYS: &[FieldDesc] =
    &[FieldDesc::of::<Vec<String>>("lines").with_value_kind(ValueKind::TextKey)];

/// The format of NTSC, written in a constant.
const NTSC: TimecodeFormat = TimecodeFormat {
    rate: Rate::new_const(30_000, 1001),
    drop_frame: true,
};

/// A time code by each source of its format.
const fn timecode_at(format: TimecodeFormatSource) -> [FieldDesc; 1] {
    [FieldDesc::of::<Timecode>("at").with_value_kind(ValueKind::Timecode { format })]
}
const AT_FILM: &[FieldDesc] = &timecode_at(TimecodeFormatSource::Fixed(FILM));
const AT_NTSC: &[FieldDesc] = &timecode_at(TimecodeFormatSource::Fixed(NTSC));
const AT_FIELD: &[FieldDesc] = &timecode_at(TimecodeFormatSource::Field("format"));
const AT_OTHER_FIELD: &[FieldDesc] = &timecode_at(TimecodeFormatSource::Field("source"));
const AT_UNSET: &[FieldDesc] = &timecode_at(TimecodeFormatSource::Unset);

/// The fingerprint of a color in a space a project names.
fn color_in(space: &str) -> Result<u64, t3dd_base::BaseError> {
    let field = [FieldDesc::of::<[f32; 3]>("color")
        .with_color_space(ColorSpace::Named(NameKey::new(space)?))];
    Ok(shape_hash(
        TypeKind::Struct,
        ValueKind::Composite,
        &field,
        &[],
    ))
}

#[test]
fn the_shape_changes_with_names_kinds_and_units_only() -> Outcome {
    let base = one_field(BASE);
    // The same declaration gives the same fingerprint, wherever it is written.
    assert_eq!(base, one_field(BASE_AGAIN));
    assert_ne!(base, 0);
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
    // The kind of the item of a list counts, its refinement included.
    assert_ne!(one_field(TEXTS), one_field(KEYS));
    // The source of the format of a time code counts.
    let sources = [AT_FILM, AT_NTSC, AT_FIELD, AT_OTHER_FIELD, AT_UNSET].map(one_field);
    for (at, first) in sources.iter().enumerate() {
        for second in &sources[at + 1..] {
            assert_ne!(first, second);
        }
    }
    // A space a project names counts by its name.
    assert_ne!(color_in("studio_log")?, color_in("print_log")?);
    assert_eq!(color_in("studio_log")?, color_in("studio_log")?);
    // A variant counts like a field.
    const ONE: &[VariantDesc] = &[VariantDesc::unit("a")];
    const OTHER: &[VariantDesc] = &[VariantDesc::unit("b")];
    assert_ne!(
        shape_hash(TypeKind::Enum, ValueKind::Composite, &[], ONE),
        shape_hash(TypeKind::Enum, ValueKind::Composite, &[], OTHER)
    );
    Ok(())
}
