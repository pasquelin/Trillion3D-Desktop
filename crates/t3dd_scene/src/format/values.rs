//! The writing of a component through the walk of the reflection (`Reflect::visit`), field
//! by field in the order of declaration, with the stable names: each saved field an entry of
//! the block, its value in canonical text (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4). A field that is not
//! saved is skipped; an empty optional value is an absent key. The same canonical text as the
//! writer of the syntax tree: a list whose first item is a table or a list one item per line,
//! anything inside on one line.

use t3dd_base::{
    AssetId, Rate, RawHandle, STABLE_ID_TEXT_BYTES, StableId, TIMECODE_TEXT_BYTES, Timecode,
    TimecodeFormat,
};
use t3dd_reflect::{
    CELL_COORDS_TEXT_BYTES, CellCoords, FieldDesc, FieldFlags, Reflect, TypeDesc, TypeKind,
    ValueVisitor, VariantDesc,
};

use crate::format::error::{SceneError, Unwritable};
use crate::format::syntax::scalars::{
    FloatWritten, write_bool, write_f32, write_f64, write_i64, write_key, write_text, write_u64,
};
use crate::format::syntax::tree::{SourceTree, Span32, TableKind, ValueShape};
use crate::format::syntax::value::to_u32;
use crate::format::translate::EntityIds;

/// The axes of a position in the world, as the walk of the reflection gives one.
pub(crate) const WORLD_AXES: usize = t3dd_math::AXES;

/// The width in bits of a float of 32 bits, as the walk of the reflection says it.
const F32_BITS: u32 = u8::BITS * t3dd_base::exact_u32_of_usize(size_of::<f32>());

/// What a writing reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WriteReport {
    /// The NaN written `nan`, their payload lost.
    pub nan_written: u32,
}

/// A container being written.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// The component: each field an entry of the block.
    Block,
    /// A structure, inline: `{ a = 1, b = 2 }`; written its opening once a field comes.
    Table { first: bool },
    /// A tuple: `[a, b]`.
    Tuple { first: bool },
    /// A tuple of one field: written as that field.
    Wrapper,
    /// An enumeration whose variant has not come yet.
    Enum,
    /// A variant without data: its name, already written.
    UnitVariant(&'static str),
    /// A variant of one field by rank: `{ name = <field> }`.
    VariantWrapper,
    /// A variant of fields by rank: `{ name = [a, b] }`.
    VariantRanked { first: bool },
    /// A variant of named fields: `{ name = { a = 1 } }`.
    VariantNamed { first: bool },
    /// A list: one line, or one item per line.
    List {
        first: bool,
        multi_line: bool,
        field_level: bool,
    },
    /// A field that is not saved: its value is skipped, `depth` containers deep.
    Skip { depth: u32 },
}

/// The writer of components: its buffers kept from one component to the next.
#[derive(Default)]
pub struct ComponentWriter {
    frames: Vec<Frame>,
    /// The key of the field whose value comes next, not yet written: an empty optional value
    /// writes no key.
    pending: Option<&'static str>,
    /// The entry of the block being written: its key and where its value starts.
    entry: Option<(Span32, u32, ValueShape)>,
    error: Option<Unwritable>,
    report: WriteReport,
}

impl ComponentWriter {
    /// A writer with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes `value`, a component, as a block of the object being built in `tree`:
    /// `[object."<type>@<version>"]`, then one entry per saved field. References to entities
    /// are written as the identity of their object, from `entities`. A value that cannot be
    /// written leaves `tree` as it was.
    pub fn write_component(
        &mut self,
        value: &dyn Reflect,
        entities: &dyn EntityIds,
        tree: &mut SourceTree,
    ) -> Result<WriteReport, SceneError> {
        let desc = value.type_desc();
        if desc.kind != TypeKind::Struct {
            return Err(SceneError::ValueUnwritable(Unwritable::NotAStructure));
        }
        let mark = tree.mark();
        tree.begin_table(TableKind::Component, desc.stable_name, desc.version);
        self.frames.clear();
        self.pending = None;
        self.entry = None;
        self.error = None;
        self.report = WriteReport::default();
        let mut visitor = Visitor {
            writer: self,
            entities,
            tree,
        };
        value.visit(&mut visitor);
        match self.error {
            Some(what) => {
                tree.rewind(mark);
                Err(SceneError::ValueUnwritable(what))
            }
            None => Ok(self.report),
        }
    }
}

/// The visitor of one component.
struct Visitor<'w, 'e, 't> {
    writer: &'w mut ComponentWriter,
    entities: &'e dyn EntityIds,
    tree: &'t mut SourceTree,
}

impl Visitor<'_, '_, '_> {
    fn out(&mut self) -> &mut String {
        &mut self.tree.text
    }

    /// Whether the value that comes is skipped; counts the containers of a skipped value.
    fn skipping(&mut self, opens: bool, closes: bool) -> bool {
        let Some(Frame::Skip { depth }) = self.writer.frames.last_mut() else {
            return false;
        };
        if opens {
            *depth += 1;
        } else if closes {
            *depth = depth.saturating_sub(1);
        }
        if *depth == 0 {
            self.writer.frames.pop();
        }
        true
    }

    /// The rank of the container a value goes to: the last frame that is not a wrapper nor
    /// an enumeration waiting for its variant, which a value goes through.
    fn effective(&self) -> Option<usize> {
        self.writer
            .frames
            .iter()
            .rposition(|frame| !matches!(frame, Frame::Wrapper | Frame::Enum))
    }

    /// What comes before a value: the key of a field, a separator.
    fn before_value(&mut self, shape: ValueShape, composite: bool) {
        let Some(at) = self.effective() else {
            return;
        };
        let pending = self.writer.pending.take();
        let Some(frame) = self.writer.frames.get_mut(at) else {
            return;
        };
        match frame {
            Frame::Block => {
                if let Some(key) = pending {
                    let key = self.tree.store(key);
                    let start = to_u32(self.tree.text.len());
                    self.writer.entry = Some((key, start, shape));
                }
            }
            Frame::Table { first } | Frame::VariantNamed { first } => {
                if let Some(key) = pending {
                    let out = &mut self.tree.text;
                    out.push_str(if *first { "{ " } else { ", " });
                    *first = false;
                    write_key(key, out);
                    out.push_str(" = ");
                }
            }
            Frame::Tuple { first } | Frame::VariantRanked { first } => {
                if !*first {
                    self.tree.text.push_str(", ");
                }
                *first = false;
            }
            Frame::List {
                first,
                multi_line,
                field_level,
            } => {
                if *first {
                    *multi_line = *field_level && composite;
                }
                let separator = match (*first, *multi_line) {
                    (true, true) => "\n  ",
                    (false, true) => ",\n  ",
                    (true, false) => "",
                    (false, false) => ", ",
                };
                *first = false;
                self.tree.text.push_str(separator);
            }
            Frame::Wrapper
            | Frame::Enum
            | Frame::UnitVariant(_)
            | Frame::VariantWrapper
            | Frame::Skip { .. } => {}
        }
    }

    /// What comes after a value: the entry of the block ends with its value. A text value
    /// keeps its decoded text: `text` when given, else the inside of its quotes (a text form
    /// of fixed room, which needs no escape).
    fn after_value(&mut self, text: Option<&str>) {
        if !self.at_block() {
            return;
        }
        if let Some((key, start, shape)) = self.writer.entry.take() {
            let value = Span32 {
                start,
                end: to_u32(self.tree.text.len()),
            };
            let decoded = match (shape, text) {
                (ValueShape::Text, Some(text)) => self.tree.decoded_of(value, text),
                (ValueShape::Text, None) => Span32 {
                    start: value.start.saturating_add(1),
                    end: value.end.saturating_sub(1).max(value.start),
                },
                _ => Span32::EMPTY,
            };
            self.tree.push_stored(key, value, decoded, shape);
        }
    }

    /// Whether the value that comes is the value of a field of the block.
    fn at_block(&self) -> bool {
        self.effective()
            .and_then(|at| self.writer.frames.get(at))
            .is_some_and(|frame| matches!(frame, Frame::Block))
    }

    fn fail(&mut self, what: Unwritable) {
        if self.writer.error.is_none() {
            self.writer.error = Some(what);
        }
    }

    /// Writes a scalar given by `write`.
    fn scalar(&mut self, shape: ValueShape, write: impl FnOnce(&mut String)) {
        self.written(shape, false, write);
    }

    /// Writes a value given by `write` in one piece; `composite` as `before_value` takes it.
    fn written(&mut self, shape: ValueShape, composite: bool, write: impl FnOnce(&mut String)) {
        if self.skipping(false, false) {
            return;
        }
        self.before_value(shape, composite);
        write(&mut self.tree.text);
        self.after_value(None);
    }

    /// Writes a text form of fixed room, quoted.
    fn quoted(&mut self, bytes: &[u8]) {
        let text = core::str::from_utf8(bytes).unwrap_or_default();
        self.scalar(ValueShape::Text, |out| write_text(text, false, out));
    }
}

impl ValueVisitor for Visitor<'_, '_, '_> {
    fn begin_composite(&mut self, desc: &'static TypeDesc) {
        if self.skipping(true, false) {
            return;
        }
        if self.writer.frames.is_empty() {
            self.writer.frames.push(Frame::Block);
            return;
        }
        let frame = match desc.kind {
            TypeKind::Struct => {
                self.before_value(ValueShape::Table, true);
                Frame::Table { first: true }
            }
            TypeKind::Tuple if desc.is_wrapper() => Frame::Wrapper,
            TypeKind::Tuple | TypeKind::Opaque => {
                self.before_value(ValueShape::List, true);
                self.out().push('[');
                Frame::Tuple { first: true }
            }
            TypeKind::Enum => Frame::Enum,
        };
        self.writer.frames.push(frame);
    }

    fn variant(&mut self, variant: &'static VariantDesc, _rank: usize) {
        if matches!(self.writer.frames.last(), Some(Frame::Skip { .. })) {
            return;
        }
        let frame = if variant.fields.is_empty() {
            self.before_value(ValueShape::Text, false);
            write_text(variant.name, false, &mut self.tree.text);
            Frame::UnitVariant(variant.name)
        } else {
            self.before_value(ValueShape::Table, true);
            let out = &mut self.tree.text;
            out.push_str("{ ");
            write_key(variant.name, out);
            out.push_str(" = ");
            match (variant.kind, variant.fields.len()) {
                (TypeKind::Tuple, 1) => Frame::VariantWrapper,
                (TypeKind::Tuple, _) => {
                    out.push('[');
                    Frame::VariantRanked { first: true }
                }
                _ => Frame::VariantNamed { first: true },
            }
        };
        if let Some(top) = self.writer.frames.last_mut() {
            *top = frame;
        }
    }

    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        if matches!(self.writer.frames.last(), Some(Frame::Skip { .. })) {
            return;
        }
        let named = matches!(
            self.writer.frames.last(),
            Some(Frame::Block | Frame::Table { .. } | Frame::VariantNamed { .. })
        );
        if !named {
            return;
        }
        if field.flags.contains(FieldFlags::SAVED) {
            self.writer.pending = Some(field.name);
        } else {
            self.writer.frames.push(Frame::Skip { depth: 0 });
        }
    }

    fn end_composite(&mut self) {
        if self.skipping(false, true) {
            return;
        }
        let Some(frame) = self.writer.frames.pop() else {
            return;
        };
        let mut text = None;
        let close = match frame {
            Frame::Block => {
                return;
            }
            Frame::UnitVariant(name) => {
                text = Some(name);
                ""
            }
            Frame::Table { first } | Frame::VariantNamed { first } => {
                let table = if first { "{}" } else { " }" };
                if matches!(frame, Frame::VariantNamed { .. }) {
                    self.out().push_str(table);
                    " }"
                } else {
                    table
                }
            }
            Frame::Tuple { .. } => "]",
            Frame::VariantRanked { .. } => "] }",
            Frame::VariantWrapper => " }",
            Frame::Wrapper | Frame::Enum | Frame::List { .. } | Frame::Skip { .. } => "",
        };
        self.out().push_str(close);
        self.after_value(text);
    }

    fn begin_list(&mut self, _count: usize) {
        if self.skipping(true, false) {
            return;
        }
        let field_level = self.at_block();
        self.before_value(ValueShape::List, true);
        self.out().push('[');
        self.writer.frames.push(Frame::List {
            first: true,
            multi_line: false,
            field_level,
        });
    }

    fn end_list(&mut self) {
        if self.skipping(false, true) {
            return;
        }
        if let Some(Frame::List { multi_line, .. }) = self.writer.frames.pop() {
            self.out().push_str(if multi_line { ",\n]" } else { "]" });
        }
        self.after_value(None);
    }

    fn none(&mut self) {
        if self.skipping(false, false) {
            return;
        }
        // Through the wrappers, to the container the value goes to.
        let frame = self.effective().and_then(|at| self.writer.frames.get(at));
        match frame {
            Some(Frame::Block | Frame::Table { .. } | Frame::VariantNamed { .. })
                if self.writer.pending.is_some() =>
            {
                self.writer.pending = None;
            }
            _ => self.fail(Unwritable::EmptyInList),
        }
    }

    fn bool(&mut self, value: bool) {
        self.scalar(ValueShape::Boolean, |out| write_bool(value, out));
    }

    fn signed(&mut self, value: i64, _bits: u8) {
        self.scalar(ValueShape::Integer, |out| write_i64(value, out));
    }

    fn unsigned(&mut self, value: u64, _bits: u8) {
        let shape = if i64::try_from(value).is_ok() {
            ValueShape::Integer
        } else {
            ValueShape::Text
        };
        self.scalar(shape, |out| write_u64(value, out));
    }

    fn float(&mut self, value: f64, bits: u8) {
        let mut written = FloatWritten::Exact;
        self.scalar(ValueShape::Float, |out| {
            // A float of 32 bits is walked widened exactly: narrowing it back is exact.
            written = if u32::from(bits) == F32_BITS {
                write_f32(value as f32, out)
            } else {
                write_f64(value, out)
            };
        });
        if written == FloatWritten::NotANumber {
            self.writer.report.nan_written += 1;
        }
    }

    fn text(&mut self, value: &str) {
        if self.skipping(false, false) {
            return;
        }
        let at_block = self.at_block();
        self.before_value(ValueShape::Text, false);
        write_text(value, at_block, &mut self.tree.text);
        self.after_value(Some(value));
    }

    fn name(&mut self, value: &str) {
        self.text(value);
    }

    fn stable_id(&mut self, value: StableId) {
        // A field skipped writes no text (`skipping` changes nothing when it answers no).
        if self.skipping(false, false) {
            return;
        }
        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
        value.write_text(&mut text);
        self.quoted(&text);
    }

    fn entity(&mut self, value: RawHandle) {
        // A field that is not saved is skipped before its reference is resolved: it costs no
        // lookup (written by the lot scene-L8, `006-scenes-et-sauvegarde` A18.9).
        if self.skipping(false, false) {
            return;
        }
        match self.entities.id_of(value) {
            Some(id) => self.stable_id(id),
            None => self.fail(Unwritable::EntityOutsideDocument),
        }
    }

    fn world_position(&mut self, value: [f64; WORLD_AXES]) {
        // A list, as the tree of values sees it: a list of positions one per line.
        self.written(ValueShape::List, true, |out| {
            out.push('[');
            for (index, coordinate) in value.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_f64(*coordinate, out);
            }
            out.push(']');
        });
    }

    fn asset_ref(&mut self, value: AssetId) {
        if self.skipping(false, false) {
            return;
        }
        let mut text = [0_u8; t3dd_base::ASSET_ID_TEXT_BYTES];
        value.write_text(&mut text);
        self.quoted(&text);
    }

    fn rate(&mut self, value: Rate) {
        if self.skipping(false, false) {
            return;
        }
        let mut text = [0_u8; t3dd_base::RATE_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.quoted(text.get(..len).unwrap_or_default());
    }

    fn timecode(&mut self, value: Timecode, format: Option<TimecodeFormat>) {
        if self.skipping(false, false) {
            return;
        }
        let mut text = [0_u8; TIMECODE_TEXT_BYTES];
        let drop_frame = format.is_some_and(|format| format.drop_frame);
        let len = value.write_text(drop_frame, &mut text);
        self.quoted(text.get(..len).unwrap_or_default());
    }

    fn cell_key(&mut self, value: CellCoords) {
        let mut text = [0_u8; CELL_COORDS_TEXT_BYTES];
        let len = value.write_text(&mut text);
        self.quoted(text.get(..len).unwrap_or_default());
    }

    fn text_key(&mut self, value: &str) {
        self.text(value);
    }
}
