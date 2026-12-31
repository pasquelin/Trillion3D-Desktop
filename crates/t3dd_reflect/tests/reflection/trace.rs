//! A writer built on the walk alone, as the scene and the settings build theirs: it writes
//! a compact trace of what the walk gives, kinds included.

use core::fmt::Write;

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_reflect::{CellCoords, FieldDesc, Reflect, TypeDesc, ValueVisitor, VariantDesc};

/// Where a value is written.
enum Context {
    Composite { first: bool },
    List { first: bool },
}

/// The trace of a walk.
#[derive(Default)]
pub struct Trace {
    out: String,
    contexts: Vec<Context>,
}

/// The trace of `value`.
pub fn trace(value: &dyn Reflect) -> String {
    let mut trace = Trace::default();
    value.visit(&mut trace);
    trace.out
}

/// The text of a time code: a semicolon before the frames when its format drops numbers.
pub fn timecode_text(value: Timecode, format: Option<TimecodeFormat>) -> String {
    let drop_frame = format.is_some_and(|format| format.drop_frame);
    let mut out = [0u8; t3dd_base::TIMECODE_TEXT_BYTES];
    let len = value.write_text(drop_frame, &mut out);
    String::from_utf8_lossy(&out[..len]).into_owned()
}

impl Trace {
    /// A value begins: a comma between two items of a list.
    fn item(&mut self) {
        if let Some(Context::List { first }) = self.contexts.last_mut() {
            if !*first {
                self.out.push(',');
            }
            *first = false;
        }
    }

    fn write(&mut self, text: core::fmt::Arguments<'_>) {
        self.item();
        // Writing into a `String` does not fail.
        let _ = self.out.write_fmt(text);
    }
}

impl ValueVisitor for Trace {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        self.item();
        let _ = write!(self.out, "{}{{", desc.stable_name);
        self.contexts.push(Context::Composite { first: true });
    }
    fn variant(&mut self, variant: &'static VariantDesc, rank: usize) {
        let _ = write!(self.out, "{}#{rank}:", variant.name);
    }
    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        if let Some(Context::Composite { first }) = self.contexts.last_mut() {
            if !*first {
                self.out.push(',');
            }
            *first = false;
        }
        let _ = write!(self.out, "{}=", field.name);
    }
    fn end_composite(&mut self) {
        self.contexts.pop();
        self.out.push('}');
    }
    fn begin_list(&mut self, count: usize) {
        self.item();
        let _ = write!(self.out, "{count}[");
        self.contexts.push(Context::List { first: true });
    }
    fn end_list(&mut self) {
        self.contexts.pop();
        self.out.push(']');
    }
    fn none(&mut self) {
        self.write(format_args!("none"));
    }
    fn bool(&mut self, value: bool) {
        self.write(format_args!("{value}"));
    }
    fn signed(&mut self, value: i64, bits: u8) {
        self.write(format_args!("{value}i{bits}"));
    }
    fn unsigned(&mut self, value: u64, bits: u8) {
        self.write(format_args!("{value}u{bits}"));
    }
    fn float(&mut self, value: f64, bits: u8) {
        self.write(format_args!("{value:?}f{bits}"));
    }
    fn text(&mut self, value: &str) {
        self.write(format_args!("{value:?}"));
    }
    fn name(&mut self, value: &str) {
        self.write(format_args!("name:{value}"));
    }
    fn stable_id(&mut self, value: StableId) {
        self.write(format_args!("id:{value}"));
    }
    fn entity(&mut self, value: RawHandle) {
        self.write(format_args!("entity:{value}"));
    }
    fn world_position(&mut self, value: [f64; 3]) {
        self.write(format_args!("position:{value:?}"));
    }
    fn asset_ref(&mut self, value: AssetId) {
        self.write(format_args!("asset:{value}"));
    }
    fn rate(&mut self, value: Rate) {
        self.write(format_args!("rate:{value}"));
    }
    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        let text = timecode_text(value, format);
        let known = if format.is_some() { "known" } else { "unknown" };
        self.write(format_args!("timecode:{text}({known})"));
    }
    fn cell_key(&mut self, value: CellCoords) {
        self.write(format_args!("cell:{value}"));
    }
    fn text_key(&mut self, value: &str) {
        self.write(format_args!("key:{value}"));
    }
}
