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
//! | world position | a list of three finite numbers |
//! | integer | an integer; for 64 bits, also its canonical decimal text |
//! | float | a float, `inf` and `-inf` included (never NaN), or an integer it holds exactly |
//! | text, name, key of text | a text |
//! | identity, entity, asset, rate, time code, cell | their text form (a rate also as a whole integer) |
//!
//! Strict: a text is never a number, a float never an integer, `"On"` never a boolean.
//! Each error gives the path of the field, what it admits and the span of the value; the
//! reader then skips that value and goes on, so that a document gives one error per wrong
//! entry; an event out of its place is refused, and the reader goes on after the end of
//! the table or list it was in.
//!
//! A refused value leaves its field as it was before the reading: a variant, an optional
//! value, an item of a list, a coordinate, a time code are written only once accepted (the
//! caller may keep the right entries of a document that holds wrong ones). A time code
//! whose format is a neighbor field is checked when its table ends, and written then; the
//! time codes the document does not give are checked against the format it gives. A tuple too
//! short, an array or a list refused whole is put back from a copy made before it is read; a
//! type without a starting value cannot be copied, and its value keeps what was read.
//!
//! A list starts empty and grows by its items: an item read whole is made from the value
//! read (`Reflected::from_reflected`), any other from its starting value. An enumeration
//! given by the text of a variant without fields is read whole too, as the rank of that
//! variant (`ChosenVariant`): in a list or an empty optional value, it needs no starting
//! value. A read-only field is loaded like any other: only a write by path refuses it.
//!
//! A name read follows the rule of the caller (`NameRule`): looked up only, for the
//! arguments of a command, or interned, for a scene and the settings, once the whole value
//! is read (`finish`); one too long is refused as it is read, as any other value.
//!
//! A document that stops before the end of its value is refused by `finish`, which ends what
//! it left open as on an event out of its place.
//!
//! A loader that reads many values lends the same `ReaderStacks` to the reader of each
//! (`ReflectReader::reusing`): the stacks are emptied, never given back, and the copies made
//! stay for the next values. Past the first values, a reading allocates nothing of its own:
//! what it allocates is what the value read owns (a text longer than the one it replaces, an
//! item more in a list).

use core::fmt;
use core::ops::Range;
use std::collections::VecDeque;

use t3dd_base::{
    AssetId, FieldPath, HasErrorCode, Rate, RawHandle, StableId, Timecode, TimecodeFormat,
    read_signed_decimal, read_unsigned_decimal,
};
use t3dd_collections::{
    NameError, NameId, WORD_BITS, bit_place, find_name, intern, name_max_bytes,
};
use t3dd_math::WorldPosition;

use crate::bounds::{
    Admitted, FloatValue, Ranges, Refusal, check_count, check_text, check_timecode, form_refusal,
    timecode_fits,
};
use crate::cell::CellCoords;
use crate::desc::{
    EXACT_JSON_INTEGER, FieldDesc, LengthRange, NumericRange, TimecodeFormatSource, TypeDesc,
    TypeKind, ValueKind, field_rank, nearest_float_of_signed, nearest_float_of_unsigned,
};
use crate::error::ReflectError;
use crate::path::{resolve, resolve_for_write, write_path_names};
use crate::pattern::TextPattern;
use crate::provided::{BITS_32, BITS_64, ChosenVariant};
use crate::reflect::{Reflect, copy_value, heap_bytes_of, timecode_format, value_as, value_as_mut};

/// The form of a 64-bit integer given as a text.
const DECIMAL_FORM: &str = "a canonical decimal integer, `-?(0|[1-9][0-9]*)`";
/// The form of the key of a cell.
const CELL_KEY_FORM: &str = "a cell, `L<level>:<x>,<y>,<z>`";
/// The form of a format that a time code of its composite, not given, no longer fits.
const FORMAT_OF_NEIGHBORS: &str =
    "a format in which the time codes of the neighbor fields that depend on it name images";
/// The form of a name that cannot be interned.
const NAME_FORM: &str = t3dd_base::joined_text!(
    "a name the table of names holds (`",
    t3dd_collections::settings::names::NAME_MAX_BYTES,
    "`)"
);

/// The form of a name a command gives.
const KNOWN_NAME_FORM: &str = "a name the engine already knows";
/// What a rate given as an integer must be.
const WHOLE_RATE_FORM: &str = "a whole rate from 1 to 4294967295 images per second";

/// Fixed (standard): the greatest integer a 32-bit float keeps exactly (IEEE 754), every one
/// below it with it: 2²⁴, two to the digits of its significand.
const EXACT_F32_INTEGER: u64 = 1 << f32::MANTISSA_DIGITS;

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
    /// An integer past the signed ones (above `i64::MAX`); any integer from zero may also
    /// come as one.
    Unsigned(u64),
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
    pub fn opens(self) -> bool {
        matches!(self, Self::TableStart | Self::ListStart)
    }

    /// Whether the event closes a table or a list.
    pub fn closes(self) -> bool {
        matches!(self, Self::TableEnd | Self::ListEnd)
    }

    /// Whether the event can begin a value: what a caller that follows the events counts the
    /// items of a list by.
    pub fn begins_value(self) -> bool {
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

/// What the reader does with a name it reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameRule {
    /// Interns it, once the whole value is read (`ReflectReader::finish`): a scene, the
    /// settings, the files of the project.
    Intern,
    /// Looks it up only (`find_name`), and refuses a name the engine does not know: the
    /// arguments of a command, so that a client never fills the table of names.
    LookupOnly,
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
        t3dd_base::write_code_head(out, self.error.code())?;
        write_path_names(root, &self.path, out)?;
        write!(out, ": {}", self.error.reason())?;
        write_admitted(self.admitted, out)
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        t3dd_base::write_code_head(f, self.error.code())?;
        write!(f, "{}: {}", self.path, self.error.reason())?;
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
    /// What the value is, refined by its field (a key of text, a time code and its format).
    kind: ValueKind,
    /// The refinement of the items of a list or of the value of an optional value.
    item_kind: ValueKind,
    /// The field whose bounds apply.
    field: Option<&'static FieldDesc>,
    /// The ranges of the wrappers around the field, intersected.
    outer: Option<NumericRange>,
    /// Whether the length of the field applies to this value (not to an item of it).
    whole: bool,
    /// The rank of the field in the table or tuple that holds it, for a time code whose
    /// format is a neighbor field.
    rank: Option<usize>,
    /// The optional values entered since the last step of the path, to reach the value.
    peel: u32,
    /// An item made from the value read and added at the end of its list: the path of the
    /// list, `peel` optional values entered.
    append: Option<FieldPath>,
}

impl Slot {
    /// The value read as a whole.
    fn root(desc: &'static TypeDesc) -> Self {
        Self {
            desc,
            kind: desc.value_kind,
            item_kind: desc.item().map_or(desc.value_kind, |item| item.item_kind),
            field: None,
            outer: None,
            whole: true,
            rank: None,
            peel: 0,
            append: None,
        }
    }

    /// The value of `field`, at `rank` in its composite.
    fn of_field(field: &'static FieldDesc, rank: usize, outer: Option<NumericRange>) -> Self {
        Self {
            desc: field.type_desc(),
            kind: field.value_kind,
            item_kind: field.item_kind,
            field: Some(field),
            outer,
            whole: true,
            rank: Some(rank),
            peel: 0,
            append: None,
        }
    }

    /// The item `item` of this list or optional value, bounded by the same field.
    fn inside(self, item: &'static FieldDesc) -> Self {
        Self {
            desc: item.type_desc(),
            kind: item.value_kind.refined_by(self.item_kind),
            ..self
        }
    }

    /// Whether the value is read whole from one scalar event.
    fn is_scalar(&self) -> bool {
        matches!(self.desc.kind, TypeKind::Opaque) && self.desc.value_kind.is_scalar()
    }

    /// Whether the value that `event` begins is written once, when read whole: a scalar, a
    /// world position at the end of its list, or a variant of an enumeration named by a text
    /// (made from its rank, `ChosenVariant`). It is made from the value read, and needs no
    /// starting value.
    fn reads_whole(&self, event: ValueEvent<'_>) -> bool {
        match self.desc.kind {
            TypeKind::Opaque => {
                self.is_scalar() || matches!(self.desc.value_kind, ValueKind::WorldPosition)
            }
            TypeKind::Enum => matches!(event, ValueEvent::Text(_)),
            TypeKind::Struct | TypeKind::Tuple => false,
        }
    }

    fn ranges(&self) -> Ranges {
        Ranges::of(self.field, self.outer)
    }

    fn length(&self) -> Option<LengthRange> {
        self.field
            .filter(|_| self.whole)
            .and_then(|field| field.length)
    }

    fn pattern(&self) -> Option<&'static TextPattern> {
        self.field.and_then(|field| field.pattern)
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
        outer: Option<NumericRange>,
        /// The length of the field, when the list is its whole value.
        length: Option<LengthRange>,
        item_kind: ValueKind,
        /// The items the document gave.
        next: usize,
        /// The items the list holds: those accepted, and the one under way.
        written: usize,
        /// Whether the item under way is one of them: refused, it leaves the list.
        counted: bool,
        fixed: Option<usize>,
        /// Whether an item past the count was refused already.
        overflowed: bool,
        /// Whether an item of an array was refused: the array is put back at its end. A list
        /// that grows leaves the item out instead.
        refused: bool,
        peel: u32,
        /// The rank of the field the list is, in the composite that holds it.
        rank: Option<usize>,
    },
    /// The fields of a tuple or of a variant, by rank.
    Ranked {
        fields: &'static [FieldDesc],
        next: usize,
        /// Whether an item past the fields was refused already.
        overflowed: bool,
        peel: u32,
    },
    /// The three coordinates of a world position, written once all are read: at the path,
    /// or added at the end of the list at `append`.
    Position {
        values: [f64; t3dd_math::AXES],
        count: usize,
        ranges: Ranges,
        peel: u32,
        append: Option<FieldPath>,
    },
    /// A value passed over: an unknown field, kept or not, a value refused, or the rest of
    /// a table or list after an event out of its place.
    Skip {
        depth: u32,
        started: bool,
        keep: bool,
    },
}

/// An open frame: what it reads, the steps of the path it pushed, where it began, and what
/// puts its value back when it ends refused.
struct Frame {
    shape: Shape,
    steps: u32,
    start: TextSpan,
    undo: Undo,
    /// What was held when the frame opened: what is held inside a frame put back goes with
    /// it.
    marks: Marks,
}

/// The counts of the held names, of their texts, of the held time codes and of the held lists.
#[derive(Clone, Copy)]
struct Marks {
    names: usize,
    texts: usize,
    timecodes: usize,
    lists: usize,
}

/// What puts a value back as it was, when the frame that reads it ends refused (a tuple too
/// short, an event out of place).
enum Undo {
    Nothing,
    /// An optional value filled for the frame, or a list that grows and held nothing before
    /// it: emptied again.
    Empty {
        path: FieldPath,
        peel: u32,
    },
    /// A variant changed for the frame, or whose tuple the frame reads.
    Variant {
        owner: FieldPath,
        peel: u32,
        undo: VariantUndo,
    },
    /// A copy of the value before the frame, put back whole: a list, an array or a tuple
    /// refused whole (too short, a length out of its bounds, an item of an array refused).
    Restore {
        path: FieldPath,
        peel: u32,
        copy: Box<dyn Reflect>,
    },
}

/// Where a held time code is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Not written yet: assigned at its path, `peel` optional values entered; refused, the
    /// optional value filled for it, `filled` entered to reach it, is emptied again.
    Field { peel: u32, filled: Option<u32> },
    /// Already an item of a list, so that the places of the items after it are known: taken
    /// out again if it does not fit.
    Item,
}

/// A time code whose format is a neighbor field, in the field `rank` of the composite at
/// `frame`, alone or in lists, arrays and optional values at any depth: checked when that
/// composite ends, its format then known.
#[derive(Clone, Copy)]
struct HeldTimecode {
    frame: usize,
    rank: usize,
    place: Place,
    /// Where it is, which its error names.
    path: FieldPath,
    timecode: Timecode,
    drop_frame: bool,
    span: TextSpan,
}

impl HeldTimecode {
    /// Whether it names an image of `format`; any does of a field without one.
    fn fits(&self, format: Option<TimecodeFormat>) -> bool {
        format.is_none_or(|format| timecode_fits(self.timecode, self.drop_frame, format))
    }
}

/// An array or a list, the value of a field of the composite at `frame`, accepted but for the
/// time codes it holds at any depth. At the end of that composite, each that does not fit is
/// refused as any item is: it leaves the list that holds it, and an array that holds it is
/// refused with it.
struct HeldList {
    frame: usize,
    /// Its time codes, by rank among those held: those held before them outlive them.
    held: Range<usize>,
    /// The steps of its path, and those of the innermost list that grows around the time
    /// codes: an item of that list is what leaves. `None` when all are arrays: the value is
    /// then put back whole.
    steps: usize,
    leaves: Option<usize>,
    /// Its count of items, and the length it fails when those that leave make it too short.
    count: usize,
    length: Option<LengthRange>,
    /// Its path and its span.
    path: FieldPath,
    span: TextSpan,
    undo: Undo,
}

/// The value a format of time code had before the document gave a new one: put back when
/// a time code of its composite that the document did not give no longer fits.
#[derive(Clone, Copy)]
struct SavedFormat {
    frame: usize,
    rank: usize,
    format: TimecodeFormat,
    span: TextSpan,
}

/// Where a name held until the end goes.
#[derive(Clone, Copy)]
enum NameTarget {
    /// Assigned to the value at its path.
    Set,
    /// Added at the end of the list at this path.
    Push(FieldPath),
    /// The field of the variant `rank` of the enumeration at this path.
    Variant(FieldPath, usize),
}

/// A name read under `NameRule::Intern`, interned and written once the whole value is read.
#[derive(Clone, Copy)]
struct HeldName {
    path: FieldPath,
    peel: u32,
    target: NameTarget,
    /// Its text, in the texts of the held names.
    start: usize,
    end: usize,
    span: TextSpan,
}

/// How a variant changed for a value is put back when that value is refused.
enum VariantUndo {
    Nothing,
    /// The variant it was, without data.
    Select(usize),
    /// A copy of the value it was.
    Copy(Box<dyn Reflect>),
}

impl VariantUndo {
    /// The undo of the frame for which the variant of the enumeration at `owner` changed.
    fn of_frame(self, owner: FieldPath, peel: u32) -> Undo {
        match self {
            Self::Nothing => Undo::Nothing,
            undo => Undo::Variant { owner, peel, undo },
        }
    }
}

/// A scalar read and checked, not written yet.
#[derive(Clone, Copy)]
enum Carrier<'t> {
    Bool(bool),
    Signed(i64),
    Unsigned(u64),
    Wide(f64),
    Narrow(f32),
    Text(&'t str),
    Name(NameId),
    /// A name to intern once the whole value is read.
    NameText(&'t str),
    StableId(StableId),
    Entity(RawHandle),
    Asset(AssetId),
    Rate(Rate),
    Timecode(Timecode, bool),
    Cell(CellCoords),
}

/// Calls `write` with the value a carrier holds, in the type of `kind` for an integer.
fn with_carried<R>(
    carrier: Carrier<'_>,
    kind: ValueKind,
    write: impl FnOnce(&dyn Reflect) -> R,
) -> Result<R, ReflectError> {
    // Within the type of its kind, checked on reading: every conversion below holds.
    macro_rules! typed {
        ($value:expr, $ty:ty) => {
            write(&<$ty>::try_from($value).map_err(|_| ReflectError::OutOfRange)?)
        };
    }
    Ok(match carrier {
        Carrier::Bool(value) => write(&value),
        Carrier::Signed(value) => match kind {
            ValueKind::Int { bits: 8, .. } => typed!(value, i8),
            ValueKind::Int { bits: 16, .. } => typed!(value, i16),
            ValueKind::Int { bits: 32, .. } => typed!(value, i32),
            _ => write(&value),
        },
        Carrier::Unsigned(value) => match kind {
            ValueKind::Int { bits: 8, .. } => typed!(value, u8),
            ValueKind::Int { bits: 16, .. } => typed!(value, u16),
            ValueKind::Int { bits: 32, .. } => typed!(value, u32),
            _ => write(&value),
        },
        Carrier::Wide(value) => write(&value),
        Carrier::Narrow(value) => write(&value),
        Carrier::Text(text) | Carrier::NameText(text) => write(&text.to_owned()),
        Carrier::Name(name) => write(&name),
        Carrier::StableId(id) => write(&id),
        Carrier::Entity(handle) => write(&handle),
        Carrier::Asset(id) => write(&id),
        Carrier::Rate(rate) => write(&rate),
        Carrier::Timecode(timecode, _) => write(&timecode),
        Carrier::Cell(cell) => write(&cell),
    })
}

/// Where the reader is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Waiting,
    Reading,
    Done,
}

/// The memory of a reader, kept from one value to the next: its stacks and the copies it
/// reuses. A loader that reads many values, the components of a scene, lends the same stacks
/// to the reader of each (`ReflectReader::reusing`): each reader starts from them emptied,
/// their memory kept, so that once the first values have grown them, a reading allocates
/// nothing of its own. A reader made by `ReflectReader::new` has stacks of its own, which go
/// with it.
///
/// What is kept between two values is bounded: past the bytes given to `keeping_at_most`, the
/// largest memory is given back first, at the end of the value that grew it. Within them
/// nothing is given back, and the next value of the same types and sizes allocates nothing.
pub struct ReaderStacks {
    /// The most bytes kept from one value to the next.
    most_kept_bytes: usize,
    /// The bytes of the spare copies, theirs and their own sizes.
    spare_bytes: usize,
    frames: Vec<Frame>,
    /// The fields seen in each open table, by words of bits.
    seen: Vec<u64>,
    held_timecodes: Vec<HeldTimecode>,
    held_lists: Vec<HeldList>,
    saved_formats: Vec<SavedFormat>,
    held_names: Vec<HeldName>,
    /// The texts of the held names, one after the other.
    held_name_texts: String,
    /// Copies of variants and lists no longer needed, reused for the next of their type: as
    /// many copies per type as were open at once; none made again from one value to the
    /// next. One shelf per type, sorted by type: found by a binary search, however many
    /// types a loader keeps.
    spare_copies: Vec<SpareShelf>,
    /// The errors an event brought after the one `push` returned.
    further_errors: VecDeque<ReadError>,
    unknown_name: String,
}

impl ReaderStacks {
    /// Empty stacks, which grow with the first values read, and keep at most
    /// `most_kept_bytes` from one value to the next.
    pub fn keeping_at_most(most_kept_bytes: usize) -> Self {
        Self {
            most_kept_bytes,
            spare_bytes: 0,
            frames: Vec::new(),
            seen: Vec::new(),
            held_timecodes: Vec::new(),
            held_lists: Vec::new(),
            saved_formats: Vec::new(),
            held_names: Vec::new(),
            held_name_texts: String::new(),
            spare_copies: Vec::new(),
            further_errors: VecDeque::new(),
            unknown_name: String::new(),
        }
    }

    /// The bytes kept now: the rooms of the stacks, and the spare copies (the headers of their
    /// shelves, one per type, are not counted).
    pub fn kept_bytes(&self) -> usize {
        self.rooms_bytes() + self.spare_bytes
    }

    /// The bytes of the rooms of the stacks.
    fn rooms_bytes(&self) -> usize {
        fn room<T>(items: &Vec<T>) -> usize {
            items.capacity() * size_of::<T>()
        }
        room(&self.frames)
            + room(&self.seen)
            + room(&self.held_timecodes)
            + room(&self.held_lists)
            + room(&self.saved_formats)
            + room(&self.held_names)
            + self.held_name_texts.capacity()
            + self.further_errors.capacity() * size_of::<ReadError>()
            + self.unknown_name.capacity()
    }

    /// Gives memory back until at most `most_kept_bytes` are kept, the largest first: the rooms
    /// of the emptied stacks together, or one spare copy.
    fn trim(&mut self) {
        while self.kept_bytes() > self.most_kept_bytes {
            let rooms = self.rooms_bytes();
            let largest = self
                .spare_copies
                .iter()
                .enumerate()
                .flat_map(|(shelf, held)| {
                    held.copies
                        .iter()
                        .enumerate()
                        .map(move |(at, spare)| (spare.bytes, shelf, at))
                })
                .max();
            match largest {
                Some((bytes, shelf, at)) if bytes >= rooms => {
                    self.spare_bytes -= bytes;
                    self.spare_copies[shelf].copies.remove(at);
                    if self.spare_copies[shelf].copies.is_empty() {
                        self.spare_copies.remove(shelf);
                    }
                }
                _ => {
                    self.frames = Vec::new();
                    self.seen = Vec::new();
                    self.held_timecodes = Vec::new();
                    self.held_lists = Vec::new();
                    self.saved_formats = Vec::new();
                    self.held_names = Vec::new();
                    self.held_name_texts = String::new();
                    self.further_errors = VecDeque::new();
                    self.unknown_name = String::new();
                }
            }
        }
        // The shelves hold one header per type: they go with the last copy.
        if self.spare_bytes == 0 {
            self.spare_copies = Vec::new();
        }
    }

    /// Empties what one value left, its memory kept within `most_kept_bytes`; the spare copies
    /// stay for the next values, and so do the copies the frames of a value left in the middle
    /// held to put their value back.
    fn clear(&mut self) {
        while let Some(frame) = self.frames.pop() {
            self.discard(frame.undo);
        }
        self.seen.clear();
        self.held_timecodes.clear();
        self.drop_held_lists(0);
        self.saved_formats.clear();
        self.held_names.clear();
        self.held_name_texts.clear();
        self.further_errors.clear();
        self.unknown_name.clear();
        self.trim();
    }

    /// A box of the type of `desc`: a spare copy of that type, or else one `make` makes.
    fn spare_or_make(
        &mut self,
        desc: &'static TypeDesc,
        make: fn() -> Box<dyn Reflect>,
    ) -> Box<dyn Reflect> {
        // The last kept first: a copy goes back to the depth it served at, and a list
        // copied again finds the capacity it grew to.
        let spare = self
            .shelf_of(desc)
            .ok()
            .and_then(|at| self.spare_copies.get_mut(at))
            .and_then(|shelf| shelf.copies.pop());
        match spare {
            Some(spare) => {
                self.spare_bytes -= spare.bytes;
                spare.copy
            }
            None => make(),
        }
    }

    /// The items that leave `list` under `format`, one per item whatever the time codes it
    /// holds that do not fit; the whole list is one when none of them can leave.
    fn leaving(&self, list: &HeldList, format: Option<TimecodeFormat>) -> usize {
        let kept = list.leaves.unwrap_or(list.steps);
        let mut last: Option<FieldPath> = None;
        let mut count = 0;
        for held in self.held_of(list) {
            if !held.fits(format) && last.is_none_or(|last| !same_steps(&last, &held.path, kept)) {
                last = Some(held.path);
                count += 1;
            }
        }
        count
    }

    /// The time codes of `list`.
    fn held_of(&self, list: &HeldList) -> &[HeldTimecode] {
        self.held_timecodes
            .get(list.held.clone())
            .unwrap_or_default()
    }

    /// Whether `list` is refused whole under `format`: an array that holds a time code that
    /// does not fit, or a list left too short.
    fn is_put_back(&self, list: &HeldList, format: Option<TimecodeFormat>) -> bool {
        let leaving = match list.leaves {
            None => return self.leaving(list, format) > 0,
            // The items of a list further in leave the count of this one as it is.
            Some(steps) if steps > list.steps + 1 => 0,
            Some(_) => self.leaving(list, format),
        };
        let least = list.length.map_or(0, |length| {
            usize::try_from(length.min).unwrap_or(usize::MAX)
        });
        leaving > 0 && list.count - leaving < least
    }

    /// Drops the held lists from the `from`-th on, their copies kept for the next values.
    fn drop_held_lists(&mut self, from: usize) {
        while self.held_lists.len() > from {
            if let Some(list) = self.held_lists.pop() {
                self.discard(list.undo);
            }
        }
    }

    /// Where the held time codes of the composite at `top` and deeper begin. What is held is in
    /// the order of its frames: it is added for the innermost composite open, a frame that ends
    /// takes its own with it, and nothing leaves but from the end. A composite that ends looks
    /// at nothing held around it, however much that is.
    fn timecodes_from(&self, top: usize) -> usize {
        self.held_timecodes.partition_point(|held| held.frame < top)
    }

    /// Where the saved formats of the composite at `top` and deeper begin.
    fn formats_from(&self, top: usize) -> usize {
        self.saved_formats
            .partition_point(|saved| saved.frame < top)
    }

    /// Drops the time codes, the lists and the formats held for the composites at `top` and
    /// deeper.
    fn drop_held_of(&mut self, top: usize) {
        self.held_timecodes.truncate(self.timecodes_from(top));
        self.saved_formats.truncate(self.formats_from(top));
        let from = self.held_lists.partition_point(|list| list.frame < top);
        self.drop_held_lists(from);
    }

    /// An undo no longer needed: its copy is kept for the next value of its type.
    fn discard(&mut self, undo: Undo) {
        match undo {
            Undo::Restore { copy, .. } => self.keep_spare(copy),
            Undo::Variant { undo, .. } => self.recycle(undo),
            Undo::Nothing | Undo::Empty { .. } => {}
        }
    }

    /// A copy of a variant no longer needed: kept for the next one of its type.
    fn recycle(&mut self, undo: VariantUndo) {
        if let VariantUndo::Copy(copy) = undo {
            self.keep_spare(copy);
        }
    }

    /// Keeps `copy` for the next value of its type. A copy is made only when none of its
    /// type is kept, so the copies of a type are never more than were open at once (two for
    /// a recursive type whose list holds a list of itself): bounded, and none made again
    /// from one value to the next.
    fn keep_spare(&mut self, copy: Box<dyn Reflect>) {
        let key = SpareKey::of(copy.type_desc());
        let bytes = size_of::<Spare>() + size_of_val(&*copy) + heap_bytes_of(&*copy);
        self.spare_bytes += bytes;
        let copy = Spare { bytes, copy };
        match self
            .spare_copies
            .binary_search_by(|shelf| shelf.key.cmp(&key))
        {
            Ok(at) => self.spare_copies[at].copies.push(copy),
            // The first copy of its type: a shelf of its own, once.
            Err(at) => {
                self.spare_copies.insert(
                    at,
                    SpareShelf {
                        key,
                        copies: vec![copy],
                    },
                );
            }
        }
    }

    /// The shelf of the type of `desc`, or where it goes among the shelves.
    fn shelf_of(&self, desc: &TypeDesc) -> Result<usize, usize> {
        let key = SpareKey::of(desc);
        self.spare_copies
            .binary_search_by(|shelf| shelf.key.cmp(&key))
    }
}

/// What tells the copies of two types apart: what `TypeDesc::same_type` compares, in an
/// order, for the search of a shelf.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SpareKey {
    identity: core::any::TypeId,
    shape_hash: u64,
    version: u32,
}

impl SpareKey {
    fn of(desc: &TypeDesc) -> Self {
        Self {
            identity: desc.identity,
            shape_hash: desc.shape_hash,
            version: desc.version,
        }
    }
}

/// The spare copies of one type, the last kept on top.
struct SpareShelf {
    key: SpareKey,
    copies: Vec<Spare>,
}

/// A spare copy, and the bytes it holds in all, read when it was kept: nothing changes it
/// before it is taken.
struct Spare {
    bytes: usize,
    copy: Box<dyn Reflect>,
}

/// The stacks a reader works in: those the caller lends for many values, or else its own.
/// Not an enum of the two: its variants would differ in size by the whole stacks, and boxing
/// them would cost a reader made by `new` an allocation. Lent stacks leave the reader's own
/// empty, which costs their empty headers and no allocation.
struct Stacks<'a> {
    own: ReaderStacks,
    lent: Option<&'a mut ReaderStacks>,
}

impl<'a> Stacks<'a> {
    /// The stacks `lent`, or else stacks of the reader's own: those go with it, nothing to give
    /// back before.
    fn of(lent: Option<&'a mut ReaderStacks>) -> Self {
        Self {
            own: ReaderStacks::keeping_at_most(usize::MAX),
            lent,
        }
    }
}

impl Drop for Stacks<'_> {
    /// The reading ends, whole or abandoned: the stacks lent go back emptied, with no more
    /// memory than they keep.
    fn drop(&mut self) {
        if let Some(lent) = &mut self.lent {
            lent.clear();
        }
    }
}

impl core::ops::Deref for Stacks<'_> {
    type Target = ReaderStacks;

    fn deref(&self) -> &ReaderStacks {
        match &self.lent {
            Some(lent) => lent,
            None => &self.own,
        }
    }
}

impl core::ops::DerefMut for Stacks<'_> {
    fn deref_mut(&mut self) -> &mut ReaderStacks {
        match &mut self.lent {
            Some(lent) => lent,
            None => &mut self.own,
        }
    }
}

/// The reader of one value. Its stacks grow as the value nests: its own (`new`), or stacks
/// lent from one value to the next (`reusing`), which then cost no allocation per value.
pub struct ReflectReader<'a> {
    root: &'a mut dyn Reflect,
    root_desc: &'static TypeDesc,
    unknown: UnknownFields<'a>,
    names: NameRule,
    path: FieldPath,
    /// Steps that did not fit in the path: while there are some, nothing can be written.
    overflow: u32,
    stacks: Stacks<'a>,
    progress: Progress,
    /// The 64-bit integers in the one form of the schema of the commands (JSON): a decimal
    /// text past ±2⁵³, a number within. Off: both forms are read (the text form of a file).
    one_integer_form: bool,
    /// The most items a list that grows holds, whatever its field admits; none without a cap.
    list_cap: Option<u32>,
}

impl<'a> ReflectReader<'a> {
    /// Refuses a list that grows at its first item given past `max_items`, refused items
    /// counted, while it is read, as one past the length of its field: `TooLong`, what is
    /// admitted then being a length up to `max_items`, and the list put back whole. What a
    /// caller bounds every list of a value by, whatever its fields admit (the settings, by
    /// `setting.max_list_items`): the reading of a list too long stops there.
    pub fn with_list_cap(mut self, max_items: u32) -> Self {
        self.list_cap = Some(max_items);
        self
    }

    /// Reads every 64-bit integer in the one form of the schema of the commands, and refuses
    /// the other with `TypeMismatch` (docs/design/commandes.md §3.3.1): a decimal text when
    /// the ranges of its field pass ±2⁵³, a number when they keep within.
    pub fn with_one_integer_form(mut self) -> Self {
        self.one_integer_form = true;
        self
    }

    /// A reader that fills `target`, a part of its value of departure, does with unknown
    /// fields what `unknown` says, and with names what `names` says; in stacks of its own.
    pub fn new(target: &'a mut dyn Reflect, unknown: UnknownFields<'a>, names: NameRule) -> Self {
        Self::with_stacks(target, unknown, names, Stacks::of(None))
    }

    /// The same reader, in the stacks `stacks`, lent for this value and kept by the caller
    /// for the next: given back emptied when the reader goes, at its end or abandoned, their
    /// memory kept within the bytes they keep at most.
    pub fn reusing(
        target: &'a mut dyn Reflect,
        unknown: UnknownFields<'a>,
        names: NameRule,
        stacks: &'a mut ReaderStacks,
    ) -> Self {
        Self::with_stacks(target, unknown, names, Stacks::of(Some(stacks)))
    }

    fn with_stacks(
        target: &'a mut dyn Reflect,
        unknown: UnknownFields<'a>,
        names: NameRule,
        stacks: Stacks<'a>,
    ) -> Self {
        let root_desc = target.type_desc();
        Self {
            root: target,
            root_desc,
            unknown,
            names,
            path: FieldPath::EMPTY,
            overflow: 0,
            stacks,
            progress: Progress::Waiting,
            one_integer_form: false,
            list_cap: None,
        }
    }

    /// The type read.
    pub fn root_desc(&self) -> &'static TypeDesc {
        self.root_desc
    }

    /// Reads one event at `span`. An error refuses one value; the reader skips it and goes on.
    pub fn push(&mut self, event: ValueEvent<'_>, span: TextSpan) -> Result<(), ReadError> {
        let Some(top) = self.stacks.frames.len().checked_sub(1) else {
            if self.progress == Progress::Done || !event.begins_value() {
                return Err(self.unexpected(span));
            }
            self.progress = Progress::Reading;
            let result = self.begin_value(Slot::root(self.root_desc), event, span, 0);
            self.after_value();
            return result;
        };
        match self.stacks.frames[top].shape {
            Shape::Skip { .. } => self.push_skip(top, event, span),
            Shape::Table { .. } => self.push_table(top, event, span),
            Shape::Variant { .. } => {
                let result = self.push_variant(top, event, span);
                if result.is_err() {
                    // Its frame may be closed: what holds it is then the last one.
                    self.refuse_item(self.stacks.frames.len().min(top + 1));
                }
                result
            }
            Shape::Items { .. } => self.push_items(top, event, span),
            Shape::Ranked { .. } => self.push_ranked(top, event, span),
            Shape::Position { .. } => self.push_position(top, event, span),
        }
    }

    /// After an error of `push`, the further errors the same event brought, in order: a
    /// composite that ends refuses each time code and format that does not fit, after the
    /// error of its end. `None` once all are given.
    pub fn next_error(&mut self) -> Option<ReadError> {
        self.stacks.further_errors.pop_front()
    }

    /// Reads one event at `span`, as [`push`](Self::push), and hands `keep` every error the
    /// event brought: its first, then the further ones of [`next_error`](Self::next_error), in
    /// order. The reading goes on after them. `keep` is called only when the event is refused.
    #[inline]
    pub fn push_keeping_errors(
        &mut self,
        event: ValueEvent<'_>,
        span: TextSpan,
        keep: &mut dyn FnMut(ReadError),
    ) {
        if let Err(error) = self.push(event, span) {
            keep(error);
            while let Some(further) = self.next_error() {
                keep(further);
            }
        }
    }

    /// Ends the reading: the whole value must have been read. The names held
    /// (`NameRule::Intern`) are interned and written now; the first that cannot be is
    /// refused, the others are written. A document that stops before is refused, and what it
    /// left open ends here, as on an event out of its place: nothing stays half read.
    pub fn finish(mut self) -> Result<(), ReadError> {
        let mut first = Ok(());
        if self.progress != Progress::Done {
            first = Err(self.unexpected(TextSpan::NONE));
            while let Some(top) = self.stacks.frames.len().checked_sub(1) {
                // The first error says that the document stops; those after it follow from it.
                self.misplaced(top, ValueEvent::TableEnd, TextSpan::NONE)
                    .ok();
            }
        }
        let mut at = 0;
        while let Some(&name) = self.stacks.held_names.get(at) {
            at += 1;
            let written = self.write_held_name(&name);
            if first.is_ok() {
                first = written;
            }
        }
        first
    }

    /// Interns a held name and writes it.
    fn write_held_name(&mut self, held: &HeldName) -> Result<(), ReadError> {
        let refused = |error: ReflectError, admitted| ReadError {
            error,
            path: held.path,
            span: held.span,
            admitted,
        };
        let text = self
            .stacks
            .held_name_texts
            .get(held.start..held.end)
            .unwrap_or_default();
        let name = intern(text).map_err(|error| match error {
            NameError::TooLong { .. } => refused(ReflectError::TooLong, Admitted::Form(NAME_FORM)),
            NameError::TableFull => refused(ReflectError::OutOfRange, Admitted::Form(NAME_FORM)),
        })?;
        let written = match held.target {
            NameTarget::Set => self
                .target_at(&held.path, held.peel)
                .and_then(|target| target.set_from(&name)),
            NameTarget::Push(list) => self
                .target_at(&list, held.peel)
                .and_then(|list| list.push_item(&name)),
            NameTarget::Variant(owner, rank) => self
                .target_at(&owner, held.peel)
                .and_then(|owner| owner.select_variant_with(rank, &name)),
        };
        written.map_err(|error| refused(error, Admitted::Kind(ValueKind::Name)))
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

    /// An event that has no place where the reader is.
    fn unexpected(&self, span: TextSpan) -> ReadError {
        self.error(bare(ReflectError::UnexpectedEvent), span)
    }

    /// Refuses at `span`, then passes over the next value.
    fn refuse_next(&mut self, refusal: Refusal, span: TextSpan) -> Result<(), ReadError> {
        let error = self.error(refusal, span);
        self.skip_next(false, span);
        Err(error)
    }

    /// The value at `path`, `peel` optional values entered.
    fn target_at(&mut self, path: &FieldPath, peel: u32) -> Result<&mut dyn Reflect, ReflectError> {
        let mut target = resolve_for_write(&mut *self.root, path, false)?;
        for _ in 0..peel {
            target = enter_optional(target)?;
        }
        Ok(target)
    }

    /// The value at the path, `peel` optional values entered.
    fn target(&mut self, peel: u32) -> Result<&mut dyn Reflect, ReflectError> {
        if self.overflow > 0 {
            return Err(ReflectError::PathTooLong);
        }
        let path = self.path;
        self.target_at(&path, peel)
    }

    /// Writes with `write` into the value at the path, every full optional value entered.
    fn write(
        &mut self,
        peel: u32,
        write: impl FnOnce(&mut dyn Reflect) -> Result<(), ReflectError>,
    ) -> Result<(), ReflectError> {
        self.target(peel).and_then(write)
    }

    // ---- frames -------------------------------------------------------------------------

    /// After a value of the root completed, or a frame closed: done when nothing is open.
    fn after_value(&mut self) {
        if self.stacks.frames.is_empty() && self.progress == Progress::Reading {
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
            let skip = Shape::Skip {
                depth: 1,
                started: true,
                keep: false,
            };
            self.open(skip, 0, span, Undo::Nothing);
        }
    }

    /// Opens a frame for the value that `event` begins.
    fn open(&mut self, shape: Shape, steps: u32, span: TextSpan, undo: Undo) {
        let marks = self.marks();
        self.stacks.frames.push(Frame {
            shape,
            steps,
            start: span,
            undo,
            marks,
        });
    }

    /// What is held now.
    fn marks(&self) -> Marks {
        Marks {
            names: self.stacks.held_names.len(),
            texts: self.stacks.held_name_texts.len(),
            timecodes: self.stacks.held_timecodes.len(),
            lists: self.stacks.held_lists.len(),
        }
    }

    /// Puts a value back as it was.
    fn undo(&mut self, undo: Undo) {
        match undo {
            Undo::Nothing => {}
            Undo::Empty { path, peel } => {
                // It was empty: emptying it again cannot be refused.
                self.target_at(&path, peel)
                    .and_then(|option| option.resize_items(0))
                    .ok();
            }
            Undo::Variant { owner, peel, undo } => self.restore_variant(&owner, peel, undo),
            Undo::Restore { path, peel, copy } => {
                // It was this value a moment ago: putting it back cannot be refused.
                if let Ok(target) = self.target_at(&path, peel) {
                    copy_value(target, &*copy).ok();
                }
                self.stacks.keep_spare(copy);
            }
        }
    }

    /// A copy of the value at the path, `peel` optional values entered, in a box of its
    /// type kept from before or made from its starting value; `None` when the type has
    /// none.
    fn copy_at_path(&mut self, desc: &'static TypeDesc, peel: u32) -> Option<Box<dyn Reflect>> {
        let make = desc.default_value?;
        let mut copy = self.stacks.spare_or_make(desc, make);
        let copied = match self.target(peel) {
            Ok(target) => copy_value(&mut *copy, &*target).is_ok(),
            Err(_) => false,
        };
        if copied {
            Some(copy)
        } else {
            self.stacks.keep_spare(copy);
            None
        }
    }

    /// The frame at `top` ends refused: its value is put back as it was, and what was held
    /// inside it, which no longer has a place, goes.
    fn undo_frame(&mut self, top: usize) {
        self.put_back(top);
        self.refuse_item(top);
    }

    /// Puts back the value of the frame at `top`, without what was held inside it.
    fn put_back(&mut self, top: usize) {
        let undo = core::mem::replace(&mut self.stacks.frames[top].undo, Undo::Nothing);
        if !matches!(undo, Undo::Nothing) {
            self.drop_held_since(self.stacks.frames[top].marks);
        }
        self.undo(undo);
    }

    /// Drops what was held since `marks`.
    fn drop_held_since(&mut self, marks: Marks) {
        self.stacks.held_names.truncate(marks.names);
        self.stacks.held_name_texts.truncate(marks.texts);
        self.stacks.held_timecodes.truncate(marks.timecodes);
        self.stacks.drop_held_lists(marks.lists);
    }

    /// The frame of the list or of the array of which the value whose frame is, or would be,
    /// at `at` is an item, itself or as the value of an enumeration.
    fn holder_of(&self, at: usize) -> Option<usize> {
        let frames = self.stacks.frames.get(..at)?;
        let holder = frames
            .iter()
            .rposition(|frame| !matches!(frame.shape, Shape::Variant { .. }))?;
        matches!(frames[holder].shape, Shape::Items { .. }).then_some(holder)
    }

    /// The value whose frame is, or would be, at `at` is refused: so is the enumeration it is
    /// the value of, put back when it was made for it (an empty optional value), and the item
    /// of a list or of an array they are. The array is then refused whole; the item leaves the
    /// list, with what was held inside it.
    fn refuse_item(&mut self, mut at: usize) {
        while let Some(owner) = at.checked_sub(1)
            && matches!(self.stacks.frames[owner].shape, Shape::Variant { .. })
        {
            self.put_back(owner);
            at = owner;
        }
        let Some(holder) = self.holder_of(at) else {
            return;
        };
        let Shape::Items {
            fixed,
            refused,
            written,
            counted,
            peel,
            ..
        } = &mut self.stacks.frames[holder].shape
        else {
            return;
        };
        if fixed.is_some() {
            *refused = true;
            return;
        }
        if !core::mem::take(counted) {
            return;
        }
        *written -= 1;
        let (left, peel) = (*written, *peel);
        if let Some(item) = self.stacks.frames.get(holder + 1) {
            self.drop_held_since(item.marks);
        }
        // The path of the list: that of the reader, without the steps of the frames inside.
        let mut list = self.path;
        let inside: u32 = self.stacks.frames[holder + 1..]
            .iter()
            .map(|frame| frame.steps)
            .sum();
        for _ in self.overflow..inside {
            list.pop();
        }
        // It did not exist: taking it out again cannot be refused.
        self.target_at(&list, peel)
            .and_then(|list| list.resize_items(left))
            .ok();
    }

    /// The frame of a table of `fields`, with no field seen.
    fn table(&mut self, fields: &'static [FieldDesc], peel: u32) -> Shape {
        let seen_at = self.stacks.seen.len();
        let words = fields.len().div_ceil(WORD_BITS);
        self.stacks.seen.resize(seen_at + words, 0);
        Shape::Table {
            fields,
            seen_at,
            awaiting: None,
            peel,
        }
    }

    /// Closes the frame at `top`: its seen fields, its held time codes and its steps go.
    fn close(&mut self, top: usize) {
        if let Some(frame) = self.stacks.frames.pop() {
            if let Shape::Table { seen_at, .. } = frame.shape {
                self.stacks.seen.truncate(seen_at);
            }
            self.stacks.discard(frame.undo);
            self.stacks.drop_held_of(top);
            self.pop_steps(frame.steps);
        }
        self.after_value();
    }

    /// An event out of its place in the frame at `top`: refused; the reader goes on after
    /// the end of that frame (`event` itself, when it closes one).
    fn misplaced(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let mut refused = Err(self.unexpected(span));
        if let Shape::Table {
            awaiting: Some(_), ..
        } = self.stacks.frames[top].shape
        {
            // The key read had no value: its step goes.
            self.pop_steps(1);
        }
        // The time codes held for a composite that ends here are checked and written as at
        // its end; their errors follow that of the event out of place (`next_error`).
        if let Shape::Table { fields, peel, .. } | Shape::Ranked { fields, peel, .. } =
            self.stacks.frames[top].shape
        {
            refused = self.check_timecodes(top, fields, peel, refused);
        }
        // A list without a bound keeps the items read before the event: its time codes wait.
        if matches!(self.stacks.frames[top].undo, Undo::Nothing) {
            self.hold_list(top, span);
        }
        self.undo_frame(top);
        if event.closes() {
            self.close(top);
        } else {
            self.resync(top, 1 + u32::from(event.opens()));
        }
        refused
    }

    /// Turns the frame at `top` into a skip of the rest of its value, `depth` levels deep.
    fn resync(&mut self, top: usize, depth: u32) {
        if let Shape::Table { seen_at, .. } = self.stacks.frames[top].shape {
            self.stacks.seen.truncate(seen_at);
        }
        self.stacks.drop_held_of(top);
        self.stacks.frames[top].shape = Shape::Skip {
            depth,
            started: true,
            keep: false,
        };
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
        } = self.stacks.frames[top].shape
        else {
            return Ok(());
        };
        if !started {
            if !event.begins_value() {
                // A key without its value: the frame that holds it resynchronizes.
                self.stacks.frames.pop();
                return match top.checked_sub(1) {
                    Some(parent) => self.misplaced(parent, event, span),
                    None => Err(self.unexpected(span)),
                };
            }
            started = true;
            self.stacks.frames[top].start = span;
        }
        if event.opens() {
            depth += 1;
        } else if event.closes() {
            depth = depth.saturating_sub(1);
        }
        if depth > 0 {
            self.stacks.frames[top].shape = Shape::Skip {
                depth,
                started,
                keep,
            };
            return Ok(());
        }
        let start = self.stacks.frames[top].start;
        if keep && let UnknownFields::Keep(sink) = &mut self.unknown {
            sink.keep(&self.path, &self.stacks.unknown_name, start.through(span));
        }
        if let Some(frame) = self.stacks.frames.pop() {
            self.pop_steps(frame.steps);
        }
        self.after_value();
        Ok(())
    }

    /// Passes over the next value, kept for the sink when `keep`.
    fn skip_next(&mut self, keep: bool, span: TextSpan) {
        let skip = Shape::Skip {
            depth: 0,
            started: false,
            keep,
        };
        self.open(skip, 0, span, Undo::Nothing);
    }

    // ---- values -------------------------------------------------------------------------

    /// Begins the value `event` starts, in `slot`; `steps` were pushed for it. A value
    /// refused leaves its field as it was: an optional value filled for it is emptied again.
    fn begin_value(
        &mut self,
        slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
        steps: u32,
    ) -> Result<(), ReadError> {
        self.begin_value_undone_by(slot, event, span, steps, Undo::Nothing)
    }

    /// Begins the value `event` starts, `undo` already putting it back if refused (a variant
    /// changed for it): the value then makes no undo of its own, which `undo` covers.
    fn begin_value_undone_by(
        &mut self,
        slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
        steps: u32,
        undo: Undo,
    ) -> Result<(), ReadError> {
        let mut steps = steps;
        let mut undo = undo;
        match self.begin(slot, event, span, &mut steps, &mut undo) {
            Ok(Some(shape)) => {
                self.open(shape, steps, span, undo);
                Ok(())
            }
            Ok(None) => {
                // A time code that waits for its format may be refused yet.
                if let Undo::Empty { peel: empty, .. } = undo
                    && let Some(held) = self.stacks.held_timecodes.last_mut()
                    && held.path == self.path
                    && let Place::Field { filled, .. } = &mut held.place
                {
                    *filled = Some(empty);
                }
                self.stacks.discard(undo);
                self.pop_steps(steps);
                Ok(())
            }
            Err(refusal) => {
                let error = self.error(refusal, span);
                self.undo(undo);
                self.pop_steps(steps);
                self.pass_over(event, span);
                Err(error)
            }
        }
    }

    /// Begins a value: the frame to open for it, or `None` when it was read whole. What puts
    /// the value back if refused (an optional value filled on the way, a copy of a list
    /// whose count is bounded) goes in `undo`.
    fn begin(
        &mut self,
        mut slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
        steps: &mut u32,
        undo: &mut Undo,
    ) -> Result<Option<Shape>, Refusal> {
        loop {
            let desc = slot.desc;
            let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
            match (desc.kind, desc.value_kind) {
                (TypeKind::Opaque, ValueKind::Optional) => {
                    if event == ValueEvent::Null {
                        self.write(slot.peel, |target| target.resize_items(0))
                            .map_err(bare)?;
                        return Ok(None);
                    }
                    let inside = slot.inside(desc.item().ok_or(mismatch)?);
                    let empty = self.target(slot.peel).map_err(bare)?.item_count() == 0;
                    if empty && inside.reads_whole(event) {
                        // Made from the value read by the `set_from` of the optional value,
                        // only once accepted.
                        slot = inside;
                        continue;
                    }
                    if empty {
                        self.write(slot.peel, |target| target.resize_items(1))
                            .map_err(bare)?;
                        if matches!(undo, Undo::Nothing) {
                            *undo = Undo::Empty {
                                path: self.path,
                                peel: slot.peel,
                            };
                        }
                    }
                    slot = Slot {
                        peel: slot.peel + 1,
                        ..inside
                    };
                    continue;
                }
                (TypeKind::Tuple, _) if desc.is_wrapper() => {
                    let field = desc.fields.first().ok_or(mismatch)?;
                    let outer = slot.ranges().entering_wrapper();
                    self.push_step(0);
                    *steps += 1;
                    slot = Slot {
                        rank: None,
                        ..Slot::of_field(field, 0, outer)
                    };
                    continue;
                }
                _ => {}
            }
            if event == ValueEvent::Null {
                return Err(mismatch);
            }
            return match desc.kind {
                TypeKind::Struct if event == ValueEvent::TableStart => {
                    Ok(Some(self.table(desc.fields, slot.peel)))
                }
                TypeKind::Tuple if event == ValueEvent::ListStart => {
                    self.keep_whole(&slot, undo);
                    Ok(Some(Shape::Ranked {
                        fields: desc.fields,
                        next: 0,
                        overflowed: false,
                        peel: slot.peel,
                    }))
                }
                TypeKind::Enum => match event {
                    ValueEvent::Text(name) => match desc.variant_rank(name) {
                        Some(rank) if desc.variants[rank].fields.is_empty() => {
                            self.choose_variant(slot, rank).map_err(bare)?;
                            Ok(None)
                        }
                        Some(_) => Err(mismatch),
                        None => Err(bare(ReflectError::NoSuchField)),
                    },
                    ValueEvent::TableStart => Ok(Some(Shape::Variant {
                        desc,
                        stage: VariantStage::Key,
                        peel: slot.peel,
                    })),
                    _ => Err(mismatch),
                },
                TypeKind::Opaque => self.begin_opaque(slot, event, span, undo),
                TypeKind::Struct | TypeKind::Tuple => Err(mismatch),
            };
        }
    }

    /// Keeps in `undo` what puts back the value of `slot`, which may be refused whole: a copy
    /// of it; a list that grows and holds nothing yet is emptied again, without a copy. None
    /// for a value `undo` already covers, nor for an item, which leaves its list when refused,
    /// or is put back with its array.
    fn keep_whole(&mut self, slot: &Slot, undo: &mut Undo) {
        if !matches!(undo, Undo::Nothing) || self.holder_of(self.stacks.frames.len()).is_some() {
            return;
        }
        let (path, peel) = (self.path, slot.peel);
        let holds_nothing = slot.desc.value_kind == ValueKind::List { fixed: None }
            && self.target(peel).is_ok_and(|list| list.item_count() == 0);
        if holds_nothing {
            *undo = Undo::Empty { path, peel };
        } else if let Some(copy) = self.copy_at_path(slot.desc, peel) {
            *undo = Undo::Restore { path, peel, copy };
        }
    }

    /// Begins a value read whole, a list or a world position.
    fn begin_opaque(
        &mut self,
        slot: Slot,
        event: ValueEvent<'_>,
        span: TextSpan,
        undo: &mut Undo,
    ) -> Result<Option<Shape>, Refusal> {
        let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
        match slot.desc.value_kind {
            ValueKind::List { fixed } => {
                let item = slot.desc.item().filter(|_| event == ValueEvent::ListStart);
                let item = item.ok_or(mismatch)?;
                let fixed = fixed.map(|count| usize::try_from(count).unwrap_or(usize::MAX));
                // An array, or a list whose length is bounded (by its field, or by the cap of
                // the reader), may be refused whole; any other list costs no copy.
                if fixed.is_some() || slot.length().is_some() || self.list_cap.is_some() {
                    self.keep_whole(&slot, undo);
                }
                if fixed.is_none() {
                    self.write(slot.peel, |target| target.resize_items(0))
                        .map_err(bare)?;
                }
                Ok(Some(Shape::Items {
                    item,
                    bounds: slot.field,
                    outer: slot.outer,
                    length: slot.length(),
                    item_kind: slot.item_kind,
                    next: 0,
                    written: 0,
                    counted: false,
                    fixed,
                    overflowed: false,
                    refused: false,
                    peel: slot.peel,
                    rank: slot.rank,
                }))
            }
            ValueKind::WorldPosition if event == ValueEvent::ListStart => {
                Ok(Some(Shape::Position {
                    values: [0.0; t3dd_math::AXES],
                    count: 0,
                    ranges: slot.ranges(),
                    peel: slot.peel,
                    append: slot.append,
                }))
            }
            _ if event.opens() => Err(mismatch),
            _ => {
                let carrier = self.read_scalar(slot, event)?;
                self.store(slot, carrier, span)?;
                Ok(None)
            }
        }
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
        } = self.stacks.frames[top].shape
        else {
            return Ok(());
        };
        if let Some(rank) = awaiting {
            if !event.begins_value() {
                return self.misplaced(top, event, span);
            }
            self.stacks.frames[top].shape = Shape::Table {
                fields,
                seen_at,
                awaiting: None,
                peel,
            };
            let Some(field) = fields.get(rank) else {
                return self.fail(event, span, 1, bare(ReflectError::NoSuchField));
            };
            self.save_format(top, fields, rank, span);
            return self.begin_value(Slot::of_field(field, rank, None), event, span, 1);
        }
        match event {
            ValueEvent::Key(name) => {
                let Some(rank) = field_rank(fields, name) else {
                    return self.unknown_field(name, span);
                };
                let (word, bit) = bit_place(rank);
                let word = seen_at + word;
                if self.stacks.seen[word] & bit != 0 {
                    self.push_step(rank);
                    let refused = self.refuse_next(bare(ReflectError::DuplicateField), span);
                    self.pop_steps(1);
                    return refused;
                }
                self.stacks.seen[word] |= bit;
                self.push_step(rank);
                self.stacks.frames[top].shape = Shape::Table {
                    fields,
                    seen_at,
                    awaiting: Some(rank),
                    peel,
                };
                Ok(())
            }
            ValueEvent::TableEnd => {
                let checked = self.check_timecodes(top, fields, peel, Ok(()));
                self.close(top);
                checked
            }
            _ => self.misplaced(top, event, span),
        }
    }

    /// A key the table does not have: refused, or its value kept for the sink.
    fn unknown_field(&mut self, name: &str, span: TextSpan) -> Result<(), ReadError> {
        match self.unknown {
            UnknownFields::Refuse => self.refuse_next(bare(ReflectError::NoSuchField), span),
            UnknownFields::Keep(_) => {
                self.stacks.unknown_name.clear();
                self.stacks.unknown_name.push_str(name);
                self.skip_next(true, span);
                Ok(())
            }
        }
    }

    /// Keeps the value of the field at `rank` of the composite at `top`, before the document
    /// writes it, when it is the format of a neighbor time code: put back if a time code the
    /// document does not give no longer fits it.
    fn save_format(
        &mut self,
        top: usize,
        fields: &'static [FieldDesc],
        rank: usize,
        span: TextSpan,
    ) {
        let formats_a_neighbor = fields[rank].value_kind == ValueKind::TimecodeFormat
            && fields.iter().any(
                |field| matches!(neighbor_format(fields, field), Some((_, Some(at))) if at == rank),
            );
        if !formats_a_neighbor {
            return;
        }
        if let Some(format) = self
            .target(0)
            .ok()
            .and_then(|value| value_as::<TimecodeFormat>(&*value).copied())
        {
            self.stacks.saved_formats.push(SavedFormat {
                frame: top,
                rank,
                format,
                span,
            });
        }
    }

    /// Checks, at the end of the composite at `top`, the time codes whose format is a neighbor
    /// field. First the formats the document changed: one under which a time code, as it
    /// will stand, no longer fits is refused and put back. Then the time codes the document
    /// gave: each is written once it fits its format. A composite whose document gave no
    /// format and no time code costs nothing. The first error is returned, `first` when the end
    /// of the composite is refused itself, and the others queued after it (`next_error`).
    fn check_timecodes(
        &mut self,
        top: usize,
        fields: &'static [FieldDesc],
        peel: u32,
        mut first: Result<(), ReadError>,
    ) -> Result<(), ReadError> {
        let mut at = self.stacks.formats_from(top);
        while let Some(&saved) = self.stacks.saved_formats.get(at) {
            at += 1;
            if !self.format_fits_its_time_codes(top, fields, peel, saved) {
                let refused = self.restore_format(top, saved.rank);
                self.note(&mut first, refused);
            }
        }
        // The held time codes stay in the table: the frame closed next drops them.
        let mut at = self.stacks.timecodes_from(top);
        while let Some(&held) = self.stacks.held_timecodes.get(at) {
            // One already an item is only checked here: refused, it leaves its list below.
            let format = self.format_of_held(at, fields, peel);
            at += 1;
            let checked = format.map_or(Ok(()), |format| {
                check_timecode(held.timecode, held.drop_frame, format)
            });
            let written = match checked {
                Ok(()) => self.write_held(&held),
                Err(refusal) => {
                    if let Place::Field {
                        filled: Some(filled),
                        ..
                    } = held.place
                    {
                        let path = held.path;
                        self.undo(Undo::Empty { path, peel: filled });
                    }
                    Err(ReadError {
                        error: refusal.error,
                        path: held.path,
                        span: held.span,
                        admitted: refusal.admitted,
                    })
                }
            };
            self.note(&mut first, written);
        }
        // The arrays and the lists whose time codes were just checked.
        while let Some(list) = self.stacks.held_lists.pop_if(|list| list.frame == top) {
            let format = self.format_of_held(list.held.start, fields, peel);
            if !self.stacks.is_put_back(&list, format) {
                self.take_out(&list, format);
                self.stacks.discard(list.undo);
                continue;
            }
            self.undo(list.undo);
            // An array is refused by the error of its time code alone.
            if let Some(length) = list.length.filter(|_| list.leaves.is_some()) {
                let refused = Err(ReadError {
                    error: ReflectError::TooShort,
                    path: list.path,
                    span: list.span,
                    admitted: Admitted::Length(length),
                });
                self.note(&mut first, refused);
            }
        }
        first
    }

    /// Takes out of `list` the items that hold a time code that does not fit `format`. Those
    /// after them move up, each copied once through one value of their type: linear in the
    /// items, and nothing when every time code fits.
    fn take_out(&mut self, list: &HeldList, format: Option<TimecodeFormat>) {
        let Some(steps) = list.leaves else {
            return;
        };
        let mut at = list.held.start;
        while at < list.held.end {
            let Some(&first) = self.stacks.held_timecodes.get(at) else {
                return;
            };
            if first.fits(format) {
                at += 1;
                continue;
            }
            // Every time code of the same innermost list, up to the end of those of `list`.
            let mut inner = first.path;
            while inner.steps().count() >= steps {
                inner.pop();
            }
            let rank_at = |path: &FieldPath| {
                let step = path.steps().nth(steps - 1)?;
                usize::try_from(step).ok()
            };
            let Some(left) = rank_at(&first.path) else {
                return;
            };
            let count = match self.target_at(&inner, 0).and_then(innermost) {
                Ok(target) => target.item_count(),
                Err(_) => return,
            };
            let mut spare: Option<Box<dyn Reflect>> = None;
            let mut write = left;
            for read in left..count {
                let mut leaves = false;
                while let Some(held) = self.stacks.held_timecodes[..list.held.end].get(at)
                    && same_steps(&held.path, &first.path, steps - 1)
                    && rank_at(&held.path) == Some(read)
                {
                    leaves |= !held.fits(format);
                    at += 1;
                }
                if leaves {
                    continue;
                }
                if self.move_item(&inner, (read, write), &mut spare).is_err() {
                    // Items without a starting value do not move: the list ends here.
                    break;
                }
                write += 1;
            }
            if let Some(spare) = spare {
                self.stacks.keep_spare(spare);
            }
            self.target_at(&inner, 0)
                .and_then(innermost)
                .and_then(|target| target.resize_items(write))
                .ok();
            // Past the time codes of this list a break left.
            while let Some(held) = self.stacks.held_timecodes[..list.held.end].get(at)
                && same_steps(&held.path, &first.path, steps - 1)
            {
                at += 1;
            }
        }
    }

    /// Copies the item `from` of the list at `path` over its item `to`, through `spare`.
    fn move_item(
        &mut self,
        path: &FieldPath,
        (from, to): (usize, usize),
        spare: &mut Option<Box<dyn Reflect>>,
    ) -> Result<(), ReflectError> {
        if spare.is_none() {
            let list = innermost(self.target_at(path, 0)?)?;
            let desc = list
                .field(from)
                .ok_or(ReflectError::NoSuchField)?
                .type_desc();
            let make = desc.default_value.ok_or(ReflectError::NoDefault)?;
            *spare = Some(self.stacks.spare_or_make(desc, make));
        }
        let spare = spare.as_mut().ok_or(ReflectError::NoDefault)?;
        let list = innermost(self.target_at(path, 0)?)?;
        copy_value(
            &mut **spare,
            list.field(from).ok_or(ReflectError::NoSuchField)?,
        )?;
        copy_value(
            list.field_mut(to).ok_or(ReflectError::NoSuchField)?,
            &**spare,
        )
    }

    /// The format of the held time code `at`, a neighbor field of the composite of `fields` at
    /// the path.
    fn format_of_held(
        &self,
        at: usize,
        fields: &'static [FieldDesc],
        peel: u32,
    ) -> Option<TimecodeFormat> {
        let field = fields.get(self.stacks.held_timecodes.get(at)?.rank)?;
        let (source, _) = neighbor_format(fields, field)?;
        timecode_format(self.value_at(peel)?, fields, source)
    }

    /// Keeps the first error of an event in `first`, and queues the others after it.
    fn note(&mut self, first: &mut Result<(), ReadError>, result: Result<(), ReadError>) {
        if let Err(error) = result {
            if first.is_ok() {
                *first = Err(error);
            } else {
                self.stacks.further_errors.push_back(error);
            }
        }
    }

    /// Whether the format `saved` was kept for, in the composite at `top`, is unchanged, or
    /// fits every time code that depends on it as that time code will stand: an array or a list
    /// given that will be put back must fit as it was; a list given keeps only the time codes
    /// that fit; a time code given that fits is taken; any other stays as it is, and must fit.
    fn format_fits_its_time_codes(
        &self,
        top: usize,
        fields: &'static [FieldDesc],
        peel: u32,
        saved: SavedFormat,
    ) -> bool {
        let Some(owner) = self.value_at(peel) else {
            return true;
        };
        let Some(format) = owner
            .field(saved.rank)
            .and_then(value_as::<TimecodeFormat>)
            .copied()
        else {
            return true;
        };
        if format == saved.format {
            return true;
        }
        fields.iter().enumerate().all(|(rank, field)| {
            if !matches!(neighbor_format(fields, field), Some((_, Some(at))) if at == saved.rank) {
                return true;
            }
            let list = self.stacks.held_lists.iter().find(|list| {
                let rank_of = |held: &HeldTimecode| held.rank;
                list.frame == top && self.stacks.held_of(list).first().map(rank_of) == Some(rank)
            });
            if let Some(list) = list {
                // Kept, it holds only time codes of the format.
                return match &list.undo {
                    Undo::Restore { copy, .. } if self.stacks.is_put_back(list, Some(format)) => {
                        holds_timecodes_of(&**copy, format)
                    }
                    _ => true,
                };
            }
            // Taken if it fits.
            self.stacks
                .held_timecodes
                .iter()
                .skip(self.stacks.timecodes_from(top))
                .any(|held| {
                    held.rank == rank && held.place != Place::Item && held.fits(Some(format))
                })
                || owner
                    .field(rank)
                    .is_none_or(|value| holds_timecodes_of(value, format))
        })
    }

    /// The value at the path, to read, `peel` optional values entered.
    fn value_at(&self, peel: u32) -> Option<&dyn Reflect> {
        if self.overflow > 0 {
            return None;
        }
        let mut value = resolve(&*self.root, &self.path).ok()?;
        for _ in 0..peel {
            if matches!(value.type_desc().value_kind, ValueKind::Optional) {
                value = value.field(0)?;
            }
        }
        Some(value)
    }

    /// Writes a time code held until the end of its composite, unless it is an item already.
    fn write_held(&mut self, held: &HeldTimecode) -> Result<(), ReadError> {
        let Place::Field { peel, .. } = held.place else {
            return Ok(());
        };
        self.target_at(&held.path, peel)
            .and_then(|target| target.set_from(&held.timecode))
            .map_err(|error| ReadError {
                error,
                path: held.path,
                span: held.span,
                admitted: Admitted::Nothing,
            })
    }

    /// Refuses the format at `format_rank` of the composite at `top`, and puts back the value
    /// it had before the document.
    fn restore_format(&mut self, top: usize, format_rank: usize) -> Result<(), ReadError> {
        let saved = self
            .stacks
            .saved_formats
            .iter()
            .find(|saved| saved.frame == top && saved.rank == format_rank)
            .copied();
        self.push_step(format_rank);
        if let Some(saved) = saved {
            // The value it had a moment ago: putting it back cannot be refused.
            self.write(0, |target| target.set_from(&saved.format)).ok();
        }
        let span = saved.map_or(self.stacks.frames[top].start, |saved| saved.span);
        let error = self.error(
            Refusal::new(
                ReflectError::TextInvalid,
                Admitted::Form(FORMAT_OF_NEIGHBORS),
            ),
            span,
        );
        self.pop_steps(1);
        Err(error)
    }

    fn push_variant(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Variant { desc, stage, peel } = self.stacks.frames[top].shape else {
            return Ok(());
        };
        let set_stage = |reader: &mut Self, stage| {
            reader.stacks.frames[top].shape = Shape::Variant { desc, stage, peel };
        };
        match stage {
            VariantStage::Key => match event {
                ValueEvent::Key(name) => {
                    set_stage(self, VariantStage::End);
                    let Some(rank) = desc.variant_rank(name) else {
                        return self.refuse_next(bare(ReflectError::NoSuchField), span);
                    };
                    if desc.variants[rank].fields.is_empty() {
                        let mismatch = Refusal::new(
                            ReflectError::TypeMismatch,
                            Admitted::Kind(ValueKind::Text),
                        );
                        return self.refuse_next(mismatch, span);
                    }
                    set_stage(self, VariantStage::Value(rank));
                    Ok(())
                }
                ValueEvent::TableEnd => {
                    let error = self.error(bare(ReflectError::TooShort), span);
                    self.undo_frame(top);
                    self.close(top);
                    Err(error)
                }
                _ => self.misplaced(top, event, span),
            },
            VariantStage::Value(rank) => {
                if !event.begins_value() {
                    return self.misplaced(top, event, span);
                }
                set_stage(self, VariantStage::End);
                self.begin_variant(top, desc, rank, peel, event, span)
            }
            VariantStage::End => match event {
                ValueEvent::TableEnd => {
                    self.close(top);
                    Ok(())
                }
                ValueEvent::Key(_) => {
                    let error = self.error(bare(ReflectError::TooLong), span);
                    self.skip_next(false, span);
                    Err(error)
                }
                _ => self.misplaced(top, event, span),
            },
        }
    }

    /// Begins the value of the variant `rank`, the enumeration at the path. The variant
    /// changes only for a value accepted: a scalar is read before, a table or a list is
    /// checked before, any other value puts the variant back when refused.
    fn begin_variant(
        &mut self,
        top: usize,
        desc: &'static TypeDesc,
        rank: usize,
        peel: u32,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let owner = self.path;
        let current = self.target(peel).map(|target| target.variant_rank());
        self.push_step(rank);
        self.stacks.frames[top].steps += 1;
        let current = match current {
            Ok(current) => current,
            Err(error) => return self.fail(event, span, 0, bare(error)),
        };
        let variant = &desc.variants[rank];
        let switching = current != Some(rank);
        let mismatch = Refusal::new(
            ReflectError::TypeMismatch,
            Admitted::Kind(ValueKind::Composite),
        );
        if !variant.is_wrapper() {
            let opened = match (variant.kind, event) {
                (TypeKind::Tuple, ValueEvent::ListStart) => Shape::Ranked {
                    fields: variant.fields,
                    next: 0,
                    overflowed: false,
                    peel: 0,
                },
                (TypeKind::Struct, ValueEvent::TableStart) => self.table(variant.fields, 0),
                _ => return self.fail(event, span, 0, mismatch),
            };
            // The variant changes now; a tuple refused at its end puts it back. Already there,
            // its tuple is put back too, unless what holds the enumeration covers it.
            let uncovered = matches!(self.stacks.frames[top].undo, Undo::Nothing)
                && self.holder_of(top).is_none();
            let undo = match self.select_with_undo(&owner, peel, desc, current, rank) {
                Ok(_) if !switching && uncovered && variant.kind == TypeKind::Tuple => self
                    .variant_snapshot(&owner, peel, desc, current)
                    .of_frame(owner, peel),
                Ok(undo) => undo.of_frame(owner, peel),
                Err(error) => {
                    if let Shape::Table { seen_at, .. } = opened {
                        self.stacks.seen.truncate(seen_at);
                    }
                    return self.fail(event, span, 0, bare(error));
                }
            };
            self.open(opened, 0, span, undo);
            return Ok(());
        }
        let Some(field) = variant.fields.first() else {
            return self.fail(event, span, 0, mismatch);
        };
        let slot = Slot::of_field(field, 0, None);
        if slot.is_scalar() && event.opens() {
            // A table or a list for a scalar: refused at once, without a copy of the variant.
            self.push_step(0);
            let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
            return self.fail(event, span, 1, mismatch);
        }
        if switching && slot.is_scalar() {
            // Read and checked before the variant changes.
            self.push_step(0);
            let result = self
                .read_scalar(slot, event)
                .and_then(|carrier| self.switch_variant(owner, peel, rank, slot, carrier, span))
                .map_err(|refusal| self.error(refusal, span));
            self.pop_steps(1);
            return result;
        }
        let undo = match self.select_with_undo(&owner, peel, desc, current, rank) {
            Ok(undo) => undo,
            Err(error) => return self.fail(event, span, 0, bare(error)),
        };
        self.push_step(0);
        // The value puts the variant back if refused, at once or at the end of its frame:
        // the whole enumeration, which covers what the value would put back itself, so that
        // it makes no copy of its own. Without a change, an optional value it fills is its
        // own undo.
        self.begin_value_undone_by(slot, event, span, 1, undo.of_frame(owner, peel))
    }

    /// Makes `rank` the current variant of the enumeration at `owner`, whose variant is
    /// `current`, after a copy of it to put it back: that copy, nothing when `rank` already
    /// is the current variant, or the error of the change, the copy then kept for the next
    /// value of its type.
    fn select_with_undo(
        &mut self,
        owner: &FieldPath,
        peel: u32,
        desc: &'static TypeDesc,
        current: Option<usize>,
        rank: usize,
    ) -> Result<VariantUndo, ReflectError> {
        if current == Some(rank) {
            return Ok(VariantUndo::Nothing);
        }
        let undo = self.variant_snapshot(owner, peel, desc, current);
        match self
            .target_at(owner, peel)
            .and_then(|target| target.select_variant(rank))
        {
            Ok(()) => Ok(undo),
            Err(error) => {
                self.stacks.recycle(undo);
                Err(error)
            }
        }
    }

    /// Makes `rank` the current variant of the enumeration at `owner`, its field made from
    /// `carrier`; a name to intern is held until the end.
    fn switch_variant(
        &mut self,
        owner: FieldPath,
        peel: u32,
        rank: usize,
        slot: Slot,
        carrier: Carrier<'_>,
        span: TextSpan,
    ) -> Result<(), Refusal> {
        if self.overflow > 0 {
            return Err(bare(ReflectError::PathTooLong));
        }
        if let Carrier::NameText(text) = carrier {
            self.hold_name(NameTarget::Variant(owner, rank), peel, text, span);
            return Ok(());
        }
        let refusal = |error| Refusal::new(error, Admitted::Kind(slot.kind));
        let target = self.target_at(&owner, peel).map_err(refusal)?;
        with_carried(carrier, slot.kind, |value| {
            target.select_variant_with(rank, value)
        })
        .and_then(|written| written)
        .map_err(refusal)
    }

    /// What puts the enumeration at `owner` back as it is, before its variant or its tuple
    /// changes.
    fn variant_snapshot(
        &mut self,
        owner: &FieldPath,
        peel: u32,
        desc: &'static TypeDesc,
        current: Option<usize>,
    ) -> VariantUndo {
        let Some(old) = current else {
            return VariantUndo::Nothing;
        };
        if desc
            .variants
            .get(old)
            .is_some_and(|variant| variant.fields.is_empty())
        {
            return VariantUndo::Select(old);
        }
        // A variant with data: a copy, from the starting value of the type. A type without
        // one cannot be copied, and keeps the new variant.
        let Some(make) = desc.default_value else {
            return VariantUndo::Nothing;
        };
        let mut copy = self.stacks.spare_or_make(desc, make);
        let copied = match self.target_at(owner, peel) {
            Ok(target) => copy_value(&mut *copy, &*target).is_ok(),
            Err(_) => false,
        };
        if copied {
            VariantUndo::Copy(copy)
        } else {
            self.stacks.keep_spare(copy);
            VariantUndo::Nothing
        }
    }

    /// Puts the enumeration at `owner` back as it was.
    fn restore_variant(&mut self, owner: &FieldPath, peel: u32, undo: VariantUndo) {
        // It was this value a moment ago: putting it back cannot be refused.
        if let Ok(target) = self.target_at(owner, peel) {
            match &undo {
                VariantUndo::Nothing => {}
                VariantUndo::Select(old) => {
                    target.select_variant(*old).ok();
                }
                VariantUndo::Copy(copy) => {
                    copy_value(target, &**copy).ok();
                }
            }
        }
        self.stacks.recycle(undo);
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
            outer,
            length,
            item_kind,
            next,
            written,
            counted: _,
            fixed,
            overflowed,
            refused,
            peel,
            rank,
        } = self.stacks.frames[top].shape
        else {
            return Ok(());
        };
        let count = if fixed.is_some() { next } else { written };
        if event == ValueEvent::ListEnd {
            let start = self.stacks.frames[top].start;
            let counted = match fixed {
                Some(fixed) if next < fixed => Err(bare(ReflectError::TooShort)),
                // Past the count: refused at the first item too many, once.
                _ if overflowed => Ok(()),
                _ => check_count(length, count),
            };
            let result = counted.map_err(|refusal| self.error(refusal, start.through(span)));
            // Refused whole: too short, past its count or its length, or an array one of whose
            // items was refused, which said its error.
            if result.is_err() || overflowed || refused {
                self.undo_frame(top);
            } else {
                self.hold_list(top, start.through(span));
            }
            self.close(top);
            return result;
        }
        if !event.begins_value() {
            return self.misplaced(top, event, span);
        }
        let past_fixed = fixed.is_some_and(|fixed| next >= fixed);
        let past = |max: u32| usize::try_from(max).is_ok_and(|max| count >= max);
        let past_length = length.is_some_and(|length| past(length.max));
        // The cap of the reader bounds a list that grows, past what its field admits. It counts
        // the items given, refused ones too, so that a list of refused items stops there.
        let cap = self
            .list_cap
            .filter(|&cap| fixed.is_none() && usize::try_from(cap).is_ok_and(|cap| next >= cap));
        if let Shape::Items {
            next,
            overflowed,
            counted,
            ..
        } = &mut self.stacks.frames[top].shape
        {
            *next += 1;
            *counted = false;
            *overflowed |= past_fixed || past_length || cap.is_some();
        }
        if past_fixed || past_length || cap.is_some() {
            self.pass_over(event, span);
            if overflowed {
                // One error for the items too many, not one each.
                return Ok(());
            }
            let admitted = match (past_length, cap) {
                (false, Some(cap)) => Admitted::Length(LengthRange {
                    min: length.map_or(0, |length| length.min),
                    max: cap,
                }),
                _ => length.map_or(Admitted::Nothing, Admitted::Length),
            };
            return Err(self.error(Refusal::new(ReflectError::TooLong, admitted), span));
        }
        let mut slot = Slot {
            desc: item.type_desc(),
            kind: item.value_kind.refined_by(item_kind),
            item_kind,
            field: bounds,
            outer,
            whole: false,
            rank,
            peel: 0,
            append: None,
        };
        if fixed.is_some() {
            self.push_step(next);
            let result = self.begin_value(slot, event, span, 1);
            if result.is_err() {
                self.refuse_item(top + 1);
            }
            return result;
        }
        // An item read whole (a scalar, a world position, a variant named by a text) is made
        // from the value read and added once accepted; any other is made from its starting
        // value, and removed again when refused, at once or at the end of its frame.
        let made = if slot.reads_whole(event) {
            slot.append = Some(self.path);
            slot.peel = peel;
            false
        } else {
            if let Err(error) = self.write(peel, |list| list.resize_items(written + 1)) {
                self.push_step(written);
                return self.fail(event, span, 1, bare(error));
            }
            true
        };
        self.push_step(written);
        let result = self.begin_value(slot, event, span, 1);
        // A world position is added at its end, and counted then.
        let added_later = matches!(
            self.stacks.frames.get(top + 1).map(|frame| &frame.shape),
            Some(Shape::Position {
                append: Some(_),
                ..
            })
        );
        match result {
            Ok(()) if added_later => {}
            Ok(()) => {
                let under_way = self.stacks.frames.len() > top + 1;
                if let Shape::Items {
                    written, counted, ..
                } = &mut self.stacks.frames[top].shape
                {
                    *written += 1;
                    *counted = under_way;
                }
            }
            Err(_) if made => {
                // It did not exist: removing it again cannot be refused.
                self.write(peel, |list| list.resize_items(written)).ok();
            }
            Err(_) => {}
        }
        result
    }

    /// Holds the array or the list at `top`, accepted, when it is the value of a field and the
    /// time codes it holds wait for their format: what puts it back goes with it, to the end
    /// of its composite.
    fn hold_list(&mut self, top: usize, span: TextSpan) {
        let Shape::Items {
            item,
            length,
            written,
            fixed,
            ..
        } = self.stacks.frames[top].shape
        else {
            return;
        };
        let held = self.stacks.frames[top].marks.timecodes..self.stacks.held_timecodes.len();
        // An item of another list or array waits with it.
        let frame = match self.stacks.held_timecodes.get(held.start) {
            Some(held) if held.frame + 1 == top => held.frame,
            _ => return,
        };
        let path = self.path;
        let steps = path.steps().count();
        let undo = core::mem::replace(&mut self.stacks.frames[top].undo, Undo::Nothing);
        self.stacks.held_lists.push(HeldList {
            frame,
            held,
            steps,
            leaves: innermost_growing(fixed.is_none(), item).map(|depth| steps + depth),
            count: written,
            length,
            path,
            span,
            undo,
        });
    }

    fn push_ranked(
        &mut self,
        top: usize,
        event: ValueEvent<'_>,
        span: TextSpan,
    ) -> Result<(), ReadError> {
        let Shape::Ranked {
            fields,
            next,
            overflowed,
            peel,
        } = self.stacks.frames[top].shape
        else {
            return Ok(());
        };
        if event == ValueEvent::ListEnd {
            let start = self.stacks.frames[top].start;
            let short = next < fields.len();
            let counted = if short {
                Err(self.error(bare(ReflectError::TooShort), start.through(span)))
            } else {
                Ok(())
            };
            let checked = self.check_timecodes(top, fields, peel, counted);
            if short {
                self.undo_frame(top);
            }
            self.close(top);
            return checked;
        }
        if !event.begins_value() {
            return self.misplaced(top, event, span);
        }
        let Some(field) = fields.get(next) else {
            self.stacks.frames[top].shape = Shape::Ranked {
                fields,
                next: next + 1,
                overflowed: true,
                peel,
            };
            if overflowed {
                // One error for the fields too many, not one each.
                self.pass_over(event, span);
                return Ok(());
            }
            return self.fail(event, span, 0, bare(ReflectError::TooLong));
        };
        self.stacks.frames[top].shape = Shape::Ranked {
            fields,
            next: next + 1,
            overflowed,
            peel,
        };
        self.push_step(next);
        self.save_format(top, fields, next, span);
        self.begin_value(Slot::of_field(field, next, None), event, span, 1)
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
            ranges,
            peel,
            append,
        } = self.stacks.frames[top].shape
        else {
            return Ok(());
        };
        if event == ValueEvent::ListEnd {
            let start = self.stacks.frames[top].start;
            let result = if count == values.len() {
                let position = WorldPosition::from_array(values);
                let written = match append {
                    _ if self.overflow > 0 => Err(ReflectError::PathTooLong),
                    Some(list) => self
                        .target_at(&list, peel)
                        .and_then(|list| list.push_item(&position)),
                    None => self.write(peel, |target| target.set_from(&position)),
                };
                written.map_err(|error| self.error(bare(error), start.through(span)))
            } else {
                Err(self.error(
                    Refusal::new(
                        ReflectError::TooShort,
                        Admitted::Kind(ValueKind::WorldPosition),
                    ),
                    start.through(span),
                ))
            };
            if result.is_err() {
                self.undo_frame(top);
            }
            self.close(top);
            // An item added at the end of its list: counted now.
            if result.is_ok()
                && append.is_some()
                && let Some(Shape::Items { written, .. }) =
                    self.stacks.frames.last_mut().map(|frame| &mut frame.shape)
            {
                *written += 1;
            }
            return result;
        }
        if !event.begins_value() {
            return self.misplaced(top, event, span);
        }
        // A coordinate is kept only once checked; the first refused refuses the position,
        // which is not written, and the rest of it is passed over.
        let checked = match (
            values.get_mut(count),
            float_of(event, EXACT_JSON_INTEGER.unsigned_abs()),
        ) {
            (None, _) => Err(Refusal::new(
                ReflectError::TooLong,
                Admitted::Kind(ValueKind::WorldPosition),
            )),
            (Some(_), None) => Err(Refusal::new(
                ReflectError::TypeMismatch,
                Admitted::Kind(ValueKind::Float { bits: BITS_64 }),
            )),
            (Some(slot), Some(coordinate)) => ranges.check_float(BITS_64, coordinate).map(|_| {
                *slot = coordinate;
            }),
        };
        match checked {
            Ok(()) => {
                self.stacks.frames[top].shape = Shape::Position {
                    values,
                    count: count + 1,
                    ranges,
                    peel,
                    append,
                };
                Ok(())
            }
            Err(refusal) => {
                let error = self.error(refusal, span);
                self.undo_frame(top);
                self.resync(top, 1 + u32::from(event.opens()));
                Err(error)
            }
        }
    }

    // ---- scalars ------------------------------------------------------------------------

    /// Reads and checks the scalar `event` for `slot`, without writing it.
    fn read_scalar<'t>(
        &mut self,
        slot: Slot,
        event: ValueEvent<'t>,
    ) -> Result<Carrier<'t>, Refusal> {
        let mismatch = Refusal::new(ReflectError::TypeMismatch, Admitted::Kind(slot.kind));
        match (slot.kind, event) {
            (ValueKind::Bool, ValueEvent::Bool(value)) => Ok(Carrier::Bool(value)),
            (ValueKind::Int { bits, signed }, _) => {
                read_int(slot, bits, signed, event, self.one_integer_form)
            }
            (ValueKind::Float { bits }, _) => read_float(slot, bits, event),
            (ValueKind::Text | ValueKind::TextKey, ValueEvent::Text(text)) => {
                check_text(slot.kind, slot.length(), slot.pattern(), text)?;
                Ok(Carrier::Text(text))
            }
            (ValueKind::Name, ValueEvent::Text(text)) => {
                check_text(slot.kind, slot.length(), slot.pattern(), text)?;
                match self.names {
                    // Refused here, where its item still leaves its list, not once interned.
                    NameRule::Intern
                        if usize::try_from(name_max_bytes())
                            .is_ok_and(|most| text.len() > most) =>
                    {
                        Err(Refusal::new(
                            ReflectError::TooLong,
                            Admitted::Form(NAME_FORM),
                        ))
                    }
                    NameRule::Intern => Ok(Carrier::NameText(text)),
                    NameRule::LookupOnly => find_name(text).map(Carrier::Name).ok_or(Refusal::new(
                        ReflectError::TextInvalid,
                        Admitted::Form(KNOWN_NAME_FORM),
                    )),
                }
            }
            (ValueKind::StableId, ValueEvent::Text(text)) => StableId::parse(text)
                .map(Carrier::StableId)
                .map_err(form_refusal),
            (ValueKind::EntityHandle, ValueEvent::Text(text)) => RawHandle::parse(text)
                .map(Carrier::Entity)
                .map_err(form_refusal),
            (ValueKind::AssetRef, ValueEvent::Text(text)) => AssetId::parse(text)
                .map(Carrier::Asset)
                .map_err(form_refusal),
            (ValueKind::Rate, ValueEvent::Text(text)) => {
                Rate::parse(text).map(Carrier::Rate).map_err(form_refusal)
            }
            (ValueKind::Rate, ValueEvent::Int(whole)) => whole_rate(u32::try_from(whole).ok()),
            (ValueKind::Rate, ValueEvent::Unsigned(whole)) => whole_rate(u32::try_from(whole).ok()),
            (ValueKind::Timecode { format }, ValueEvent::Text(text)) => {
                let (timecode, drop_frame) = Timecode::parse(text).map_err(form_refusal)?;
                if let TimecodeFormatSource::Fixed(format) = format {
                    check_timecode(timecode, drop_frame, format)?;
                }
                Ok(Carrier::Timecode(timecode, drop_frame))
            }
            (ValueKind::CellKey, ValueEvent::Text(text)) => CellCoords::parse(text)
                .map(Carrier::Cell)
                .map_err(|error| Refusal::new(error, Admitted::Form(CELL_KEY_FORM))),
            _ => Err(mismatch),
        }
    }

    /// Stores a scalar read: written now, or held until its table ends (a time code whose
    /// format is a neighbor field) or the whole value is read (a name to intern).
    fn store(&mut self, slot: Slot, carrier: Carrier<'_>, span: TextSpan) -> Result<(), Refusal> {
        if self.overflow > 0 {
            return Err(bare(ReflectError::PathTooLong));
        }
        match carrier {
            Carrier::NameText(text) => {
                let target = slot.append.map_or(NameTarget::Set, NameTarget::Push);
                self.hold_name(target, slot.peel, text, span);
                return Ok(());
            }
            Carrier::Timecode(timecode, drop_frame)
                if matches!(
                    slot.kind,
                    ValueKind::Timecode {
                        format: TimecodeFormatSource::Field(_)
                    }
                ) =>
            {
                // Held until the end of the composite that holds the field, through the lists and
                // the arrays the time code is in.
                let frames = &self.stacks.frames;
                let owner = frames
                    .iter()
                    .rposition(|frame| !matches!(frame.shape, Shape::Items { .. }))
                    .filter(|&owner| {
                        matches!(
                            frames[owner].shape,
                            Shape::Table { .. } | Shape::Ranked { .. }
                        )
                    });
                if let (Some(rank), Some(frame)) = (slot.rank, owner) {
                    let place = if frame + 1 == frames.len() {
                        Place::Field {
                            peel: slot.peel,
                            filled: None,
                        }
                    } else {
                        self.write_carrier(slot, carrier)?;
                        Place::Item
                    };
                    self.stacks.held_timecodes.push(HeldTimecode {
                        frame,
                        rank,
                        place,
                        path: self.path,
                        timecode,
                        drop_frame,
                        span,
                    });
                    return Ok(());
                }
            }
            _ => {}
        }
        self.write_carrier(slot, carrier)
    }

    /// Holds a name until the whole value is read.
    fn hold_name(&mut self, target: NameTarget, peel: u32, text: &str, span: TextSpan) {
        let start = self.stacks.held_name_texts.len();
        self.stacks.held_name_texts.push_str(text);
        let end = self.stacks.held_name_texts.len();
        self.stacks.held_names.push(HeldName {
            path: self.path,
            peel,
            target,
            start,
            end,
            span,
        });
    }

    /// Chooses the variant without fields `rank` of the enumeration a text named: added at the
    /// end of its list, made by the `set_from` of the empty optional value at the path, or
    /// selected in place. Made from its rank alone (`ChosenVariant`), it needs no starting
    /// value.
    fn choose_variant(&mut self, slot: Slot, rank: usize) -> Result<(), ReflectError> {
        let chosen = ChosenVariant { rank };
        match slot.append {
            _ if self.overflow > 0 => Err(ReflectError::PathTooLong),
            Some(list) => self
                .target_at(&list, slot.peel)
                .and_then(|list| list.push_item(&chosen)),
            None => self.write(slot.peel, |target| {
                if matches!(target.type_desc().value_kind, ValueKind::Optional) {
                    target.set_from(&chosen)
                } else {
                    target.select_variant(rank)
                }
            }),
        }
    }

    /// Writes a scalar into the value at the path; or, for an item to make, through the
    /// `push_item` of its list.
    fn write_carrier(&mut self, slot: Slot, carrier: Carrier<'_>) -> Result<(), Refusal> {
        let refusal = |error| Refusal::new(error, Admitted::Kind(slot.kind));
        let target = match slot.append {
            Some(list) => self.target_at(&list, slot.peel),
            None => self.target(slot.peel),
        };
        let target = target.map_err(refusal)?;
        let appending = slot.append.is_some();
        if let Carrier::Text(text) = carrier {
            return write_text(target, text, appending).map_err(refusal);
        }
        with_carried(carrier, slot.kind, |value| {
            if appending {
                target.push_item(value)
            } else {
                target.set_from(value)
            }
        })
        .and_then(|written| written)
        .map_err(refusal)
    }
}

/// Reads an integer of `bits`: a number, or for 64 bits its canonical decimal text.
fn read_int<'t>(
    slot: Slot,
    bits: u8,
    signed: bool,
    event: ValueEvent<'_>,
    one_form: bool,
) -> Result<Carrier<'t>, Refusal> {
    let of_type = NumericRange::of_int(bits, signed);
    let out_of_type = Refusal::new(ReflectError::OutOfRange, Admitted::Range(of_type));
    // With one form, that of the schema: a 64-bit integer whose ranges pass ±2⁵³ is a
    // decimal text, one whose ranges keep within is a number.
    let ranges = slot.ranges();
    let wide = bits == BITS_64
        && ![ranges.outer, ranges.field]
            .into_iter()
            .flatten()
            .any(NumericRange::within_exact_json_integers);
    let number_form = !one_form || !wide;
    let text_form = bits == BITS_64 && (!one_form || wide);
    let value: i128 = match event {
        ValueEvent::Int(value) if number_form => i128::from(value),
        ValueEvent::Unsigned(value) if number_form => i128::from(value),
        ValueEvent::Text(text) if text_form => {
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
        let value = i64::try_from(value)
            .ok()
            .filter(|&value| of_type.contains_signed(value))
            .ok_or(out_of_type)?;
        ranges.check_signed(value)?;
        Ok(Carrier::Signed(value))
    } else {
        let value = u64::try_from(value)
            .ok()
            .filter(|&value| of_type.contains_unsigned(value))
            .ok_or(out_of_type)?;
        ranges.check_unsigned(value)?;
        Ok(Carrier::Unsigned(value))
    }
}

/// Reads a float of `bits`: a finite float, an infinity, or an integer it holds exactly.
/// NaN is refused.
fn read_float<'t>(slot: Slot, bits: u8, event: ValueEvent<'_>) -> Result<Carrier<'t>, Refusal> {
    let exact_limit = if bits == BITS_32 {
        EXACT_F32_INTEGER
    } else {
        EXACT_JSON_INTEGER.unsigned_abs()
    };
    let value = match (event, float_of(event, exact_limit)) {
        (_, Some(value)) => value,
        (ValueEvent::Int(_) | ValueEvent::Unsigned(_), None) => {
            let limit = i64::try_from(exact_limit).unwrap_or(i64::MAX);
            return Err(Refusal::new(
                ReflectError::OutOfRange,
                Admitted::Range(NumericRange::Signed {
                    min: -limit,
                    max: limit,
                }),
            ));
        }
        (_, None) => {
            return Err(Refusal::new(
                ReflectError::TypeMismatch,
                Admitted::Kind(slot.kind),
            ));
        }
    };
    // An infinity given as such is kept, as a scene writes one; the ranges still apply.
    Ok(match slot.ranges().check_infinity(bits, value)? {
        FloatValue::Wide(value) => Carrier::Wide(value),
        FloatValue::Narrow(value) => Carrier::Narrow(value),
    })
}

/// Writes `text` into `target`, or adds it at the end when `appending`: in place for a
/// `String`, an empty optional `String` or a list of them, so that the text is copied once.
fn write_text(target: &mut dyn Reflect, text: &str, appending: bool) -> Result<(), ReflectError> {
    if appending {
        if let Some(list) = value_as_mut::<Vec<String>>(target) {
            list.push(text.to_owned());
            return Ok(());
        }
        return target.push_item(&text.to_owned());
    }
    if let Some(string) = value_as_mut::<String>(target) {
        string.clear();
        string.push_str(text);
        return Ok(());
    }
    if let Some(option) = value_as_mut::<Option<String>>(target) {
        match option {
            Some(string) => {
                string.clear();
                string.push_str(text);
            }
            None => *option = Some(text.to_owned()),
        }
        return Ok(());
    }
    target.set_from(&text.to_owned())
}

/// The value inside a full optional value.
fn enter_optional(value: &mut dyn Reflect) -> Result<&mut dyn Reflect, ReflectError> {
    if !matches!(value.type_desc().value_kind, ValueKind::Optional) {
        return Ok(value);
    }
    value.field_mut(0).ok_or(ReflectError::NoSuchField)
}

/// The list inside `value`, every optional value around it entered.
fn innermost(mut value: &mut dyn Reflect) -> Result<&mut dyn Reflect, ReflectError> {
    while matches!(value.type_desc().value_kind, ValueKind::Optional) {
        value = enter_optional(value)?;
    }
    Ok(value)
}

/// How deep the innermost list that grows is, from a list that `grows` or an array of `item`,
/// at 1, through the lists, the arrays and the optional values of its items. `None` without
/// one.
fn innermost_growing(grows: bool, item: &'static FieldDesc) -> Option<usize> {
    let mut depth = 1;
    let mut growing = grows.then_some(depth);
    let mut desc = item.type_desc();
    while let (ValueKind::Optional | ValueKind::List { .. }, Some(item)) =
        (desc.value_kind, desc.item())
    {
        if let ValueKind::List { fixed } = desc.value_kind {
            depth += 1;
            if fixed.is_none() {
                growing = Some(depth);
            }
        }
        desc = item.type_desc();
    }
    growing
}

/// Whether `a` and `b` share their first `count` steps.
fn same_steps(a: &FieldPath, b: &FieldPath, count: usize) -> bool {
    a.steps().take(count).eq(b.steps().take(count))
}

/// Whether every time code of `value` (a time code, or a list or optional value of them)
/// names an image of `format`.
fn holds_timecodes_of(value: &dyn Reflect, format: TimecodeFormat) -> bool {
    match value.type_desc().value_kind {
        ValueKind::Optional | ValueKind::List { .. } => (0..value.item_count())
            .filter_map(|index| value.field(index))
            .all(|item| holds_timecodes_of(item, format)),
        _ => value_as::<Timecode>(value).is_none_or(|timecode| timecode.to_index(format).is_ok()),
    }
}

/// A refusal that has nothing to say of what the field admits.
fn bare(error: ReflectError) -> Refusal {
    Refusal::new(error, Admitted::Nothing)
}

/// The float an event gives: a float, or an integer within ±`exact_limit` (at most 2⁵³),
/// which a float holds exactly. `None` for an integer past the limit and any other event.
fn float_of(event: ValueEvent<'_>, exact_limit: u64) -> Option<f64> {
    match event {
        ValueEvent::Float(value) => Some(value),
        // Within ±2⁵³: every such integer is a float, the nearest is the integer itself.
        ValueEvent::Int(value) if value.unsigned_abs() <= exact_limit => {
            Some(nearest_float_of_signed(value))
        }
        ValueEvent::Unsigned(value) if value <= exact_limit => {
            Some(nearest_float_of_unsigned(value))
        }
        _ => None,
    }
}

/// A whole rate, from an integer that fits 32 bits.
fn whole_rate<'t>(whole: Option<u32>) -> Result<Carrier<'t>, Refusal> {
    whole
        .and_then(|whole| Rate::new(whole, 1).ok())
        .map(Carrier::Rate)
        .ok_or(Refusal::new(
            ReflectError::OutOfRange,
            Admitted::Form(WHOLE_RATE_FORM),
        ))
}

/// The time code format a field takes from a neighbor field, and the rank of that field.
fn neighbor_format(
    fields: &[FieldDesc],
    field: &FieldDesc,
) -> Option<(TimecodeFormatSource, Option<usize>)> {
    match field.item_kind {
        ValueKind::Timecode {
            format: source @ TimecodeFormatSource::Field(name),
        } => Some((source, field_rank(fields, name))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflect::Reflected;

    use core::sync::atomic::{AtomicUsize, Ordering};

    /// The copies `made` makes.
    static MADE: AtomicUsize = AtomicUsize::new(0);

    fn made() -> Box<dyn Reflect> {
        MADE.fetch_add(1, Ordering::Relaxed);
        Box::new([0u8; 2])
    }

    impl ReaderStacks {
        /// The spare copies kept of the type of `desc`.
        fn spare_count(&self, desc: &TypeDesc) -> usize {
            self.shelf_of(desc)
                .ok()
                .and_then(|at| self.spare_copies.get(at))
                .map_or(0, |shelf| shelf.copies.len())
        }
    }

    /// Many types kept side by side: each found on its own shelf, by a binary search, in the
    /// order of the types and not of their keeping.
    #[test]
    fn the_shelves_stay_sorted_by_type() {
        let mut stacks = ReaderStacks::keeping_at_most(usize::MAX);
        stacks.keep_spare(Box::new(Vec::<u16>::new()));
        stacks.keep_spare(Box::new([0u8; 2]));
        stacks.keep_spare(Box::new(Vec::<u32>::new()));
        stacks.keep_spare(Box::new(Vec::<u16>::new()));
        assert!(
            stacks
                .spare_copies
                .windows(2)
                .all(|pair| pair[0].key < pair[1].key)
        );
        assert_eq!(stacks.spare_copies.len(), 3);
        assert_eq!(stacks.spare_count(<Vec<u16> as Reflected>::TYPE_DESC), 2);
        assert_eq!(stacks.spare_count(<Vec<u32> as Reflected>::TYPE_DESC), 1);
        assert_eq!(stacks.spare_count(<[u8; 2] as Reflected>::TYPE_DESC), 1);
    }

    #[test]
    fn at_zero_the_shelves_go_too() {
        let mut stacks = ReaderStacks::keeping_at_most(0);
        stacks.keep_spare(Box::new([0u8; 2]));
        // Taken and never given back: its shelf is empty.
        drop(stacks.spare_or_make(<[u8; 2] as Reflected>::TYPE_DESC, made));
        stacks.keep_spare(Box::new(Vec::<u16>::with_capacity(8)));
        stacks.clear();
        assert_eq!(stacks.kept_bytes(), 0);
        assert_eq!(stacks.spare_copies.capacity(), 0);
    }

    #[test]
    fn the_stacks_keep_as_many_copies_as_were_open_at_once() {
        let desc = <[u8; 2] as Reflected>::TYPE_DESC;
        let mut stacks = ReaderStacks::keeping_at_most(usize::MAX);
        // Two copies of one type open at once, as a recursive type opens them, then given
        // back, value after value: two made, never more, and none dropped.
        for _ in 0..3 {
            let outer = stacks.spare_or_make(desc, made);
            let inner = stacks.spare_or_make(desc, made);
            stacks.keep_spare(inner);
            stacks.keep_spare(outer);
        }
        assert_eq!(MADE.load(Ordering::Relaxed), 2);
        assert_eq!(stacks.spare_count(desc), 2);
        // Another type is kept beside them, found by its own descriptor.
        stacks.keep_spare(Box::new(Vec::<u16>::new()));
        let list = <Vec<u16> as Reflected>::TYPE_DESC;
        assert_eq!(stacks.spare_count(list), 1);
        let taken = stacks.spare_or_make(list, made);
        // A constant descriptor may lie at more than one address: same type, not same address.
        assert!(taken.type_desc().same_type(list));
        assert_eq!(stacks.spare_count(list), 0);
        assert_eq!(stacks.spare_count(desc), 2);
        assert_eq!(MADE.load(Ordering::Relaxed), 2);
    }

    /// Reads `events` into `target` under the cap `cap`; the errors met.
    fn read_capped(
        target: &mut dyn Reflect,
        cap: u32,
        events: &[ValueEvent<'_>],
    ) -> Vec<ReadError> {
        let mut reader =
            ReflectReader::new(target, UnknownFields::Refuse, NameRule::Intern).with_list_cap(cap);
        let mut errors = Vec::new();
        for (at, event) in events.iter().enumerate() {
            let span = TextSpan {
                start: at,
                end: at + 1,
            };
            if let Err(error) = reader.push(*event, span) {
                errors.push(error);
            }
        }
        if let Err(error) = reader.finish() {
            errors.push(error);
        }
        errors
    }

    #[test]
    fn a_list_past_the_cap_is_refused_at_its_first_item_too_many_and_put_back() {
        use ValueEvent as E;
        let mut list = vec![9_u32];
        let events = [
            E::ListStart,
            E::Int(1),
            E::Int(2),
            E::Int(3),
            E::Int(4),
            E::ListEnd,
        ];
        let errors = read_capped(&mut list, 2, &events);
        // One error, at the first item too many, which admits a length up to the cap.
        let refused: Vec<_> = errors
            .iter()
            .map(|error| (error.error, error.span.start, error.admitted))
            .collect();
        let up_to_cap = Admitted::Length(LengthRange { min: 0, max: 2 });
        assert_eq!(refused, [(ReflectError::TooLong, 3, up_to_cap)]);
        // The list refused whole is put back as it was.
        assert_eq!(list, [9]);
        // At the cap, the list is read whole.
        let errors = read_capped(
            &mut list,
            2,
            &[E::ListStart, E::Int(1), E::Int(2), E::ListEnd],
        );
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(list, [1, 2]);
        // An array is bounded by its own count, never by the cap.
        let mut array = [0_u8; 3];
        let events = [E::ListStart, E::Int(1), E::Int(2), E::Int(3), E::ListEnd];
        let errors = read_capped(&mut array, 2, &events);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(array, [1, 2, 3]);
        // A list that held nothing, refused at the cap, is empty again.
        let mut empty = Vec::<u32>::new();
        let events = [
            E::ListStart,
            E::Int(1),
            E::Int(2),
            E::Int(3),
            E::Int(4),
            E::ListEnd,
        ];
        let errors = read_capped(&mut empty, 2, &events);
        let refused: Vec<_> = errors.iter().map(|error| error.error).collect();
        assert_eq!(refused, [ReflectError::TooLong]);
        assert!(empty.is_empty(), "{empty:?}");
    }

    #[test]
    fn a_list_of_refused_items_is_cut_at_the_cap_too() {
        use ValueEvent as E;
        // Seven items, each past what a byte holds: the cap counts the items given, so two
        // are refused one by one, then the third is the first too many, and nothing after.
        let mut list = Vec::<u8>::new();
        let mut events = vec![E::ListStart];
        events.extend([E::Int(1_000); 7]);
        events.push(E::ListEnd);
        let errors = read_capped(&mut list, 2, &events);
        let refused: Vec<_> = errors
            .iter()
            .map(|error| (error.error, error.span.start))
            .collect();
        assert_eq!(
            refused,
            [
                (ReflectError::OutOfRange, 1),
                (ReflectError::OutOfRange, 2),
                (ReflectError::TooLong, 3),
            ]
        );
        assert!(list.is_empty(), "{list:?}");
    }
}
