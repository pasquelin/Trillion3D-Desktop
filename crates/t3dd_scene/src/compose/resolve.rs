//! The resolution of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.9, §3.10, §3.12 step 5): one walk
//! in depth, parents first, of the document, its inclusions and the compositions of its
//! instances, each source read where it is open, never copied. The walk is iterative: no
//! depth of hierarchy or of nesting can overflow the stack of the thread. An override is
//! aimed, as it is met, at the final identity of its target; each object takes the
//! overrides aimed at it in one lookup. What does not apply is kept and said.

use core::cmp::Reverse;
use core::fmt::Write as _;
use core::ops::Range;

use t3dd_base::{ErrorCode, StableId};
use t3dd_collections::{FastMap, FastSet};
use t3dd_ecs::{ComponentKey, FrozenTypes};

use crate::compose::ComposeError;
use crate::compose::codes;
use crate::compose::keys::{has_settings, includes, is_projected_occurrence, variant_overrides};
use crate::compose::links::LinkKind;
use crate::compose::overrides::{
    DecodeSink, FieldProbe, Followed, NONE, OrphanReason, OverrideEntry, OverrideKind,
    OverrideState, OverrideTexts, Span, TupleText, field_path, migrated_field, read_override,
    read_removal, target_id, write_decode_item, written_field,
};
use crate::compose::resolution::{
    AddedEntry, Compaction, CompositionSources, Decoded, HeldPlace, MissingEntry, NumberedIds,
    ObjectEntry, Resolution, final_id, push_decimal,
};
use crate::document::{Document, DocumentKey, ObjectSlot, OverrideTable};
use crate::format::syntax::read::{VERSION_SEPARATOR, component_key};
use crate::format::syntax::{DocumentClass, DocumentFormat, LoadMode, TableKind};
use crate::format::{ReadContext, ReadReport, RecordReader, SceneError, SourceSpot};
use crate::index::codes as index_codes;
use crate::migrate::MigrationRegistry;
use crate::settings::{SceneCompositionSettings, SceneDocumentSettings, SettingOutOfRange};

/// The bounds of a resolution, from the settings of the scene: made by `from_settings` from
/// the values the registry resolved and checked, or by `Default` from their declared defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResolveLimits {
    /// The deepest nesting of instances (`scene.composition.max_depth`).
    max_depth: u32,
    /// How many texts of overrides no resolution uses any more the decoded values keep per
    /// text used before they are compacted (`scene.composition.decoded_keep_ratio`;
    /// `004-identites-compositions-et-documents.md` A16.2).
    decoded_keep_ratio: u32,
}

impl ResolveLimits {
    /// The bounds `max_depth` and `decoded_keep_ratio`, given by hand.
    ///
    /// # Errors
    ///
    /// A value out of the range its setting declares (`setting.out_of_range`).
    pub fn new(max_depth: u32, decoded_keep_ratio: u32) -> Result<Self, SettingOutOfRange> {
        SettingOutOfRange::check(
            SceneCompositionSettings::MAX_DEPTH,
            max_depth,
            &SceneCompositionSettings::MAX_DEPTH_RANGE,
        )?;
        SettingOutOfRange::check(
            SceneCompositionSettings::DECODED_KEEP_RATIO,
            decoded_keep_ratio,
            &SceneCompositionSettings::DECODED_KEEP_RATIO_RANGE,
        )?;
        Ok(Self {
            max_depth,
            decoded_keep_ratio,
        })
    }

    /// The deepest nesting of instances.
    pub fn max_depth(&self) -> u32 {
        self.max_depth
    }

    /// The texts of overrides kept unused per text used.
    pub fn decoded_keep_ratio(&self) -> u32 {
        self.decoded_keep_ratio
    }

    /// The bounds `settings` give.
    pub fn from_settings(settings: &SceneDocumentSettings) -> Self {
        Self::of(&settings.composition)
    }

    /// The bounds `composition` gives.
    fn of(composition: &SceneCompositionSettings) -> Self {
        Self {
            max_depth: composition.max_depth,
            decoded_keep_ratio: composition.decoded_keep_ratio,
        }
    }
}

impl Default for ResolveLimits {
    /// The bounds of the declared defaults.
    fn default() -> Self {
        Self::of(&SceneCompositionSettings::default())
    }
}

/// What a resolution reads.
#[derive(Clone, Copy)]
pub struct ResolveContext<'a> {
    /// The open documents: the one resolved, its sources and its inclusions.
    pub sources: &'a dyn CompositionSources,
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules: the value of an override carries the
    /// version of its type, and is brought up by them.
    pub migrations: &'a MigrationRegistry,
    /// The bounds.
    pub limits: ResolveLimits,
    /// The deferred objects to resolve all the same, by final identity: those projected on
    /// demand.
    pub expanded: &'a [StableId],
    /// The delta of the document resolved, one of the sources: its changes of fields, its
    /// removals and the objects it adds, all aimed by the identities of that document and
    /// stronger than every override of its instances (`project_cell`).
    pub delta: Option<DocumentKey>,
}

/// A document walked under a chain of instances.
#[derive(Clone, Copy, Debug)]
struct Scope {
    document: u32,
    chain: (u32, u32),
    /// The parent of its roots in the resolution: its instance, or the parent of the roots
    /// of the document that includes it.
    root_parent: u32,
    /// The scope it was opened from, `NONE` for the document resolved: what a cycle is looked
    /// for along (`004-identites-compositions-et-documents.md` A15.1).
    parent: u32,
    /// The scopes of its inclusions, made with it: a range of the scopes (`004-identites-compositions-et-documents.md` A16.3).
    includes: (u32, u32),
}

/// Where an override is met: its instance, the document it is written in, the chain the
/// composition is seen through, whether a variant gives it, whether its source is open.
#[derive(Clone, Copy, Debug)]
struct OverridePlace {
    owner: u32,
    document: u32,
    chain: (u32, u32),
    variant: bool,
    source_missing: bool,
}

/// A step of the walk.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// Begins a scope: its roots, then its inclusions.
    Scope(u32),
    /// The rest of a list of siblings: the next one, under a parent of the resolution.
    Siblings {
        scope: u32,
        next: ObjectSlot,
        parent: u32,
    },
    /// One object, without its siblings: an object of a document added under an object of a
    /// composition, once that object is met (`added`), or left a root when it never is.
    Object {
        scope: u32,
        slot: ObjectSlot,
        parent: u32,
        added: bool,
    },
    /// An object walked out of the subtree that holds it, to make its own move now: walked
    /// there again when it cannot.
    Extracted { scope: u32, slot: ObjectSlot },
    /// The composition of an instance, the object at `object` of the resolution.
    Instance {
        scope: u32,
        object: u32,
        slot: ObjectSlot,
    },
}

/// An object waiting for its parent, an object of a composition.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    scope: u32,
    slot: ObjectSlot,
    /// The length of the chain of its scope.
    depth: u32,
    /// The next waiting for the same identity.
    next: u32,
    /// Whether it no longer waits: placed, or held with its parent.
    done: bool,
}

/// An object left out of the resolution with everything under it, removed by an override or
/// deferred: what the objects still waiting at the end are looked for under.
#[derive(Clone, Copy, Debug)]
struct Hidden {
    scope: u32,
    slot: ObjectSlot,
    /// The rank of its parent in the resolution, `NONE` for a root.
    parent: u32,
    /// The final identity of the object first left out, which it is under or is.
    root: StableId,
}

/// An object of a subtree left out, walked to find what waits under it: its document, a rank
/// among the documents of the walk, the object, and its chain, a range of
/// `Resolver::hidden_chains`.
#[derive(Clone, Copy, Debug)]
struct HiddenStep {
    document: u32,
    /// The object; `None`: the roots of the document and those of its inclusions.
    slot: Option<ObjectSlot>,
    chain: (u32, u32),
}

/// An object of a composition a `parent` override moves under an object not met yet: it
/// waits for it, with everything under it (`004-identites-compositions-et-documents.md` A21.1 (b)).
#[derive(Clone, Copy, Debug)]
struct Mover {
    scope: u32,
    slot: ObjectSlot,
    /// Its parent of the source, where it goes when the move fails.
    parent: u32,
    added: bool,
    /// Its final identity.
    id: StableId,
    /// The override that moves it.
    at: u32,
    /// The next waiting for the same parent.
    next: u32,
    /// Whether it no longer waits.
    done: bool,
}

impl Mover {
    /// The frame that walks it under the object at `parent`.
    fn frame(self, parent: u32) -> Frame {
        Frame::Object {
            scope: self.scope,
            slot: self.slot,
            parent,
            added: self.added,
        }
    }
}

/// Where a `parent` override puts its object, with the override chosen (`NONE`: none).
#[derive(Clone, Copy, Debug)]
enum Move {
    /// Under its parent of the source.
    Stay(u32),
    /// Under the object at that rank.
    To(u32, u32),
    /// Waits for the object of that final identity.
    Wait(StableId, u32),
}

/// Why a move failed: what names its override.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MoveFailure {
    /// Its new parent cannot come: missing, outside, or met only under the object.
    Unreachable,
    /// Its new parent, or an object above it, is removed by an override.
    Removed,
    /// It closes a cycle of the final hierarchy.
    Cycle,
}

/// What an object met on the way up from a new parent says of the move.
#[derive(Clone, Copy, Debug)]
enum Hop {
    /// It is the object moved: a cycle.
    Cycle,
    /// It is removed by an override.
    Removed,
    /// It waits with the deferred object of that final identity.
    Held(StableId),
    /// It is placed.
    Placed,
    /// It moves, by the override at that rank: its own new parent is followed. The object,
    /// when it is not met yet, with its slot and its scope when known.
    Jump(u32, Option<(StableId, ObjectSlot, Option<u32>)>),
}

/// What becomes of a move still waiting once the walk is over.
#[derive(Clone, Copy, Debug)]
enum Fate {
    /// It waits: another move decides first.
    Wait,
    /// It fails.
    Fail(MoveFailure),
    /// The move of an object not met yet, on its way, fails.
    FailOther(u32, MoveFailure),
    /// It waits with the deferred object of that final identity.
    Hold(StableId),
    /// The object not met yet on its way, moved by the override `at`, is walked now, its own
    /// move possible.
    Extract {
        scope: u32,
        slot: ObjectSlot,
        id: StableId,
        at: u32,
    },
    /// It is on a cycle, which the override at that rank gives up.
    Cycle(u32),
}

/// Where an object walked out of the subtree that holds it stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Extraction {
    /// Its walk is queued: its fate waits for it.
    Queued,
    /// Its walk gave it back to its subtree (deferred, removed, or its move not possible
    /// there): the override that leads to it fails.
    Refused,
    /// Walked: out of its subtree, or in it, met there first.
    Done,
}

/// What becomes of the objects waiting for an object met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Release {
    /// Under it, at its rank in the resolution: it is projected.
    Place(u32),
    /// With it: removed by an override, or deferred; the rank of the parent of the object
    /// first left out, and its final identity.
    Hold(u32, StableId),
}

/// The resolver: its buffers keep their capacity from one resolution to the next.
#[derive(Default)]
pub struct Resolver {
    frames: Vec<Frame>,
    scopes: Vec<Scope>,
    /// The first override aimed at each final identity not yet met.
    pending: FastMap<StableId, u32>,
    gathered: Vec<u32>,
    ids: Vec<StableId>,
    included: FastSet<StableId>,
    said_settings: FastSet<u32>,
    text: String,
    reader: RecordReader,
    report: ReadReport,
    keys: Vec<(ComponentKey, bool)>,
    /// The overrides whose texts are not decoded yet, by rank.
    misses: Vec<u32>,
    /// By override, the entry of the decoded values kept for its text, `NONE` for none.
    slots: Vec<u32>,
    /// The overrides not applied decoded for a detachment's plan, each with its state.
    unapplied: Vec<(u32, OverrideState)>,
    /// A field as a block writes it (`written_field`), and the text of one through a tuple
    /// of several fields; for one of an older version, its value and its type at the
    /// version of the build.
    written: String,
    tuple: TupleText,
    found: String,
    current: String,
    /// What follows a field through the migration steps, and the name it gives.
    probe: FieldProbe,
    field: String,
    /// The chain of the last refusal.
    chain: Vec<DocumentKey>,
    /// The objects added under an object of a composition, each waiting for it: by the
    /// identity they wait for, seen from their scope, the first of a list in
    /// `waiting_list`.
    waiting: FastMap<StableId, u32>,
    waiting_list: Vec<Waiting>,
    /// How many objects wait, by the length of the chain of their scope: an object met is
    /// looked for only at the lengths where one waits.
    waiting_depths: Vec<u32>,
    /// The deferred objects to resolve all the same, from the context, for one lookup each.
    expanded: FastSet<StableId>,
    /// The objects an override removed, by final identity.
    removed: FastSet<StableId>,
    /// The objects left out, removed or deferred, in the order met; the first `hidden_walked`
    /// were looked under already.
    hidden: Vec<Hidden>,
    hidden_walked: usize,
    /// The chains of the objects of the subtrees left out, being walked, the steps of that
    /// walk, and a buffer of its documents kept empty between two walks.
    hidden_chains: Vec<StableId>,
    hidden_stack: Vec<HiddenStep>,
    spare_hidden: Vec<&'static ()>,
    /// The documents walked under each chain of the walk of what is left out, by rank and
    /// chain: an inclusion met twice is walked once.
    hidden_seen: FastSet<(u32, u32)>,
    /// The scopes whose inclusions are being made.
    scope_work: Vec<u32>,
    /// By document of the resolution: whether its roots hold objects added under objects of
    /// compositions, `None` until learnt, once per resolution.
    document_waits: Vec<Option<bool>>,
    /// The buffer of the documents met, kept empty between two resolutions.
    spare_documents: Vec<&'static ()>,
    /// The objects a `parent` override moves, waiting for their new parent: by its final
    /// identity, the first of a list in `movers`.
    moving: FastMap<StableId, u32>,
    movers: Vec<Mover>,
    /// The `parent` overrides whose move failed, and why: their object stays under its
    /// parent of the source, or under the new parent of its next override.
    failed_moves: FastMap<u32, MoveFailure>,
    /// The final identities deferred or held, each with the deferred object it waits with,
    /// kept as they come.
    stopped: FastMap<StableId, StableId>,
    /// The movers still waiting, by rank, and by final identity at each settling.
    open_movers: Vec<u32>,
    open_by_id: FastMap<StableId, u32>,
    /// The overrides that close a cycle, at a settling.
    cycles: Vec<u32>,
    /// The objects to walk out of the subtree that holds them, their own move possible: where
    /// each stands (they are not walked twice).
    extracted: FastMap<StableId, Extraction>,
    /// The objects queued to be walked out at the last settling.
    queued: Vec<StableId>,
    /// The movers released under an object, in the order of their keys, and by the scope
    /// that lists its children and the rank of that object, the range still to place among
    /// them: the roots of the composition of an instance, under it too, are another list.
    arrivals: Vec<u32>,
    arriving: FastMap<(u32, u32), (u32, u32)>,
    /// Whether the object visited now is walked out of the subtree that holds it.
    extracting: bool,
    /// The buffers of the judgement of a move, kept from one to the next.
    fate_work: FateWork,
    /// The chains of scopes a failed move has looked from, each once (`names_outside`).
    outside_chains: FastSet<(u32, u32)>,
}

/// The buffers of the judgement of a move (`Walk::fate`): the overrides of its path, and the
/// chain and the parts of a new parent.
#[derive(Debug, Default)]
struct FateWork {
    path: Vec<u32>,
    on_path: PathMarks,
    lookup: NewParentWork,
}

/// Whether an override is on the path of the judgement under way: by the rank of the override,
/// the number of the judgement that last met it. A judgement takes the next number, so nothing
/// is emptied from one to the next; the marks are wiped only when the numbers wrap.
#[derive(Debug, Default)]
struct PathMarks {
    seen: Vec<u32>,
    judgement: u32,
}

impl PathMarks {
    /// Begins a judgement over `overrides` overrides.
    fn begin(&mut self, overrides: usize) {
        if self.seen.len() < overrides {
            self.seen.resize(overrides, 0);
        }
        self.judgement = self.judgement.wrapping_add(1);
        if self.judgement == 0 {
            self.seen.fill(0);
            self.judgement = 1;
        }
    }

    /// Marks `at`: whether it was not on the path yet.
    fn insert(&mut self, at: u32) -> bool {
        match self.seen.get_mut(at as usize) {
            Some(mark) if *mark == self.judgement => false,
            Some(mark) => {
                *mark = self.judgement;
                true
            }
            // Out of the overrides: never on a path.
            None => true,
        }
    }
}

/// The buffers of the search of a new parent (`Walk::above_new_parent`): the chain and the
/// parts of the new parent, and the documents to look in among the inclusions, with those seen.
#[derive(Debug, Default)]
struct NewParentWork {
    chain: Vec<StableId>,
    parts: Vec<(DocumentKey, ObjectSlot, usize)>,
    included: Vec<DocumentKey>,
    included_seen: FastSet<DocumentKey>,
}

impl Resolver {
    /// A resolver with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// The chain of the last refusal of `resolve`: the documents of a cycle, the one met
    /// again at both ends; or those of a nesting too deep, from the document resolved down to
    /// the source past the bound.
    pub fn chain(&self) -> &[DocumentKey] {
        &self.chain
    }

    /// Resolves the document `root` into `out` (emptied first). A source that is not open
    /// leaves its instance empty, said; a composition that contains itself, or nested deeper
    /// than the bound, is refused, its chain kept (`chain`).
    pub fn resolve(
        &mut self,
        root: DocumentKey,
        context: &ResolveContext<'_>,
        out: &mut Resolution,
    ) -> Result<(), ComposeError> {
        out.clear();
        self.frames.clear();
        self.scopes.clear();
        self.pending.clear();
        self.included.clear();
        self.said_settings.clear();
        self.chain.clear();
        self.waiting.clear();
        self.waiting_list.clear();
        self.waiting_depths.clear();
        self.removed.clear();
        self.hidden.clear();
        self.hidden_walked = 0;
        self.document_waits.clear();
        self.moving.clear();
        self.movers.clear();
        self.failed_moves.clear();
        self.stopped.clear();
        self.open_movers.clear();
        self.extracted.clear();
        self.queued.clear();
        self.arrivals.clear();
        self.arriving.clear();
        self.extracting = false;
        self.expanded.clear();
        self.expanded.extend(context.expanded.iter().copied());
        let document = context
            .sources
            .document(root)
            .ok_or(ComposeError::DocumentNotFound(root))?;
        let mut documents = lend_documents(&mut self.spare_documents);
        documents.push(document);
        register(out, root);
        self.included.insert(root.0);
        self.scopes.push(Scope {
            document: 0,
            chain: (0, 0),
            root_parent: NONE,
            parent: NONE,
            includes: (0, 0),
        });
        self.frames.push(Frame::Scope(0));
        let mut walk = Walk {
            resolver: self,
            context,
            documents: &mut documents,
            out,
        };
        let walked = walk.take_delta().and_then(|()| walk.run());
        if walked.is_ok() {
            self.decode(context, out);
            self.settle(context, &documents, out);
        } else {
            // Nothing half resolved is left.
            out.clear();
        }
        self.spare_documents = give_room_back(documents);
        walked
    }

    /// Gives each override that applies its decoded value: the one kept for its text, or,
    /// for the texts not decoded yet, in one reading through the reader of the format, each
    /// in an object of its own, its type at the version it carries (`004-identites-compositions-et-documents.md` A15.10).
    /// Nothing is read again, nor allocated, while the texts stay the same.
    fn decode(&mut self, context: &ResolveContext<'_>, out: &mut Resolution) {
        // The types and the steps known by their stamps: others, and every value is read
        // again (`004-identites-compositions-et-documents.md` A16.1). The reader, which keeps a value per rank of type,
        // knows the freeze of its values itself and keeps its buffers (`005-projection-chargement-et-enregistrement.md` A23.1).
        let made_with = (context.types.stamp(), context.migrations.stamp());
        if out.decoded.made_with != Some(made_with) {
            // Other types: their columns too go (`004-identites-compositions-et-documents.md` A16.12).
            out.forget_decoded_types();
            out.decoded.made_with = Some(made_with);
        }
        out.decoded.next_epoch();

        // First the texts are looked for and counted; then, compacted if need be, their
        // values given: no override keeps the row of a value moved since.
        if self.mark_decoded(out, context.types, context.limits.decoded_keep_ratio) {
            // The texts no override uses any more outnumber those used, by the ratio kept:
            // the values used copied apart, the others gone, nothing read again.
            let forgotten = match out.compact_decoded(context.types) {
                Compaction::Kept => {
                    for slot in &mut self.slots {
                        if *slot != NONE {
                            *slot = out
                                .decoded
                                .renumber
                                .get(*slot as usize)
                                .copied()
                                .unwrap_or(NONE);
                        }
                    }
                    false
                }
                // A row out of its column: the values go, every text decoded again.
                Compaction::RowAstray => {
                    out.forget_decoded();
                    true
                }
                // Columns of another freeze: their columns go too, every text decoded again
                // into columns of these types.
                Compaction::OtherFreeze => {
                    out.forget_decoded_types();
                    true
                }
            };
            if forgotten {
                self.mark_decoded(out, context.types, context.limits.decoded_keep_ratio);
            }
        }
        self.give_decoded(out);
        if !self.misses.is_empty() {
            out.decoded.reads += u64::try_from(self.misses.len()).unwrap_or(u64::MAX);
            let count = self.misses.len();
            let before = out.decoded_room();
            if !self.read_misses(context, out, 0..count) && count > 1 {
                // One text breaks the reading of all of them: each is read alone, so that only
                // the one at fault is unreadable, and every one is kept, never read again. What
                // the first reading decoded goes: no override would name it.
                out.rewind_decoded(&before);
                for rank in 0..count {
                    let Some(&at) = self.misses.get(rank) else {
                        continue;
                    };
                    if let Some(entry) = out.overrides.get_mut(at as usize) {
                        entry.key = None;
                        entry.state = OverrideState::Applied;
                    }
                    self.read_misses(context, out, rank..rank + 1);
                }
            }
        }
        // The texts decoded now: their paths, then kept.
        for rank in 0..self.misses.len() {
            let Some(&at) = self.misses.get(rank) else {
                continue;
            };
            self.settle_decoded(context, out, at as usize);
            let Some(entry) = out.overrides.get(at as usize).copied() else {
                continue;
            };
            let waiting = self
                .unapplied
                .binary_search_by_key(&at, |&(rank, _)| rank)
                .is_ok();
            out.key_decoded(&entry, waiting);
            if out.decoded.find().is_some() {
                // The same text twice in this resolution: kept once.
                continue;
            }
            let epoch = out.decoded.epoch;
            out.decoded.insert(Decoded {
                key: entry.key,
                row: entry.row,
                path: entry.path,
                state: entry.state,
                epoch,
            });
        }
        // The overrides not applied, decoded for a plan: their states given back, their
        // values kept.
        for &(at, state) in &self.unapplied {
            if let Some(found) = out.overrides.get_mut(at as usize) {
                if found.state != OverrideState::Applied {
                    found.key = None;
                }
                found.state = state;
            }
        }
        // What names a type without a value: a component removed.
        for at in 0..out.overrides.len() {
            let Some(entry) = out.overrides.get(at).copied() else {
                continue;
            };
            if entry.state != OverrideState::Applied || entry.kind != OverrideKind::RemoveComponent
            {
                continue;
            }
            let name = type_name(out.text(entry.component));
            let key = context.types.type_by_name(name).ok();
            if let Some(found) = out.overrides.get_mut(at) {
                match key {
                    Some(key) => found.key = Some(key),
                    None => found.state = OverrideState::Unreadable,
                }
            }
        }
    }

    /// Reads the values of the overrides `misses` holds at `ranks` through the reader of the
    /// format, in one text; whether the reader read it whole. A text that cannot be read at all
    /// leaves its values undecoded, said by `settle_decoded`.
    fn read_misses(
        &mut self,
        context: &ResolveContext<'_>,
        out: &mut Resolution,
        ranks: Range<usize>,
    ) -> bool {
        self.text.clear();
        self.text.push_str("format = \"");
        DocumentFormat::current(DocumentClass::Scene).write_text(&mut self.text);
        self.text.push_str("\"\nobject = [\n");
        for rank in ranks {
            if let Some(&at) = self.misses.get(rank) {
                self.write_miss(context, out, at);
            }
        }
        self.text.push_str("]\n");
        let Resolution {
            overrides,
            values,
            value_refs,
            value_ref_numbers,
            ..
        } = out;
        let mut refs = NumberedIds {
            ids: value_refs,
            numbers: value_ref_numbers,
        };
        let mut read = ReadContext {
            types: context.types,
            migrations: context.migrations,
            entities: &mut refs,
        };
        let mut sink = DecodeSink {
            overrides,
            values,
            types: context.types,
            current: None,
        };
        self.report.clear();
        self.reader
            .read(&self.text, &mut read, &mut sink, &mut self.report)
            .is_ok()
    }

    /// Writes into `text` the item of the override at `rank`, in the version of its type the
    /// build has.
    fn write_miss(&mut self, context: &ResolveContext<'_>, out: &Resolution, rank: u32) {
        let Some(entry) = out.overrides.get(rank as usize) else {
            return;
        };
        // A field through a tuple: written as the format writes it — a tuple of one
        // field as that field, one of several whole, its other ranks at their
        // default (`004-identites-compositions-et-documents.md` A16.13 and 14).
        let mut component = out.text(entry.component);
        let mut field = out.text(entry.field);
        let mut value = out.text(entry.value);
        let found = component_key(component).and_then(|(name, version)| {
            let key = context.types.type_by_name(name).ok()?;
            Some((context.types.decl(key).ok()?.desc, version))
        });
        if entry.kind == OverrideKind::Field
            && let Some((desc, version)) = found
        {
            if desc.version == version {
                if let Some(first) = self.tuple.make(desc, field, value) {
                    field = first;
                    value = &self.tuple.value;
                } else if written_field(desc, field, &mut self.written) {
                    field = &self.written;
                }
            } else if version < desc.version
                && migrated_field(
                    context.migrations,
                    desc.stable_name,
                    (version, desc.version),
                    (field, value),
                    &mut self.probe,
                    &mut self.field,
                ) == Followed::Found
            {
                // Through a tuple of several fields, written at an older version: the
                // steps give its name and value at the version of the build, where
                // it is written whole (`004-identites-compositions-et-documents.md` A16.15).
                self.probe.write_found(&mut self.found);
                // A tuple of one field the same: as that field alone.
                let current = if let Some(first) = self.tuple.make(desc, &self.field, &self.found) {
                    field = first;
                    value = &self.tuple.value;
                    true
                } else if written_field(desc, &self.field, &mut self.written) {
                    field = &self.written;
                    value = &self.found;
                    true
                } else {
                    false
                };
                if current {
                    self.current.clear();
                    self.current.push_str(desc.stable_name);
                    self.current.push(VERSION_SEPARATOR);
                    push_decimal(desc.version as usize, &mut self.current);
                    component = &self.current;
                }
            }
        }
        write_decode_item(
            rank as usize,
            entry.kind,
            component,
            field,
            value,
            &mut self.text,
        );
    }

    /// Gives the overrides that apply the decoded values kept for their texts; those not
    /// decoded yet, into `misses`. Whether the texts kept that no override uses outnumber
    /// those used times `ratio`, while some are to decode.
    fn mark_decoded(&mut self, out: &mut Resolution, types: &FrozenTypes, ratio: u32) -> bool {
        // A second marking, after a compaction refused: the waiting overrides marked before
        // are waiting again.
        for &(at, state) in &self.unapplied {
            if let Some(found) = out.overrides.get_mut(at as usize) {
                found.state = state;
            }
        }
        self.unapplied.clear();
        self.misses.clear();
        self.slots.clear();
        self.slots.resize(out.overrides.len(), NONE);
        let mut used = 0_usize;
        let epoch = out.decoded.epoch;
        for at in 0..out.overrides.len() {
            let Some(entry) = out.overrides.get(at).copied() else {
                continue;
            };
            let decodable = matches!(entry.kind, OverrideKind::Field | OverrideKind::AddComponent);
            let waiting = waits_for_plan(out, &entry);
            if !decodable || (entry.state != OverrideState::Applied && !waiting) {
                continue;
            }
            // One key per override and per resolution (`004-identites-compositions-et-documents.md` A16.17).
            out.key_decoded(&entry, waiting);
            let found = out.decoded.find().filter(|&slot| {
                out.decoded
                    .entries
                    .get_mut(slot as usize)
                    .is_some_and(|kept| {
                        used += usize::from(kept.epoch != epoch);
                        kept.epoch = epoch;
                        true
                    })
            });
            if waiting {
                // A waiting override is decoded for a detachment's plan only when its type
                // can hold a reference; the answer « nothing to keep » is kept too, so its
                // type is looked for by its name once (`004-identites-compositions-et-documents.md` A16.15 and 17).
                let kept = found
                    .and_then(|slot| out.decoded.entries.get(slot as usize))
                    .map(|kept| kept.key);
                match kept {
                    Some(None) => continue,
                    Some(Some(_)) => {}
                    None => {
                        let key = types
                            .type_by_name(type_name(out.text(entry.component)))
                            .ok()
                            .filter(|&key| types.may_hold_references(key));
                        if key.is_none() {
                            // Its state is never given: a waiting override is not decoded.
                            out.decoded.insert(Decoded {
                                key: None,
                                row: NONE,
                                path: t3dd_base::FieldPath::EMPTY,
                                state: OverrideState::Unreadable,
                                epoch,
                            });
                            continue;
                        }
                    }
                }
                self.unapplied.push((to_index(at), entry.state));
                if let Some(marked) = out.overrides.get_mut(at) {
                    marked.state = OverrideState::Applied;
                }
            }
            match (found, self.slots.get_mut(at)) {
                (Some(found), Some(slot)) => *slot = found,
                _ => self.misses.push(u32::try_from(at).unwrap_or(NONE)),
            }
        }
        let unused = out.decoded.entries.len().saturating_sub(used);
        let ratio = usize::try_from(ratio).unwrap_or(usize::MAX);
        !self.misses.is_empty() && unused > used.saturating_mul(ratio)
    }

    /// Gives each override found by `mark_decoded` the decoded value kept for its text.
    fn give_decoded(&mut self, out: &mut Resolution) {
        for (at, &slot) in self.slots.iter().enumerate() {
            let Some(kept) = out.decoded.entries.get(slot as usize).copied() else {
                continue;
            };
            if let Some(entry) = out.overrides.get_mut(at) {
                entry.key = kept.key;
                entry.row = kept.row;
                entry.path = kept.path;
                entry.state = kept.state;
            }
        }
    }

    /// Gives the override at `at`, decoded now, the path of its field in the version of its
    /// type the build has: a field written with an older version is followed through the
    /// migration steps of its type (`004-identites-compositions-et-documents.md` A15.9); a field the type lacks orphans it,
    /// and a value not read leaves it unreadable.
    fn settle_decoded(&mut self, context: &ResolveContext<'_>, out: &mut Resolution, at: usize) {
        let Some(entry) = out.overrides.get(at).copied() else {
            return;
        };
        if entry.state != OverrideState::Applied {
            return;
        }
        let Some(key) = entry.key else {
            if let Some(found) = out.overrides.get_mut(at) {
                found.state = OverrideState::Unreadable;
            }
            return;
        };
        if entry.kind != OverrideKind::Field {
            return;
        }
        let Ok(decl) = context.types.decl(key) else {
            return;
        };
        let desc = decl.desc;
        let mut field = out.text(entry.field);
        let written = component_key(out.text(entry.component)).map(|(_, version)| version);
        let mut gone = false;
        if let Some(version) = written.filter(|&version| version < desc.version) {
            match migrated_field(
                context.migrations,
                desc.stable_name,
                (version, desc.version),
                (field, out.text(entry.value)),
                &mut self.probe,
                &mut self.field,
            ) {
                Followed::Found => field = &self.field,
                Followed::Gone => gone = true,
                Followed::Unknown => {}
            }
        }
        let path = if gone { None } else { field_path(desc, field) };
        if let Some(found) = out.overrides.get_mut(at) {
            match path {
                Some(path) => found.path = path,
                None => found.state = OverrideState::Orphaned(OrphanReason::FieldMissing),
            }
        }
    }

    /// Says, on each object, which overrides find no component to apply to, and which a
    /// stronger addition or removal of their component replaced; which overrides wait for a
    /// deferred object or went with a removed one; then what the resolution leaves: overrides
    /// orphaned or not applied, sources missing.
    fn settle(
        &mut self,
        context: &ResolveContext<'_>,
        documents: &[&Document],
        out: &mut Resolution,
    ) {
        for index in 0..out.objects.len() {
            let Some(entry) = out.objects.get(index).copied() else {
                continue;
            };
            if entry.applied.0 == entry.applied.1 {
                continue;
            }
            let Some(&document) = documents.get(entry.document as usize) else {
                continue;
            };
            self.keys.clear();
            self.keys
                .extend(document.component_keys(entry.origin).map(|key| (key, true)));
            for rank in entry.applied.0..entry.applied.1 {
                let Some(&at) = out.applied.get(rank as usize) else {
                    continue;
                };
                let Some(found) = out.overrides.get(at as usize).copied() else {
                    continue;
                };
                let (Some(key), OverrideState::Applied) = (found.key, found.state) else {
                    continue;
                };
                let present = self
                    .keys
                    .iter()
                    .find(|(known, _)| *known == key)
                    .is_some_and(|&(_, present)| present);
                let now = match found.kind {
                    OverrideKind::AddComponent => true,
                    OverrideKind::RemoveComponent | OverrideKind::Field if !present => {
                        if let Some(found) = out.overrides.get_mut(at as usize) {
                            found.state = OverrideState::Orphaned(OrphanReason::ComponentMissing);
                        }
                        continue;
                    }
                    OverrideKind::RemoveComponent => false,
                    _ => continue,
                };
                // A whole component added or removed replaces the fields set before it.
                for earlier in entry.applied.0..rank {
                    let Some(&weaker) = out.applied.get(earlier as usize) else {
                        continue;
                    };
                    if let Some(weaker) = out.overrides.get_mut(weaker as usize)
                        && weaker.kind == OverrideKind::Field
                        && weaker.key == Some(key)
                        && weaker.state == OverrideState::Applied
                    {
                        weaker.state = OverrideState::Superseded;
                    }
                }
                match self.keys.iter_mut().find(|(known, _)| *known == key) {
                    Some(slot) => slot.1 = now,
                    None => self.keys.push((key, now)),
                }
            }
        }
        // An override still waiting for its target: under a deferred object, it waits with
        // it; under a removed one, it went with it.
        for at in 0..out.overrides.len() {
            let Some(found) = out.overrides.get(at).copied() else {
                continue;
            };
            if found.state != OverrideState::Orphaned(OrphanReason::TargetMissing) {
                continue;
            }
            if let Some(state) = self.classify(context, documents, out, &found)
                && let Some(entry) = out.overrides.get_mut(at)
            {
                entry.state = state;
            }
        }
        // One remark per instance whose overrides are orphaned, one per instance whose
        // overrides are kept without applying.
        let mut at = 0;
        while let Some(first) = out.overrides.get(at).copied() {
            let mut orphaned = 0_u32;
            let mut unread = 0_u32;
            let mut end = at;
            while let Some(entry) = out.overrides.get(end) {
                if entry.owner != first.owner {
                    break;
                }
                orphaned += u32::from(matches!(entry.state, OverrideState::Orphaned(_)));
                unread += u32::from(matches!(
                    entry.state,
                    OverrideState::Unreadable | OverrideState::Cycle
                ));
                end += 1;
            }
            let owner = out.objects.get(first.owner as usize).map(|owner| owner.id);
            // No owner: the changes of the delta of the document.
            if owner.is_some() || first.owner == NONE {
                for (count, code) in [
                    (orphaned, codes::OVERRIDES_ORPHANED),
                    (unread, codes::OVERRIDES_NOT_APPLIED),
                ] {
                    if count > 0 {
                        self.text.clear();
                        let _ = match owner {
                            Some(owner) => write!(self.text, "{owner}: {count}"),
                            None => write!(self.text, "{count}"),
                        };
                        out.remarks.add(code, spot(owner), &self.text);
                    }
                }
            }
            at = end;
        }
        for rank in 0..out.missing.len() {
            let Some(missing) = out.missing.get(rank).copied() else {
                continue;
            };
            self.text.clear();
            let _ = write!(self.text, "{}", missing.document.0);
            if let Some(hint) = missing.hint {
                let _ = write!(self.text, " ({})", out.text(hint));
            }
            out.remarks.add(
                index_codes::DOCUMENT_NOT_FOUND,
                spot(missing.instance),
                &self.text,
            );
        }
    }

    /// What an override whose target was never met waits for: its target, or an object
    /// above it, deferred (`Deferred`), or removed by an override (`TargetRemoved`); `None`
    /// when its target is not in its source. Its path is walked from its instance, document
    /// by document: rare, and its length only.
    fn classify(
        &mut self,
        context: &ResolveContext<'_>,
        documents: &[&Document],
        out: &Resolution,
        found: &OverrideEntry,
    ) -> Option<OverrideState> {
        let owner = out.objects.get(found.owner as usize)?;
        let owner_document = documents.get(owner.document as usize)?;
        let link = owner_document.instance_of(owner.origin)?;
        let mut document = context.sources.document(link.document)?;
        self.ids.clear();
        self.ids.extend_from_slice(out.chain(owner.chain));
        self.ids.push(owner.origin_id);
        let target = out.text(found.target);
        let mut parts = target.split('/').peekable();
        while let Some(part) = parts.next() {
            let id = StableId::parse(part).ok()?;
            let slot = document.find(id)?;
            let mut above = Some(slot);
            while let Some(object) = above {
                let seen = final_id(&self.ids, document.id(object)?);
                if self.removed.contains(&seen) {
                    return Some(OverrideState::Orphaned(OrphanReason::TargetRemoved));
                }
                // Under an object that waits with a deferred one (a move held).
                if self.stopped.contains_key(&seen) {
                    return Some(OverrideState::Deferred);
                }
                if document.load(object) == LoadMode::Deferred && !self.expanded.contains(&seen) {
                    return Some(OverrideState::Deferred);
                }
                above = document.parent(object);
            }
            if parts.peek().is_some() {
                let link = document.instance_of(slot)?;
                self.ids.push(id);
                document = context.sources.document(link.document)?;
            }
        }
        None
    }
}

/// A walk of a resolution: the resolver, what it reads, the documents met, the output.
struct Walk<'w, 'a> {
    resolver: &'w mut Resolver,
    context: &'w ResolveContext<'a>,
    documents: &'w mut Vec<&'a Document>,
    out: &'w mut Resolution,
}

impl<'a> Walk<'_, 'a> {
    fn run(&mut self) -> Result<(), ComposeError> {
        loop {
            while let Some(frame) = self.resolver.frames.pop() {
                self.step(frame)?;
            }
            if self.settle_moves() {
                continue;
            }
            if self.resolver.waiting.is_empty() {
                self.name_failed_moves();
                return Ok(());
            }
            // Some objects still wait: those under an object left out follow it. Looked for
            // only now, and only under what was left out since: nothing is walked for
            // nothing.
            if self.resolver.hidden_walked < self.resolver.hidden.len() {
                self.walk_hidden();
                continue;
            }
            // The objects whose parent never came: roots of their scope, as a document
            // projects an object whose parent it does not hold.
            let Resolver {
                waiting,
                waiting_list,
                waiting_depths,
                frames,
                scopes,
                ..
            } = &mut *self.resolver;
            for left in waiting_list.iter_mut().rev() {
                if left.done {
                    continue;
                }
                left.done = true;
                let parent = scopes
                    .get(left.scope as usize)
                    .map_or(NONE, |scope| scope.root_parent);
                frames.push(Frame::Object {
                    scope: left.scope,
                    slot: left.slot,
                    parent,
                    added: false,
                });
            }
            waiting.clear();
            waiting_depths.clear();
        }
    }

    /// Walks the subtrees left out since the last time, the compositions of their instances
    /// included: what waits for an object there is held with it.
    fn walk_hidden(&mut self) {
        let mut chains = core::mem::take(&mut self.resolver.hidden_chains);
        chains.clear();
        let mut stack = core::mem::take(&mut self.resolver.hidden_stack);
        let mut documents: Vec<&'a Document> = lend_documents(&mut self.resolver.spare_hidden);
        while let Some(hidden) = self
            .resolver
            .hidden
            .get(self.resolver.hidden_walked)
            .copied()
        {
            self.resolver.hidden_walked += 1;
            let (Some(scope), Some(document)) =
                (self.scope(hidden.scope), self.document_of(hidden.scope))
            else {
                continue;
            };
            let start = to_index(chains.len());
            chains.extend_from_slice(self.out.chain(scope.chain));
            stack.push(HiddenStep {
                document: rank_of(&mut documents, document),
                slot: Some(hidden.slot),
                chain: (start, to_index(chains.len())),
            });
            self.resolver.hidden_seen.clear();
            while let Some(at) = stack.pop() {
                if self.resolver.waiting.is_empty() {
                    break;
                }
                let Some(document) = documents.get(at.document as usize).copied() else {
                    continue;
                };
                let Some(slot) = at.slot else {
                    // The roots of a composition, then those of its inclusions, under the
                    // same chain (`004-identites-compositions-et-documents.md` A16.4).
                    if !self.resolver.hidden_seen.insert((at.document, at.chain.0)) {
                        continue;
                    }
                    for root in document.children(None) {
                        stack.push(HiddenStep {
                            slot: Some(root),
                            ..at
                        });
                    }
                    for (key, _) in includes(document.head()) {
                        if let Some(included) = self.context.sources.document(key) {
                            stack.push(HiddenStep {
                                document: rank_of(&mut documents, included),
                                slot: None,
                                chain: at.chain,
                            });
                        }
                    }
                    continue;
                };
                let Some(origin) = document.id(slot) else {
                    continue;
                };
                let chain = chains
                    .get(at.chain.0 as usize..at.chain.1 as usize)
                    .unwrap_or_default();
                let length = chain.len();
                // Its final identity, made only when an object waits at some depth.
                let mut id = None;
                for depth in 0..=length {
                    if self.waits_at(depth) {
                        let id = *id.get_or_insert_with(|| final_id(chain, origin));
                        let key = waiting_key(chain, depth, origin, id);
                        let held = Release::Hold(hidden.parent, hidden.root);
                        self.take_waiting(key, held, length);
                    }
                }
                for child in document.children(Some(slot)) {
                    stack.push(HiddenStep {
                        slot: Some(child),
                        ..at
                    });
                }
                // The composition of an instance, under the bound of nesting.
                let source = document
                    .instance_of(slot)
                    .and_then(|link| self.context.sources.document(link.document));
                if let Some(source) = source
                    && length < self.context.limits.max_depth as usize
                {
                    let start = to_index(chains.len());
                    chains.extend_from_within(at.chain.0 as usize..at.chain.1 as usize);
                    chains.push(origin);
                    stack.push(HiddenStep {
                        document: rank_of(&mut documents, source),
                        slot: None,
                        chain: (start, to_index(chains.len())),
                    });
                }
            }
            stack.clear();
        }
        self.resolver.spare_hidden = give_room_back(documents);
        self.resolver.hidden_stack = stack;
        self.resolver.hidden_chains = chains;
    }

    fn step(&mut self, frame: Frame) -> Result<(), ComposeError> {
        match frame {
            Frame::Scope(scope) => self.begin_scope(scope)?,
            Frame::Siblings {
                scope,
                next,
                parent,
            } => {
                // An object moved under the parent that sorts before this child goes first.
                if !self.resolver.arriving.is_empty()
                    && self.arrive_before(scope, parent, Some(next))
                {
                    return Ok(());
                }
                let document = self.document_of(scope);
                if let Some(following) = document.and_then(|document| document.sibling_after(next))
                {
                    self.resolver.frames.push(Frame::Siblings {
                        scope,
                        next: following,
                        parent,
                    });
                } else if !self.resolver.arriving.is_empty() {
                    // The last child: the objects moved that sort after it come after it.
                    self.arrive_before(scope, parent, None);
                }
                // An object added under an object of a composition waits for it: it was
                // listed when its scope began.
                if !document.is_some_and(|document| waits(document, next)) {
                    self.visit(scope, next, parent, false);
                }
            }
            Frame::Object {
                scope,
                slot,
                parent,
                added,
            } => self.visit(scope, slot, parent, added),
            Frame::Extracted { scope, slot } => {
                self.resolver.extracting = true;
                self.visit(scope, slot, NONE, false);
            }
            Frame::Instance {
                scope,
                object,
                slot,
            } => self.instance(scope, object, slot)?,
        }
        Ok(())
    }

    fn scope(&self, scope: u32) -> Option<Scope> {
        self.resolver.scopes.get(scope as usize).copied()
    }

    fn document_of(&self, scope: u32) -> Option<&'a Document> {
        let scope = self.scope(scope)?;
        self.documents.get(scope.document as usize).copied()
    }

    /// The roots of the document of `scope`, then its inclusions; settings of a document
    /// other than the one resolved are said, once. The scope of the document resolved, or of
    /// a composition, makes first the scopes of all its inclusions, and lists what they all
    /// add under objects of compositions, to wait for them wherever they are met: before any
    /// root is walked (`004-identites-compositions-et-documents.md` A16.3).
    fn begin_scope(&mut self, at: u32) -> Result<(), ComposeError> {
        let Some(scope) = self.scope(at) else {
            return Ok(());
        };
        let Some(document) = self.document_of(at) else {
            return Ok(());
        };
        if scope.document != 0
            && has_settings(document.head())
            && self.resolver.said_settings.insert(scope.document)
        {
            self.say_document(codes::SETTINGS_IGNORED, document);
        }
        let head = scope.parent == NONE
            || self
                .scope(scope.parent)
                .is_some_and(|parent| parent.chain != scope.chain);
        if head {
            self.make_inclusions(at)?;
        }
        let Some(scope) = self.scope(at) else {
            return Ok(());
        };
        for included in (scope.includes.0..scope.includes.1).rev() {
            self.resolver.frames.push(Frame::Scope(included));
        }
        if let Some(first) = document.children(None).next() {
            self.resolver.frames.push(Frame::Siblings {
                scope: at,
                next: first,
                parent: scope.root_parent,
            });
        }
        Ok(())
    }

    /// Makes the scopes of the inclusions of the scope `at`, and of theirs, each document
    /// included once under one chain; lists what each of these documents waits for.
    fn make_inclusions(&mut self, at: u32) -> Result<(), ComposeError> {
        let mut work = core::mem::take(&mut self.resolver.scope_work);
        work.clear();
        work.push(at);
        let mut made = Ok(());
        'work: while let Some(from) = work.pop() {
            let (Some(scope), Some(document)) = (self.scope(from), self.document_of(from)) else {
                continue;
            };
            self.list_waiting(from, scope, document);
            let start = to_index(self.resolver.scopes.len());
            for (key, _) in includes(document.head()) {
                if let Err(error) = self.include(from, key) {
                    made = Err(error);
                    break 'work;
                }
            }
            if scope.parent == NONE {
                self.add_delta_scope(from, scope);
            }
            let end = to_index(self.resolver.scopes.len());
            if let Some(scope) = self.resolver.scopes.get_mut(from as usize) {
                scope.includes = (start, end);
            }
            work.extend((start..end).rev());
        }
        self.resolver.scope_work = work;
        made
    }

    /// Says `code` of `document`, its identity as the subject.
    fn say_document(&mut self, code: ErrorCode, document: &Document) {
        self.resolver.text.clear();
        if let Some(key) = document.key() {
            let _ = write!(self.resolver.text, "{}", key.0);
        }
        self.out
            .remarks
            .add(code, SourceSpot::default(), &self.resolver.text);
    }

    /// Lists the roots of the document of `scope` whose parent is not in it: objects added
    /// under objects of compositions (`003-architecture-format-et-migration.md` A14.4), each waiting for the identity
    /// its parent has seen from this scope (`004-identites-compositions-et-documents.md` A15.3); one whose parent is met
    /// already goes under it at once.
    fn list_waiting(&mut self, at: u32, scope: Scope, document: &Document) {
        // Most documents add nothing under compositions: learnt once per resolution.
        let known = self.resolver.document_waits.get(scope.document as usize);
        if known == Some(&Some(false)) {
            return;
        }
        let mut any = false;
        let depth = scope.chain.1 - scope.chain.0;
        let mut next = document.children(None).next();
        while let Some(slot) = next {
            next = document.sibling_after(slot);
            if !waits(document, slot) || !is_projected_occurrence(document, slot) {
                continue;
            }
            any = true;
            let Some(parent) = document.written_parent(slot) else {
                continue;
            };
            let key = final_id(self.out.chain(scope.chain), parent);
            let rank = u32::try_from(self.resolver.waiting_list.len()).unwrap_or(NONE);
            let previous = self.resolver.waiting.insert(key, rank).unwrap_or(NONE);
            self.resolver.waiting_list.push(Waiting {
                scope: at,
                slot,
                depth,
                next: previous,
                done: false,
            });
            let depths = &mut self.resolver.waiting_depths;
            if depths.len() <= depth as usize {
                depths.resize(depth as usize + 1, 0);
            }
            if let Some(count) = depths.get_mut(depth as usize) {
                *count += 1;
            }
            // Its parent met already: an object of a document walked before this one.
            if let Some(&index) = self.out.by_id.get(&key) {
                let length = self
                    .out
                    .objects
                    .get(index as usize)
                    .map_or(0, |parent| (parent.chain.1 - parent.chain.0) as usize);
                self.take_waiting(key, Release::Place(index), length);
            }
        }
        let waits = &mut self.resolver.document_waits;
        if waits.len() <= scope.document as usize {
            waits.resize(scope.document as usize + 1, None);
        }
        if let Some(known) = waits.get_mut(scope.document as usize) {
            *known = Some(any);
        }
    }

    /// Whether an object waits whose scope has a chain of length `depth`.
    fn waits_at(&self, depth: usize) -> bool {
        self.resolver
            .waiting_depths
            .get(depth)
            .is_some_and(|&count| count > 0)
    }

    /// The objects waiting for the object `origin` seen through `chain`, of final identity
    /// `id`: under it (`Place`), or held with it (`Hold`). Looked for only at the lengths of
    /// chain where an object waits: the identity of the object, seen from each.
    fn release(&mut self, chain: (u32, u32), (origin, id): (StableId, StableId), into: Release) {
        if self.resolver.waiting.is_empty() {
            return;
        }
        let length = (chain.1 - chain.0) as usize;
        for depth in 0..=length {
            if self.waits_at(depth) {
                let key = waiting_key(self.out.chain(chain), depth, origin, id);
                self.take_waiting(key, into, length);
            }
        }
    }

    /// Takes the objects waiting for `key`, an object whose chain has the length `length`:
    /// under it, or held with it. Pushed the newest first, they are walked in the order they
    /// came.
    fn take_waiting(&mut self, key: StableId, into: Release, length: usize) {
        let Some(first) = self.resolver.waiting.remove(&key) else {
            return;
        };
        let mut next = first;
        while let Some(waiting) = self.resolver.waiting_list.get_mut(next as usize) {
            waiting.done = true;
            let waiting = *waiting;
            next = waiting.next;
            if let Some(count) = self.resolver.waiting_depths.get_mut(waiting.depth as usize) {
                *count = count.saturating_sub(1);
            }
            match into {
                Release::Place(index) => {
                    // An object of the document resolved under an object of a composition:
                    // the document's own, which a detachment moves.
                    let own = (waiting.depth as usize) < length
                        && self
                            .scope(waiting.scope)
                            .is_some_and(|scope| scope.document == 0);
                    self.resolver.frames.push(Frame::Object {
                        scope: waiting.scope,
                        slot: waiting.slot,
                        parent: index,
                        added: own,
                    });
                }
                Release::Hold(parent, root) => {
                    let id = self.waiting_id(waiting);
                    self.hold(waiting.scope, waiting.slot, id, parent, root);
                }
            }
        }
    }

    /// The final identity of an object waiting.
    fn waiting_id(&self, waiting: Waiting) -> StableId {
        let scope = self.scope(waiting.scope);
        let id = self
            .document_of(waiting.scope)
            .and_then(|document| document.id(waiting.slot))
            .unwrap_or(StableId::from_bits(0));
        scope.map_or(id, |scope| final_id(self.out.chain(scope.chain), id))
    }

    /// Puts the object `slot` of the document of `scope` in the resolution, under `parent`,
    /// with the overrides aimed at it; then its children, after the composition of an
    /// instance, then the objects added under it. `added`: it is itself one of these.
    fn visit(&mut self, at: u32, slot: ObjectSlot, parent: u32, added: bool) {
        let extracting = core::mem::take(&mut self.resolver.extracting);
        let (Some(scope), Some(document)) = (self.scope(at), self.document_of(at)) else {
            return;
        };
        let Some(origin_id) = document.id(slot) else {
            return;
        };
        if !is_projected_occurrence(document, slot) {
            return;
        }
        let id = final_id(self.out.chain(scope.chain), origin_id);
        // Walked out of the subtree that holds it: only once its move is made there, and then
        // never again in that subtree; met in its subtree first, never walked out of it.
        match self.resolver.extracted.get(&id) {
            Some(Extraction::Done) => return,
            Some(_) if !extracting => {
                self.resolver.extracted.insert(id, Extraction::Done);
            }
            _ => {}
        }
        let deferred = self.waits_deferred(document, slot, id);
        if extracting && deferred {
            // It waits in its subtree, under its parent of the source.
            self.resolver.extracted.insert(id, Extraction::Refused);
            return;
        }
        if deferred {
            if added {
                // The document's own, deferred: a detachment moves it without loading it.
                self.out.added.push(AddedEntry {
                    id,
                    parent,
                    rank: NONE,
                });
            }
            self.out.deferred.push(id);
            self.out.deferred_parents.push(parent);
            self.resolver.stopped.insert(id, id);
            self.resolver.hidden.push(Hidden {
                scope: at,
                slot,
                parent,
                root: id,
            });
            return;
        }
        if extracting && self.pending_removal(id) {
            // Removed: it goes with its subtree, when that subtree is walked; its overrides
            // are left as they wait, untouched.
            self.resolver.extracted.insert(id, Extraction::Refused);
            return;
        }
        // The head of the list of overrides taken, to give it back to an object that waits.
        let (head, removed) = self.gather(id);
        if removed {
            self.resolver.removed.insert(id);
            self.resolver.hidden.push(Hidden {
                scope: at,
                slot,
                parent,
                root: id,
            });
            return;
        }
        let moved = self.moved_parent();
        if extracting {
            if !matches!(moved, Move::To(..)) {
                // Its move cannot be made out of its subtree: it is walked there, its
                // overrides waiting again.
                if head != NONE {
                    self.resolver.pending.insert(id, head);
                }
                self.resolver.extracted.insert(id, Extraction::Refused);
                return;
            }
            self.resolver.extracted.insert(id, Extraction::Done);
        }
        let (parent, chosen) = match moved {
            Move::Stay(chosen) => (parent, chosen),
            Move::To(index, chosen) => (index, chosen),
            Move::Wait(to, rule) => {
                // Its overrides go back to wait with it.
                self.resolver.pending.insert(id, head);
                let rank = to_index(self.resolver.movers.len());
                self.resolver.open_movers.push(rank);
                let next = core::mem::replace(self.resolver.moving.entry(to).or_insert(NONE), rank);
                self.resolver.movers.push(Mover {
                    scope: at,
                    slot,
                    parent,
                    added,
                    id,
                    at: rule,
                    next,
                    done: false,
                });
                return;
            }
        };
        let index = u32::try_from(self.out.objects.len()).unwrap_or(NONE);
        let start = u32::try_from(self.out.applied.len()).unwrap_or(NONE);
        for &found in &self.resolver.gathered {
            if let Some(entry) = self.out.overrides.get_mut(found as usize) {
                entry.state = if entry.kind == OverrideKind::Parent && found != chosen {
                    // A weaker `parent` override of the same target: the strongest wins.
                    OverrideState::Superseded
                } else {
                    OverrideState::Applied
                };
            }
        }
        self.out.applied.extend_from_slice(&self.resolver.gathered);
        let end = u32::try_from(self.out.applied.len()).unwrap_or(NONE);
        let next_same_origin = self
            .out
            .by_origin
            .insert((scope.document, origin_id), index)
            .unwrap_or(NONE);
        let instance = document.instance_of(slot).is_some();
        self.out.objects.push(ObjectEntry {
            id,
            origin_id,
            origin: slot,
            parent,
            document: scope.document,
            chain: scope.chain,
            applied: (start, end),
            next_same_origin,
            instance,
        });
        if added {
            self.out.added.push(AddedEntry {
                id,
                parent,
                rank: index,
            });
        }
        if *self.out.by_id.entry(id).or_insert(index) != index {
            self.out.collisions += 1;
        }
        // Pushed first, walked last: the objects added under it, in the order they came.
        self.release(scope.chain, (origin_id, id), Release::Place(index));
        // The objects moved under it take their place among its children by their keys.
        let arrivals = self.release_movers(id);
        if let Some(first) = document.children(Some(slot)).next() {
            if arrivals.0 < arrivals.1 {
                self.resolver.arriving.insert((at, index), arrivals);
            }
            self.resolver.frames.push(Frame::Siblings {
                scope: at,
                next: first,
                parent: index,
            });
        } else {
            for rank in (arrivals.0..arrivals.1).rev() {
                self.push_arrival(rank, index);
            }
        }
        if instance {
            self.resolver.frames.push(Frame::Instance {
                scope: at,
                object: index,
                slot,
            });
        }
    }

    /// Takes the overrides aimed at `id`, the weakest first, into `gathered`: the head of their
    /// list (`NONE` without one), to give back to an object that waits, and whether one of
    /// them removes the object, which is then left out with everything under it.
    fn gather(&mut self, id: StableId) -> (u32, bool) {
        let gathered = &mut self.resolver.gathered;
        gathered.clear();
        // Most objects are reached by no override: no lookup once none is left.
        if self.resolver.pending.is_empty() {
            return (NONE, false);
        }
        let head = self.resolver.pending.remove(&id).unwrap_or(NONE);
        let mut next = head;
        while let Some(entry) = self.out.overrides.get(next as usize) {
            gathered.push(next);
            next = entry.next;
        }
        let overrides = &self.out.overrides;
        // The deeper instance is the weaker; a variant is weaker than its instance; then in
        // the order met.
        gathered.sort_unstable_by_key(|&at| {
            overrides
                .get(at as usize)
                .map_or((Reverse(0), false, at), |entry| {
                    (Reverse(entry.level), !entry.variant, at)
                })
        });
        let removed = gathered.iter().any(|&at| {
            overrides
                .get(at as usize)
                .is_some_and(|entry| entry.kind == OverrideKind::RemoveObject)
        });
        if removed {
            for &at in gathered.iter() {
                if let Some(entry) = self.out.overrides.get_mut(at as usize) {
                    entry.state = if entry.kind == OverrideKind::RemoveObject {
                        OverrideState::Applied
                    } else {
                        OverrideState::Orphaned(OrphanReason::TargetRemoved)
                    };
                }
            }
        }
        (head, removed)
    }

    /// Where the strongest `parent` override among those `gather` took, and whose move has
    /// not failed, moves the object: it stays (none), goes under an object met, or waits for
    /// its new parent. When the strongest fails, the next one applies, as for any override.
    fn moved_parent(&self) -> Move {
        let Some(chosen) = self.strongest_move(self.resolver.gathered.iter().copied()) else {
            return Move::Stay(NONE);
        };
        let Some(to) = self
            .out
            .overrides
            .get(chosen as usize)
            .and_then(|entry| entry.parent)
        else {
            return Move::Stay(chosen);
        };
        match self.out.by_id.get(&to) {
            Some(&index) => Move::To(index, chosen),
            None => Move::Wait(to, chosen),
        }
    }

    /// The strongest `parent` override among `overrides` whose move has not failed: the last
    /// in the order of application.
    fn strongest_move(&self, overrides: impl Iterator<Item = u32>) -> Option<u32> {
        overrides
            .filter(|&at| {
                !self.resolver.failed_moves.contains_key(&at)
                    && self
                        .out
                        .overrides
                        .get(at as usize)
                        .is_some_and(|entry| entry.kind == OverrideKind::Parent)
            })
            .max_by_key(|&at| self.applied_order(at))
    }

    /// The `parent` override that will move the object `id`, not met yet, when it is.
    fn pending_move(&self, id: StableId) -> Option<u32> {
        let mut next = *self.resolver.pending.get(&id)?;
        let overrides = &self.out.overrides;
        self.strongest_move(core::iter::from_fn(|| {
            let at = next;
            next = overrides.get(at as usize)?.next;
            Some(at)
        }))
    }

    /// Whether an override waiting for the object `id`, not met yet, removes it. Reads only:
    /// the states of its overrides are written when it is met.
    fn pending_removal(&self, id: StableId) -> bool {
        let Some(&head) = self.resolver.pending.get(&id) else {
            return false;
        };
        let overrides = &self.out.overrides;
        let mut next = head;
        while let Some(entry) = overrides.get(next as usize) {
            if entry.kind == OverrideKind::RemoveObject {
                return true;
            }
            next = entry.next;
        }
        false
    }

    /// Whether the object `id`, at `slot` of `document`, waits deferred when it is met.
    fn waits_deferred(&self, document: &Document, slot: ObjectSlot, id: StableId) -> bool {
        document.load(slot) == LoadMode::Deferred && !self.resolver.expanded.contains(&id)
    }

    /// The order in which the override `at` applies: the deeper instance first, a variant
    /// before its instance, then in the order met.
    fn applied_order(&self, at: u32) -> (Reverse<u32>, bool, u32) {
        self.out
            .overrides
            .get(at as usize)
            .map_or((Reverse(0), false, at), |entry| {
                (Reverse(entry.level), !entry.variant, at)
            })
    }

    /// The objects a `parent` override moves under the object `id`, just placed, in the order
    /// of their keys `order` (`004-identites-compositions-et-documents.md` A21.1 (a)): the range of `arrivals` they take.
    fn release_movers(&mut self, id: StableId) -> (u32, u32) {
        let start = to_index(self.resolver.arrivals.len());
        if self.resolver.moving.is_empty() {
            return (start, start);
        }
        let Some(mut next) = self.resolver.moving.remove(&id) else {
            return (start, start);
        };
        while let Some(mover) = self.resolver.movers.get_mut(next as usize) {
            let rank = next;
            next = mover.next;
            if !mover.done {
                mover.done = true;
                self.resolver.arrivals.push(rank);
            }
        }
        let mut arrivals = core::mem::take(&mut self.resolver.arrivals);
        if let Some(mine) = arrivals.get_mut(start as usize..) {
            mine.sort_by(|&a, &b| self.mover_key(a).cmp(&self.mover_key(b)));
        }
        self.resolver.arrivals = arrivals;
        (start, to_index(self.resolver.arrivals.len()))
    }

    /// The key that sorts the mover at `rank` among its new siblings: its key `order`, then
    /// its identity of origin, as a document sorts its children.
    fn mover_key(&self, rank: u32) -> (&'a str, StableId) {
        self.resolver
            .movers
            .get(rank as usize)
            .and_then(|mover| {
                let document = self.document_of(mover.scope)?;
                Some(sibling_key(document, mover.slot))
            })
            .unwrap_or(("", StableId::from_bits(0)))
    }

    /// Puts the objects moved under `parent` that sort before `next`, its next child of its
    /// document, in their place: whether one goes first (the siblings are walked again after
    /// it). With no child left (`next` is `None`), all of them, after what is walked now.
    fn arrive_before(&mut self, scope: u32, parent: u32, next: Option<ObjectSlot>) -> bool {
        let key = (scope, parent);
        let Some(&(cursor, end)) = self.resolver.arriving.get(&key) else {
            return false;
        };
        let Some(next) = next else {
            self.resolver.arriving.remove(&key);
            for at in (cursor..end).rev() {
                self.push_arrival(at, parent);
            }
            return false;
        };
        let Some(&head) = self.resolver.arrivals.get(cursor as usize) else {
            return false;
        };
        let native = self
            .document_of(scope)
            .map_or(("", StableId::from_bits(0)), |document| {
                sibling_key(document, next)
            });
        if self.mover_key(head) >= native {
            return false;
        }
        if cursor + 1 >= end {
            self.resolver.arriving.remove(&key);
        } else {
            self.resolver.arriving.insert(key, (cursor + 1, end));
        }
        self.resolver.frames.push(Frame::Siblings {
            scope,
            next,
            parent,
        });
        self.push_arrival(cursor, parent);
        true
    }

    /// Walks the mover of `arrivals[at]` under the object at `parent`.
    fn push_arrival(&mut self, at: u32, parent: u32) {
        let mover = self
            .resolver
            .arrivals
            .get(at as usize)
            .and_then(|&rank| self.resolver.movers.get(rank as usize))
            .copied();
        if let Some(mover) = mover {
            self.resolver.frames.push(mover.frame(parent));
        }
    }

    /// The moves still waiting once the walk is over (`004-identites-compositions-et-documents.md` A21.2 and 8 (c)), judged
    /// on the final hierarchy: from its new parent up, each object is placed, waits with a
    /// deferred object, went with a removed one, is moved itself (its own new parent is
    /// followed), or is the object moved (a cycle). In one pass: a move whose new parent
    /// cannot come fails (missing, outside, removed); one whose new parent waits with a
    /// deferred object waits with it; an object not met yet whose own move can be made now is
    /// walked now, out of the subtree that holds it. Only when nothing else is left, one
    /// override per cycle fails, the last in the order of application among those of the
    /// cycle. Whether anything was done.
    fn settle_moves(&mut self) -> bool {
        let mut open = core::mem::take(&mut self.resolver.open_movers);
        let movers = &self.resolver.movers;
        open.retain(|&rank| movers.get(rank as usize).is_some_and(|mover| !mover.done));
        let mut by_id = core::mem::take(&mut self.resolver.open_by_id);
        by_id.clear();
        for &rank in &open {
            if let Some(mover) = self.resolver.movers.get(rank as usize) {
                by_id.insert(mover.id, rank);
            }
        }
        let mut acted = false;
        // The walk is over (its frames all taken): an extraction queued at the last settling
        // that wrote nothing (its visit left early) is refused.
        for id in self.resolver.queued.drain(..) {
            if let Some(state) = self.resolver.extracted.get_mut(&id)
                && *state == Extraction::Queued
            {
                *state = Extraction::Refused;
            }
        }
        let mut work = core::mem::take(&mut self.resolver.fate_work);
        let mut cycles = core::mem::take(&mut self.resolver.cycles);
        cycles.clear();
        for &rank in &open {
            let Some(mover) = self.resolver.movers.get(rank as usize).copied() else {
                continue;
            };
            if mover.done {
                continue;
            }
            match self.fate(mover, &by_id, &mut work) {
                Fate::Wait => {}
                Fate::Fail(failure) => {
                    self.fail_move(rank, mover, failure);
                    acted = true;
                }
                Fate::FailOther(at, failure) => {
                    acted |= self.resolver.failed_moves.insert(at, failure).is_none();
                }
                Fate::Hold(root) => {
                    self.finish_mover(rank);
                    // What waits under it is held with it.
                    self.hold(mover.scope, mover.slot, mover.id, mover.parent, root);
                    acted = true;
                }
                Fate::Extract {
                    scope,
                    slot,
                    id,
                    at,
                } => match self.resolver.extracted.get(&id) {
                    None => {
                        self.resolver.extracted.insert(id, Extraction::Queued);
                        self.resolver.queued.push(id);
                        // Its move goes to a placed parent: the parent of the source is never
                        // taken from here (`Frame::Extracted`).
                        self.resolver.frames.push(Frame::Extracted { scope, slot });
                        acted = true;
                    }
                    Some(Extraction::Refused) => {
                        // Walked out already, its move refused there: the override that leads
                        // to it fails, never another move.
                        acted |= self
                            .resolver
                            .failed_moves
                            .insert(at, MoveFailure::Unreachable)
                            .is_none();
                    }
                    // Queued, its walk still to come; or walked.
                    Some(Extraction::Queued | Extraction::Done) => {}
                },
                Fate::Cycle(at) => {
                    if !cycles.contains(&at) {
                        cycles.push(at);
                    }
                }
            }
        }
        if !acted {
            // Only cycles are left: one override of each fails.
            for &at in &cycles {
                let moved = self
                    .out
                    .overrides
                    .get(at as usize)
                    .and_then(|entry| by_id.get(&entry.target_id).copied());
                match moved.and_then(|rank| {
                    let mover = self.resolver.movers.get(rank as usize).copied()?;
                    (!mover.done && mover.at == at).then_some((rank, mover))
                }) {
                    Some((rank, mover)) => self.fail_move(rank, mover, MoveFailure::Cycle),
                    None => {
                        self.resolver.failed_moves.insert(at, MoveFailure::Cycle);
                    }
                }
                acted = true;
            }
        }
        if !acted {
            // Nothing can be judged (a new parent deeper than the walk reaches): the last in
            // the order of application fails, so that the walk ends.
            let last = open
                .iter()
                .filter_map(|&rank| {
                    let mover = self.resolver.movers.get(rank as usize).copied()?;
                    (!mover.done).then_some((rank, mover))
                })
                .max_by_key(|(_, mover)| self.applied_order(mover.at));
            if let Some((rank, mover)) = last {
                self.fail_move(rank, mover, MoveFailure::Unreachable);
                acted = true;
            }
        }
        self.resolver.fate_work = work;
        self.resolver.cycles = cycles;
        self.resolver.open_by_id = by_id;
        self.resolver.open_movers = open;
        acted
    }

    /// What becomes of `mover`, judged on the final hierarchy: its new parent followed up,
    /// through the moves of the objects met on the way. `open` holds the movers still waiting,
    /// by identity; `work`, the buffers of the walk, kept from one judgement to the next.
    fn fate(&self, mover: Mover, open: &FastMap<StableId, u32>, work: &mut FateWork) -> Fate {
        let FateWork {
            path,
            on_path,
            lookup: work_lookup,
        } = work;
        // The overrides of the path, the first the mover's own: a list, and marks to test.
        path.clear();
        on_path.begin(self.out.overrides.len());
        path.push(mover.at);
        on_path.insert(mover.at);
        let mut current = mover.at;
        // The object not met yet whose override is `current`, with its scope when known.
        let mut unmet: Option<(StableId, ObjectSlot, Option<u32>)> = None;
        // The first object not met yet on the way that will wait deferred: it stays under its
        // parent of the source, and the mover waits with it unless what lies above says more.
        let mut deferred: Option<StableId> = None;
        loop {
            let first = current == mover.at;
            // The new parent itself first, by its final identity, wherever it lies.
            let to = self
                .out
                .overrides
                .get(current as usize)
                .and_then(|entry| entry.parent);
            let known = to.and_then(|to| self.known_hop(mover.id, open, to));
            let hop = known.or_else(|| {
                let mut each = |id, document: &Document, slot, seen: &[StableId]| {
                    // The new parent was judged by its identity just above.
                    if Some(id) != to
                        && let Some(hop) = self.known_hop(mover.id, open, id)
                    {
                        return Some(hop);
                    }
                    // Not met yet: judged as the walk will judge it, deferred first.
                    if self.waits_deferred(document, slot, id) {
                        deferred.get_or_insert(id);
                        return None;
                    }
                    if self.pending_removal(id) {
                        return Some(Hop::Removed);
                    }
                    let at = self.pending_move(id)?;
                    // Its scope: the one of the mover whose subtree holds it.
                    let scope = ancestors(document, slot).skip(1).find_map(|above| {
                        let rank = *open.get(&final_id(seen, document.id(above)?))?;
                        Some(self.resolver.movers.get(rank as usize)?.scope)
                    });
                    Some(Hop::Jump(at, Some((id, slot, scope))))
                };
                self.above_new_parent(current, work_lookup, &mut each)
            });
            let failure = match hop {
                Some(Hop::Jump(at, object)) => {
                    if !on_path.insert(at) {
                        // A cycle the mover is not on, made of the overrides of the path from
                        // `at` on: the one the order of application gives up is said, so that
                        // the mover is not the one that fails.
                        let start = path.iter().position(|&on| on == at).unwrap_or(0);
                        let last = path
                            .get(start..)
                            .unwrap_or_default()
                            .iter()
                            .copied()
                            .max_by_key(|&on| self.cycle_order(on))
                            .unwrap_or(at);
                        return Fate::Cycle(last);
                    }
                    path.push(at);
                    current = at;
                    if matches!(object, Some((_, _, Some(_)))) {
                        // An object not met yet above the deferred one, to walk out first: the
                        // mover waits with a deferred object only when it is the highest. One
                        // of no known scope is never walked out: the deferred one stays.
                        deferred = None;
                    }
                    unmet = object;
                    continue;
                }
                Some(Hop::Cycle) => {
                    let last = path
                        .iter()
                        .copied()
                        .max_by_key(|&at| self.cycle_order(at))
                        .unwrap_or(mover.at);
                    return Fate::Cycle(last);
                }
                Some(Hop::Held(root)) => return Fate::Hold(root),
                Some(Hop::Removed) => MoveFailure::Removed,
                Some(Hop::Placed) | None if deferred.is_some() => {
                    return deferred.map_or(Fate::Wait, Fate::Hold);
                }
                Some(Hop::Placed) if !first => {
                    return match unmet {
                        Some((id, slot, Some(scope))) => Fate::Extract {
                            scope,
                            slot,
                            id,
                            at: current,
                        },
                        _ => Fate::Wait,
                    };
                }
                Some(Hop::Placed) | None => MoveFailure::Unreachable,
            };
            return if first {
                Fate::Fail(failure)
            } else if unmet.is_some() {
                Fate::FailOther(current, failure)
            } else {
                // A mover of its own: it fails when it is judged.
                Fate::Wait
            };
        }
    }

    /// What the object of final identity `id` is to the move of `moving`, when the walk knows
    /// it without its sources: the object moved itself, removed, waiting with a deferred
    /// object, placed, or a mover still waiting.
    fn known_hop(
        &self,
        moving: StableId,
        open: &FastMap<StableId, u32>,
        id: StableId,
    ) -> Option<Hop> {
        if id == moving {
            return Some(Hop::Cycle);
        }
        if self.resolver.removed.contains(&id) {
            return Some(Hop::Removed);
        }
        if let Some(&root) = self.resolver.stopped.get(&id) {
            return Some(Hop::Held(root));
        }
        if self.out.by_id.contains_key(&id) {
            return Some(Hop::Placed);
        }
        let &rank = open.get(&id)?;
        let at = self.resolver.movers.get(rank as usize)?.at;
        Some(Hop::Jump(at, None))
    }

    /// The order in which a cycle gives up its overrides: the last in the order of application
    /// (the force, then the identity of the target), whatever the order of the file.
    fn cycle_order(&self, at: u32) -> (Reverse<u32>, bool, StableId) {
        self.out
            .overrides
            .get(at as usize)
            .map_or((Reverse(0), false, StableId::from_bits(0)), |entry| {
                (Reverse(entry.level), !entry.variant, entry.target_id)
            })
    }

    /// Calls `each` on the new parent the `parent` override `at` names, then on each object
    /// above it in its sources, up to the roots of the composition of its instance: its final
    /// identity, its document, its slot, the chain it is seen through. Each part of the chain
    /// is looked for in its document, then in the documents that document includes. The first
    /// answer comes back; `None` when none answers, or when the new parent is not in its
    /// sources. `work` holds the buffers, kept by the caller.
    fn above_new_parent(
        &self,
        at: u32,
        work: &mut NewParentWork,
        each: &mut AboveNewParent<'a, '_>,
    ) -> Option<Hop> {
        let NewParentWork {
            chain,
            parts,
            included,
            included_seen,
        } = work;
        let entry = self.out.overrides.get(at as usize)?;
        let owner = self.out.objects.get(entry.owner as usize)?;
        let owner_document = *self.documents.get(owner.document as usize)?;
        let link = owner_document.instance_of(owner.origin)?;
        let sources = self.context.sources;
        let mut key = link.document;
        let mut document = sources.document(key)?;
        chain.clear();
        chain.extend_from_slice(self.out.chain(owner.chain));
        chain.push(owner.origin_id);
        parts.clear();
        let text = self.out.text(entry.value);
        // Each document of the chain of the new parent, with its object there.
        let mut names = text.split('/').filter(|part| !part.is_empty()).peekable();
        while let Some(part) = names.next() {
            let origin = StableId::parse(part).ok()?;
            let (held_by, slot) = match document.find(origin) {
                Some(slot) => (key, slot),
                None => self.find_included(key, origin, included, included_seen)?,
            };
            parts.push((held_by, slot, chain.len()));
            if names.peek().is_some() {
                let link = sources.document(held_by)?.instance_of(slot)?;
                chain.push(origin);
                key = link.document;
                document = sources.document(key)?;
            }
        }
        for &(key, slot, length) in parts.iter().rev() {
            let document = sources.document(key)?;
            let seen_through = chain.get(..length)?;
            for object in ancestors(document, slot) {
                let id = final_id(seen_through, document.id(object)?);
                if let Some(hop) = each(id, document, object, seen_through) {
                    return Some(hop);
                }
            }
        }
        None
    }

    /// The document, among those `key` includes and those they include, that holds the object
    /// `origin`, and its slot there: a walk of the inclusions, each document once, in `stack`
    /// and `seen`, buffers of the caller.
    fn find_included(
        &self,
        key: DocumentKey,
        origin: StableId,
        stack: &mut Vec<DocumentKey>,
        seen: &mut FastSet<DocumentKey>,
    ) -> Option<(DocumentKey, ObjectSlot)> {
        let sources = self.context.sources;
        stack.clear();
        seen.clear();
        stack.push(key);
        while let Some(from) = stack.pop() {
            let Some(document) = sources.document(from) else {
                continue;
            };
            for (included, _) in includes(document.head()) {
                if !seen.insert(included) {
                    continue;
                }
                if let Some(slot) = sources
                    .document(included)
                    .and_then(|held| held.find(origin))
                {
                    return Some((included, slot));
                }
                stack.push(included);
            }
        }
        None
    }

    /// Holds the object `id`, at `slot` of `scope`, with the deferred object `root`: it waits
    /// with it, under `parent`, and what waits under it is held with it (`004-identites-compositions-et-documents.md` A16.4).
    fn hold(&mut self, scope: u32, slot: ObjectSlot, id: StableId, parent: u32, root: StableId) {
        let outer = self
            .scope(scope)
            .and_then(|scope| self.out.chain(scope.chain).first().copied());
        self.out.held_places.push(HeldPlace {
            parent,
            outer,
            root,
        });
        self.out.held.push(id);
        self.resolver.stopped.insert(id, root);
        self.resolver.hidden.push(Hidden {
            scope,
            slot,
            parent,
            root,
        });
    }

    /// The mover at `rank` no longer waits.
    fn finish_mover(&mut self, rank: u32) {
        if let Some(mover) = self.resolver.movers.get_mut(rank as usize) {
            mover.done = true;
        }
    }

    /// The move of `mover` fails, for `failure`: the object goes under its parent of the
    /// source.
    fn fail_move(&mut self, rank: u32, mover: Mover, failure: MoveFailure) {
        self.finish_mover(rank);
        self.resolver.failed_moves.insert(mover.at, failure);
        self.resolver.frames.push(mover.frame(mover.parent));
    }

    /// Says why each move that failed did: its new parent removed, met only under the
    /// object it moves (a cycle), an object outside the composition, or none.
    fn name_failed_moves(&mut self) {
        for (&at, &failure) in &self.resolver.failed_moves {
            let Some(entry) = self.out.overrides.get(at as usize).copied() else {
                continue;
            };
            let Some(to) = entry.parent else {
                continue;
            };
            // Looked for only when the other causes are not the one.
            let mut outside = || {
                names_outside(
                    &*self.out,
                    &self.resolver.scopes,
                    (&mut self.resolver.ids, &mut self.resolver.outside_chains),
                    entry,
                    to,
                )
            };
            let state = match failure {
                MoveFailure::Removed => OverrideState::Orphaned(OrphanReason::ParentRemoved),
                MoveFailure::Cycle => OverrideState::Cycle,
                MoveFailure::Unreachable if self.out.by_id.contains_key(&to) => {
                    OverrideState::Cycle
                }
                MoveFailure::Unreachable if outside() => {
                    OverrideState::Orphaned(OrphanReason::ParentOutside)
                }
                MoveFailure::Unreachable => OverrideState::Orphaned(OrphanReason::ParentMissing),
            };
            if let Some(entry) = self.out.overrides.get_mut(at as usize) {
                entry.state = state;
            }
        }
    }

    /// Makes the scope of an inclusion: the same chain, its roots beside the roots of the
    /// document that includes it. A document included twice under one chain is walked once.
    /// Walked when the scope that includes it is.
    fn include(&mut self, at: u32, key: DocumentKey) -> Result<(), ComposeError> {
        let Some(scope) = self.scope(at) else {
            return Ok(());
        };
        let mark = final_id(self.out.chain(scope.chain), key.0);
        self.refuse_cycle(at, key)?;
        if !self.resolver.included.insert(mark) {
            return Ok(());
        }
        let Some(document) = self.context.sources.document(key) else {
            let hint = self
                .document_of(at)
                .and_then(|document| {
                    includes(document.head())
                        .find(|&(found, _)| found == key)
                        .and_then(|(_, hint)| hint)
                })
                .map(|hint| self.out.store(hint))
                .transpose()?;
            self.out.missing.push(MissingEntry {
                kind: LinkKind::Include,
                document: key,
                hint,
                instance: None,
                parent: scope.root_parent,
            });
            return Ok(());
        };
        let index = self.document_index(key, document);
        if scope.chain.0 == scope.chain.1 {
            // Included by the document resolved, or by one of its inclusions: what a
            // detachment's plan looks at, walked or not (`004-identites-compositions-et-documents.md` A16.13).
            self.out.included.push(key);
        }
        self.resolver.scopes.push(Scope {
            document: index,
            parent: at,
            includes: (0, 0),
            ..scope
        });
        Ok(())
    }

    /// Aims the changes of the delta of the document resolved at their targets, before any
    /// object is walked.
    fn take_delta(&mut self) -> Result<(), ComposeError> {
        let Some(key) = self.context.delta else {
            return Ok(());
        };
        let delta = self
            .context
            .sources
            .document(key)
            .ok_or(ComposeError::DocumentNotFound(key))?;
        let place = OverridePlace {
            owner: NONE,
            document: self.document_index(key, delta),
            chain: (0, 0),
            variant: false,
            source_missing: false,
        };
        let tree = delta.head();
        for (index, table) in (0_u32..).zip(tree.head_tables()) {
            let texts = match table.kind() {
                TableKind::Override => read_override(OverrideTable { tree, table }),
                TableKind::Removed => read_removal(OverrideTable { tree, table }),
                _ => continue,
            };
            self.add_override(texts, index, place)?;
        }
        Ok(())
    }

    /// Makes the scope of the objects the delta adds, beside those of the document resolved,
    /// whose scope is `scope`, at `at`: each goes under its parent once that one is met.
    fn add_delta_scope(&mut self, at: u32, scope: Scope) {
        let Some(key) = self.context.delta else {
            return;
        };
        let Some(delta) = self.context.sources.document(key) else {
            return;
        };
        let document = self.document_index(key, delta);
        self.resolver.scopes.push(Scope {
            document,
            parent: at,
            includes: (0, 0),
            ..scope
        });
    }

    /// Opens the scope of the composition of the instance at `object`, after its overrides
    /// and those of the variant it chooses are aimed at their targets.
    fn instance(&mut self, at: u32, object: u32, slot: ObjectSlot) -> Result<(), ComposeError> {
        let (Some(scope), Some(document)) = (self.scope(at), self.document_of(at)) else {
            return Ok(());
        };
        let Some(link) = document.instance_of(slot) else {
            return Ok(());
        };
        let source = link.document;
        let Some(origin_id) = document.id(slot) else {
            return Ok(());
        };
        // A cycle first: a composition that contains itself is no nesting too deep.
        self.refuse_cycle(at, source)?;
        // The chain of the composition: the instance's, then the instance itself.
        let start = u32::try_from(self.out.chains.len()).unwrap_or(NONE);
        self.out
            .chains
            .extend_from_within(scope.chain.0 as usize..scope.chain.1 as usize);
        self.out.chains.push(origin_id);
        let chain = (start, u32::try_from(self.out.chains.len()).unwrap_or(NONE));
        let depth = chain.1 - chain.0;
        if depth > self.context.limits.max_depth {
            self.keep_chain(at, NONE, source);
            return Err(ComposeError::DepthExceeded {
                document: source,
                max_depth: self.context.limits.max_depth,
            });
        }
        let found = self.context.sources.document(source);
        let source_index = found.map(|found| self.document_index(source, found));
        let place = OverridePlace {
            owner: object,
            document: scope.document,
            chain,
            variant: false,
            source_missing: found.is_none(),
        };
        for (index, table) in document.overrides(slot).enumerate() {
            self.add_override(read_override(table), to_index(index), place)?;
        }
        match (found, source_index) {
            (Some(found), Some(source_index)) => {
                if let Some(name) = document.variant(slot) {
                    match variant_overrides(found.head(), name) {
                        Some(tables) => {
                            let place = OverridePlace {
                                document: source_index,
                                variant: true,
                                ..place
                            };
                            for (index, table) in tables.enumerate() {
                                self.add_override(read_override(table), to_index(index), place)?;
                            }
                        }
                        None => {
                            let id = self.out.objects.get(object as usize).map(|entry| entry.id);
                            self.resolver.text.clear();
                            let _ = write!(self.resolver.text, "{name}");
                            self.out.remarks.add(
                                codes::VARIANT_UNKNOWN,
                                spot(id),
                                &self.resolver.text,
                            );
                        }
                    }
                }
                self.push_scope(Scope {
                    document: source_index,
                    chain,
                    root_parent: object,
                    parent: at,
                    includes: (0, 0),
                });
            }
            _ => {
                let hint = link.hint.map(|hint| self.out.store(hint)).transpose()?;
                let instance = self.out.objects.get(object as usize).map(|entry| entry.id);
                self.out.missing.push(MissingEntry {
                    kind: LinkKind::Instance,
                    document: source,
                    hint,
                    instance,
                    parent: object,
                });
            }
        }
        Ok(())
    }

    /// Records the override of the texts `texts`, at `place`: aimed at its target, or kept as it cannot
    /// apply.
    fn add_override(
        &mut self,
        texts: OverrideTexts<'_>,
        index: u32,
        place: OverridePlace,
    ) -> Result<(), ComposeError> {
        let OverridePlace {
            owner,
            document,
            chain,
            variant,
            source_missing,
        } = place;
        let target = texts
            .target
            .and_then(|target| target_id(self.out.chain(chain), target, &mut self.resolver.ids));
        // The new parent of a `parent` override: from the instance, or the instance itself.
        let parent = match (texts.kind, texts.value) {
            (Some(OverrideKind::Parent), Some("")) => {
                self.out.objects.get(owner as usize).map(|owner| owner.id)
            }
            (Some(OverrideKind::Parent), Some(text)) => {
                target_id(self.out.chain(chain), text, &mut self.resolver.ids)
            }
            _ => None,
        };
        let state = match (texts.kind, target) {
            (None, _) | (_, None) => OverrideState::Unreadable,
            (Some(OverrideKind::Parent), _) if parent.is_none() => OverrideState::Unreadable,
            (Some(_), Some(_)) if source_missing => OverrideState::SourceMissing,
            (Some(_), Some(_)) => OverrideState::Orphaned(OrphanReason::TargetMissing),
        };
        let at = u32::try_from(self.out.overrides.len()).unwrap_or(NONE);
        let mut next = NONE;
        let target_id = target.unwrap_or(StableId::from_bits(0));
        if state == OverrideState::Orphaned(OrphanReason::TargetMissing) {
            next = self.resolver.pending.insert(target_id, at).unwrap_or(NONE);
        }
        let entry = OverrideEntry {
            owner,
            document,
            level: chain.1 - chain.0,
            variant,
            target_id,
            target: self.store_option(texts.target)?,
            component: self.store_option(texts.component)?,
            field: self.store_option(texts.field)?,
            value: self.store_option(texts.value)?,
            kind: texts.kind.unwrap_or(OverrideKind::Field),
            state,
            key: None,
            row: 0,
            path: t3dd_base::FieldPath::EMPTY,
            next,
            table: index,
            parent,
        };
        self.out.overrides.push(entry);
        Ok(())
    }

    fn store_option(&mut self, text: Option<&str>) -> Result<Span, SceneError> {
        text.map_or(Ok(Span::default()), |text| self.out.store(text))
    }

    fn push_scope(&mut self, scope: Scope) {
        let at = u32::try_from(self.resolver.scopes.len()).unwrap_or(NONE);
        self.resolver.scopes.push(scope);
        self.resolver.frames.push(Frame::Scope(at));
    }

    /// The rank of the document `key` in the resolution, added when new.
    fn document_index(&mut self, key: DocumentKey, document: &'a Document) -> u32 {
        let next = u32::try_from(self.out.documents.len()).unwrap_or(NONE);
        let at = register(self.out, key);
        if at == next {
            self.documents.push(document);
        }
        at
    }

    /// Refuses `key` when the scope `at`, or one it was opened from, walks its document: a
    /// composition that would contain itself. Only the scopes this one comes from count,
    /// never those the walk has open beside it (`004-identites-compositions-et-documents.md` A15.1).
    fn refuse_cycle(&mut self, at: u32, key: DocumentKey) -> Result<(), ComposeError> {
        let Some(&document) = self.out.document_index.get(&key.0) else {
            return Ok(());
        };
        let mut up = at;
        while let Some(scope) = self.scope(up) {
            if scope.document == document {
                self.keep_chain(at, up, key);
                return Err(ComposeError::Cycle {
                    document: key,
                    length: u32::try_from(self.resolver.chain.len()).unwrap_or(NONE),
                });
            }
            up = scope.parent;
        }
        Ok(())
    }

    /// Keeps, as the chain of a refusal, the documents of the scopes from `top` (`NONE`: the
    /// document resolved) down to `at`, then `last`.
    fn keep_chain(&mut self, at: u32, top: u32, last: DocumentKey) {
        self.resolver.chain.clear();
        let mut up = at;
        while let Some(scope) = self.scope(up) {
            if let Some(&key) = self.out.documents.get(scope.document as usize) {
                self.resolver.chain.push(key);
            }
            if up == top {
                break;
            }
            up = scope.parent;
        }
        self.resolver.chain.reverse();
        self.resolver.chain.push(last);
    }
}

/// The key that sorts `slot` among its siblings of `document`: its key `order`, then its
/// identity.
fn sibling_key(document: &Document, slot: ObjectSlot) -> (&str, StableId) {
    (
        document.order(slot).unwrap_or_default(),
        document.id(slot).unwrap_or(StableId::from_bits(0)),
    )
}

/// `slot`, then each object above it in `document`.
fn ancestors(document: &Document, slot: ObjectSlot) -> impl Iterator<Item = ObjectSlot> + '_ {
    core::iter::successors(Some(slot), |&object| document.parent(object))
}

/// What `above_new_parent` asks of each object it meets: its final identity, its document,
/// its slot and the chain it is seen through; the first answer ends the walk.
type AboveNewParent<'a, 'f> =
    dyn FnMut(StableId, &'a Document, ObjectSlot, &[StableId]) -> Option<Hop> + 'f;

/// The identity the objects waiting in a scope whose chain is the first `depth` of `chain`
/// wait for, for the object `origin` seen through `chain`: the object as the document of
/// that scope names it, seen through its chain.
fn waiting_key(chain: &[StableId], depth: usize, origin: StableId, id: StableId) -> StableId {
    // At the ends, the final identity itself: no hash made again (`004-identites-compositions-et-documents.md` A16.9).
    if depth == 0 || depth >= chain.len() {
        return id;
    }
    let (prefix, rest) = chain.split_at(depth);
    final_id(prefix, final_id(rest, origin))
}

/// Whether `entry` is an override of the document resolved or of its inclusions, not of a
/// variant, that does not apply yet — its target missing or removed, its source missing —
/// and that a detachment's plan decodes when its type can hold a reference (`004-identites-compositions-et-documents.md` A16.13).
fn waits_for_plan(out: &Resolution, entry: &OverrideEntry) -> bool {
    let waiting = matches!(
        entry.state,
        OverrideState::Orphaned(OrphanReason::TargetMissing | OrphanReason::TargetRemoved)
            | OverrideState::SourceMissing
    );
    waiting
        && !entry.variant
        && out
            .objects
            .get(entry.owner as usize)
            .is_some_and(|owner| owner.chain.0 == owner.chain.1)
}

/// A list of documents in the room of `spare`, a buffer kept empty between two walks: the
/// same room, no allocation once it has grown. It counts on `collect` taking the room of an
/// emptied vector of items of the same size and alignment in place, which the standard
/// library does without promising it: the tests of allocation of a warm resolution watch it.
fn lend_documents<'a>(spare: &mut Vec<&'static ()>) -> Vec<&'a Document> {
    core::mem::take(spare)
        .into_iter()
        .filter_map(|_| None)
        .collect()
}

/// The room of `documents`, emptied, kept for the next walk (`lend_documents`).
fn give_room_back(documents: Vec<&Document>) -> Vec<&'static ()> {
    documents.into_iter().filter_map(|_| None).collect()
}

/// The rank of `document` among `documents`, added when new.
fn rank_of<'a>(documents: &mut Vec<&'a Document>, document: &'a Document) -> u32 {
    let at = documents
        .iter()
        .position(|&known| core::ptr::eq(known, document))
        .unwrap_or_else(|| {
            documents.push(document);
            documents.len() - 1
        });
    to_index(at)
}

/// A length as an index of the buffers, which a resolution keeps under `u32`.
fn to_index(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(NONE)
}

/// Whether the root `slot` of `document` is an object added under an object the document does
/// not hold: a root whose file writes a parent absent from it.
fn waits(document: &Document, slot: ObjectSlot) -> bool {
    document.parent(slot).is_none()
        && document
            .written_parent(slot)
            .is_some_and(|parent| document.find(parent).is_none())
}

/// Whether the chain of the new parent of the `parent` override `entry`, whose final identity
/// `to` is no object of the composition of its instance, names an object of `out` outside that
/// composition (`004-identites-compositions-et-documents.md` A21.2 (f)): an object of the host document by its own identity
/// (one it added under the instance among them), an object seen from an instance above (the
/// chain goes on through another instance), or an object of the composition of another
/// instance, the chain written from it. A chain that names nothing anywhere is a missing
/// parent. Only on a failed move: one derivation per instance above and per chain of the other
/// scopes, into the buffer `ids`, each chain once by the set `seen`; both keep their room.
fn names_outside(
    out: &Resolution,
    scopes: &[Scope],
    (ids, seen): (&mut Vec<StableId>, &mut FastSet<(u32, u32)>),
    entry: OverrideEntry,
    to: StableId,
) -> bool {
    let Some(owner) = out.objects.get(entry.owner as usize) else {
        return false;
    };
    let above = out.chain(owner.chain);
    // The composition of the instance: its chain, then the instance itself.
    let inside = |object: &ObjectEntry| {
        let chain = out.chain(object.chain);
        chain.starts_with(above) && chain.get(above.len()) == Some(&owner.origin_id)
    };
    let outside = |id: StableId| {
        id != to
            && out
                .by_id
                .get(&id)
                .and_then(|&index| out.objects.get(index as usize))
                .is_some_and(|object| !inside(object))
    };
    let text = out.text(entry.value);
    // By its own identity: an object of the host document.
    if text
        .rsplit('/')
        .next()
        .and_then(|last| StableId::parse(last).ok())
        .is_some_and(outside)
    {
        return true;
    }
    // Seen from an instance above: the chain names the other instance, then its object.
    let from_above = (1..=above.len()).rev().any(|depth| {
        above
            .get(..depth)
            .and_then(|chain| target_id(chain, text, ids))
            .is_some_and(outside)
    }) || (text.contains('/') && target_id(&[], text, ids).is_some_and(outside));
    if from_above {
        return true;
    }
    // Written from another instance: its composition, each chain once (the scopes of the
    // inclusions of a composition share its chain), in a set kept warm.
    seen.clear();
    scopes.iter().any(|scope| {
        let chain = out.chain(scope.chain);
        if chain.is_empty() || !seen.insert(scope.chain) {
            return false;
        }
        target_id(chain, text, ids).is_some_and(outside)
    })
}

/// The rank of the document `key` in `out`, added when new.
fn register(out: &mut Resolution, key: DocumentKey) -> u32 {
    let next = u32::try_from(out.documents.len()).unwrap_or(NONE);
    let at = *out.document_index.entry(key.0).or_insert(next);
    if at == next {
        out.documents.push(key);
    }
    at
}

/// The stable name of a type written `<name>@<version>`.
fn type_name(component: &str) -> &str {
    component
        .rsplit_once(VERSION_SEPARATOR)
        .map_or(component, |(name, _)| name)
}

/// A spot that names an object only, when there is one.
fn spot(object: Option<StableId>) -> SourceSpot {
    SourceSpot {
        object,
        ..SourceSpot::default()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::TypeRegistry;

    use super::*;
    use crate::compose::ValueScratch;
    use crate::compose::resolution::may_hold_references;
    use crate::document::walk::RENUMBERED;
    use crate::document::{DocumentLimits, DocumentRead};
    use crate::identity::derived_id;
    use crate::test_support::Shelf;

    fn open(text: &str, types: &FrozenTypes, migrations: &MigrationRegistry) -> Outcome<Document> {
        let context = DocumentRead {
            types,
            migrations,
            limits: DocumentLimits::default(),
        };
        let mut document = Document::new();
        document.read(
            text,
            &context,
            &mut RecordReader::new(),
            &mut ReadReport::new(),
        )?;
        Ok(document)
    }

    #[test]
    fn the_marks_of_a_path_need_no_emptying_and_survive_their_wrap() {
        let mut marks = PathMarks::default();
        marks.begin(4);
        assert!(marks.insert(2));
        assert!(!marks.insert(2), "on the path");
        marks.begin(4);
        assert!(marks.insert(2), "another judgement");
        // The numbers wrap: the marks are wiped, never read as this judgement's.
        marks.judgement = u32::MAX;
        assert!(marks.insert(1));
        marks.begin(4);
        assert!(marks.insert(1));
        assert!(!marks.insert(1));
    }
    /// The deepest nesting a resolution admits is the one of its setting.
    #[test]
    fn the_depth_of_a_resolution_follows_its_setting() -> Outcome {
        let types = TypeRegistry::new().freeze()?;
        let migrations = MigrationRegistry::new();
        let source = "format = \"t3dd.scene.v1\"\nid = \"00000000000000aa-0000000000000001\"\n\n[[object]]\nid = \"00000000000000aa-0000000000000010\"\norder = \"a0\"\n";
        let middle = "format = \"t3dd.scene.v1\"\nid = \"00000000000000cc-0000000000000001\"\n\n[[object]]\nid = \"00000000000000cc-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"00000000000000aa-0000000000000001\" }\n";
        let level = "format = \"t3dd.scene.v1\"\nid = \"00000000000000bb-0000000000000001\"\n\n[[object]]\nid = \"00000000000000bb-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"00000000000000cc-0000000000000001\" }\n";
        let shelf = Shelf(vec![
            open(source, &types, &migrations)?,
            open(middle, &types, &migrations)?,
            open(level, &types, &migrations)?,
        ]);
        let level_key = DocumentKey(StableId::from_parts(0xbb, 1));
        let resolved = |settings: &SceneDocumentSettings| {
            let context = ResolveContext {
                sources: &shelf,
                types: &types,
                migrations: &migrations,
                limits: ResolveLimits::from_settings(settings),
                expanded: &[],
                delta: None,
            };
            let mut out = Resolution::new();
            Resolver::new()
                .resolve(level_key, &context, &mut out)
                .map(|()| out.len())
        };
        assert_eq!(resolved(&SceneDocumentSettings::default()), Ok(3));
        let mut settings = SceneDocumentSettings::default();
        settings.composition.max_depth = 1;
        assert!(matches!(
            resolved(&settings),
            Err(ComposeError::DepthExceeded { max_depth: 1, .. })
        ));
        Ok(())
    }

    /// A change of a source reaches the objects that see the object changed, one per
    /// instance, and walks nothing else: not the other objects of the source, not those of
    /// the document resolved.
    #[test]
    fn base_edit_reprojects_only_touched() -> Outcome {
        let types = TypeRegistry::new().freeze()?;
        let migrations = MigrationRegistry::new();
        let mut source = String::from(
            "format = \"t3dd.scene.v1\"\nid = \"00000000000000aa-0000000000000001\"\n",
        );
        for rank in 0..200 {
            write!(
                source,
                "\n[[object]]\nid = \"00000000000000aa-{:016x}\"\norder = \"a{rank:03}\"\n",
                rank + 16
            )?;
        }
        let mut level = String::from(
            "format = \"t3dd.scene.v1\"\nid = \"00000000000000bb-0000000000000001\"\n",
        );
        for rank in 0..3 {
            write!(
                level,
                "\n[[object]]\nid = \"00000000000000bb-{:016x}\"\norder = \"a{rank}\"\ninstance_of = {{ document = \"00000000000000aa-0000000000000001\" }}\n",
                rank + 16
            )?;
        }
        for rank in 0..500 {
            write!(
                level,
                "\n[[object]]\nid = \"00000000000000bb-{:016x}\"\norder = \"b{rank:03}\"\n",
                rank + 64
            )?;
        }
        let shelf = Shelf(vec![
            open(&source, &types, &migrations)?,
            open(&level, &types, &migrations)?,
        ]);
        let source_key = DocumentKey(StableId::from_parts(0xaa, 1));
        let level_key = DocumentKey(StableId::from_parts(0xbb, 1));
        let context = ResolveContext {
            sources: &shelf,
            types: &types,
            migrations: &migrations,
            limits: ResolveLimits::default(),
            expanded: &[],
            delta: None,
        };
        let mut out = Resolution::new();
        Resolver::new().resolve(level_key, &context, &mut out)?;
        assert_eq!(out.len(), 3 + 3 * 200 + 500);
        let touched = StableId::from_parts(0xaa, 16 + 123);
        out.steps.set(0);
        let affected: Vec<u32> = out.affected(source_key, touched).collect();
        assert_eq!(affected.len(), 3, "one per instance");
        assert_eq!(out.steps.get(), 3, "nothing else walked");
        for index in affected {
            let object = out.object(index).ok_or("an object")?;
            assert_eq!(object.origin_id(), touched);
            assert_eq!(object.chain().len(), 1);
            assert_eq!(
                object.id(),
                derived_id(object.chain(), touched),
                "seen through its instance"
            );
        }
        // An object of the document resolved is its own origin.
        let own = StableId::from_parts(0xbb, 64 + 7);
        out.steps.set(0);
        assert_eq!(out.affected(level_key, own).count(), 1);
        assert_eq!(out.steps.get(), 1);
        assert_eq!(out.affected(source_key, own).count(), 0);
        Ok(())
    }

    /// A type the freeze does not know, a key outside its table, is walked for references:
    /// nothing is missed; a type of numbers it knows is not (`005-projection-chargement-et-enregistrement.md` A25.1).
    #[test]
    fn a_type_the_freeze_does_not_know_is_walked() -> Outcome {
        let socle = TypeRegistry::new().freeze()?;
        let things = crate::document::things()?;
        let pointer = things.type_by_name("test.pointer")?;
        let thing = things.type_by_name("test.thing")?;
        for key in [pointer, thing] {
            assert!(usize::from(key.raw()) >= socle.len(), "outside the socle");
        }
        assert!(may_hold_references(&socle, pointer));
        assert!(may_hold_references(&socle, thing));
        assert!(may_hold_references(&things, pointer));
        assert!(!may_hold_references(&things, thing));
        Ok(())
    }

    /// The text of an override written again walks its value for references only when its
    /// type can hold one: never for a type of numbers (`004-identites-compositions-et-documents.md` A23.3).
    #[test]
    fn an_override_of_a_type_without_references_is_not_walked() -> Outcome {
        let types = crate::document::things()?;
        let migrations = MigrationRegistry::new();
        let source = "format = \"t3dd.scene.v1\"\nid = \"00000000000000aa-0000000000000001\"\n\n[[object]]\nid = \"00000000000000aa-0000000000000010\"\norder = \"a0\"\n\n[object.\"test.thing@1\"]\nlevel = 1\n\n[object.\"test.pointer@1\"]\ntarget = \"00000000000000aa-0000000000000010\"\n";
        let level = "format = \"t3dd.scene.v1\"\nid = \"00000000000000bb-0000000000000001\"\n\n[[object]]\nid = \"00000000000000bb-0000000000000010\"\norder = \"a0\"\ninstance_of = { document = \"00000000000000aa-0000000000000001\" }\n\n[[object.override]]\ntarget = \"00000000000000aa-0000000000000010\"\ncomponent = \"test.thing@1\"\nfield = \"level\"\nvalue = 5\n\n[[object.override]]\ntarget = \"00000000000000aa-0000000000000010\"\ncomponent = \"test.pointer@1\"\nfield = \"target\"\nvalue = \"00000000000000aa-0000000000000010\"\n";
        let shelf = Shelf(vec![
            open(source, &types, &migrations)?,
            open(level, &types, &migrations)?,
        ]);
        let context = ResolveContext {
            sources: &shelf,
            types: &types,
            migrations: &migrations,
            limits: ResolveLimits::default(),
            expanded: &[],
            delta: None,
        };
        let mut out = Resolution::new();
        Resolver::new().resolve(
            DocumentKey(StableId::from_parts(0xbb, 1)),
            &context,
            &mut out,
        )?;
        let mut scratch = ValueScratch::new();
        let mut text = String::new();
        // The walks of each override written again, by the type it sets.
        let mut walks = Vec::new();
        for rank in 0..2 {
            let component = out.override_at(rank).ok_or("an override")?.component;
            let before = RENUMBERED.get();
            let written = out.override_text(rank, &types, &mut scratch, &|id| id, &mut text)?;
            assert!(written, "{component}: written again");
            walks.push((component.to_owned(), RENUMBERED.get() - before));
        }
        walks.sort();
        assert_eq!(
            walks,
            vec![
                ("test.pointer@1".to_owned(), 1),
                ("test.thing@1".to_owned(), 0)
            ]
        );
        Ok(())
    }
}
