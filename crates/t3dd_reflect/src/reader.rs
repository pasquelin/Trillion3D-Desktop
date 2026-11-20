//! The one reader of the meaning of a value, for every format: fed with value events (table
//! and list starts and ends, keys, scalars with their span), it fills a `&mut dyn Reflect`
//! in one pass, from its starting value. The syntax stays with proven readers: the scene
//! translates the events of `toml_parser`, the settings walk the tree of `toml_edit` and
//! their own JSON, the commands go through `ReflectSeed` over `serde_json`.
//!
//! The shape a document gives each kind:
//!
//! | Kind | Shape |
//! |------|-------|
//! | structure | a table of its fields by name (an alias is read only when the name is unknown) |
//! | wrapper (a tuple of one field) | its field, as is |
//! | tuple | a list of its fields, in order |
//! | enumeration | the name of a variant without data, as a text; otherwise a table of one key, the name of the variant, whose value is its field (one by rank), the list of its fields (by rank) or the table of its fields (named) |
//! | list, array, vector, matrix | a list |
//! | optional value | its value, or nothing (`Null`, or an absent key) |
//! | world position | a list of three numbers |
//! | integer | an integer; for 64 bits, also its canonical decimal text |
//! | float | a float, or an integer it holds exactly |
//! | text, name, key of text | a text |
//! | identity, entity, asset, rate, time code, cell | their text form (a rate also as a whole integer) |
//!
//! Strict: a text is never a number, a float never an integer, `"On"` never a boolean.
//! Each error gives the path of the field, what it admits and the span of the value; the
//! reader then skips that value and goes on, so that a document gives one error per wrong
//! entry.
//!
//! A list starts empty and grows by its items, each from its starting value; an item, or
//! the value of an optional value, whose type has none (a reference to an entity, a name,
//! an identity) is made from the scalar read (`Reflected::from_reflected`). A read-only
//! field is loaded like any other: only a write by path refuses it.

use core::fmt;

use t3dd_base::{
    AssetId, BaseError, FieldPath, HasErrorCode, Rate, RawHandle, StableId, Timecode,
    TimecodeFormat,
};
use t3dd_collections::{NameError, intern};
use t3dd_math::WorldPosition;

use crate::bounds::{
    Admitted, Refusal, check_count, check_float, check_signed, check_text, check_unsigned,
};
use crate::cell::CellCoords;
use crate::desc::{
    EXACT_JSON_INTEGER, FieldDesc, LengthRange, NumericRange, TimecodeFormatSource, TypeDesc,
    TypeKind, ValueKind,
};
use crate::error::ReflectError;
use crate::path::{resolve_for_write, write_path_names};
use crate::reflect::{Reflect, timecode_format, value_as, value_as_mut};
use crate::text_form::{is_text_key, read_signed_decimal, read_unsigned_decimal};

/// The form of a key of text, named by its errors.
const TEXT_KEY_FORM: &str = "a key of text: segments of `[a-z][a-z0-9_]*` joined by dots";
/// The form of a 64-bit integer given as a text.
const DECIMAL_FORM: &str = "a canonical decimal integer, `-?(0|[1-9][0-9]*)`";
/// The form of the key of a cell.
const CELL_KEY_FORM: &str = "a cell, `L<level>:<x>,<y>,<z>`";
/// The form of a time code that does not fit its format.
const TIMECODE_IN_FORMAT: &str =
    "a time code of the format of its field, `;` before the images with dropped frame numbers";
/// The form of a name that cannot be interned.
const NAME_FORM: &str = "a name the table of names holds (`name.max_bytes`)";
/// What a rate given as an integer must be.
const WHOLE_RATE_FORM: &str = "a whole rate from 1 to 4294967295 images per second";

/// The widest float of 32 bits, as a 64-bit float: past it, a value does not fit.
const F32_LIMIT: f64 = f32::MAX as f64;
/// The greatest integer a 32-bit float keeps exactly: 2²⁴.
const EXACT_F32_INTEGER: i64 = 1 << 24;
/// The width of a float of 32 bits.
const F32_BITS: u8 = 32;
/// The width of an integer carried as text.
const WIDE_INT_BITS: u8 = 64;

/// Where a value lies in the text read: byte offsets, `start` included, `end` excluded.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TextSpan {
    /// The first byte.
    pub start: usize,
    /// Past the last byte.
    pub end: usize,
}

impl TextSpan {
    /// No position: a reader that does not keep them (`serde_json`).
    pub const NONE: Self = Self { start: 0, end: 0 };

    /// From the start of `self` to the end of `last`.
    pub fn through(self, last: TextSpan) -> Self {
        Self {
            start: self.start,
            end: last.end.max(self.start),
        }
    }
}

/// One event of a value.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ValueEvent<'t> {
    /// A table begins.
    TableStart,
    /// The table ends.
    TableEnd,
    /// The key of the next value of the table.
    Key(&'t str),
    /// A list begins.
    ListStart,
    /// The list ends.
    ListEnd,
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text.
    Text(&'t str),
    /// No value: an empty optional value (`null` of JSON).
    Null,
}

impl ValueEvent<'_> {
    /// Whether the event opens a table or a list.
    fn opens(self) -> bool {
        matches!(self, Self::TableStart | Self::ListStart)
    }

    /// Whether the event closes a table or a list.
    fn closes(self) -> bool {
        matches!(self, Self::TableEnd | Self::ListEnd)
    }

    /// Whether the event can begin a value.
    fn begins_value(self) -> bool {
        !self.closes() && !matches!(self, Self::Key(_))
    }
}

/// Where the fields a type does not have go, when the caller keeps them.
pub trait UnknownSink {
    /// The field `name` of the composite at `path` is unknown; its whole value lies at
    /// `value_span`, which the caller cuts from its text to give it back as it was.
    fn keep(&mut self, path: &FieldPath, name: &str, value_span: TextSpan);
}

/// What the reader does with a field the type does not have.
pub enum UnknownFields<'a> {
    /// Refuses it (`NoSuchField`): the commands.
    Refuse,
    /// Skips its value and gives its span to the sink: the scene, the settings.
    Keep(&'a mut dyn UnknownSink),
}

/// An error of the reader: what, where in the value, where in the text, and what the field
/// admits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ReadError {
    /// What went wrong.
    pub error: ReflectError,
    /// The path of the field, from the value read; marked truncated past its capacity.
    pub path: FieldPath,
    /// The span of the value, or of the key.
    pub span: TextSpan,
    /// What the field admits.
    pub admitted: Admitted,
}

impl ReadError {
    /// Writes the error with the path in names, from the type read (`root`).
    pub fn write_with_names(
        &self,
        root: &'static TypeDesc,
        out: &mut dyn fmt::Write,
    ) -> fmt::Result {
        write!(out, "{}: ", self.error.code())?;
        write_path_names(root, &self.path, out)?;
        write!(out, ": {}", self.error.reason())?;
        write_admitted(self.admitted, out)
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}: {}",
            self.error.code(),
            self.path,
            self.error.reason()
        )?;
        write_admitted(self.admitted, f)
    }
}

impl std::error::Error for ReadError {}

/// Writes what a field admits, after an error.
fn write_admitted(admitted: Admitted, out: &mut dyn fmt::Write) -> fmt::Result {
    match admitted {
        Admitted::Nothing => Ok(()),
        Admitted::Kind(kind) => write!(out, " (expected: {})", kind.label()),
        Admitted::Range(NumericRange::Signed { min, max }) => {
            write!(out, " (admitted: {min}..={max})")
        }
        Admitted::Range(NumericRange::Unsigned { min, max }) => {
            write!(out, " (admitted: {min}..={max})")
        }
        Admitted::Range(NumericRange::Float { min, max }) => {
            write!(out, " (admitted: {min}..={max})")
        }
        Admitted::Length(LengthRange { min, max }) => {
            write!(out, " (admitted length: {min}..={max})")
        }
        Admitted::Pattern(pattern) => write!(out, " (admitted: texts matching `{pattern}`)"),
        Admitted::Form(form) => write!(out, " (expected: {form})"),
    }
}

/// Where the next value goes: its type, its kind, the field that bounds it.
#[derive(Clone, Copy)]
struct Slot {
    desc: &'static TypeDesc,
    kind: ValueKind,
    /// The field whose bounds apply.
    field: Option<&'static FieldDesc>,
    /// Whether the length of the field applies to this value (not to an item of it).
    whole: bool,
    /// The rank of the field in the table that holds it, for a time code to find its format.
    rank: Option<usize>,
    /// The optional values entered since the last step of the path, to reach the value.
    peel: u32,
    /// An item that does not exist yet, of a type without a starting value: made from the
    /// value read and added at the end of the list, at this index.
    append: Option<usize>,
}

impl Slot {
    fn of_field(field: &'static FieldDesc, rank: usize) -> Self {
        Self {
            desc: field.type_desc(),
            kind: field.value_kind,
            field: Some(field),
            whole: true,
            rank: Some(rank),
            peel: 0,
            append: None,
        }
    }

    /// Whether the value is read whole from one scalar event.
    fn is_scalar(&self) -> bool {
        matches!(self.desc.kind, TypeKind::Opaque) && self.desc.value_kind.is_scalar()
    }

    fn range(&self) -> Option<NumericRange> {
        self.field.and_then(|field| field.range)
    }
}

/// The stage of an enumeration given as a table of one key.
#[derive(Clone, Copy)]
enum VariantStage {
    Key,
    Value(usize),
    End,
}

/// What an open frame reads.
enum Shape {
    /// The fields of a structure or of a variant, by name.
    Table {
        fields: &'static [FieldDesc],
        seen_at: usize,
        awaiting: Option<usize>,
        peel: u32,
    },
    /// An enumeration as a table of one key.
    Variant {
        desc: &'static TypeDesc,
        stage: VariantStage,
        peel: u32,
    },
    /// The items of a list.
    Items {
        item: &'static FieldDesc,
        bounds: Option<&'static FieldDesc>,
        next: usize,
        fixed: Option<usize>,
        /// Whether an item past the count was refused already.
        overflowed: bool,
        peel: u32,
    },
    /// The fields of a tuple or of a variant, by rank.
    Ranked {
        fields: &'static [FieldDesc],
        next: usize,
    },
    /// The three coordinates of a world position.
    Position {
        values: [f64; 3],
        count: usize,
        bounds: Option<&'static FieldDesc>,
        peel: u32,
    },
    /// A value passed over: an unknown field, kept or not, or a value refused.
    Skip {
        depth: u32,
        started: bool,
        keep: bool,
    },
}

/// An open frame: what it reads, the steps of the path it pushed, where it began.
struct Frame {
    shape: Shape,
    steps: u32,
    start: TextSpan,
}

/// A time code whose format is the value of a neighbor field: checked when its table ends.
struct PendingTimecode {
    frame: usize,
    rank: usize,
    drop_frame: bool,
    span: TextSpan,
}

/// Where the reader is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Waiting,
    Reading,
    Done,
}

/// The reader. One per value read; it allocates its frames as the value nests.
pub struct ReflectReader<'a> {
    root: &'a mut dyn Reflect,
    root_desc: &'static TypeDesc,
    unknown: UnknownFields<'a>,
    path: FieldPath,
    /// Steps that did not fit in the path: while there are some, nothing can be written.
    overflow: u32,
    frames: Vec<Frame>,
    /// The fields seen in each open table, by words of bits.
    seen: Vec<u64>,
    pending_timecodes: Vec<PendingTimecode>,
    unknown_name: String,
    progress: Progress,
}

impl<'a> ReflectReader<'a> {
    /// A reader that fills `target`, a part of its value of departure, and does with unknown
    /// fields what `unknown` says.
    pub fn new(target: &'a mut dyn Reflect, unknown: UnknownFields<'a>) -> Self {
        let root_desc = target.type_desc();
        Self {
            root: target,
            root_desc,
            unknown,
            path: FieldPath::EMPTY,
            overflow: 0,
            frames: Vec::new(),
            seen: Vec::new(),
            pending_timecodes: Vec::new(),
            unknown_name: String::new(),
            progress: Progress::Waiting,
        }
    }

    /// The type read.
    pub fn root_desc(&self) -> &'static TypeDesc {
        self.root_desc
    }

    /// Reads one event at `span`. An error refuses one value; the reader skips it and goes on.
    pub fn push(&mut self, event: ValueEvent<'_>, span: TextSpan) -> Result<(), ReadError> {
        let Some(top) = self.frames.len().checked_sub(1) else {
            if self.progress == Progress::Done || !event.begins_value() {
                return Err(self.error(
                    Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                    span,
                ));
            }
            self.progress = Progress::Reading;
            let slot = Slot {
                desc: self.root_desc,
                kind: self.root_desc.value_kind,
                field: None,
                whole: true,
                rank: None,
                peel: 0,
                append: None,
            };
            let result = self.begin_value(slot, event, span, 0);
            self.after_value();
            return result;
        };
        match self.frames[top].shape {
            Shape::Skip { .. } => self.push_skip(top, event, span),
            Shape::Table { .. } => self.push_table(top, event, span),
            Shape::Variant { .. } => self.push_variant(top, event, span),
            Shape::Items { .. } => self.push_items(top, event, span),
            Shape::Ranked { .. } => self.push_ranked(top, event, span),
            Shape::Position { .. } => self.push_position(top, event, span),
        }
    }

    /// Ends the reading: the whole value must have been read.
    pub fn finish(self) -> Result<(), ReadError> {
        if self.progress == Progress::Done {
            Ok(())
        } else {
            Err(ReadError {
                error: ReflectError::UnexpectedEvent,
                path: self.error_path(),
                span: TextSpan::NONE,
                admitted: Admitted::Nothing,
            })
        }
    }

    // ---- the path -----------------------------------------------------------------------

    fn push_step(&mut self, rank: usize) {
        let pushed = self.overflow == 0
            && u32::try_from(rank).is_ok_and(|rank| self.path.push(rank).is_ok());
        if !pushed {
            self.overflow += 1;
        }
    }

    fn pop_steps(&mut self, steps: u32) {
        for _ in 0..steps {
            if self.overflow > 0 {
                self.overflow -= 1;
            } else {
                self.path.pop();
            }
        }
    }

    fn error_path(&self) -> FieldPath {
        let mut path = self.path;
        if self.overflow > 0 {
            path.mark_truncated();
        }
        path
    }

    fn error(&self, refusal: Refusal, span: TextSpan) -> ReadError {
        ReadError {
            error: refusal.error,
            path: self.error_path(),
            span,
            admitted: refusal.admitted,
        }
    }

    /// The value at the path, `peel` optional values entered.
    fn target(&mut self, peel: u32) -> Result<&mut dyn Reflect, ReflectError> {
        if self.overflow > 0 {
            return Err(ReflectError::PathTooLong);
        }
        let mut target = resolve_for_write(&mut *self.root, &self.path, false)?;
        for _ in 0..peel {
            target = enter_optional(target)?;
        }
        Ok(target)
    }

    /// Writes with `write` into the value at the path, every full optional value entered.
    fn write(
        &mut self,
        peel: u32,
        write: impl FnOnce(&mut dyn Reflect) -> Result<(), ReflectError>,
    ) -> Result<(), ReflectError> {
        let target = self.target(peel)?;
        write(target)
    }

    // ---- values -------------------------------------------------------------------------

    /// After a value of the root completed, or a frame closed: done when nothing is open.
    fn after_value(&mut self) {
        if self.frames.is_empty() && self.progress == Progress::Reading {
            self.progress = Progress::Done;
        }
    }

    /// Refuses the value that `event` begins: skips the rest of it, pops its steps.
    fn fail(
        &mut self,
        event: ValueEvent<'_>,
        span: TextSpan,
        steps: u32,
        refusal: Refusal,
    ) -> Result<(), ReadError> {
        let error = self.error(refusal, span);
        self.pop_steps(steps);
        self.pass_over(event, span);
        Err(error)
    }

    /// Passes over the rest of the value that `event` begins, when it opens a table or a list.
    fn pass_over(&mut self, event: ValueEvent<'_>, span: TextSpan) {
        if event.opens() {
            self.frames.push(Frame {
                shape: Shape::Skip {
                    depth: 1,
                    started: true,
                    keep: false,
                },
                steps: 0,
                start: span,
            });
        }
    }

    /// Opens a frame for the value that `event` begins.
    fn open(&mut self, shape: Shape, steps: u32, span: TextSpan) -> Result<(), ReadError> {
        self.frames.push(Frame {
            shape,
            steps,
            start: span,
        });
        Ok(())
    }

    /// Begins the value `event` starts, in `slot`; `steps` were pushed for it.
    fn begin_value(
        &mut self,
        mut slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
        mut steps: u32,
    ) -> Result<(), ReadError> {
        loop {
            let desc = slot.desc;
            let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
            if matches!(
                (desc.kind, desc.value_kind),
                (TypeKind::Opaque, ValueKind::Optional)
            ) {
                if event == ValueEvent::Null {
                    let result = self.write(slot.peel, |target| target.resize_items(0));
                    return self.complete(
                        result.map_err(|error| Refusal::new(error, Admitted::Nothing)),
                        span,
                        steps,
                    );
                }
                let Some(item) = desc.item() else {
                    return self.fail(event, span, steps, mismatch);
                };
                let inside = Slot {
                    desc: item.type_desc(),
                    kind: item.value_kind,
                    ..slot
                };
                let empty = match self.target(slot.peel) {
                    Ok(target) => target.item_count() == 0,
                    Err(error) => {
                        return self.fail(
                            event,
                            span,
                            steps,
                            Refusal::new(error, Admitted::Nothing),
                        );
                    }
                };
                if empty && inside.is_scalar() && !event.opens() {
                    // Made from the value read by the `set_from` of the optional value, so
                    // that a scalar without a starting value fills it.
                    slot = inside;
                    continue;
                }
                if empty && let Err(error) = self.write(slot.peel, |target| target.resize_items(1))
                {
                    return self.fail(event, span, steps, Refusal::new(error, Admitted::Nothing));
                }
                slot = Slot {
                    peel: slot.peel + 1,
                    ..inside
                };
                continue;
            }
            if event == ValueEvent::Null {
                return self.fail(event, span, steps, mismatch);
            }
            match desc.kind {
                TypeKind::Tuple if desc.is_wrapper() => {
                    let Some(field) = desc.fields.first() else {
                        return self.fail(event, span, steps, mismatch);
                    };
                    self.push_step(0);
                    steps += 1;
                    slot = Slot::of_field(field, 0);
                    continue;
                }
                TypeKind::Struct => {
                    if event != ValueEvent::TableStart {
                        return self.fail(event, span, steps, mismatch);
                    }
                    let shape = self.table(desc.fields, slot.peel);
                    return self.open(shape, steps, span);
                }
                TypeKind::Tuple => {
                    if event != ValueEvent::ListStart {
                        return self.fail(event, span, steps, mismatch);
                    }
                    return self.open(
                        Shape::Ranked {
                            fields: desc.fields,
                            next: 0,
                        },
                        steps,
                        span,
                    );
                }
                TypeKind::Enum => {
                    return match event {
                        ValueEvent::Text(name) => {
                            let selected = match desc.variant_rank(name) {
                                Some(rank) if desc.variants[rank].fields.is_empty() => self
                                    .write(slot.peel, |target| target.select_variant(rank))
                                    .map_err(|error| Refusal::new(error, Admitted::Nothing)),
                                Some(_) => Err(mismatch),
                                None => {
                                    Err(Refusal::new(ReflectError::NoSuchField, Admitted::Nothing))
                                }
                            };
                            self.complete(selected, span, steps)
                        }
                        ValueEvent::TableStart => self.open(
                            Shape::Variant {
                                desc,
                                stage: VariantStage::Key,
                                peel: slot.peel,
                            },
                            steps,
                            span,
                        ),
                        _ => self.fail(event, span, steps, mismatch),
                    };
                }
                TypeKind::Opaque => {}
            }
            return match desc.value_kind {
                ValueKind::List { fixed } => {
                    if event != ValueEvent::ListStart {
                        return self.fail(event, span, steps, mismatch);
                    }
                    let Some(item) = desc.item() else {
                        return self.fail(event, span, steps, mismatch);
                    };
                    let fixed = fixed.map(|count| usize::try_from(count).unwrap_or(usize::MAX));
                    if fixed.is_none()
                        && let Err(error) = self.write(slot.peel, |target| target.resize_items(0))
                    {
                        return self.fail(
                            event,
                            span,
                            steps,
                            Refusal::new(error, Admitted::Nothing),
                        );
                    }
                    self.open(
                        Shape::Items {
                            item,
                            bounds: slot.field,
                            next: 0,
                            fixed,
                            overflowed: false,
                            peel: slot.peel,
                        },
                        steps,
                        span,
                    )
                }
                ValueKind::WorldPosition => {
                    if event != ValueEvent::ListStart {
                        return self.fail(event, span, steps, mismatch);
                    }
                    self.open(
                        Shape::Position {
                            values: [0.0; 3],
                            count: 0,
                            bounds: slot.field,
                            peel: slot.peel,
                        },
                        steps,
                        span,
                    )
                }
                _ => {
                    if event.opens() {
                        return self.fail(event, span, steps, mismatch);
                    }
                    let read = self.read_scalar(slot, event, span);
                    self.complete(read, span, steps)
                }
            };
        }
    }

    /// A value read whole: reports its refusal at the path, then pops its steps.
    fn complete(
        &mut self,
        result: Result<(), Refusal>,
        span: TextSpan,
        steps: u32,
    ) -> Result<(), ReadError> {
        let result = result.map_err(|refusal| self.error(refusal, span));
        self.pop_steps(steps);
        result
    }

    /// The frame of a table of `fields`, with no field seen.
    fn table(&mut self, fields: &'static [FieldDesc], peel: u32) -> Shape {
        let seen_at = self.seen.len();
        let words = fields.len().div_ceil(u64::BITS as usize);
        self.seen.resize(seen_at + words, 0);
        Shape::Table {
            fields,
            seen_at,
            awaiting: None,
            peel,
        }
    }

    /// Closes the frame at `top`: its seen fields and its steps go.
    fn close(&mut self, top: usize) {
        if let Some(frame) = self.frames.pop() {
            if let Shape::Table { seen_at, .. } = frame.shape {
                self.seen.truncate(seen_at);
            }
            self.pending_timecodes.retain(|pending| pending.frame < top);
            self.pop_steps(frame.steps);
        }
        self.after_value();
    }

    /// Passes over the value of an unknown field, or of a refused value.
    fn push_skip(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Skip {
            mut depth,
            mut started,
            keep,
        } = self.frames[top].shape
        else {
            return Ok(());
        };
        if !started {
            if !event.begins_value() {
                self.frames.pop();
                return Err(self.error(
                    Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                    span,
                ));
            }
            started = true;
            self.frames[top].start = span;
        }
        if event.opens() {
            depth += 1;
        } else if event.closes() {
            depth = depth.saturating_sub(1);
        }
        if depth > 0 {
            self.frames[top].shape = Shape::Skip {
                depth,
                started,
                keep,
            };
            return Ok(());
        }
        let start = self.frames[top].start;
        self.frames.pop();
        if keep && let UnknownFields::Keep(sink) = &mut self.unknown {
            sink.keep(&self.path, &self.unknown_name, start.through(span));
        }
        self.after_value();
        Ok(())
    }

    /// Passes over the next value, kept for the sink when `keep`.
    fn skip_next(&mut self, keep: bool, span: TextSpan) {
        self.frames.push(Frame {
            shape: Shape::Skip {
                depth: 0,
                started: false,
                keep,
            },
            steps: 0,
            start: span,
        });
    }

    fn push_table(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Table {
            fields,
            seen_at,
            awaiting,
            peel,
        } = self.frames[top].shape
        else {
            return Ok(());
        };
        if let Some(rank) = awaiting {
            if !event.begins_value() {
                return Err(self.error(
                    Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                    span,
                ));
            }
            self.frames[top].shape = Shape::Table {
                fields,
                seen_at,
                awaiting: None,
                peel,
            };
            let Some(field) = fields.get(rank) else {
                return Ok(());
            };
            return self.begin_value(Slot::of_field(field, rank), event, span, 1);
        }
        match event {
            ValueEvent::Key(name) => {
                let Some(rank) = crate::desc::field_rank(fields, name) else {
                    return self.unknown_field(name, span);
                };
                let word = seen_at + rank / u64::BITS as usize;
                let bit = 1u64 << (rank % u64::BITS as usize);
                if self.seen[word] & bit != 0 {
                    self.push_step(rank);
                    let error = self.error(
                        Refusal::new(ReflectError::DuplicateField, Admitted::Nothing),
                        span,
                    );
                    self.pop_steps(1);
                    self.skip_next(false, span);
                    return Err(error);
                }
                self.seen[word] |= bit;
                self.push_step(rank);
                self.frames[top].shape = Shape::Table {
                    fields,
                    seen_at,
                    awaiting: Some(rank),
                    peel,
                };
                Ok(())
            }
            ValueEvent::TableEnd => {
                let checked = self.check_pending_timecodes(top, fields, peel);
                self.close(top);
                checked
            }
            _ => Err(self.error(
                Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                span,
            )),
        }
    }

    /// A key the table does not have: refused, or its value kept for the sink.
    fn unknown_field(&mut self, name: &str, span: TextSpan) -> Result<(), ReadError> {
        match self.unknown {
            UnknownFields::Refuse => {
                let error = self.error(
                    Refusal::new(ReflectError::NoSuchField, Admitted::Nothing),
                    span,
                );
                self.skip_next(false, span);
                Err(error)
            }
            UnknownFields::Keep(_) => {
                self.unknown_name.clear();
                self.unknown_name.push_str(name);
                self.skip_next(true, span);
                Ok(())
            }
        }
    }

    /// Checks the time codes of the table at `top` whose format is a neighbor field.
    fn check_pending_timecodes(
        &mut self,
        top: usize,
        fields: &'static [FieldDesc],
        peel: u32,
    ) -> Result<(), ReadError> {
        let mut first_error = None;
        let mut at = 0;
        while at < self.pending_timecodes.len() {
            let pending = &self.pending_timecodes[at];
            at += 1;
            if pending.frame != top {
                continue;
            }
            let (rank, drop_frame, span) = (pending.rank, pending.drop_frame, pending.span);
            let fits = self.target(peel).ok().and_then(|owner| {
                let field = fields.get(rank)?;
                let ValueKind::Timecode { format } = field.value_kind else {
                    return None;
                };
                let format = timecode_format(owner, fields, format)?;
                let timecode = *value_as::<Timecode>(owner.field(rank)?)?;
                Some(timecode_fits(timecode, drop_frame, format))
            });
            if fits == Some(false) && first_error.is_none() {
                self.push_step(rank);
                first_error = Some(self.error(
                    Refusal::new(
                        ReflectError::TextInvalid,
                        Admitted::Form(TIMECODE_IN_FORMAT),
                    ),
                    span,
                ));
                self.pop_steps(1);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn push_variant(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Variant { desc, stage, peel } = self.frames[top].shape else {
            return Ok(());
        };
        let set_stage = |reader: &mut Self, stage| {
            reader.frames[top].shape = Shape::Variant { desc, stage, peel };
        };
        let unexpected = Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing);
        match stage {
            VariantStage::Key => match event {
                ValueEvent::Key(name) => {
                    set_stage(self, VariantStage::End);
                    let Some(rank) = desc.variant_rank(name) else {
                        let error = self.error(
                            Refusal::new(ReflectError::NoSuchField, Admitted::Nothing),
                            span,
                        );
                        self.skip_next(false, span);
                        return Err(error);
                    };
                    let selected = self.write(peel, |target| target.select_variant(rank));
                    if let Err(error) = selected {
                        let error = self.error(Refusal::new(error, Admitted::Nothing), span);
                        self.skip_next(false, span);
                        return Err(error);
                    }
                    self.push_step(rank);
                    self.frames[top].steps += 1;
                    if desc.variants[rank].fields.is_empty() {
                        let error = self.error(
                            Refusal::new(
                                ReflectError::TypeMismatch,
                                Admitted::Kind(ValueKind::Text),
                            ),
                            span,
                        );
                        self.skip_next(false, span);
                        return Err(error);
                    }
                    set_stage(self, VariantStage::Value(rank));
                    Ok(())
                }
                ValueEvent::TableEnd => {
                    let error = self.error(
                        Refusal::new(ReflectError::TooShort, Admitted::Nothing),
                        span,
                    );
                    self.close(top);
                    Err(error)
                }
                _ => Err(self.error(unexpected, span)),
            },
            VariantStage::Value(rank) => {
                if !event.begins_value() {
                    return Err(self.error(unexpected, span));
                }
                set_stage(self, VariantStage::End);
                let variant = &desc.variants[rank];
                let mismatch = Refusal::new(
                    ReflectError::TypeMismatch,
                    Admitted::Kind(ValueKind::Composite),
                );
                if variant.is_wrapper() {
                    let Some(field) = variant.fields.first() else {
                        return self.fail(event, span, 0, mismatch);
                    };
                    self.push_step(0);
                    return self.begin_value(Slot::of_field(field, 0), event, span, 1);
                }
                match (variant.kind, event) {
                    (TypeKind::Tuple, ValueEvent::ListStart) => self.open(
                        Shape::Ranked {
                            fields: variant.fields,
                            next: 0,
                        },
                        0,
                        span,
                    ),
                    (TypeKind::Struct, ValueEvent::TableStart) => {
                        let shape = self.table(variant.fields, 0);
                        self.open(shape, 0, span)
                    }
                    _ => self.fail(event, span, 0, mismatch),
                }
            }
            VariantStage::End => match event {
                ValueEvent::TableEnd => {
                    self.close(top);
                    Ok(())
                }
                _ => {
                    let error =
                        self.error(Refusal::new(ReflectError::TooLong, Admitted::Nothing), span);
                    if matches!(event, ValueEvent::Key(_)) {
                        self.skip_next(false, span);
                    }
                    Err(error)
                }
            },
        }
    }

    fn push_items(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Items {
            item,
            bounds,
            next,
            fixed,
            overflowed,
            peel,
        } = self.frames[top].shape
        else {
            return Ok(());
        };
        let length = bounds.and_then(|field| field.length);
        if event == ValueEvent::ListEnd {
            let start = self.frames[top].start;
            let counted = match fixed {
                Some(count) if next < count => {
                    Err(Refusal::new(ReflectError::TooShort, Admitted::Nothing))
                }
                // Past the count: refused at the first item too many, once.
                _ if overflowed => Ok(()),
                _ => check_count(length, next),
            };
            let result = counted.map_err(|refusal| self.error(refusal, start.through(span)));
            self.close(top);
            return result;
        }
        if !event.begins_value() {
            return Err(self.error(
                Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                span,
            ));
        }
        let past_fixed = fixed.is_some_and(|count| next >= count);
        let past_length =
            length.is_some_and(|length| usize::try_from(length.max).is_ok_and(|max| next >= max));
        self.frames[top].shape = Shape::Items {
            item,
            bounds,
            next: next + 1,
            fixed,
            overflowed: overflowed || past_fixed || past_length,
            peel,
        };
        if past_fixed || past_length {
            self.pass_over(event, span);
            if overflowed {
                // One error for the items too many, not one each.
                return Ok(());
            }
            let admitted = length.map_or(Admitted::Nothing, Admitted::Length);
            return Err(self.error(Refusal::new(ReflectError::TooLong, admitted), span));
        }
        let mut slot = Slot {
            desc: item.type_desc(),
            kind: item.value_kind,
            field: bounds,
            whole: false,
            rank: None,
            peel: 0,
            append: None,
        };
        if fixed.is_none() {
            match self.write(peel, |target| target.resize_items(next + 1)) {
                Ok(()) => {}
                // An item without a starting value, read whole: made from the value read.
                Err(ReflectError::NoDefault) if slot.is_scalar() && !event.opens() => {
                    slot.append = Some(next);
                    slot.peel = peel;
                }
                Err(error) => {
                    return self.fail(event, span, 0, Refusal::new(error, Admitted::Nothing));
                }
            }
        }
        self.push_step(next);
        self.begin_value(slot, event, span, 1)
    }

    fn push_ranked(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Ranked { fields, next } = self.frames[top].shape else {
            return Ok(());
        };
        if event == ValueEvent::ListEnd {
            let start = self.frames[top].start;
            let result = if next < fields.len() {
                Err(self.error(
                    Refusal::new(ReflectError::TooShort, Admitted::Nothing),
                    start.through(span),
                ))
            } else {
                Ok(())
            };
            self.close(top);
            return result;
        }
        if !event.begins_value() {
            return Err(self.error(
                Refusal::new(ReflectError::UnexpectedEvent, Admitted::Nothing),
                span,
            ));
        }
        self.frames[top].shape = Shape::Ranked {
            fields,
            next: next + 1,
        };
        let Some(field) = fields.get(next) else {
            return self.fail(
                event,
                span,
                0,
                Refusal::new(ReflectError::TooLong, Admitted::Nothing),
            );
        };
        self.push_step(next);
        self.begin_value(Slot::of_field(field, next), event, span, 1)
    }

    fn push_position(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Position {
            mut values,
            count,
            bounds,
            peel,
        } = self.frames[top].shape
        else {
            return Ok(());
        };
        let coordinate = match event {
            ValueEvent::Float(value) => value,
            ValueEvent::Int(value) if value.unsigned_abs() <= EXACT_JSON_INTEGER.unsigned_abs() => {
                exact_float(value)
            }
            ValueEvent::ListEnd => {
                let start = self.frames[top].start;
                let result = if count == values.len() {
                    let position = WorldPosition::from_array(values);
                    self.write(peel, |target| target.set_from(&position))
                        .map_err(|error| {
                            self.error(Refusal::new(error, Admitted::Nothing), start.through(span))
                        })
                } else {
                    let error = if count < values.len() {
                        ReflectError::TooShort
                    } else {
                        ReflectError::TooLong
                    };
                    Err(self.error(
                        Refusal::new(error, Admitted::Kind(ValueKind::WorldPosition)),
                        start.through(span),
                    ))
                };
                self.close(top);
                return result;
            }
            _ => {
                let mismatch = Refusal::new(
                    ReflectError::TypeMismatch,
                    Admitted::Kind(ValueKind::Float {
                        bits: WIDE_INT_BITS,
                    }),
                );
                return self.fail(event, span, 0, mismatch);
            }
        };
        if let Some(slot) = values.get_mut(count) {
            *slot = coordinate;
        }
        self.frames[top].shape = Shape::Position {
            values,
            count: count + 1,
            bounds,
            peel,
        };
        check_float(bounds.and_then(|field| field.range), coordinate)
            .map_err(|refusal| self.error(refusal, span))
    }

    // ---- scalars ------------------------------------------------------------------------

    /// Reads the scalar `event` into the value at the path.
    fn read_scalar(
        &mut self,
        slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), Refusal> {
        let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
        match (slot.kind, event) {
            (ValueKind::Bool, ValueEvent::Bool(value)) => self.set(slot, &value),
            (ValueKind::Int { bits, signed }, _) => self.read_int(slot, bits, signed, event),
            (ValueKind::Float { bits }, _) => self.read_float(slot, bits, event),
            (ValueKind::Text, ValueEvent::Text(text)) => {
                self.check_item_text(slot, text)?;
                self.set_text(slot, text)
            }
            (ValueKind::TextKey, ValueEvent::Text(text)) => {
                if !is_text_key(text) {
                    return Err(Refusal::new(
                        ReflectError::TextInvalid,
                        Admitted::Form(TEXT_KEY_FORM),
                    ));
                }
                self.check_item_text(slot, text)?;
                self.set_text(slot, text)
            }
            (ValueKind::Name, ValueEvent::Text(text)) => {
                self.check_item_text(slot, text)?;
                let name = intern(text).map_err(|error| match error {
                    NameError::TooLong { .. } => {
                        Refusal::new(ReflectError::TooLong, Admitted::Form(NAME_FORM))
                    }
                    NameError::TableFull => {
                        Refusal::new(ReflectError::OutOfRange, Admitted::Form(NAME_FORM))
                    }
                })?;
                self.set(slot, &name)
            }
            (ValueKind::StableId, ValueEvent::Text(text)) => {
                let id = StableId::parse(text).map_err(form_refusal)?;
                self.set(slot, &id)
            }
            (ValueKind::EntityHandle, ValueEvent::Text(text)) => {
                let handle = RawHandle::parse(text).map_err(form_refusal)?;
                self.set(slot, &handle)
            }
            (ValueKind::AssetRef, ValueEvent::Text(text)) => {
                let id = AssetId::parse(text).map_err(form_refusal)?;
                self.set(slot, &id)
            }
            (ValueKind::Rate, ValueEvent::Text(text)) => {
                let rate = Rate::parse(text).map_err(form_refusal)?;
                self.set(slot, &rate)
            }
            (ValueKind::Rate, ValueEvent::Int(whole)) => {
                let rate = u32::try_from(whole)
                    .ok()
                    .and_then(|whole| Rate::new(whole, 1).ok())
                    .ok_or(Refusal::new(
                        ReflectError::OutOfRange,
                        Admitted::Form(WHOLE_RATE_FORM),
                    ))?;
                self.set(slot, &rate)
            }
            (ValueKind::Timecode { format }, ValueEvent::Text(text)) => {
                let (timecode, drop_frame) = Timecode::parse(text).map_err(form_refusal)?;
                match format {
                    TimecodeFormatSource::Fixed(format) => {
                        if !timecode_fits(timecode, drop_frame, format) {
                            return Err(Refusal::new(
                                ReflectError::TextInvalid,
                                Admitted::Form(TIMECODE_IN_FORMAT),
                            ));
                        }
                    }
                    TimecodeFormatSource::Field(_) => self.defer_timecode(slot, drop_frame, span),
                    TimecodeFormatSource::Unset => {}
                }
                self.set(slot, &timecode)
            }
            (ValueKind::CellKey, ValueEvent::Text(text)) => {
                let cell = CellCoords::parse(text)
                    .map_err(|error| Refusal::new(error, Admitted::Form(CELL_KEY_FORM)))?;
                self.set(slot, &cell)
            }
            _ => Err(mismatch),
        }
    }

    /// The length (for the whole value) and the pattern of a text.
    fn check_item_text(&self, slot: Slot, text: &str) -> Result<(), Refusal> {
        if slot.whole {
            check_text(slot.field, text)
        } else {
            crate::bounds::check_pattern(slot.field.and_then(|field| field.pattern), text)
        }
    }

    /// Keeps a time code whose format is a neighbor field, to check when its table ends.
    fn defer_timecode(&mut self, slot: Slot, drop_frame: bool, span: TextSpan) {
        let Some(rank) = slot.rank else {
            return;
        };
        let Some(frame) = self.frames.len().checked_sub(1) else {
            return;
        };
        if matches!(self.frames[frame].shape, Shape::Table { .. }) {
            self.pending_timecodes.push(PendingTimecode {
                frame,
                rank,
                drop_frame,
                span,
            });
        }
    }

    fn read_int(
        &mut self,
        slot: Slot,
        bits: u8,
        signed: bool,
        event: ValueEvent<'_>,
    ) -> Result<(), Refusal> {
        let of_type = NumericRange::of_int(bits, signed);
        let out_of_type = Refusal::new(ReflectError::OutOfRange, Admitted::Range(of_type));
        let value: i128 = match event {
            ValueEvent::Int(value) => i128::from(value),
            ValueEvent::Text(text) if bits == WIDE_INT_BITS => {
                let read = if signed {
                    read_signed_decimal(text).map(i128::from)
                } else {
                    read_unsigned_decimal(text).map(i128::from)
                };
                read.ok_or(Refusal::new(
                    ReflectError::TextInvalid,
                    Admitted::Form(DECIMAL_FORM),
                ))?
            }
            _ => {
                return Err(Refusal::new(
                    ReflectError::TypeMismatch,
                    Admitted::Kind(slot.kind),
                ));
            }
        };
        if signed {
            let value = i64::try_from(value).map_err(|_| out_of_type)?;
            if !of_type.contains_signed(value) {
                return Err(out_of_type);
            }
            check_signed(slot.range(), value)?;
            self.set_int(slot, bits, i128::from(value))
        } else {
            let value = u64::try_from(value).map_err(|_| out_of_type)?;
            if !of_type.contains_unsigned(value) {
                return Err(out_of_type);
            }
            check_unsigned(slot.range(), value)?;
            self.set_int(slot, bits, i128::from(value))
        }
    }

    /// Sets an integer checked against its type, in the type of its width and sign.
    fn set_int(&mut self, slot: Slot, bits: u8, value: i128) -> Result<(), Refusal> {
        let signed = matches!(slot.kind, ValueKind::Int { signed: true, .. });
        let out = Refusal::new(
            ReflectError::OutOfRange,
            Admitted::Range(NumericRange::of_int(bits, signed)),
        );
        macro_rules! set_as {
            ($ty:ty) => {{
                let typed = <$ty>::try_from(value).map_err(|_| out)?;
                self.set(slot, &typed)
            }};
        }
        match (bits, signed) {
            (8, true) => set_as!(i8),
            (16, true) => set_as!(i16),
            (32, true) => set_as!(i32),
            (64, true) => set_as!(i64),
            (8, false) => set_as!(u8),
            (16, false) => set_as!(u16),
            (32, false) => set_as!(u32),
            (64, false) => set_as!(u64),
            _ => Err(Refusal::new(
                ReflectError::TypeMismatch,
                Admitted::Kind(slot.kind),
            )),
        }
    }

    fn read_float(&mut self, slot: Slot, bits: u8, event: ValueEvent<'_>) -> Result<(), Refusal> {
        let exact_limit = if bits == F32_BITS {
            EXACT_F32_INTEGER
        } else {
            EXACT_JSON_INTEGER
        };
        let value = match event {
            ValueEvent::Float(value) => value,
            ValueEvent::Int(value) if value.unsigned_abs() <= exact_limit.unsigned_abs() => {
                exact_float(value)
            }
            ValueEvent::Int(_) => {
                return Err(Refusal::new(
                    ReflectError::OutOfRange,
                    Admitted::Range(NumericRange::Signed {
                        min: -exact_limit,
                        max: exact_limit,
                    }),
                ));
            }
            _ => {
                return Err(Refusal::new(
                    ReflectError::TypeMismatch,
                    Admitted::Kind(slot.kind),
                ));
            }
        };
        check_float(slot.range(), value)?;
        if bits == F32_BITS {
            if value.is_finite() && value.abs() > F32_LIMIT {
                return Err(Refusal::new(
                    ReflectError::OutOfRange,
                    Admitted::Range(NumericRange::Float {
                        min: -F32_LIMIT,
                        max: F32_LIMIT,
                    }),
                ));
            }
            self.set(slot, &narrow_to_f32(value))
        } else {
            self.set(slot, &value)
        }
    }

    /// Sets `value`, through the `set_from` of the value at the path; or, for an item to
    /// make, through the `push_item` of its list.
    fn set(&mut self, slot: Slot, value: &dyn Reflect) -> Result<(), Refusal> {
        let written = match slot.append {
            None => self.write(slot.peel, |target| target.set_from(value)),
            Some(index) => {
                // The list is one step above the item.
                self.pop_steps(1);
                let pushed = self.write(slot.peel, |list| list.push_item(value));
                self.push_step(index);
                pushed
            }
        };
        written.map_err(|error| Refusal::new(error, Admitted::Kind(slot.kind)))
    }

    /// Sets a text, in the place of the text at the path when it is a `String`.
    fn set_text(&mut self, slot: Slot, text: &str) -> Result<(), Refusal> {
        if slot.append.is_some() {
            return self.set(slot, &text.to_owned());
        }
        self.write(slot.peel, |target| match value_as_mut::<String>(target) {
            Some(string) => {
                string.clear();
                string.push_str(text);
                Ok(())
            }
            None => target.set_from(&text.to_owned()),
        })
        .map_err(|error| Refusal::new(error, Admitted::Kind(slot.kind)))
    }
}

/// The value inside a full optional value.
fn enter_optional(value: &mut dyn Reflect) -> Result<&mut dyn Reflect, ReflectError> {
    if !matches!(value.type_desc().value_kind, ValueKind::Optional) {
        return Ok(value);
    }
    value.field_mut(0).ok_or(ReflectError::NoSuchField)
}

/// Whether `timecode`, written with or without dropped frame numbers, names an image of
/// `format`.
fn timecode_fits(timecode: Timecode, drop_frame: bool, format: TimecodeFormat) -> bool {
    drop_frame == format.drop_frame && timecode.to_index(format).is_ok()
}

/// The refusal of a text form of the foundation, with the form it expected.
fn form_refusal(error: BaseError) -> Refusal {
    let admitted = match error {
        BaseError::TextInvalid { expected } => Admitted::Form(expected),
        _ => Admitted::Nothing,
    };
    Refusal::new(ReflectError::TextInvalid, admitted)
}

/// An integer that a float holds exactly (checked by the caller, within 2⁵³).
fn exact_float(value: i64) -> f64 {
    // Within ±2⁵³: every such integer is a float, the conversion is exact.
    value as f64
}

/// A float of 64 bits to 32, within the range of 32 bits (checked by the caller), rounded
/// to the nearest.
fn narrow_to_f32(value: f64) -> f32 {
    // Rounded to the nearest 32-bit float; the range is checked before.
    value as f32
}
