//! The validation of a scene file (docs/design/scene.md §3.19, §9 `scene.validate`): a
//! reading that projects nothing, its remarks listed with their line and column, judged by
//! the sorts of remark a caller denies.
//!
//! - **The remarks** are those of an opening: blocks kept, fields unknown or filled, values
//!   invalid, keys reserved… (`format::codes`, `document::codes`), the fields filled one per
//!   type and field, and the conflicts of a merge the file keeps (`scene.conflicts_present`,
//!   one per conflict, at its table). A caller that resolves the compositions of the document
//!   read (`Validator::document`) adds the remarks of the resolution (`scene.overrides_orphaned`
//!   …) by `Validation::add_remarks`.
//! - **The canonical form**, on demand (`check_canonical`): the file read, then written again
//!   by the writer of the documents, the very path of a save; a text that would change is
//!   said at its first byte that differs (`scene.not_canonical`). A check of the repository
//!   runs it on every file.
//! - **The judgement** (`Validation::judge`): a remark fails the validation when a rule
//!   denies it — a sort (`filled`, `unknown`, `orphaned`, `merge_conflict`) or a code
//!   (`scene.reserved_key_kept`) — and always for a block that is not TOML
//!   (`scene.parse_failed`) or a form a save would change (`scene.not_canonical`, asked).
//!
//! A file the engine cannot read at all (a format unknown or too new) is refused by the
//! reading itself: an error, not a remark.

use t3dd_base::{BaseError, ErrorCode, StableId, is_valid_error_code};

use crate::compose::codes as compose_codes;
use crate::diff::tree::{CONFLICT_KIND, CONFLICT_OBJECT, MERGE_CONFLICT_PATH, is_merge_conflict};
use crate::document::{Document, DocumentRead, DocumentWriter};
use crate::format::codes as format_codes;
use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::position::{LineCursor, spot_at};
use crate::format::syntax::value::{NodeKind, ROOT, ValueTree};
use crate::format::syntax::{SourceTree, last_block_start};
use crate::format::{ReadReport, RecordReader, Remark, Remarks, SceneError, SourceSpot};
use crate::save::SaveLimits;

/// The codes of the validation.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// The document keeps conflicts of a merge (`[[merge_conflict]]`): one per conflict,
        /// its kind named; `scene.conflict.list` lists them, `scene.conflict.set` settles one.
        pub CONFLICTS_PRESENT = "scene.conflicts_present"
    );
    t3dd_base::error_code!(
        /// The file is not in the form the engine writes: read then written again, it would
        /// change from the byte named. A save, or `scene.migrate`, rewrites it.
        pub NOT_CANONICAL = "scene.not_canonical"
    );

    /// Every code of the validation.
    pub static ALL: &[&ErrorCode] = &[&CONFLICTS_PRESENT, &NOT_CANONICAL];
}

/// What a deny rule names that is not a code (docs/design/scene.md §9).
const DENY_FORM: &str = "a sort of remark (`filled`, `unknown`, `orphaned`, `merge_conflict`) \
     or a code `domain.reason`";

/// A sort of remark a validation can deny.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RemarkSort {
    /// A field absent from a block, filled with its starting value: a document to save once
    /// more before it is shared.
    Filled,
    /// What the code does not know: a field its type no longer has, a component of a module
    /// the project does not take, a type its module retired.
    Unknown,
    /// An override whose target is gone from its source.
    Orphaned,
    /// A conflict of a merge kept in the document.
    MergeConflict,
}

impl RemarkSort {
    /// Fixed (structure): every sort, the four that a caller denies by name.
    pub const ALL: [Self; 4] = [
        Self::Filled,
        Self::Unknown,
        Self::Orphaned,
        Self::MergeConflict,
    ];

    /// Its name in the argument `deny`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Unknown => "unknown",
            Self::Orphaned => "orphaned",
            Self::MergeConflict => "merge_conflict",
        }
    }

    /// The sort named `name`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|sort| sort.name() == name)
    }

    /// Whether a remark of `code` is of this sort.
    pub fn holds(self, code: ErrorCode) -> bool {
        match self {
            Self::Filled => code == format_codes::FIELD_FILLED,
            Self::Unknown => [
                format_codes::FIELD_UNKNOWN,
                format_codes::MODULE_MISSING,
                format_codes::TYPE_RETIRED,
            ]
            .contains(&code),
            Self::Orphaned => code == compose_codes::OVERRIDES_ORPHANED,
            Self::MergeConflict => code == codes::CONFLICTS_PRESENT,
        }
    }
}

/// What a validation denies: a sort of remark, or one code.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DenyRule<'r> {
    /// Every remark of a sort.
    Sort(RemarkSort),
    /// Every remark of a code, written `domain.reason`.
    Code(&'r str),
}

impl<'r> DenyRule<'r> {
    /// Reads a rule: the name of a sort, or a code.
    pub fn parse(text: &'r str) -> Result<Self, BaseError> {
        if let Some(sort) = RemarkSort::parse(text) {
            return Ok(Self::Sort(sort));
        }
        if is_valid_error_code(text) {
            return Ok(Self::Code(text));
        }
        Err(BaseError::TextInvalid {
            expected: DENY_FORM,
        })
    }

    /// Whether the rule denies a remark of `code`.
    pub fn denies(&self, code: ErrorCode) -> bool {
        match self {
            Self::Sort(sort) => sort.holds(code),
            Self::Code(text) => code.as_str() == *text,
        }
    }
}

/// The codes that fail a validation whatever is denied: a block that is not TOML, and a form
/// a save would change (said only when asked).
const ALWAYS_DENIED: &[ErrorCode] = &[format_codes::PARSE_FAILED, codes::NOT_CANONICAL];

/// The outcome of a validation: its remarks, and those that fail it.
#[derive(Clone, Debug, Default)]
pub struct Validation {
    remarks: Remarks,
    /// Whether each remark fails the validation, by rank, once judged.
    denied: Vec<bool>,
    /// A subject being composed.
    subject: String,
}

impl Validation {
    /// No remark.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every remark, keeping the capacity.
    pub fn clear(&mut self) {
        self.remarks.clear();
        self.denied.clear();
    }

    /// The remarks, in the order they were made.
    pub fn remarks(&self) -> &Remarks {
        &self.remarks
    }

    /// Adds the remarks `remarks` (those of the resolution of the compositions of the
    /// document, those an opening kept).
    pub fn add_remarks(&mut self, remarks: &Remarks) {
        for remark in remarks.list() {
            self.remarks
                .add(remark.code, remark.spot, remarks.subject(remark));
        }
    }

    /// Adds one remark per conflict of a merge the header of a document `head` keeps (a
    /// document open, whose file is not read again), its kind as subject and its object in
    /// its spot.
    pub fn add_conflicts(&mut self, head: &SourceTree) {
        self.add_conflicts_at(head, None);
    }

    /// The same, each conflict at the header line of its table when `places` gives the text
    /// read and the offset of each table, in the order of the file.
    fn add_conflicts_at(&mut self, head: &SourceTree, places: Option<(&str, &[u32])>) {
        let mut lines = LineCursor::new();
        let mut at = places.map(|(_, offsets)| offsets.iter());
        for table in head.trailer_tables() {
            if !is_merge_conflict(head, table) {
                continue;
            }
            let decoded = |key: &str| head.entry(table, key).and_then(|entry| head.text(entry));
            let object = decoded(CONFLICT_OBJECT).and_then(|text| StableId::parse(text).ok());
            let offset = at.as_mut().and_then(Iterator::next);
            let spot = match (places, offset) {
                (Some((text, _)), Some(&offset)) => lines.spot(text, offset as usize, object),
                _ => SourceSpot {
                    object,
                    ..SourceSpot::default()
                },
            };
            self.remarks.add(
                codes::CONFLICTS_PRESENT,
                spot,
                decoded(CONFLICT_KIND).unwrap_or_default(),
            );
        }
    }

    /// Judges the remarks: a remark fails the validation when one of `deny` denies it, or
    /// when its code always fails one.
    pub fn judge(&mut self, deny: &[DenyRule<'_>]) {
        self.denied.clear();
        for remark in self.remarks.list() {
            let denied = ALWAYS_DENIED.contains(&remark.code)
                || deny.iter().any(|rule| rule.denies(remark.code));
            self.denied.push(denied);
        }
    }

    /// The remarks that fail the validation: those judged so, and those added since the
    /// last judgement, never judged.
    pub fn denied(&self) -> impl Iterator<Item = &Remark> {
        let judged = self.denied.iter().copied().chain(core::iter::repeat(true));
        self.remarks
            .list()
            .iter()
            .zip(judged)
            .filter_map(|(remark, denied)| denied.then_some(remark))
    }

    /// Whether no remark fails the validation: every remark judged, none denied. A remark
    /// added after the judgement fails it until it is judged.
    pub fn passed(&self) -> bool {
        self.denied.len() == self.remarks.list().len() && !self.denied.contains(&true)
    }
}

/// The validation of scene files: its buffers kept from one file to the next.
#[derive(Default)]
pub struct Validator {
    document: Document,
    reader: RecordReader,
    report: ReadReport,
    writer: DocumentWriter,
    rewritten: String,
    conflicts: ConflictPlaces,
    /// The limits of the saves the check follows (`scene.save.migrate`): under `all`, the
    /// reading keeps no text of a migrated block, the writer writes every block at the version
    /// of the code.
    save: SaveLimits,
}

/// Where the conflicts of a merge of a file lie, found by the reader of TOML: its buffers
/// kept from one file to the next.
#[derive(Default)]
struct ConflictPlaces {
    driver: Driver,
    values: ValueTree,
    /// The offset of the header line of each conflict, in the order of the file.
    offsets: Vec<u32>,
}

impl ConflictPlaces {
    /// Finds the conflicts of `text`: they end the file, so they lie in its last block, which
    /// is read as TOML; each table's header line, whatever its spacing or quoting, and never a
    /// line of a text value that looks like one.
    fn find(&mut self, text: &str) {
        self.offsets.clear();
        let start = last_block_start(text);
        let Some(piece) = text.get(start..) else {
            return;
        };
        self.values.clear();
        if self
            .driver
            .run(piece, start, DriveMode::Full, &mut self.values)
            .is_some()
        {
            return;
        }
        let Some(found) = self.values.find(ROOT, MERGE_CONFLICT_PATH) else {
            return;
        };
        let header = |node: u32| self.values.node(node).map(|node| node.value_start);
        match self.values.kind(found) {
            NodeKind::List => {
                for item in self.values.children(found) {
                    self.offsets.extend(header(item));
                }
            }
            NodeKind::Table => self.offsets.extend(header(found)),
            _ => {}
        }
    }
}

impl Validator {
    /// A validation with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// The limits of the saves `limits` (`scene.save.migrate`), for the check of the canonical
    /// text: under `all`, a block at an old version is not canonical, as a save would write it
    /// at the version of the code; under `touched` (the default) it is, as a save writes it
    /// again as it is while its object is not touched. The reading follows, by
    /// `SaveLimits::reading`: under `all`, it keeps no text of a migrated block.
    pub fn follow_save(&mut self, limits: SaveLimits) {
        self.save = limits;
        self.writer.migrate_all(limits.migrate_all);
    }

    /// Reads the scene file `text` into `out` (emptied first): the remarks of its reading,
    /// one per field filled, one per conflict of a merge it keeps, and, with
    /// `check_canonical`, whether a writing would change it. Nothing is projected. A file the
    /// engine cannot read is refused. The remarks are not judged: `Validation::judge` does,
    /// once the caller has added those of the compositions.
    pub fn validate_text(
        &mut self,
        text: &str,
        context: &DocumentRead<'_>,
        check_canonical: bool,
        out: &mut Validation,
    ) -> Result<(), SceneError> {
        out.clear();
        self.report.clear();
        let context = DocumentRead {
            types: context.types,
            migrations: context.migrations,
            limits: self.save.reading(context.limits),
        };
        self.document
            .read(text, &context, &mut self.reader, &mut self.report)?;
        out.add_remarks(&self.report.remarks);
        for filled in &self.report.filled {
            out.subject.clear();
            out.subject
                .push_str(context.types.name_of(filled.component));
            out.subject.push('.');
            out.subject.push_str(filled.field);
            out.remarks.add(
                format_codes::FIELD_FILLED,
                SourceSpot::default(),
                &out.subject,
            );
        }
        let head = self.document.head();
        // The end of the file is read again only when it keeps a conflict.
        if head
            .trailer_tables()
            .iter()
            .any(|table| is_merge_conflict(head, table))
        {
            self.conflicts.find(text);
            out.add_conflicts_at(head, Some((text, &self.conflicts.offsets)));
        }
        if check_canonical {
            self.rewritten.clear();
            self.writer
                .write_text(&self.document, &mut self.rewritten)?;
            if let Some(at) = first_difference(text, &self.rewritten) {
                out.remarks
                    .add(codes::NOT_CANONICAL, spot_at(text, at, None), "");
            }
        }
        Ok(())
    }

    /// The document the last validation read: what a caller resolves the compositions of.
    pub fn document(&self) -> &Document {
        &self.document
    }
}

/// The offset of the first byte where `a` and `b` differ, at the start of its character;
/// `None` when they are the same text.
fn first_difference(a: &str, b: &str) -> Option<usize> {
    if a == b {
        return None;
    }
    let mut at = a
        .bytes()
        .zip(b.bytes())
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    while at > 0 && !a.is_char_boundary(at) {
        at -= 1;
    }
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_is_a_sort_or_a_code() {
        assert_eq!(
            DenyRule::parse("filled"),
            Ok(DenyRule::Sort(RemarkSort::Filled))
        );
        assert_eq!(
            DenyRule::parse("scene.reserved_key_kept"),
            Ok(DenyRule::Code("scene.reserved_key_kept"))
        );
        assert!(DenyRule::parse("Filled").is_err());
        assert!(DenyRule::parse("scene").is_err());
        assert!(DenyRule::Sort(RemarkSort::Unknown).denies(format_codes::MODULE_MISSING));
        assert!(!DenyRule::Sort(RemarkSort::Unknown).denies(format_codes::FIELD_FILLED));
    }

    #[test]
    fn the_first_difference_is_at_the_start_of_its_character() {
        assert_eq!(first_difference("same", "same"), None);
        assert_eq!(first_difference("abc", "abd"), Some(2));
        assert_eq!(first_difference("ab", "abc"), Some(2));
        // `é` and `è` share their first byte: the difference starts at the character.
        assert_eq!(first_difference("aé", "aè"), Some(1));
    }
}
