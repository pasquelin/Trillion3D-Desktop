//! A value written by the walk and read back by the reader, through the descriptors alone:
//! from a type written by hand to its derived twin, and back. And the trace of a walk, to
//! compare two values call by call.

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{
    CellCoords, FieldDesc, NameRule, Reflect, ReflectReader, TextSpan, TypeDesc, TypeKind,
    UnknownFields, ValueEvent, ValueVisitor, VariantDesc,
};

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

/// The text of a time code: a semicolon before the frames when its format drops numbers.
fn timecode_text(value: Timecode, format: Option<TimecodeFormat>) -> String {
    let drop_frame = format.is_some_and(|format| format.drop_frame);
    let mut out = [0u8; t3dd_base::TIMECODE_TEXT_BYTES];
    let len = value.write_text(drop_frame, &mut out);
    String::from_utf8_lossy(&out[..len]).into_owned()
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

/// Every call of a walk, in words.
#[derive(Default)]
struct Tracer {
    calls: Vec<String>,
}

impl ValueVisitor for Tracer {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        self.calls.push(format!("begin {}", desc.stable_name));
    }
    fn variant(&mut self, variant: &'static VariantDesc, rank: usize) {
        self.calls.push(format!("variant {} {rank}", variant.name));
    }
    fn field(&mut self, field: &'static FieldDesc, rank: usize) {
        self.calls.push(format!("field {} {rank}", field.name));
    }
    fn end_composite(&mut self) {
        self.calls.push(String::from("end"));
    }
    fn begin_list(&mut self, count: usize) {
        self.calls.push(format!("list {count}"));
    }
    fn end_list(&mut self) {
        self.calls.push(String::from("end list"));
    }
    fn none(&mut self) {
        self.calls.push(String::from("none"));
    }
    fn bool(&mut self, value: bool) {
        self.calls.push(format!("bool {value}"));
    }
    fn signed(&mut self, value: i64, bits: u8) {
        self.calls.push(format!("i{bits} {value}"));
    }
    fn unsigned(&mut self, value: u64, bits: u8) {
        self.calls.push(format!("u{bits} {value}"));
    }
    fn float(&mut self, value: f64, bits: u8) {
        self.calls.push(format!("f{bits} {value:?}"));
    }
    fn text(&mut self, value: &str) {
        self.calls.push(format!("text {value}"));
    }
    fn name(&mut self, value: &str) {
        self.calls.push(format!("name {value}"));
    }
    fn stable_id(&mut self, value: StableId) {
        self.calls.push(format!("stable {value}"));
    }
    fn entity(&mut self, value: RawHandle) {
        self.calls.push(format!("entity {value}"));
    }
    fn world_position(&mut self, value: [f64; 3]) {
        self.calls.push(format!("position {value:?}"));
    }
    fn asset_ref(&mut self, value: AssetId) {
        self.calls.push(format!("asset {value}"));
    }
    fn rate(&mut self, value: Rate) {
        self.calls.push(format!("rate {value}"));
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        self.calls
            .push(format!("timecode {}", timecode_text(value, format)));
    }
    fn cell_key(&mut self, value: CellCoords) {
        self.calls.push(format!("cell {value}"));
    }
    fn text_key(&mut self, value: &str) {
        self.calls.push(format!("text_key {value}"));
    }
}

/// The calls of the walk of `value`.
pub fn trace(value: &dyn Reflect) -> Vec<String> {
    let mut tracer = Tracer::default();
    value.visit(&mut tracer);
    tracer.calls
}
