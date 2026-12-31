//! Passing entities from one world to another (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md §3.19): the
//! channels of a server, a paired host, zones. `World::extract`, in an exclusive node, takes
//! rows out under the form a loading takes in: sections by archetype in detached columns,
//! made for the types of the world of arrival, and a group per entity. The selection is a list
//! of entities or a filter, closed by the types of link asked (`follow`: an entity leaves with
//! the sources that link to it, its subtree). A reference to an entity of the selection (a
//! field of the kind `entity_ref`, a link) becomes local to the batch and is replaced at the
//! application by the handle the world of arrival reserves; one to the outside becomes
//! `EntityHandle::DANGLING`, counted. The stable identities leave with their rows: the world of
//! arrival refuses one it holds already, and counts it. A type the world of arrival does not
//! have is removed from the batch and named, never in silence. In `Move`, the entities leave
//! the world (destroyed at the same point, their links cleaned, their generations moved on).

use core::ops::Range;

use atomic_refcell::AtomicRef;
use t3dd_collections::{BitSet, FastMap, FastSet};
use t3dd_reflect::{Reflect, ReflectError};

use crate::deferred::batch::{CreationBatch, SectionId};
use crate::deferred::lanes::local_handle;
use crate::deferred::reference_table::ReferenceTable;
use crate::deferred::writer::QueryFilter;
use crate::entity::EntityHandle;
use crate::entity::keyed::KeyedColumn;
use crate::entity::observer::{AppliedFrom, StructureRecord};
use crate::entity::pairs::PairColumn;
use crate::entity::table::{EntityTable, Location};
use crate::entity::world::{World, WorldCells, index_of};
use crate::registry::archetype::Archetype;
use crate::registry::decl::{OnTargetDestroyed, Storage};
use crate::registry::detached::DetachedColumn;
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{RowTarget, TakeOutAll};

/// Whether the entities leave the world, or are copied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExtractMode {
    /// They leave: destroyed at the same point, their links cleaned.
    Move,
    /// They stay.
    Copy,
}

/// What `World::extract` takes: a list of entities or a filter, closed by the types of link
/// `follow` (the sources that link to an entity of the selection leave with it).
#[derive(Clone, Copy, Debug)]
pub struct ExtractSelection<'a> {
    entities: &'a [EntityHandle],
    filter: Option<&'static QueryFilter>,
    follow: &'a [ComponentKey],
}

impl<'a> ExtractSelection<'a> {
    /// The entities of `entities`, closed by `follow`.
    pub fn entities(entities: &'a [EntityHandle], follow: &'a [ComponentKey]) -> Self {
        Self {
            entities,
            filter: None,
            follow,
        }
    }

    /// The entities `filter` matches, closed by `follow`.
    pub fn filter(filter: &'static QueryFilter, follow: &'a [ComponentKey]) -> Self {
        Self {
            entities: &[],
            filter: Some(filter),
            follow,
        }
    }
}

/// What `World::extract` did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ExtractReport {
    /// The entities put in the batch.
    pub entities: u32,
    /// The references to an entity outside the selection, made `EntityHandle::DANGLING`
    /// (fields and links).
    pub dangling_refs: u32,
    /// The types the world of arrival does not have, removed from the batch (named in
    /// `CreationBatch::types_absent`).
    pub types_absent: u32,
    /// The links from an entity left behind to an entity of the selection: not carried (in
    /// `Move`, cleaned with it).
    pub incoming_links_dropped: u32,
    /// The entities added to a `Move` because they link to an entity of the selection by a
    /// link that destroys its source: they would have gone with it.
    pub closed_by_destroy_source: u32,
}

/// Where one entity of the selection goes in the batch.
#[derive(Clone, Copy, Debug)]
struct Placed {
    entity: EntityHandle,
    location: Location,
    section: usize,
    row: u32,
}

/// The key each type of the extraction has in the world of arrival, by its key in this world:
/// `None` for a type the world of arrival lacks. Only the types of the sections and of the
/// links the selection holds are looked up, each once: its room follows the selection, never
/// the count of types of either world.
type Arrivals = FastMap<ComponentKey, Option<ComponentKey>>;

/// The key in `types`, those of the world of arrival, of the type `key` of this world: looked
/// up by its name the first time, kept in `arrival`. `None` for a type the world of arrival
/// lacks.
fn ask(
    arrival: &mut Arrivals,
    cells: &WorldCells,
    types: &FrozenTypes,
    key: ComponentKey,
) -> Option<ComponentKey> {
    *arrival
        .entry(key)
        .or_insert_with(|| types.type_by_name(cells.types.name_of(key)).ok())
}

/// No section, in the chains of the sections of an archetype.
const NO_SECTION: u32 = u32::MAX;

/// The sections of an extraction: one per archetype and set of keyed types held, in the order
/// of the first entity that needs it. A section is found by its archetype, then among the
/// sections of that archetype (one, unless keyed types tell them apart) by its keyed types.
/// Its room follows the selection, never the count of archetypes of the world.
#[derive(Default)]
struct Sections {
    /// The first section of each archetype the selection meets.
    first: FastMap<ArchetypeId, u32>,
    /// The next section of the same archetype; `NO_SECTION` for none.
    next: Vec<u32>,
    /// The archetype of each section.
    archetype: Vec<ArchetypeId>,
    /// The keyed types each section holds: a range of `keyed_keys`.
    keyed: Vec<Range<usize>>,
    /// The keyed types of every section, one after the other.
    keyed_keys: Vec<ComponentKey>,
    /// The count of rows of each section.
    counts: Vec<u32>,
    /// The archetypes of the sections, each once, in the order of their first section.
    distinct: Vec<ArchetypeId>,
    /// The archetype of the last entity placed and its first section: the entities of a
    /// selection come mostly by archetype, and `first` is looked in only when it changes.
    recent: Option<(ArchetypeId, u32)>,
}

impl Sections {
    /// The section of the archetype `archetype` and the keyed types `keyed`, made when it is
    /// new; with the row the next entity takes in it, counted.
    fn place(
        &mut self,
        archetype: ArchetypeId,
        keyed: &[ComponentKey],
    ) -> Result<(usize, u32), EcsError> {
        let mut at = match self.recent {
            Some((held, first)) if held == archetype => first,
            _ => {
                #[cfg(test)]
                crate::thread_counts::add(&counts::FIRST_LOOKS);
                let first = self.first.get(&archetype).copied().unwrap_or(NO_SECTION);
                if first != NO_SECTION {
                    self.recent = Some((archetype, first));
                }
                first
            }
        };
        let mut last = NO_SECTION;
        while at != NO_SECTION {
            #[cfg(test)]
            crate::thread_counts::add(&counts::SIGNATURES_COMPARED);
            let rank = usize::try_from(at).map_err(|_| EcsError::Full)?;
            let range = self.keyed.get(rank).cloned().ok_or(EcsError::NoSuchRow)?;
            if self.keyed_keys.get(range) == Some(keyed) {
                let count = self.counts.get_mut(rank).ok_or(EcsError::NoSuchRow)?;
                let row = *count;
                *count = count.checked_add(1).ok_or(EcsError::Full)?;
                return Ok((rank, row));
            }
            last = at;
            at = self.next.get(rank).copied().unwrap_or(NO_SECTION);
        }
        let rank = self.archetype.len();
        let made = u32::try_from(rank)
            .ok()
            .filter(|&made| made != NO_SECTION)
            .ok_or(EcsError::Full)?;
        if last == NO_SECTION {
            self.distinct.push(archetype);
            self.first.insert(archetype, made);
            self.recent = Some((archetype, made));
        } else {
            *usize::try_from(last)
                .ok()
                .and_then(|last| self.next.get_mut(last))
                .ok_or(EcsError::NoSuchRow)? = made;
        }
        let start = self.keyed_keys.len();
        self.keyed_keys.extend_from_slice(keyed);
        self.keyed.push(start..self.keyed_keys.len());
        self.archetype.push(archetype);
        self.next.push(NO_SECTION);
        self.counts.push(1);
        Ok((rank, 0))
    }

    /// The count of sections.
    fn len(&self) -> usize {
        self.archetype.len()
    }
}

/// The keyed stores that hold a value, each with its type, borrowed once for an extraction.
type KeyedStores<'a> = Vec<(ComponentKey, AtomicRef<'a, Box<dyn KeyedColumn>>)>;

/// Where the values of a type of a section come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// Its store of columns, at the row of the entity.
    Column,
    /// None: a marker, without a value in the world; its rows take its starting value.
    Marker,
    /// Its keyed store: the one of this rank in the `KeyedStores` of the extraction.
    Keyed(usize),
}

/// A type of a section, judged once for the section: its key here, its key in the world of
/// arrival, where its values come from, and whether they may hold a reference to an entity.
#[derive(Clone, Copy, Debug)]
struct SectionType {
    key: ComponentKey,
    there: ComponentKey,
    source: Source,
    references: bool,
}

impl SectionType {
    /// The type `key` of this world, of key `there` in the world of arrival, judged by its
    /// declaration; a keyed type finds its store among `keyed`.
    fn judged(
        cells: &WorldCells,
        key: ComponentKey,
        there: ComponentKey,
        keyed: &KeyedStores<'_>,
    ) -> Result<Self, EcsError> {
        #[cfg(test)]
        crate::thread_counts::add(&counts::TYPES_JUDGED);
        let source = match cells.types.decl(key)?.storage {
            Storage::Dense if cells.stores.has_store(key) => Source::Column,
            Storage::Dense => Source::Marker,
            Storage::Keyed => Source::Keyed(
                keyed
                    .iter()
                    .position(|(held, _)| *held == key)
                    .ok_or(EcsError::NoComponent)?,
            ),
        };
        Ok(Self {
            key,
            there,
            source,
            references: cells.types.may_hold_references(key),
        })
    }
}

/// A marker of a section: a type without a value in the world, its starting value made once,
/// and its key in the world of arrival. Each row of the section takes a copy of the value.
type Marker = (Box<dyn Reflect>, ComponentKey);

/// The types of each section of an extraction, each judged once, and the starting value of
/// each of its markers: ranges of tables shared by every section.
struct SectionTypes {
    /// The section in the batch.
    ids: Vec<SectionId>,
    /// The types of each section: a range of `entries`.
    entries_of: Vec<Range<usize>>,
    /// The types of every section, one after the other.
    entries: Vec<SectionType>,
    /// The markers of each section: a range of `markers`.
    markers_of: Vec<Range<usize>>,
    /// The markers of every section, one after the other.
    markers: Vec<Marker>,
    /// The types whose values a row of each section hands over in `Move`: a range of `calls`.
    calls_of: Vec<Range<usize>>,
    /// The types a row of every section hands over, one after the other, each with its key in
    /// the world of arrival, in the order the world asks for their columns: its keyed types
    /// holding a value, in the order of the keyed types of the world, then the types of the
    /// columns of its archetype, in their order.
    calls: Vec<Call>,
}

/// A type whose value a row hands over in `Move`: its key here, and its key in the world of
/// arrival (`None` for a type the world of arrival lacks: its value is dropped).
type Call = (ComponentKey, Option<ComponentKey>);

impl SectionTypes {
    /// The types the rows of the section of rank `rank` hand over in `Move`, in the order the
    /// world asks for their columns.
    fn calls(&self, rank: usize) -> Result<&[Call], EcsError> {
        self.calls_of
            .get(rank)
            .and_then(|range| self.calls.get(range.clone()))
            .ok_or(EcsError::NoSuchRow)
    }

    /// The section in the batch of the section of rank `rank`, its types and its markers.
    fn of(&self, rank: usize) -> Result<(SectionId, &[SectionType], &[Marker]), EcsError> {
        let id = self.ids.get(rank).copied().ok_or(EcsError::NoSuchRow)?;
        let entries = self
            .entries_of
            .get(rank)
            .and_then(|range| self.entries.get(range.clone()))
            .ok_or(EcsError::NoSuchRow)?;
        let markers = self
            .markers_of
            .get(rank)
            .and_then(|range| self.markers.get(range.clone()))
            .ok_or(EcsError::NoSuchRow)?;
        Ok((id, entries, markers))
    }
}

impl World {
    /// Takes the entities of `selection` out into `out`, a batch made for the types of the
    /// world of arrival (`CreationBatch::new`), empty: in an exclusive node. In `Move` they
    /// leave this world. `WrongType` for a batch that holds sections already. A selection that
    /// chooses nothing borrows no store of the passage and gives an empty report (a filter
    /// still borrows the stores it judges, to find that it chooses nothing).
    ///
    /// Not all or nothing: an error leaves the batch partial, to be dropped. In `Copy`, this
    /// world is left as it was. In `Move`, the stores of columns of every archetype of the
    /// selection are taken before the first entity leaves, so that one borrowed elsewhere
    /// refuses the call (`Busy`) before anything moves; an error past that point (a keyed
    /// store or a store of links borrowed elsewhere, a value the batch refuses) leaves the
    /// entities taken out before it gone from this world.
    pub fn extract(
        &mut self,
        selection: &ExtractSelection<'_>,
        mode: ExtractMode,
        out: &mut CreationBatch,
    ) -> Result<ExtractReport, EcsError> {
        // The lists of the stores asked as the entities leave, the room of the world's, given
        // back whatever the outcome; emptied by whoever fills them next.
        let mut relations = core::mem::take(&mut self.live_relations);
        let mut keyed = core::mem::take(&mut self.live_keyed);
        let mut records = core::mem::take(&mut self.records);
        relations.clear();
        keyed.clear();
        records.clear();
        let outcome = self.extract_listed(
            selection,
            mode,
            out,
            &mut relations,
            &mut keyed,
            &mut records,
        );
        self.live_relations = relations;
        self.live_keyed = keyed;
        if matches!(outcome, Err(EcsError::Reflect(ReflectError::PathTooLong))) {
            crate::entity::world::WorldTally::add(&self.cells.tally.values_refused, 1);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                line = crate::deferred::VALUE_REFUSED_LINE,
                "a value of an extraction holds a reference to an entity deeper than a path to a field can name; the extraction was refused"
            );
        }
        // One notice for the whole passage, the lists back in the world first: an observer may
        // destroy, or give the types new keys, and finds them there.
        self.notify_list(records, AppliedFrom::Immediate);
        outcome
    }

    /// `World::extract`, with the lists of the types of link and of the keyed types whose
    /// store holds something, empty, filled in `Move` only; the records of the passage written
    /// in `records`, empty, for the notice that follows it, whatever its outcome.
    fn extract_listed(
        &mut self,
        selection: &ExtractSelection<'_>,
        mode: ExtractMode,
        out: &mut CreationBatch,
        live_relations: &mut Vec<ComponentKey>,
        moved_keyed: &mut Vec<ComponentKey>,
        records: &mut Vec<StructureRecord>,
    ) -> Result<ExtractReport, EcsError> {
        if out.section_count() != 0 {
            return Err(EcsError::WrongType);
        }
        let mut report = ExtractReport::default();
        let (chosen, closed) = self.cells.selection(selection, mode)?;
        // Nothing chosen: nothing to take out, no store borrowed, an empty report.
        if chosen.is_empty() {
            return Ok(report);
        }
        report.closed_by_destroy_source = closed;
        report.entities = u32::try_from(chosen.len()).map_err(|_| EcsError::Full)?;
        let cells: &WorldCells = &self.cells;
        let graph = cells.archetypes()?;
        // The sections: one per archetype and set of keyed types, in the order of the first
        // entity that needs it; each entity's row in its section.
        let mut sections = Sections::default();
        let mut placed: Vec<Placed> = Vec::with_capacity(chosen.len());
        // The keyed stores that hold a value, borrowed once for the extraction (given back
        // before the entities leave, in `Move`): an empty one holds nothing of any entity.
        let mut live_keyed: KeyedStores<'_> = Vec::new();
        for &key in cells.keyed_keys.iter() {
            let store = cells.keyed(key)?.shared()?;
            if store.len() != 0 {
                live_keyed.push((key, store));
            }
        }
        {
            let entities = cells.entities()?;
            let mut keyed_present = Vec::with_capacity(live_keyed.len());
            for &entity in &chosen {
                let location = entities.locate(entity)?;
                keyed_present.clear();
                for (key, store) in &live_keyed {
                    #[cfg(test)]
                    crate::thread_counts::add(&counts::KEYED_PROBES);
                    if store.value(entity).is_some() {
                        keyed_present.push(*key);
                    }
                }
                let (section, row) = sections.place(location.archetype, &keyed_present)?;
                placed.push(Placed {
                    entity,
                    location,
                    section,
                    row,
                });
            }
        }
        // The key in the world of arrival of each type a section or a link of the extraction
        // has, looked up once, by the key of this world.
        let mut arrival = Arrivals::default();
        // The types of each section in the world of arrival; the types it lacks, named.
        let mut types = SectionTypes {
            ids: Vec::with_capacity(sections.len()),
            entries_of: Vec::with_capacity(sections.len()),
            entries: Vec::new(),
            markers_of: Vec::with_capacity(sections.len()),
            markers: Vec::new(),
            // Read in `Move` only: no room in `Copy`.
            calls_of: Vec::with_capacity(if mode == ExtractMode::Move {
                sections.len()
            } else {
                0
            }),
            calls: Vec::new(),
        };
        let mut keys_there: Vec<ComponentKey> = Vec::new();
        for ((&archetype, keyed), &count) in sections
            .archetype
            .iter()
            .zip(&sections.keyed)
            .zip(&sections.counts)
        {
            let described: &Archetype = graph.get(archetype)?;
            let keyed = sections
                .keyed_keys
                .get(keyed.clone())
                .ok_or(EcsError::NoSuchRow)?;
            let start = types.entries.len();
            let markers_start = types.markers.len();
            keys_there.clear();
            for &key in described.by_name().iter().chain(keyed.iter()) {
                match ask(&mut arrival, cells, out.types(), key) {
                    Some(there) => {
                        let entry = SectionType::judged(cells, key, there, &live_keyed)?;
                        types.entries.push(entry);
                        keys_there.push(there);
                        // A marker has no value in the world: its rows take its starting
                        // value, made once here.
                        if entry.source == Source::Marker {
                            let made = cells
                                .types
                                .decl(key)?
                                .desc
                                .default_value
                                .ok_or(EcsError::NoComponent)?;
                            #[cfg(test)]
                            crate::thread_counts::add(&counts::DEFAULTS_MADE);
                            types.markers.push((made(), there));
                        }
                    }
                    None => {
                        let name = cells.types.name_of(key);
                        if !out.absent.contains(&name) {
                            out.absent.push(name);
                            report.types_absent += 1;
                        }
                    }
                }
            }
            let section = out.section(&keys_there)?;
            // A section without a column (an entity without a component, or whose types the
            // world of arrival lacks) says its rows.
            out.rows(section, count)?;
            types.ids.push(section);
            types.entries_of.push(start..types.entries.len());
            types.markers_of.push(markers_start..types.markers.len());
            // In `Move`, the order the world asks for the columns of a row in: so that a value
            // moved finds its key of arrival under a cursor, never in a table.
            if mode == ExtractMode::Move {
                let calls_start = types.calls.len();
                types.calls.reserve(keyed.len() + described.columns().len());
                for &key in keyed.iter().chain(described.columns()) {
                    let there = ask(&mut arrival, cells, out.types(), key);
                    types.calls.push((key, there));
                }
                types.calls_of.push(calls_start..types.calls.len());
            }
        }
        drop(graph);
        // Where each entity of the selection goes: its section and its row, the one numbering
        // of the batch (`003-architecture-crates-identites-et-stockage.md` precision 23 point 4).
        let mut by_entity: Vec<(u64, SectionId, u32)> = placed
            .iter()
            .filter_map(|placed| {
                types
                    .ids
                    .get(placed.section)
                    .map(|&section| (placed.entity.raw().to_word(), section, placed.row))
            })
            .collect();
        by_entity.sort_unstable_by_key(|(key, _, _)| *key);
        let local = |handle: EntityHandle| -> Option<(SectionId, u32)> {
            by_entity
                .binary_search_by_key(&handle.raw().to_word(), |(key, _, _)| *key)
                .ok()
                .and_then(|at| by_entity.get(at).map(|&(_, section, row)| (section, row)))
        };
        // The links between two entities of the selection; those to the outside are dropped
        // and counted, those from the outside counted.
        let mut dangling = 0_u32;
        // In `Move`, the types of link whose store holds something (`live_relations`): the only
        // ones asked again about each entity as it leaves.
        for &relation in cells.relations_by_name.iter() {
            let pairs = cells.pairs(relation)?.shared()?;
            // An empty store holds no link of any entity.
            if pairs.len() == 0 {
                continue;
            }
            if mode == ExtractMode::Move {
                live_relations.push(relation);
            }
            let name = cells.types.name_of(relation);
            #[cfg(test)]
            crate::thread_counts::add(&counts::LINK_STORES_READ);
            for placed in &placed {
                pairs.sources_of(placed.entity, &mut |source, _| {
                    if local(source).is_none() {
                        report.incoming_links_dropped =
                            report.incoming_links_dropped.saturating_add(1);
                    }
                });
            }
            // Looked up, or named when the world of arrival lacks it, only when an entity of
            // the selection holds such a link.
            let Some(first) = placed
                .iter()
                .position(|placed| pairs.has_targets(placed.entity))
            else {
                continue;
            };
            let Some(there) = ask(&mut arrival, cells, out.types(), relation) else {
                if !out.absent.contains(&name) {
                    out.absent.push(name);
                    report.types_absent += 1;
                }
                continue;
            };
            for placed in placed.get(first..).unwrap_or_default() {
                let Some(source) = local(placed.entity) else {
                    continue;
                };
                let mut failed = Ok(());
                pairs.targets_of(placed.entity, &mut |target, payload| {
                    if failed.is_err() {
                        return;
                    }
                    match local(target) {
                        Some(target) => failed = out.link(there, source, target, payload),
                        None => dangling = dangling.saturating_add(1),
                    }
                });
                failed?;
            }
        }
        // The values: copied through the reflection in `Copy`, moved in `Move`; their
        // references made local or dangling.
        let mut localized = false;
        let outcome = match mode {
            ExtractMode::Copy => {
                let mut outcome = Ok(());
                for placed in &placed {
                    let step = types
                        .of(placed.section)
                        .and_then(|(section, entries, markers)| {
                            copy_values(
                                &self.cells,
                                &live_keyed,
                                placed,
                                (section, entries, markers),
                                out,
                            )?;
                            localize_row(section, entries, out, &local, &mut dangling)
                        });
                    match step {
                        Ok(made) => localized |= made,
                        Err(error) => {
                            outcome = Err(error);
                            break;
                        }
                    }
                }
                // The keyed stores given back before the notice.
                drop(live_keyed);
                outcome
            }
            // One change for the whole passage: every entity moved, never copied.
            ExtractMode::Move => {
                // Nothing leaves before every value that may hold a reference is read: one too
                // deep refuses the passage, the world intact.
                check_values(
                    &self.cells,
                    &live_keyed,
                    (&placed, &types),
                    out.types().reference_table(),
                )?;
                // The entities leave with their keyed values: their stores are given back, their
                // keys kept to ask them again.
                moved_keyed.extend(live_keyed.iter().map(|(key, _)| *key));
                drop(live_keyed);
                let mut all = MoveAll {
                    placed: &placed,
                    types: &types,
                    arrival: &arrival,
                    out,
                    local: &local,
                    dangling: &mut dangling,
                    localized: false,
                    current: None,
                    calls: &[],
                    cursor: 0,
                };
                // Each archetype held once, before the first entity leaves.
                let moved = self.take_out_all(
                    &mut all,
                    &sections.distinct,
                    live_relations,
                    moved_keyed,
                    records,
                );
                localized = all.localized;
                moved
            }
        };
        outcome?;
        if localized {
            out.local_references = true;
        }
        for placed in &placed {
            let Some(&section) = types.ids.get(placed.section) else {
                continue;
            };
            out.group(&[(section, placed.row, 1)])?;
        }
        report.dangling_refs = dangling;
        Ok(report)
    }
}

impl WorldCells {
    /// The entities of `selection`, live, each once, closed by its types of link: the order
    /// of the list (or of the indices of the entities the filter matches), then the sources
    /// found, in order. In `Move`, the selection is closed by every link that destroys its
    /// source as well (`003-architecture-crates-identites-et-stockage.md` precision 23 point 5): the second value counts the entities it added.
    pub(crate) fn selection(
        &self,
        selection: &ExtractSelection<'_>,
        mode: ExtractMode,
    ) -> Result<(Vec<EntityHandle>, u32), EcsError> {
        let cells = self;
        let entities = cells.entities()?;
        let mut chosen: Vec<EntityHandle> = Vec::new();
        // The entities taken: a set of bits of the size of the world when a filter walks it,
        // a table of the size of what is taken otherwise.
        let mut seen = match selection.filter {
            Some(filter) => {
                let end = usize::try_from(entities.end()).map_err(|_| EcsError::Full)?;
                let mut bits = BitSet::with_capacity(end);
                matching(cells, &entities, filter, &mut bits, &mut chosen)?;
                Seen::World(bits)
            }
            None => {
                let mut few = Seen::Few(FastSet::with_capacity_and_hasher(
                    selection.entities.len(),
                    Default::default(),
                ));
                for &entity in selection.entities {
                    if entities.locate(entity).is_ok() && few.insert(entity) {
                        chosen.push(entity);
                    }
                }
                few
            }
        };
        // The types of link that close the selection, each with whether it closes it only for
        // `Move` (a link that destroys its source, not followed): those followed, then in
        // `Move` those that destroy their source. Of them, only those whose store holds
        // something, judged once: an empty one holds no source of any entity. Each key followed
        // is a link, whatever the selection (`NotRelation` otherwise), read in the table of the
        // stores of links; an empty selection has nothing to close: no store is borrowed.
        let mut closing: Vec<(ComponentKey, bool)> = Vec::new();
        for &relation in selection.follow {
            let pairs = cells.pairs(relation)?;
            if !chosen.is_empty() && pairs.shared()?.len() != 0 {
                closing.push((relation, false));
            }
        }
        if chosen.is_empty() {
            return Ok((chosen, 0));
        }
        if mode == ExtractMode::Move {
            for &relation in cells.relations_by_name.iter() {
                let destroys =
                    cells.relation_rules.of(relation) == OnTargetDestroyed::DestroySource;
                if destroys
                    && !selection.follow.contains(&relation)
                    && cells.pairs(relation)?.shared()?.len() != 0
                {
                    closing.push((relation, true));
                }
            }
        }
        let mut closed = 0_u32;
        let mut next = 0;
        let mut found = Vec::new();
        while let Some(&entity) = chosen.get(next) {
            next += 1;
            for &(relation, for_move) in &closing {
                #[cfg(test)]
                crate::thread_counts::add(&counts::CLOSING_LINKS_ASKED);
                found.clear();
                cells
                    .pairs(relation)?
                    .shared()?
                    .sources_of(entity, &mut |source, _| found.push(source));
                for &source in &found {
                    let taken = entities.locate(source).is_ok() && seen.insert(source);
                    if taken {
                        chosen.push(source);
                        if for_move {
                            closed = closed.saturating_add(1);
                        }
                    }
                }
            }
        }
        Ok((chosen, closed))
    }
}

/// The entities a selection took, by index.
enum Seen {
    /// A set of bits of the size of the world: what a filter, which walks it, takes.
    World(BitSet),
    /// A table of the size of what is taken: a list, and what closes it.
    Few(FastSet<u32>),
}

impl Seen {
    /// Takes `entity`; whether it was not taken yet.
    fn insert(&mut self, entity: EntityHandle) -> bool {
        let index = entity.raw().index();
        match self {
            Self::World(bits) => bits.insert(usize::try_from(index).unwrap_or(usize::MAX)),
            Self::Few(set) => set.insert(index),
        }
    }
}

/// Adds to `chosen`, empty, the live entities `filter` matches, in the order of their indices,
/// each marked in `bits`, a set of bits of the size of the world. The types of the archetypes
/// are judged once per archetype; only the keyed types and the links of the filter are judged
/// entity by entity, in the archetypes whose types match.
fn matching(
    cells: &WorldCells,
    entities: &EntityTable,
    filter: &QueryFilter,
    bits: &mut BitSet,
    chosen: &mut Vec<EntityHandle>,
) -> Result<(), EcsError> {
    // The types of the filter, split once: those of the archetypes, and the others.
    let mut with_dense = Vec::new();
    let mut without_dense = Vec::new();
    let mut outside: Vec<(Outside<'_>, bool)> = Vec::new();
    for decl in filter.with {
        // A type of another build: no entity has it.
        let Some(key) = cells.types.key_of_decl(decl) else {
            return Ok(());
        };
        if cells.types.decl(key)?.in_archetype() {
            with_dense.push(key);
        } else {
            outside.push((Outside::of(cells, key)?, true));
        }
    }
    for decl in filter.without {
        if let Some(key) = cells.types.key_of_decl(decl) {
            if cells.types.decl(key)?.in_archetype() {
                without_dense.push(key);
            } else {
                outside.push((Outside::of(cells, key)?, false));
            }
        }
    }
    let graph = cells.archetypes()?;
    let layouts = cells.stores.read_layouts()?;
    for (id, archetype) in graph.iter() {
        let types_match = with_dense.iter().all(|&key| archetype.has(key))
            && !without_dense.iter().any(|&key| archetype.has(key));
        if !types_match {
            continue;
        }
        let mut walked = Ok(());
        layouts.chunks_in_order(id, &mut |block, _| {
            if walked.is_err() {
                return;
            }
            walked = layouts.chunk_entities(id, block).map(|rows| {
                for &entity in rows {
                    if outside_matches(&outside, entity) {
                        bits.insert(index_of(entity));
                    }
                }
            });
        })?;
        walked?;
    }
    chosen.reserve(bits.len());
    for index in bits.iter() {
        let index = u32::try_from(index).map_err(|_| EcsError::Full)?;
        let (entity, _) = entities.live_at(index).ok_or(EcsError::Stale)?;
        chosen.push(entity);
    }
    Ok(())
}

/// A type of a filter kept out of the archetypes, its store borrowed once for the walk.
enum Outside<'a> {
    /// A link: its store of pairs.
    Link(AtomicRef<'a, Box<dyn PairColumn>>),
    /// A keyed type: its store.
    Keyed(AtomicRef<'a, Box<dyn KeyedColumn>>),
}

impl<'a> Outside<'a> {
    /// The store of `key`, a type kept out of the archetypes, borrowed.
    fn of(cells: &'a WorldCells, key: ComponentKey) -> Result<Self, EcsError> {
        Ok(if cells.types.decl(key)?.relation.is_some() {
            Self::Link(cells.pairs(key)?.shared()?)
        } else {
            Self::Keyed(cells.keyed(key)?.shared()?)
        })
    }

    /// Whether `entity` has the type.
    fn has(&self, entity: EntityHandle) -> bool {
        match self {
            Self::Link(pairs) => pairs.has_targets(entity),
            Self::Keyed(store) => store.value(entity).is_some(),
        }
    }
}

/// Whether `entity` has every keyed type and link of `outside` marked `true`, and none marked
/// `false`.
fn outside_matches(outside: &[(Outside<'_>, bool)], entity: EntityHandle) -> bool {
    outside.iter().all(|(store, wanted)| {
        #[cfg(test)]
        crate::thread_counts::add(&counts::ENTITIES_JUDGED);
        store.has(entity) == *wanted
    })
}

/// Copies the values of `placed` into its row of `section` of `out`, through the reflection,
/// each type as its section judged it once (`entries`), a keyed value read from its store in
/// `keyed`; its markers take their starting value, made once for the section.
fn copy_values(
    cells: &WorldCells,
    keyed: &KeyedStores<'_>,
    placed: &Placed,
    (section, entries, markers): (SectionId, &[SectionType], &[Marker]),
    out: &mut CreationBatch,
) -> Result<(), EcsError> {
    let location = placed.location;
    for entry in entries {
        match entry.source {
            Source::Column => {
                let column = out.column(section, entry.there)?;
                let mut pushed = Ok(0);
                cells
                    .stores
                    .read(entry.key, location.archetype, location.row, &mut |value| {
                        pushed = column.push_reflected(value);
                    })?;
                pushed?;
            }
            // A marker: pushed below.
            Source::Marker => {}
            Source::Keyed(rank) => {
                let (_, store) = keyed.get(rank).ok_or(EcsError::NoComponent)?;
                let value = store.value(placed.entity).ok_or(EcsError::NoComponent)?;
                out.column(section, entry.there)?.push_reflected(value)?;
            }
        }
    }
    push_markers(markers, section, out)
}

/// Pushes the starting value of each of `markers` in its column of `section` of `out`.
fn push_markers(
    markers: &[Marker],
    section: SectionId,
    out: &mut CreationBatch,
) -> Result<(), EcsError> {
    for (value, there) in markers {
        out.column(section, *there)?.push_reflected(&**value)?;
    }
    Ok(())
}

/// The entities of a passage in `Move`, each moved into its row of its section of `out`:
/// never a copy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `003-architecture-crates-identites-et-stockage.md` precision 22 point 3), their references made local or dangling.
struct MoveAll<'a> {
    placed: &'a [Placed],
    types: &'a SectionTypes,
    /// The key in the world of arrival of each type of the extraction, by its key here: looked
    /// in only for a column asked out of the order of `calls`.
    arrival: &'a Arrivals,
    out: &'a mut CreationBatch,
    local: &'a dyn Fn(EntityHandle) -> Option<(SectionId, u32)>,
    dangling: &'a mut u32,
    /// Whether a reference was made local.
    localized: bool,
    /// The section of the entity leaving, and its rank.
    current: Option<(SectionId, usize)>,
    /// The types the entity leaving hands over, in the order the world asks for them.
    calls: &'a [Call],
    /// The next of `calls` the world asks for.
    cursor: usize,
}

impl<'a> TakeOutAll for MoveAll<'a> {
    fn count(&self) -> usize {
        self.placed.len()
    }

    fn entity(&self, at: usize) -> Option<EntityHandle> {
        self.placed.get(at).map(|placed| placed.entity)
    }

    fn target(&mut self, at: usize) -> Result<&mut dyn RowTarget, EcsError> {
        let rank = self.placed.get(at).ok_or(EcsError::NoSuchRow)?.section;
        let (section, _, markers) = self.types.of(rank)?;
        // A marker has no value in the world: its row takes its starting value.
        push_markers(markers, section, self.out)?;
        let types: &'a SectionTypes = self.types;
        self.calls = types.calls(rank)?;
        self.cursor = 0;
        self.current = Some((section, rank));
        Ok(self)
    }

    // Each type of the section was judged once for it: nothing of the world is read here.
    fn left(&mut self) -> Result<(), EcsError> {
        let (section, rank) = self.current.ok_or(EcsError::NoSuchRow)?;
        let (_, entries, _) = self.types.of(rank)?;
        let made = localize_row(section, entries, self.out, self.local, self.dangling)?;
        self.localized |= made;
        Ok(())
    }
}

impl MoveAll<'_> {
    /// The key in the world of arrival of `key`, a type of the entity leaving; `None` for a
    /// type the world of arrival lacks. The one under the cursor when the world asks in the
    /// order of the section, as it does; otherwise looked up in the table of the extraction,
    /// so that a value never goes to the column of another type.
    fn key_there(&mut self, key: ComponentKey) -> Option<ComponentKey> {
        if let Some(&(here, there)) = self.calls.get(self.cursor)
            && here == key
        {
            self.cursor += 1;
            return there;
        }
        #[cfg(test)]
        crate::thread_counts::add(&counts::ARRIVAL_LOOKS);
        self.arrival.get(&key).copied().flatten()
    }
}

impl RowTarget for MoveAll<'_> {
    fn column(&mut self, key: ComponentKey) -> Option<&mut dyn DetachedColumn> {
        let (section, _) = self.current?;
        // A type the section lacks has no column there: its value is dropped. Its column in
        // the batch is then found by halves among the sorted types of the section.
        let there = self.key_there(key)?;
        self.out.column(section, there).ok()
    }
}

/// Replaces the references of the last row of `section` of `out`: to an entity of the
/// selection, by the local reference of its row in the batch; to another entity, by
/// `EntityHandle::DANGLING`, counted. Only the types of `entries` judged to hold references
/// are looked at, through the table of the world of arrival, by their keys there
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 12). Whether one was made local. A value the walk
/// refuses (a reference deeper than a path can name, point 13) is the refusal of a value by
/// the batch: the extraction stops with it; in `Move`, `check_values` read it first, before
/// anything left.
fn localize_row(
    section: SectionId,
    entries: &[SectionType],
    out: &mut CreationBatch,
    local: &dyn Fn(EntityHandle) -> Option<(SectionId, u32)>,
    dangling: &mut u32,
) -> Result<bool, EcsError> {
    let mut localized = false;
    for entry in entries.iter().filter(|entry| entry.references) {
        let (column, references) = out.column_and_references(section, entry.there)?;
        let row = column.len().saturating_sub(1);
        let Some(value) = column.row_mut(row) else {
            continue;
        };
        references.map_references(entry.there, value, &mut |handle| {
            if handle == EntityHandle::DANGLING {
                return handle;
            }
            let local =
                local(handle).and_then(|(section, row)| local_handle(section.raw(), row).ok());
            match local {
                Some(local) => {
                    localized = true;
                    local
                }
                None => {
                    *dangling = dangling.saturating_add(1);
                    EntityHandle::DANGLING
                }
            }
        })?;
    }
    Ok(localized)
}

/// Reads, before the first entity of a passage in `Move` leaves, each value of `placed` that
/// may hold a reference, through `references`, the table of the world of arrival (the same
/// types, by their keys there): a value whose reference lies deeper than a path can name
/// refuses the passage before anything moves, the world intact, as in `Copy`
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 42 point (e)). One read more, of these values only.
fn check_values(
    cells: &WorldCells,
    keyed: &KeyedStores<'_>,
    (placed, types): (&[Placed], &SectionTypes),
    references: &ReferenceTable,
) -> Result<(), EcsError> {
    // No section with a type that may hold a reference: nothing to read.
    if !types.entries.iter().any(|entry| entry.references) {
        return Ok(());
    }
    for placed in placed {
        let (_, entries, _) = types.of(placed.section)?;
        for entry in entries.iter().filter(|entry| entry.references) {
            match entry.source {
                Source::Column => {
                    let mut checked = Ok(());
                    cells.stores.read(
                        entry.key,
                        placed.location.archetype,
                        placed.location.row,
                        &mut |value| checked = references.check_references(entry.there, value),
                    )?;
                    checked?;
                }
                Source::Marker => {}
                Source::Keyed(rank) => {
                    let (_, store) = keyed.get(rank).ok_or(EcsError::NoComponent)?;
                    if let Some(value) = store.value(placed.entity) {
                        references.check_references(entry.there, value)?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// What the tests of the extraction count, on the thread that extracts.
#[cfg(test)]
mod counts {
    use core::cell::Cell;

    thread_local! {
        /// The keyed types and links judged entity by entity, for a filter.
        pub(super) static ENTITIES_JUDGED: Cell<u64> = const { Cell::new(0) };
        /// The sections compared to find the section of an entity.
        pub(super) static SIGNATURES_COMPARED: Cell<u64> = const { Cell::new(0) };
        /// The keyed stores asked for the value of an entity, to find its section.
        pub(super) static KEYED_PROBES: Cell<u64> = const { Cell::new(0) };
        /// The entities placed whose archetype's first section was looked up in the table.
        pub(super) static FIRST_LOOKS: Cell<u64> = const { Cell::new(0) };
        /// The moved values whose key in the world of arrival was looked up in the table of
        /// the extraction: asked out of the order of their section.
        pub(super) static ARRIVAL_LOOKS: Cell<u64> = const { Cell::new(0) };
        /// The types of a section judged: where their values come from, whether they may hold
        /// references.
        pub(super) static TYPES_JUDGED: Cell<u64> = const { Cell::new(0) };
        /// The starting values of markers made.
        pub(super) static DEFAULTS_MADE: Cell<u64> = const { Cell::new(0) };
        /// The stores of links read entity by entity, for the links of the selection.
        pub(super) static LINK_STORES_READ: Cell<u64> = const { Cell::new(0) };
        /// The stores of links asked entity by entity, to close the selection.
        pub(super) static CLOSING_LINKS_ASKED: Cell<u64> = const { Cell::new(0) };
    }
}

/// What an extraction costs, counted: what it looks at and the room it takes grow with what it
/// takes, never with the entities, the archetypes or the other types of the world, the world of
/// arrival or the rows of a marker. Beside that, each keyed type and each type of link of the
/// world is borrowed once per extraction, to read whether its store holds something (a type of
/// link followed, or in `Move` one that destroys its source, once more, to close the
/// selection); only those whose store does are asked about each entity taken: to close the
/// selection, to place it and read its links, and in `Move` once more as it leaves.
#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use t3dd_reflect::Reflect;

    use super::counts;
    use crate::deferred::batch::SectionId;
    use crate::entity::observer::{AppliedFrom, StructureObserver, StructureRecord};
    use crate::entity::world::destroy_counts;
    use crate::registry::error::BorrowNow;
    use crate::test_support::{types_of, world_of_sets};
    use crate::{
        Component, ComponentDecl, ComponentSet, CreationBatch, EcsError, EntityHandle, ExtractMode,
        ExtractReport, ExtractSelection, FrozenTypes, OnTargetDestroyed, QueryFilter,
        ReflectedValues, RelationDecl, RelationTargets, Storage, World,
    };

    /// A place.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.spot")]
    struct Spot(f32);

    /// A weight.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.weight")]
    struct Weight(u32);

    /// A size.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.size")]
    struct Size(u8);

    /// A speed.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.speed")]
    struct Speed(f32);

    /// A tint.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.tint")]
    struct Tint(u16);

    /// A marker, without a column.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.flag")]
    struct Flag;

    /// A note, kept by key.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.note")]
    struct Note(u32);

    /// A mark, kept by key.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "pass.mark")]
    struct Mark(u32);

    /// A type of another module: what makes the world of arrival larger.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "far.one")]
    struct FarOne(u32);

    /// Another type of the module `far`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "far.two")]
    struct FarTwo(u32);

    impl Component for Spot {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spot>();
    }

    impl Component for Weight {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Weight>();
    }

    impl Component for Size {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Size>();
    }

    impl Component for Speed {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Speed>();
    }

    impl Component for Tint {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tint>();
    }

    impl Component for Flag {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Flag>();
    }

    impl Component for Note {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Note>().with_storage(Storage::Keyed);
    }

    impl Component for Mark {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Mark>().with_storage(Storage::Keyed);
    }

    impl Component for FarOne {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<FarOne>();
    }

    impl Component for FarTwo {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<FarTwo>();
    }

    static PASS_TYPES: ComponentSet = ComponentSet {
        module: "pass",
        components: &[
            Spot::DECL,
            Weight::DECL,
            Size::DECL,
            Speed::DECL,
            Tint::DECL,
            Flag::DECL,
            Note::DECL,
            Mark::DECL,
        ],
    };

    static FAR_TYPES: ComponentSet = ComponentSet {
        module: "far",
        components: &[FarOne::DECL, FarTwo::DECL],
    };

    /// A keyed type of the module `idle`, whose store stays empty unless a test fills it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "idle.memo")]
    struct Memo(u32);

    /// Another keyed type of the module `idle`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "idle.label")]
    struct Label(u32);

    /// A type of link of the module `idle`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "idle.tie")]
    struct Tie;

    impl Component for Memo {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Memo>().with_storage(Storage::Keyed);
    }

    impl Component for Label {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Label>().with_storage(Storage::Keyed);
    }

    impl Component for Tie {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tie>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::Remove),
        );
    }

    static IDLE_TYPES: ComponentSet = ComponentSet {
        module: "idle",
        components: &[Memo::DECL, Label::DECL, Tie::DECL],
    };

    /// A world of the module `pass`, on a machine of a cache of 128 KiB.
    fn world() -> Result<World, EcsError> {
        world_of_sets(&[&PASS_TYPES])
    }

    /// An entity of the types whose bits `shape` sets, in the order spot, weight, size, speed,
    /// tint, flag.
    fn make(world: &mut World, shape: u32, at: u32) -> Result<EntityHandle, EcsError> {
        let (spot, weight, size, speed, tint) =
            (Spot(1.5), Weight(at), Size(3), Speed(2.5), Tint(7));
        let all: [(&'static ComponentDecl, &dyn Reflect); 6] = [
            (Spot::DECL, &spot),
            (Weight::DECL, &weight),
            (Size::DECL, &size),
            (Speed::DECL, &speed),
            (Tint::DECL, &tint),
            (Flag::DECL, &Flag),
        ];
        let chosen: Vec<(&'static ComponentDecl, &dyn Reflect)> = all
            .iter()
            .zip(0_u32..)
            .filter(|(_, bit)| shape & (1 << bit) != 0)
            .map(|(pair, _)| *pair)
            .collect();
        world.create_now(&mut ReflectedValues(&chosen))
    }

    /// `count` entities of the types `shape` gives for each rank.
    fn made(
        world: &mut World,
        count: u32,
        shape: impl Fn(u32) -> u32,
    ) -> Result<Vec<EntityHandle>, EcsError> {
        (0..count).map(|at| make(world, shape(at), at)).collect()
    }

    /// Extracts `entities` from `world` into a new batch of `arrival`.
    fn extract(
        world: &mut World,
        entities: &[EntityHandle],
        mode: ExtractMode,
        arrival: &FrozenTypes,
    ) -> Result<CreationBatch, EcsError> {
        let mut batch = CreationBatch::new(arrival);
        world.extract(&ExtractSelection::entities(entities, &[]), mode, &mut batch)?;
        Ok(batch)
    }

    /// The section of rank `rank` of a batch of `arrival`: the sections of a batch are
    /// numbered from zero in the order they are made.
    fn section(arrival: &FrozenTypes, rank: u32) -> Result<SectionId, EcsError> {
        let mut numbering = CreationBatch::new(arrival);
        let mut made = numbering.section(&[])?;
        for _ in 0..rank {
            made = numbering.section(&[])?;
        }
        Ok(made)
    }

    /// The bytes an extraction in `Copy` of `entities` asks of the heap, into a batch made
    /// beforehand for `arrival`; after one extraction to warm up.
    fn bytes_of(
        world: &mut World,
        entities: &[EntityHandle],
        arrival: &FrozenTypes,
    ) -> Result<u64, EcsError> {
        extract(world, entities, ExtractMode::Copy, arrival)?;
        let mut batch = CreationBatch::new(arrival);
        let selection = ExtractSelection::entities(entities, &[]);
        let mut outcome = Ok(());
        let counted = allocation_counter::measure(|| {
            outcome = world
                .extract(&selection, ExtractMode::Copy, &mut batch)
                .map(drop);
        });
        outcome?;
        Ok(counted.bytes_total)
    }

    /// The types of the world of arrival are read where they are, never copied: an extraction
    /// asks the same bytes of the heap whatever their count.
    #[test]
    fn the_types_of_arrival_are_not_copied() -> Result<(), EcsError> {
        let mut world = world()?;
        let entities = made(&mut world, 8, |_| 0b11)?;
        let small = types_of(&[&PASS_TYPES])?;
        let large = types_of(&[&PASS_TYPES, &FAR_TYPES])?;
        let with_small = bytes_of(&mut world, &entities, &small)?;
        let with_large = bytes_of(&mut world, &entities, &large)?;
        assert_eq!(with_small, with_large);
        Ok(())
    }

    /// A list takes room for what it takes, never for the world: three entities out of a large
    /// world ask the same bytes as out of a small one.
    #[test]
    fn a_list_takes_room_for_the_list_not_the_world() -> Result<(), EcsError> {
        let arrival = types_of(&[&PASS_TYPES])?;
        let mut bytes = Vec::new();
        for size in [64, 40_000] {
            let mut world = world()?;
            let entities = made(&mut world, size, |_| 0b1)?;
            let three = entities.get(..3).ok_or(EcsError::NoSuchRow)?;
            bytes.push(bytes_of(&mut world, three, &arrival)?);
        }
        assert_eq!(bytes.first(), bytes.last());
        Ok(())
    }

    /// Nor for the archetypes or the types of the world: three entities out of a world of one
    /// archetype and the types of one module ask the same bytes as out of a world of 63
    /// archetypes and the types of two modules.
    #[test]
    fn a_list_takes_room_for_the_list_not_the_archetypes_nor_the_types() -> Result<(), EcsError> {
        let arrival = types_of(&[&PASS_TYPES])?;
        let mut small = world()?;
        let three = made(&mut small, 3, |_| 0b1)?;
        let with_small = bytes_of(&mut small, &three, &arrival)?;
        let mut large = world_of_sets(&[&PASS_TYPES, &FAR_TYPES])?;
        let three = made(&mut large, 3, |_| 0b1)?;
        made(&mut large, 63, |at| at + 1)?;
        let with_large = bytes_of(&mut large, &three, &arrival)?;
        assert_eq!(with_small, with_large);
        Ok(())
    }

    static DENSE_ONLY: QueryFilter = QueryFilter::new(&[Spot::DECL], &[Weight::DECL]);
    static WITH_NOTE: QueryFilter = QueryFilter::new(&[Spot::DECL, Note::DECL], &[]);

    /// A filter judges the types of an archetype once; only its keyed types are judged entity
    /// by entity, in the archetypes that match. The entities come in the order of their
    /// indices, whatever the order of the archetypes.
    #[test]
    fn a_filter_judges_archetypes_and_keeps_the_order_of_the_indices() -> Result<(), EcsError> {
        let mut world = world()?;
        let shapes = [0b01, 0b11, 0b10];
        let entities = made(&mut world, 90, |at| {
            shapes
                .get(usize::try_from(at % 3).unwrap_or(0))
                .copied()
                .unwrap_or(1)
        })?;
        for &entity in entities.iter().step_by(4) {
            world.insert_now(entity, Note(1))?;
        }
        crate::thread_counts::take(&counts::ENTITIES_JUDGED);
        let (chosen, _) = world.cells.selection(
            &ExtractSelection::filter(&DENSE_ONLY, &[]),
            ExtractMode::Copy,
        )?;
        let expected: Vec<EntityHandle> = entities.iter().copied().step_by(3).collect();
        assert_eq!(chosen, expected);
        assert_eq!(
            crate::thread_counts::take(&counts::ENTITIES_JUDGED),
            0,
            "types of archetypes only"
        );
        let (chosen, _) = world.cells.selection(
            &ExtractSelection::filter(&WITH_NOTE, &[]),
            ExtractMode::Copy,
        )?;
        let expected: Vec<EntityHandle> = entities
            .iter()
            .zip(0..)
            .filter(|(_, at)| at % 3 != 2 && at % 4 == 0)
            .map(|(&entity, _)| entity)
            .collect();
        assert_eq!(chosen, expected);
        // The 60 entities of the two archetypes with a spot, one keyed type each.
        assert_eq!(crate::thread_counts::take(&counts::ENTITIES_JUDGED), 60);
        Ok(())
    }

    /// The section of an entity is found by its archetype, in one comparison, however many
    /// sections the extraction has.
    #[test]
    fn a_section_is_found_in_one_comparison() -> Result<(), EcsError> {
        let mut world = world()?;
        let entities = made(&mut world, 310, |at| at % 31 + 1)?;
        let arrival = types_of(&[&PASS_TYPES])?;
        crate::thread_counts::take(&counts::SIGNATURES_COMPARED);
        let batch = extract(&mut world, &entities, ExtractMode::Copy, &arrival)?;
        assert_eq!(batch.section_count(), 31);
        // Each entity after the first of its section: one comparison.
        assert_eq!(
            crate::thread_counts::take(&counts::SIGNATURES_COMPARED),
            310 - 31
        );
        Ok(())
    }

    /// A keyed store that holds nothing is never asked about an entity.
    #[test]
    fn empty_keyed_stores_are_not_asked() -> Result<(), EcsError> {
        let mut world = world()?;
        let entities = made(&mut world, 50, |_| 0b1)?;
        let arrival = types_of(&[&PASS_TYPES])?;
        crate::thread_counts::take(&counts::KEYED_PROBES);
        extract(&mut world, &entities, ExtractMode::Copy, &arrival)?;
        assert_eq!(crate::thread_counts::take(&counts::KEYED_PROBES), 0);
        if let Some(&first) = entities.first() {
            world.insert_now(first, Note(2))?;
        }
        extract(&mut world, &entities, ExtractMode::Copy, &arrival)?;
        // One store holds a value: asked once per entity; the other, empty, never.
        assert_eq!(crate::thread_counts::take(&counts::KEYED_PROBES), 50);
        Ok(())
    }

    /// The first section of an archetype is looked up in the table only when the archetype
    /// changes from one entity to the next.
    #[test]
    fn the_first_section_is_looked_up_when_the_archetype_changes() -> Result<(), EcsError> {
        let mut world = world()?;
        // Ten of one archetype, ten of another, ten of the first again.
        let entities = made(&mut world, 30, |at| if at / 10 == 1 { 0b11 } else { 0b1 })?;
        let arrival = types_of(&[&PASS_TYPES])?;
        crate::thread_counts::take(&counts::FIRST_LOOKS);
        let batch = extract(&mut world, &entities, ExtractMode::Copy, &arrival)?;
        assert_eq!(batch.section_count(), 2);
        assert_eq!(crate::thread_counts::take(&counts::FIRST_LOOKS), 3);
        Ok(())
    }

    /// A value moved finds its key in the world of arrival under a cursor, in the order the
    /// world asks for the columns (its keyed types, then the columns of its archetype): never
    /// in a table; and goes to the column of its type.
    #[test]
    fn a_moved_value_finds_its_key_of_arrival_by_the_cursor() -> Result<(), EcsError> {
        // The types of `far` come first here: the keys here differ from those of arrival.
        let arrival = types_of(&[&PASS_TYPES])?;
        let mut world = world_of_sets(&[&FAR_TYPES, &PASS_TYPES])?;
        for (key_here, key_there) in [
            (
                world.cells.types.key_of_decl(Weight::DECL),
                arrival.key_of::<Weight>(),
            ),
            (
                world.cells.types.key_of_decl(Note::DECL),
                arrival.key_of::<Note>(),
            ),
            (
                world.cells.types.key_of_decl(Mark::DECL),
                arrival.key_of::<Mark>(),
            ),
        ] {
            assert!(key_here.is_some() && key_there.is_some());
            assert_ne!(key_here, key_there);
        }
        let entities = made(&mut world, 20, |_| 0b11_1111)?;
        for (&entity, at) in entities.iter().zip(0_u32..) {
            world.insert_now(entity, Note(at))?;
            if at % 2 == 0 {
                world.insert_now(entity, Mark(at + 100))?;
            }
        }
        crate::thread_counts::take(&counts::ARRIVAL_LOOKS);
        let mut batch = extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        assert_eq!(crate::thread_counts::take(&counts::ARRIVAL_LOOKS), 0);
        // The section of the even ranks (with a mark), then the one of the odd ranks.
        let weight = arrival.key_of::<Weight>().ok_or(EcsError::UnknownType)?;
        let note = arrival.key_of::<Note>().ok_or(EcsError::UnknownType)?;
        let mark = arrival.key_of::<Mark>().ok_or(EcsError::UnknownType)?;
        for (rank, first) in [(0, 0_u32), (1, 1)] {
            let section = section(&arrival, rank)?;
            let expected: Vec<u32> = (first..20).step_by(2).collect();
            let weights: Vec<u32> = values_of::<Weight>(&mut batch, section, weight)?
                .iter()
                .map(|weight| weight.0)
                .collect();
            assert_eq!(weights, expected);
            let notes: Vec<u32> = values_of::<Note>(&mut batch, section, note)?
                .iter()
                .map(|note| note.0)
                .collect();
            assert_eq!(notes, expected);
        }
        let marks: Vec<u32> = values_of::<Mark>(&mut batch, section(&arrival, 0)?, mark)?
            .iter()
            .map(|mark| mark.0)
            .collect();
        let expected: Vec<u32> = (100..120).step_by(2).collect();
        assert_eq!(marks, expected);
        Ok(())
    }

    /// The values of the column of `key` of `section` of `batch`, of the type `T`.
    fn values_of<T: Reflect + Copy>(
        batch: &mut CreationBatch,
        section: SectionId,
        key: crate::ComponentKey,
    ) -> Result<Vec<T>, EcsError> {
        let column = batch.column(section, key)?;
        Ok((0..column.len())
            .filter_map(|row| column.row(row))
            .filter_map(|value| t3dd_reflect::value_as::<T>(value).copied())
            .collect())
    }

    /// A column asked out of the order of the section finds the key of arrival of its type in
    /// the table of the extraction: the value goes to the column of its type, never to the one
    /// under the cursor.
    #[test]
    fn a_column_asked_out_of_order_is_the_column_of_its_type() -> Result<(), EcsError> {
        // The keys here differ from those of arrival: the types of `far` come first here.
        let here = types_of(&[&FAR_TYPES, &PASS_TYPES])?;
        let arrival = types_of(&[&PASS_TYPES])?;
        let spot = (
            here.key_of::<Spot>().ok_or(EcsError::UnknownType)?,
            arrival.key_of::<Spot>().ok_or(EcsError::UnknownType)?,
        );
        let weight = (
            here.key_of::<Weight>().ok_or(EcsError::UnknownType)?,
            arrival.key_of::<Weight>().ok_or(EcsError::UnknownType)?,
        );
        assert_ne!(spot.0, spot.1);
        assert_ne!(weight.0, weight.1);
        let mut out = CreationBatch::new(&arrival);
        let made = out.section(&[spot.1, weight.1])?;
        let types = super::SectionTypes {
            ids: vec![made],
            entries_of: core::iter::once(0..0).collect(),
            entries: Vec::new(),
            markers_of: core::iter::once(0..0).collect(),
            markers: Vec::new(),
            calls_of: core::iter::once(0..2).collect(),
            calls: vec![(spot.0, Some(spot.1)), (weight.0, Some(weight.1))],
        };
        let mut arrivals = super::Arrivals::default();
        arrivals.insert(spot.0, Some(spot.1));
        arrivals.insert(weight.0, Some(weight.1));
        let local = |_: EntityHandle| None;
        let mut dangling = 0;
        let mut all = super::MoveAll {
            placed: &[],
            types: &types,
            arrival: &arrivals,
            out: &mut out,
            local: &local,
            dangling: &mut dangling,
            localized: false,
            current: Some((made, 0)),
            calls: types.calls(0)?,
            cursor: 0,
        };
        crate::thread_counts::take(&counts::ARRIVAL_LOOKS);
        // The weight first, while the spot is under the cursor; then the spot.
        let column = super::RowTarget::column(&mut all, weight.0).ok_or(EcsError::NoComponent)?;
        column.push_reflected(&Weight(9))?;
        let column = super::RowTarget::column(&mut all, spot.0).ok_or(EcsError::NoComponent)?;
        column.push_reflected(&Spot(4.5))?;
        assert_eq!(crate::thread_counts::take(&counts::ARRIVAL_LOOKS), 1);
        assert_eq!(
            values_of::<Weight>(&mut out, made, weight.1)?,
            vec![Weight(9)]
        );
        assert_eq!(values_of::<Spot>(&mut out, made, spot.1)?, vec![Spot(4.5)]);
        Ok(())
    }

    /// Each type of a section is judged once for the section (where its values come from,
    /// whether they may hold references), not once per row, in both modes.
    #[test]
    fn a_type_is_judged_once_per_section() -> Result<(), EcsError> {
        let arrival = types_of(&[&PASS_TYPES])?;
        for mode in [ExtractMode::Copy, ExtractMode::Move] {
            let mut world = world()?;
            let entities = made(&mut world, 20, |_| 0b11_1111)?;
            for &entity in &entities {
                world.insert_now(entity, Note(4))?;
            }
            crate::thread_counts::take(&counts::TYPES_JUDGED);
            let mut batch = extract(&mut world, &entities, mode, &arrival)?;
            // One section of six types of the archetype and one keyed type.
            assert_eq!(
                crate::thread_counts::take(&counts::TYPES_JUDGED),
                7,
                "{mode:?}"
            );
            let note = arrival.key_of::<Note>().ok_or(EcsError::UnknownType)?;
            let column = batch.column(section(&arrival, 0)?, note)?;
            let notes = (0..column.len())
                .filter_map(|row| column.row(row))
                .filter(|value| t3dd_reflect::value_as::<Note>(*value) == Some(&Note(4)))
                .count();
            assert_eq!(notes, 20, "{mode:?}");
        }
        Ok(())
    }

    /// The starting value of a marker is made once per section, not once per row, in both
    /// modes.
    #[test]
    fn a_marker_value_is_made_once_per_section() -> Result<(), EcsError> {
        let arrival = types_of(&[&PASS_TYPES])?;
        for mode in [ExtractMode::Copy, ExtractMode::Move] {
            let mut world = world()?;
            let entities = made(&mut world, 40, |_| 0b10_0001)?;
            crate::thread_counts::take(&counts::DEFAULTS_MADE);
            let batch = extract(&mut world, &entities, mode, &arrival)?;
            assert_eq!(
                crate::thread_counts::take(&counts::DEFAULTS_MADE),
                1,
                "{mode:?}"
            );
            let flag = arrival.key_of::<Flag>().ok_or(EcsError::UnknownType)?;
            let mut batch = batch;
            assert_eq!(
                batch.column(section(&arrival, 0)?, flag)?.len(),
                40,
                "{mode:?}"
            );
        }
        Ok(())
    }

    /// A passage in `Move` whose second archetype has a store of columns borrowed elsewhere is
    /// refused (`Busy`) before anything moves: every entity stays in the world, and the
    /// passage goes through once the store is given back.
    #[test]
    fn a_store_borrowed_elsewhere_refuses_the_passage_before_anything_moves() -> Result<(), EcsError>
    {
        let mut world = world()?;
        let entities = made(&mut world, 10, |at| if at % 2 == 0 { 0b1 } else { 0b11 })?;
        let arrival = types_of(&[&PASS_TYPES])?;
        let weight = world
            .cells
            .types
            .key_of_decl(Weight::DECL)
            .ok_or(EcsError::UnknownType)?;
        let cells = std::sync::Arc::clone(&world.cells);
        let borrowed = cells.stores.borrow_store(weight)?;
        let refused = extract(&mut world, &entities, ExtractMode::Move, &arrival);
        assert_eq!(refused.err(), Some(EcsError::Busy));
        for &entity in &entities {
            assert!(world.cells.entities()?.locate(entity).is_ok());
        }
        drop(borrowed);
        let batch = extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        assert_eq!(batch.section_count(), 2);
        for &entity in &entities {
            assert!(world.cells.entities()?.locate(entity).is_err());
        }
        Ok(())
    }

    /// A passage in `Move` holds the columns of each archetype once, however its entities
    /// alternate between archetypes; the rows of the batch keep the order of the selection.
    #[test]
    fn a_passage_holds_each_archetype_once() -> Result<(), EcsError> {
        let mut world = world()?;
        let entities = made(&mut world, 20, |at| if at % 2 == 0 { 0b1 } else { 0b11 })?;
        let arrival = types_of(&[&PASS_TYPES])?;
        let before = world.cells.stores.column_holds.load(Ordering::Relaxed);
        let mut batch = extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        let holds = world.cells.stores.column_holds.load(Ordering::Relaxed) - before;
        assert_eq!(holds, 2);
        // The weights of the second section, in the order of the selection.
        let weight = arrival.key_of::<Weight>().ok_or(EcsError::UnknownType)?;
        let column = batch.column(section(&arrival, 1)?, weight)?;
        let weights: Vec<u32> = (0..column.len())
            .filter_map(|row| column.row(row))
            .filter_map(|value| t3dd_reflect::value_as::<Weight>(value).map(|weight| weight.0))
            .collect();
        let odd: Vec<u32> = (1..20).step_by(2).collect();
        assert_eq!(weights, odd);
        Ok(())
    }

    /// An empty keyed store or store of links is never asked about an entity, neither to read
    /// its links nor as it leaves in `Move`: the stores asked follow the stores that hold
    /// something, never the keyed types and types of link of the world.
    #[test]
    fn empty_stores_are_not_asked_as_entities_leave() -> Result<(), EcsError> {
        let arrival = types_of(&[&PASS_TYPES, &IDLE_TYPES])?;
        let mut asked = Vec::new();
        for sets in [&[&PASS_TYPES][..], &[&PASS_TYPES, &IDLE_TYPES][..]] {
            let mut world = world_of_sets(sets)?;
            let entities = made(&mut world, 20, |_| 0b1)?;
            for &entity in &entities {
                world.insert_now(entity, Note(1))?;
            }
            crate::thread_counts::take(&counts::LINK_STORES_READ);
            crate::thread_counts::take(&destroy_counts::STORES_ASKED);
            extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
            asked.push((
                crate::thread_counts::take(&counts::LINK_STORES_READ),
                crate::thread_counts::take(&destroy_counts::STORES_ASKED),
            ));
        }
        // The one store that holds something, the notes, asked once per entity as it leaves;
        // the empty stores of the module `idle` never.
        assert_eq!(asked, vec![(0, 20), (0, 20)]);
        // A link fills its store: it is read once for the links, and asked twice about each
        // entity as it leaves (as a source, as a target).
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES])?;
        let entities = made(&mut world, 20, |_| 0b1)?;
        for &entity in &entities {
            world.insert_now(entity, Note(1))?;
        }
        let tie = world
            .cells
            .types
            .key_of_decl(Tie::DECL)
            .ok_or(EcsError::UnknownType)?;
        if let (Some(&source), Some(&target)) = (entities.first(), entities.last()) {
            world.relate_now(tie, source, target, &Tie)?;
        }
        crate::thread_counts::take(&counts::LINK_STORES_READ);
        crate::thread_counts::take(&destroy_counts::STORES_ASKED);
        extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        assert_eq!(crate::thread_counts::take(&counts::LINK_STORES_READ), 1);
        assert_eq!(
            crate::thread_counts::take(&destroy_counts::STORES_ASKED),
            20 + 2 * 20
        );
        // The link left with its entities.
        assert_eq!(world.cells.pairs(tie)?.shared()?.len(), 0);
        Ok(())
    }

    /// A passage in `Move` fills the lists of the stores asked as entities leave in the room
    /// of the world's, and gives them back, as it goes through or refuses: a destruction after
    /// it finds its room made.
    #[test]
    fn a_passage_gives_back_the_lists_of_the_world() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES])?;
        let room = |world: &World| (world.live_relations.capacity(), world.live_keyed.capacity());
        let made_room = room(&world);
        assert!(made_room.0 > 0 && made_room.1 > 0);
        let tie = world
            .cells
            .types
            .key_of_decl(Tie::DECL)
            .ok_or(EcsError::UnknownType)?;
        let arrival = types_of(&[&PASS_TYPES])?;
        // Refused once the lists are filled: a store of columns borrowed elsewhere.
        let entities = made(&mut world, 8, |_| 0b11)?;
        for &entity in &entities {
            world.insert_now(entity, Note(1))?;
        }
        if let (Some(&source), Some(&target)) = (entities.first(), entities.last()) {
            world.relate_now(tie, source, target, &Tie)?;
        }
        let weight = world
            .cells
            .types
            .key_of_decl(Weight::DECL)
            .ok_or(EcsError::UnknownType)?;
        let note = world
            .cells
            .types
            .key_of_decl(Note::DECL)
            .ok_or(EcsError::UnknownType)?;
        // What the lists hold: the one type of link and the one keyed type whose store holds
        // something; the empty stores of the module `idle` never.
        let listed = |world: &World| (world.live_relations.clone(), world.live_keyed.clone());
        let filled = (vec![tie], vec![note]);
        let cells = std::sync::Arc::clone(&world.cells);
        let borrowed = cells.stores.borrow_store(weight)?;
        let refused = extract(&mut world, &entities, ExtractMode::Move, &arrival);
        assert_eq!(refused.err(), Some(EcsError::Busy));
        assert_eq!(room(&world), made_room);
        assert_eq!(listed(&world), filled);
        drop(borrowed);
        drop(cells);
        extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        assert_eq!(room(&world), made_room);
        assert_eq!(listed(&world), filled);
        // The link left with its entities.
        assert_eq!(world.cells.pairs(tie)?.shared()?.len(), 0);
        Ok(())
    }

    /// An observer that gives the world new types at the first notice it receives.
    struct Rekeys {
        next: Option<FrozenTypes>,
        done: std::sync::Arc<core::sync::atomic::AtomicBool>,
    }

    impl StructureObserver for Rekeys {
        fn applied(&mut self, world: &mut World, _: &[StructureRecord], _: &AppliedFrom) {
            if let Some(types) = self.next.take() {
                self.done
                    .store(world.rekey(&types).is_ok(), Ordering::Release);
            }
        }
    }

    /// An observer that keeps the key of a type, and says whether the records it reads are at
    /// the key it holds.
    struct KeepsAKey {
        key: crate::ComponentKey,
        right: std::sync::Arc<core::sync::atomic::AtomicU32>,
    }

    impl StructureObserver for KeepsAKey {
        fn applied(&mut self, world: &mut World, records: &[StructureRecord], _: &AppliedFrom) {
            let known = world.cells.types.key_of_decl(Spot::DECL) == Some(self.key);
            if known && records.iter().any(|record| record.key() == Some(self.key)) {
                self.right.fetch_add(1, Ordering::AcqRel);
            }
        }

        fn rekeyed(&mut self, map: &crate::KeyMap) {
            self.key = map.component(self.key).unwrap_or(self.key);
        }
    }

    /// New types given by an observer in the middle of a notice reach those called before it
    /// and those called after it, whose records are at the new keys.
    #[test]
    fn new_keys_given_in_a_notice_reach_every_observer() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES])?;
        let spot = world
            .types()
            .key_of_decl(Spot::DECL)
            .ok_or(EcsError::NoComponent)?;
        let entity = world.create_now(&mut crate::test_support::Nothing)?;
        let larger = types_of(&[&EARLY_TYPES, &PASS_TYPES, &IDLE_TYPES])?;
        let moved = larger
            .key_of_decl(Spot::DECL)
            .ok_or(EcsError::NoComponent)?;
        assert_ne!(spot, moved, "the key of the type must change");
        let right = || std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
        let (before, after, done) = (right(), right(), std::sync::Arc::default());
        let keeps = |right: &std::sync::Arc<_>| {
            Box::new(KeepsAKey {
                key: spot,
                right: std::sync::Arc::clone(right),
            })
        };
        world.add_structure_observer(keeps(&before));
        world.add_structure_observer(Box::new(Rekeys {
            next: Some(larger),
            done: std::sync::Arc::clone(&done),
        }));
        world.add_structure_observer(keeps(&after));
        world.insert_now(entity, Spot::default())?;
        assert!(done.load(Ordering::Acquire), "the new types were taken");
        world.remove_now(entity, moved)?;
        assert_eq!(before.load(Ordering::Acquire), 2);
        assert_eq!(after.load(Ordering::Acquire), 2);
        Ok(())
    }

    /// An observer that panics each time it is given new keys.
    struct PanicsOnKeys;

    impl StructureObserver for PanicsOnKeys {
        fn applied(&mut self, _: &mut World, _: &[StructureRecord], _: &AppliedFrom) {}

        fn rekeyed(&mut self, _: &crate::KeyMap) {
            panic!("an observer of the test panics at its new keys");
        }
    }

    /// The first observer panics when it is given new keys, in a notice and out of one: those
    /// after it are given them all the same, and the panic reaches the caller.
    #[test]
    fn an_observer_that_panics_at_its_new_keys_leaves_none_at_the_old() -> Result<(), EcsError> {
        use std::panic::{AssertUnwindSafe, catch_unwind};
        let small = [&PASS_TYPES, &IDLE_TYPES];
        let mut world = world_of_sets(&small)?;
        let key = |types: &FrozenTypes| types.key_of_decl(Spot::DECL).ok_or(EcsError::NoComponent);
        let spot = key(world.types())?;
        let entity = world.create_now(&mut crate::test_support::Nothing)?;
        let larger = types_of(&[&EARLY_TYPES, &PASS_TYPES, &IDLE_TYPES])?;
        let moved = key(&larger)?;
        assert_ne!(spot, moved, "the key of the type must change");
        let (right, done) = (
            std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0)),
            std::sync::Arc::default(),
        );
        world.add_structure_observer(Box::new(PanicsOnKeys));
        world.add_structure_observer(Box::new(KeepsAKey {
            key: spot,
            right: std::sync::Arc::clone(&right),
        }));
        world.add_structure_observer(Box::new(Rekeys {
            next: Some(larger),
            done,
        }));
        let caught = catch_unwind(AssertUnwindSafe(|| {
            world.insert_now(entity, Spot::default())
        }));
        assert!(caught.is_err(), "the panic reaches the caller");
        world.remove_now(entity, moved)?;
        assert_eq!(right.load(Ordering::Acquire), 2);
        // Out of a notice.
        let before = types_of(&small)?;
        let caught = catch_unwind(AssertUnwindSafe(|| world.rekey(&before)));
        assert!(caught.is_err(), "the panic reaches the caller");
        world.insert_now(entity, Spot::default())?;
        assert_eq!(right.load(Ordering::Acquire), 3);
        Ok(())
    }

    /// A type of a module declared before the others, so that its arrival moves their keys.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "aaa.early")]
    struct Early(u32);

    impl Component for Early {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Early>();
    }

    static EARLY_TYPES: ComponentSet = ComponentSet {
        module: "aaa",
        components: &[Early::DECL],
    };

    /// The lists of the world are back in it before the observers hear of a passage: one that
    /// gives the world new types leaves it the lists made for them, never the older ones.
    #[test]
    fn an_observer_that_rekeys_keeps_the_lists_made_for_the_new_types() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES])?;
        let entities = made(&mut world, 4, |_| 0b1)?;
        let larger = types_of(&[&PASS_TYPES, &IDLE_TYPES, &CLING_TYPES, &KEEP_TYPES])?;
        let done = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
        world.add_structure_observer(Box::new(Rekeys {
            next: Some(larger),
            done: std::sync::Arc::clone(&done),
        }));
        let arrival = types_of(&[&PASS_TYPES])?;
        extract(&mut world, &entities, ExtractMode::Move, &arrival)?;
        assert!(done.load(Ordering::Acquire));
        assert!(world.cells.types.key_of_decl(Grip::DECL).is_some());
        assert!(world.cells.types.key_of_decl(Keep::DECL).is_some());
        assert!(world.live_relations.capacity() >= world.cells.relations_by_name.len());
        assert!(world.live_keyed.capacity() >= world.cells.keyed_keys.len());
        Ok(())
    }

    /// A keyed type the world receives only from an observer that gives it new types.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "keep.kept")]
    struct Keep(u32);

    impl Component for Keep {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Keep>().with_storage(Storage::Keyed);
    }

    static KEEP_TYPES: ComponentSet = ComponentSet {
        module: "keep",
        components: &[Keep::DECL],
    };

    /// A link that destroys its source with its target: it closes a selection in `Move`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
    #[reflect(name = "cling.grip")]
    struct Grip;

    impl Component for Grip {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Grip>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::DestroySource),
        );
    }

    static CLING_TYPES: ComponentSet = ComponentSet {
        module: "cling",
        components: &[Grip::DECL],
    };

    /// The selection is closed by asking about each entity only the stores of links that hold
    /// something: an empty type followed, or an empty type that destroys its source in `Move`,
    /// is never asked about an entity.
    #[test]
    fn empty_stores_of_links_never_close_a_selection() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES, &CLING_TYPES])?;
        let entities = made(&mut world, 10, |_| 0b1)?;
        let tie = world
            .cells
            .types
            .key_of_decl(Tie::DECL)
            .ok_or(EcsError::UnknownType)?;
        let grip = world
            .cells
            .types
            .key_of_decl(Grip::DECL)
            .ok_or(EcsError::UnknownType)?;
        let follow = [tie];
        let selection = ExtractSelection::entities(&entities, &follow);
        crate::thread_counts::take(&counts::CLOSING_LINKS_ASKED);
        let (chosen, closed) = world.cells.selection(&selection, ExtractMode::Move)?;
        assert_eq!((chosen.len(), closed), (10, 0));
        assert_eq!(crate::thread_counts::take(&counts::CLOSING_LINKS_ASKED), 0);
        // A grip from outside fills its store: it is asked about each entity chosen, the one
        // it brings in included; the ties, still empty, never.
        let holder = make(&mut world, 0b1, 99)?;
        if let Some(&first) = entities.first() {
            world.relate_now(grip, holder, first, &Grip)?;
        }
        let (chosen, closed) = world.cells.selection(&selection, ExtractMode::Move)?;
        assert_eq!((chosen.len(), closed), (11, 1));
        assert_eq!(crate::thread_counts::take(&counts::CLOSING_LINKS_ASKED), 11);
        Ok(())
    }

    /// An empty selection is closed by nothing: a store of links held elsewhere is never
    /// borrowed, and the answer is empty; a key followed that is not a link is refused all the
    /// same, as it is for a selection that holds entities.
    #[test]
    fn an_empty_selection_borrows_no_store_of_links() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&PASS_TYPES, &IDLE_TYPES, &CLING_TYPES])?;
        let weight = world
            .cells
            .types
            .key_of_decl(Weight::DECL)
            .ok_or(EcsError::UnknownType)?;
        let tie = world
            .cells
            .types
            .key_of_decl(Tie::DECL)
            .ok_or(EcsError::UnknownType)?;
        let one = made(&mut world, 1, |_| 0b1)?;
        for mode in [ExtractMode::Copy, ExtractMode::Move] {
            let not_a_link = [weight];
            for entities in [&[][..], &one[..]] {
                let selection = ExtractSelection::entities(entities, &not_a_link);
                assert_eq!(
                    world.cells.selection(&selection, mode).err(),
                    Some(EcsError::NotRelation)
                );
            }
        }
        let memo = world
            .cells
            .types
            .key_of_decl(Memo::DECL)
            .ok_or(EcsError::UnknownType)?;
        let cells = std::sync::Arc::clone(&world.cells);
        let held = cells.pairs(tie)?.exclusive()?;
        let held_keyed = cells.keyed(memo)?.exclusive()?;
        let follow = [tie];
        let selection = ExtractSelection::entities(&[], &follow);
        let arrival = types_of(&[&PASS_TYPES])?;
        for mode in [ExtractMode::Copy, ExtractMode::Move] {
            assert_eq!(world.cells.selection(&selection, mode)?, (Vec::new(), 0));
            // The whole passage of an empty selection borrows no store either: an empty
            // report, an empty batch.
            let mut batch = CreationBatch::new(&arrival);
            let report = world.extract(&selection, mode, &mut batch)?;
            assert_eq!(report, ExtractReport::default());
            assert_eq!(batch.section_count(), 0);
        }
        drop(held_keyed);
        drop(held);
        Ok(())
    }
}
