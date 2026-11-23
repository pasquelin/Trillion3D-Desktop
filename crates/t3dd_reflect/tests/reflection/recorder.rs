//! A writer of value events built on the walk and the descriptors alone, in the shapes the
//! reader reads: a value written by it and read back by `ReflectReader` comes back the same.
//! Shared by the tests of the reflection (`contract.rs`) and those of the derivation, which
//! carry a value from a type written by hand to its derived twin.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{
    CellCoords, FieldDesc, NameRule, Reflect, ReflectReader, TypeDesc, TypeKind, UnknownFields,
    ValueEvent as E, ValueVisitor, VariantDesc,
};

use crate::Outcome;
use crate::trace::timecode_text;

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
pub fn write_then_read(value: &dyn Reflect, target: &mut dyn Reflect) -> Outcome {
    let mut recorder = Recorder::default();
    value.visit(&mut recorder);
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse, NameRule::Intern);
    for event in &recorder.events {
        reader.push(event.event(), t3dd_reflect::TextSpan::NONE)?;
    }
    reader.finish()?;
    Ok(())
}
