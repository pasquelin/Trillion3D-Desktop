//! The two serde adapters of the commands, over serde without any derivation:
//! `ReflectSeed`, which turns the calls of a serde deserializer into the events of
//! `ReflectReader`, and `ValueToSerde`, which serializes a reflected value over the same
//! walk. The value has the shape the reader reads (`crate::reader`). A 64-bit integer is a
//! number when a declared range of its field, or of a wrapper around it, fits within ±2⁵³,
//! and a decimal text otherwise, the same every time (the rule of the commands). A float
//! that is not finite has no text, and is refused.

use core::fmt;

use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{self, Serialize, SerializeMap, SerializeSeq, Serializer};
use t3dd_base::{
    ASSET_ID_TEXT_BYTES, AssetId, DECIMAL_64_BYTES, RATE_TEXT_BYTES, RAW_HANDLE_TEXT_BYTES, Rate,
    RawHandle, STABLE_ID_TEXT_BYTES, StableId, TIMECODE_TEXT_BYTES, Timecode, TimecodeFormat,
    write_signed_decimal, write_unsigned_decimal,
};

use crate::bounds::Ranges;
use crate::cell::{CELL_COORDS_TEXT_BYTES, CellCoords};
use crate::desc::{
    FieldDesc, NumericRange, TimecodeFormatSource, TypeDesc, TypeKind, ValueKind, VariantDesc,
    narrow_to_f32,
};
use crate::error::ReflectError;
use crate::provided::{BITS_32, BITS_64};
use crate::reader::{NameRule, ReadError, ReflectReader, TextSpan, UnknownFields, ValueEvent};
use crate::reflect::{Reflect, current_variant, timecode_format};
use crate::visit::ValueVisitor;

/// The text written in `out`, as a `str`; empty if it were not UTF-8 (never: the forms
/// are ASCII).
fn ascii(out: &[u8]) -> &str {
    core::str::from_utf8(out).unwrap_or_default()
}

// ---- writing ------------------------------------------------------------------------------

/// A reflected value, as serde serializes it.
pub struct ValueToSerde<'a>(pub &'a dyn Reflect);

impl Serialize for ValueToSerde<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Node {
            value: self.0,
            field: None,
            outer: None,
            owner: None,
        }
        .serialize(serializer)
    }
}

/// A value, the field that holds it, the ranges of the wrappers around that field, and the
/// composite that holds the field.
#[derive(Clone, Copy)]
struct Node<'a> {
    value: &'a dyn Reflect,
    field: Option<&'static FieldDesc>,
    outer: Option<NumericRange>,
    owner: Option<(&'a dyn Reflect, &'static [FieldDesc])>,
}

impl<'a> Node<'a> {
    fn of_field(
        value: &'a dyn Reflect,
        field: &'static FieldDesc,
        owner: &'a dyn Reflect,
        fields: &'static [FieldDesc],
    ) -> Self {
        Self {
            value,
            field: Some(field),
            outer: None,
            owner: Some((owner, fields)),
        }
    }

    fn ranges(&self) -> Ranges {
        Ranges::of(self.field, self.outer)
    }

    /// The format of a time code held by this field, or by the items of its list.
    fn timecode_format(&self) -> Option<TimecodeFormat> {
        match self.field.map(|field| field.item_kind) {
            Some(ValueKind::Timecode {
                format: TimecodeFormatSource::Fixed(format),
            }) => Some(format),
            Some(ValueKind::Timecode { format }) => self
                .owner
                .and_then(|(owner, fields)| timecode_format(owner, fields, format)),
            _ => None,
        }
    }

    /// Whether a 64-bit integer of this field is written as a decimal text: unless a range
    /// of the field, or of a wrapper around it, keeps it within ±2⁵³.
    fn wide_as_text(&self) -> bool {
        let ranges = self.ranges();
        ![ranges.outer, ranges.field]
            .into_iter()
            .flatten()
            .any(NumericRange::within_exact_json_integers)
    }
}

/// Serializes the fields of a composite as a map of their names.
fn serialize_named<S: Serializer>(
    serializer: S,
    value: &dyn Reflect,
    fields: &'static [FieldDesc],
) -> Result<S::Ok, S::Error> {
    let mut map = serializer.serialize_map(Some(fields.len()))?;
    for (rank, field) in fields.iter().enumerate() {
        if let Some(child) = value.field(rank) {
            map.serialize_entry(field.name, &Node::of_field(child, field, value, fields))?;
        }
    }
    map.end()
}

/// Serializes the fields of a composite as a list, in order.
fn serialize_ranked<S: Serializer>(
    serializer: S,
    value: &dyn Reflect,
    fields: &'static [FieldDesc],
) -> Result<S::Ok, S::Error> {
    let mut seq = serializer.serialize_seq(Some(fields.len()))?;
    for (rank, field) in fields.iter().enumerate() {
        if let Some(child) = value.field(rank) {
            seq.serialize_element(&Node::of_field(child, field, value, fields))?;
        }
    }
    seq.end()
}

impl Serialize for Node<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = self.value;
        let desc = value.type_desc();
        match (desc.kind, desc.value_kind) {
            (TypeKind::Opaque, ValueKind::Optional) => match value.field(0) {
                Some(inner) => Node {
                    value: inner,
                    ..*self
                }
                .serialize(serializer),
                None => serializer.serialize_none(),
            },
            (TypeKind::Opaque, ValueKind::List { .. }) => {
                let count = value.item_count();
                let mut seq = serializer.serialize_seq(Some(count))?;
                for index in 0..count {
                    if let Some(item) = value.field(index) {
                        seq.serialize_element(&Node {
                            value: item,
                            ..*self
                        })?;
                    }
                }
                seq.end()
            }
            (TypeKind::Opaque, _) => self.serialize_scalar(serializer),
            (TypeKind::Tuple, _) if desc.is_wrapper() => {
                match (value.field(0), desc.fields.first()) {
                    (Some(inner), Some(field)) => Node {
                        outer: self.ranges().entering_wrapper(),
                        ..Node::of_field(inner, field, value, desc.fields)
                    }
                    .serialize(serializer),
                    _ => Err(ser::Error::custom("a wrapper without its field")),
                }
            }
            (TypeKind::Struct, _) => serialize_named(serializer, value, desc.fields),
            (TypeKind::Tuple, _) => serialize_ranked(serializer, value, desc.fields),
            (TypeKind::Enum, _) => {
                let Some(variant) = current_variant(value) else {
                    return Err(ser::Error::custom(
                        "an enumeration without a current variant",
                    ));
                };
                if variant.fields.is_empty() {
                    return serializer.serialize_str(variant.name);
                }
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(variant.name, &VariantBody { value, variant })?;
                map.end()
            }
        }
    }
}

impl Node<'_> {
    /// Serializes a scalar through its walk.
    fn serialize_scalar<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sink = ScalarSink {
            serializer: Some(serializer),
            wide_as_text: self.wide_as_text(),
            format: self.timecode_format(),
            result: None,
        };
        self.value.visit(&mut sink);
        sink.result
            .unwrap_or_else(|| Err(ser::Error::custom("a scalar gave no value")))
    }
}

/// The value of the current variant, inside the map of one key.
struct VariantBody<'a> {
    value: &'a dyn Reflect,
    variant: &'static VariantDesc,
}

impl Serialize for VariantBody<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = self.variant.fields;
        if self.variant.is_wrapper() {
            return match (self.value.field(0), fields.first()) {
                (Some(inner), Some(field)) => {
                    Node::of_field(inner, field, self.value, fields).serialize(serializer)
                }
                _ => Err(ser::Error::custom("a variant without its field")),
            };
        }
        match self.variant.kind {
            TypeKind::Tuple => serialize_ranked(serializer, self.value, fields),
            _ => serialize_named(serializer, self.value, fields),
        }
    }
}

/// Serializes the one scalar a walk gives.
struct ScalarSink<S: Serializer> {
    serializer: Option<S>,
    wide_as_text: bool,
    format: Option<TimecodeFormat>,
    result: Option<Result<S::Ok, S::Error>>,
}

impl<S: Serializer> ScalarSink<S> {
    fn emit(&mut self, serialize: impl FnOnce(S) -> Result<S::Ok, S::Error>) {
        if let Some(serializer) = self.serializer.take() {
            self.result = Some(serialize(serializer));
        }
    }

    fn not_scalar(&mut self) {
        self.emit(|_| Err(ser::Error::custom("not a scalar")));
    }

    fn emit_str(&mut self, value: &str) {
        self.emit(|serializer| serializer.serialize_str(value));
    }

    /// The text form a scalar wrote in `out`.
    fn emit_ascii(&mut self, out: &[u8]) {
        self.emit_str(ascii(out));
    }

    fn not_finite(&mut self) {
        self.emit(|_| Err(ser::Error::custom("a float that is not finite has no text")));
    }
}

impl<S: Serializer> ValueVisitor for ScalarSink<S> {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.not_scalar();
    }
    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}
    fn field(&mut self, _field: &'static FieldDesc, _rank: usize) {}
    fn end_composite(&mut self) {}
    fn begin_list(&mut self, _count: usize) {
        self.not_scalar();
    }
    fn end_list(&mut self) {}
    fn none(&mut self) {
        self.emit(|serializer| serializer.serialize_none());
    }
    fn bool(&mut self, value: bool) {
        self.emit(|serializer| serializer.serialize_bool(value));
    }
    fn signed(&mut self, value: i64, bits: u8) {
        if bits == BITS_64 && self.wide_as_text {
            let mut out = [0u8; DECIMAL_64_BYTES];
            let len = write_signed_decimal(value, &mut out);
            self.emit_ascii(&out[..len]);
        } else {
            self.emit(|serializer| serializer.serialize_i64(value));
        }
    }
    fn unsigned(&mut self, value: u64, bits: u8) {
        if bits == BITS_64 && self.wide_as_text {
            let mut out = [0u8; DECIMAL_64_BYTES];
            let len = write_unsigned_decimal(value, &mut out);
            self.emit_ascii(&out[..len]);
        } else {
            self.emit(|serializer| serializer.serialize_u64(value));
        }
    }
    fn float(&mut self, value: f64, bits: u8) {
        if !value.is_finite() {
            self.not_finite();
        } else if bits == BITS_32 {
            // Widened from an f32 by the walk: narrowing it back is exact.
            let narrow = narrow_to_f32(value);
            self.emit(|serializer| serializer.serialize_f32(narrow));
        } else {
            self.emit(|serializer| serializer.serialize_f64(value));
        }
    }
    fn text(&mut self, value: &str) {
        self.emit_str(value);
    }
    fn name(&mut self, value: &str) {
        self.emit_str(value);
    }
    fn stable_id(&mut self, value: StableId) {
        let mut out = [0u8; STABLE_ID_TEXT_BYTES];
        value.write_text(&mut out);
        self.emit_ascii(&out);
    }
    fn entity(&mut self, value: RawHandle) {
        let mut out = [0u8; RAW_HANDLE_TEXT_BYTES];
        let len = value.write_text(&mut out);
        self.emit_ascii(&out[..len]);
    }
    fn world_position(&mut self, value: [f64; t3dd_math::AXES]) {
        if !value.iter().all(|coordinate| coordinate.is_finite()) {
            return self.not_finite();
        }
        self.emit(|serializer| {
            let mut seq = serializer.serialize_seq(Some(value.len()))?;
            for coordinate in value {
                seq.serialize_element(&coordinate)?;
            }
            seq.end()
        });
    }
    fn asset_ref(&mut self, value: AssetId) {
        let mut out = [0u8; ASSET_ID_TEXT_BYTES];
        value.write_text(&mut out);
        self.emit_ascii(&out);
    }
    fn rate(&mut self, value: Rate) {
        let mut out = [0u8; RATE_TEXT_BYTES];
        let len = value.write_text(&mut out);
        self.emit_ascii(&out[..len]);
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        let drop_frame = self
            .format
            .or(format)
            .is_some_and(|format| format.drop_frame);
        let mut out = [0u8; TIMECODE_TEXT_BYTES];
        let len = value.write_text(drop_frame, &mut out);
        self.emit_ascii(&out[..len]);
    }
    fn cell_key(&mut self, value: CellCoords) {
        let mut out = [0u8; CELL_COORDS_TEXT_BYTES];
        let len = value.write_text(&mut out);
        self.emit_ascii(&out[..len]);
    }
    fn text_key(&mut self, value: &str) {
        self.emit_str(value);
    }
}

// ---- reading ------------------------------------------------------------------------------

/// The seed that reads a value into `target` through `ReflectReader`. Used by reference
/// (`&mut seed`): after a refusal, `error` holds the error of the reader, with the path of
/// the field and what it admits, and `key` the name of the key refused, when the error is
/// about a key; the serde error carries the same text, and the reader of the syntax adds
/// its line and column. Both are cleared at the start of each reading.
pub struct ReflectSeed<'a> {
    /// The value filled, from its value of departure.
    pub target: &'a mut dyn Reflect,
    /// What to do with a field the type does not have.
    pub unknown: UnknownFields<'a>,
    /// What to do with a name: `LookupOnly` for the arguments of a command.
    pub names: NameRule,
    /// The first refusal of the reader.
    pub error: Option<ReadError>,
    /// The name of the key the first refusal is about: an unknown or repeated field.
    /// Empty otherwise.
    pub key: String,
}

impl<'a> ReflectSeed<'a> {
    /// A seed that fills `target`.
    pub fn new(target: &'a mut dyn Reflect, unknown: UnknownFields<'a>, names: NameRule) -> Self {
        Self {
            target,
            unknown,
            names,
            error: None,
            key: String::new(),
        }
    }
}

impl<'de> DeserializeSeed<'de> for &mut ReflectSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.error = None;
        self.key.clear();
        let unknown = match &mut self.unknown {
            UnknownFields::Refuse => UnknownFields::Refuse,
            UnknownFields::Keep(sink) => UnknownFields::Keep(&mut **sink),
        };
        let mut reader =
            ReflectReader::new(&mut *self.target, unknown, self.names).with_one_integer_form();
        let root = reader.root_desc();
        let mut feed = Feed {
            reader: &mut reader,
            error: &mut self.error,
            key: &mut self.key,
            root,
        };
        let read = deserializer.deserialize_any(EventVisitor(&mut feed));
        // Ended even when the document is refused or stops: nothing stays half read.
        let finished = reader.finish();
        read?;
        finished.map_err(|error| {
            self.error.get_or_insert(error);
            de::Error::custom(Named {
                error,
                root,
                key: None,
            })
        })
    }
}

/// A reader error with its path in names, and the key it is about.
struct Named<'k> {
    error: ReadError,
    root: &'static TypeDesc,
    key: Option<&'k str>,
}

impl fmt::Display for Named<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.write_with_names(self.root, f)?;
        match self.key {
            Some(key) => write!(f, " (field `{key}`)"),
            None => Ok(()),
        }
    }
}

/// The reader fed, and where its first error and its key go.
struct Feed<'r, 'a> {
    reader: &'r mut ReflectReader<'a>,
    error: &'r mut Option<ReadError>,
    key: &'r mut String,
    root: &'static TypeDesc,
}

impl Feed<'_, '_> {
    fn push<E: de::Error>(&mut self, event: ValueEvent<'_>) -> Result<(), E> {
        let Err(error) = self.reader.push(event, TextSpan::NONE) else {
            return Ok(());
        };
        let key = match (event, error.error) {
            (ValueEvent::Key(key), ReflectError::NoSuchField | ReflectError::DuplicateField) => {
                Some(key)
            }
            _ => None,
        };
        if self.error.is_none() {
            *self.error = Some(error);
            if let Some(key) = key {
                self.key.clear();
                self.key.push_str(key);
            }
        }
        Err(E::custom(Named {
            error,
            root: self.root,
            key,
        }))
    }
}

/// Turns the calls of a deserializer into events.
struct EventVisitor<'f, 'r, 'a>(&'f mut Feed<'r, 'a>);

/// One value of a list or a map.
struct EventSeed<'f, 'r, 'a>(&'f mut Feed<'r, 'a>);

/// One key of a map.
struct KeySeed<'f, 'r, 'a>(&'f mut Feed<'r, 'a>);

/// Reads a key.
struct KeyVisitor<'f, 'r, 'a>(&'f mut Feed<'r, 'a>);

impl<'de> DeserializeSeed<'de> for EventSeed<'_, '_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(EventVisitor(self.0))
    }
}

impl<'de> DeserializeSeed<'de> for KeySeed<'_, '_, '_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_str(KeyVisitor(self.0))
    }
}

impl<'de> Visitor<'de> for KeyVisitor<'_, '_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the name of a field")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.0.push(ValueEvent::Key(value))
    }
}

impl<'de> Visitor<'de> for EventVisitor<'_, '_, '_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a value")
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<(), E> {
        self.0.push(ValueEvent::Bool(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<(), E> {
        self.0.push(ValueEvent::Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<(), E> {
        match i64::try_from(value) {
            Ok(value) => self.0.push(ValueEvent::Int(value)),
            Err(_) => self.0.push(ValueEvent::Unsigned(value)),
        }
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<(), E> {
        self.0.push(ValueEvent::Float(value))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<(), E> {
        self.0.push(ValueEvent::Text(value))
    }

    fn visit_none<E: de::Error>(self) -> Result<(), E> {
        self.0.push(ValueEvent::Null)
    }

    fn visit_unit<E: de::Error>(self) -> Result<(), E> {
        self.0.push(ValueEvent::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        self.0.push(ValueEvent::ListStart)?;
        while seq.next_element_seed(EventSeed(&mut *self.0))?.is_some() {}
        self.0.push(ValueEvent::ListEnd)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        self.0.push(ValueEvent::TableStart)?;
        while map.next_key_seed(KeySeed(&mut *self.0))?.is_some() {
            map.next_value_seed(EventSeed(&mut *self.0))?;
        }
        self.0.push(ValueEvent::TableEnd)
    }
}
