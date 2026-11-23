//! A value written by the walk and read back by the reader, through the descriptors alone:
//! from a type written by hand to its derived twin, and back.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{
    CellCoords, FieldDesc, NameRule, Reflect, ReflectReader, TextSpan, TypeDesc, TypeKind,
    UnknownFields, ValueEvent, ValueVisitor, VariantDesc,
};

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
    Unsigned(u64),
    Float(f64),
    Bool(bool),
    Text(String),
    Null,
}

impl Owned {
    fn event(&self) -> ValueEvent<'_> {
        match self {
            Self::TableStart => ValueEvent::TableStart,
            Self::TableEnd => ValueEvent::TableEnd,
            Self::Key(key) => ValueEvent::Key(key),
            Self::ListStart => ValueEvent::ListStart,
            Self::ListEnd => ValueEvent::ListEnd,
            Self::Int(value) => ValueEvent::Int(*value),
            Self::Unsigned(value) => ValueEvent::Unsigned(*value),
            Self::Float(value) => ValueEvent::Float(*value),
            Self::Bool(value) => ValueEvent::Bool(*value),
            Self::Text(value) => ValueEvent::Text(value),
            Self::Null => ValueEvent::Null,
        }
    }
}

/// What closes each composite the walk opened.
enum Opened {
    /// A wrapper, or a variant without data: nothing to close.
    Nothing,
    /// A table or a list.
    One(Owned),
    /// The table of a variant, and what is inside it.
    Two(Owned, Owned),
}

/// A writer of events built on the walk and the descriptors alone, in the shapes the reader
/// reads.
#[derive(Default)]
struct Recorder {
    events: Vec<Owned>,
    opened: Vec<Opened>,
}

impl ValueVisitor for Recorder {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        let opened = match desc.kind {
            TypeKind::Enum => Opened::Nothing,
            _ if desc.is_wrapper() => Opened::Nothing,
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
            Opened::Nothing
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
        if !field.name.bytes().all(|byte| byte.is_ascii_digit()) {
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
        self.events.push(Owned::Unsigned(value));
    }
    fn float(&mut self, value: f64, _bits: u8) {
        self.events.push(Owned::Float(value));
    }
    fn text(&mut self, value: &str) {
        self.events.push(Owned::Text(value.to_owned()));
    }
    fn name(&mut self, value: &str) {
        self.events.push(Owned::Text(value.to_owned()));
    }
    fn stable_id(&mut self, value: StableId) {
        self.events.push(Owned::Text(value.to_string()));
    }
    fn entity(&mut self, value: RawHandle) {
        self.events.push(Owned::Text(value.to_string()));
    }
    fn world_position(&mut self, value: [f64; 3]) {
        self.events.push(Owned::ListStart);
        self.events.extend(value.map(Owned::Float));
        self.events.push(Owned::ListEnd);
    }
    fn asset_ref(&mut self, value: AssetId) {
        self.events.push(Owned::Text(value.to_string()));
    }
    fn rate(&mut self, value: Rate) {
        self.events.push(Owned::Text(value.to_string()));
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        self.events.push(Owned::Text(timecode_text(value, format)));
    }
    fn cell_key(&mut self, value: CellCoords) {
        self.events.push(Owned::Text(value.to_string()));
    }
    fn text_key(&mut self, value: &str) {
        self.events.push(Owned::Text(value.to_owned()));
    }
}

/// Writes `source` by its walk, then reads it into `target` by the reader.
pub fn transfer(source: &dyn Reflect, target: &mut dyn Reflect) -> crate::Outcome {
    let mut recorder = Recorder::default();
    source.visit(&mut recorder);
    let mut reader = ReflectReader::new(target, UnknownFields::Refuse, NameRule::Intern);
    for event in &recorder.events {
        reader.push(event.event(), TextSpan::NONE)?;
    }
    reader.finish()?;
    Ok(())
}
