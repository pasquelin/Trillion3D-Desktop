//! The photo of the rows of one type `predicted` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75
//! point 3): a **shadow**, the value of each row at the last photo, by the index of its entity,
//! so that it follows a row that moves between archetypes without a copy; and the **segments**,
//! the old values `(entity, value)` of the rows a step changed, in the order they were taken,
//! cut into runs by step. Made for the type by `photo_for::<T>`, whose address the declaration
//! keeps (`ComponentDecl::predicted::<T>()`), so that the node of photo copies typed rows without
//! naming the type and without the reflection.
//!
//! A step costs only what changed: the rows marked since the last photo (§3.6), walked by words
//! of marks, nothing else; the room of the shadow and of the segments is kept from one step to
//! the next (zero allocation in a steady state).

use std::collections::VecDeque;

use t3dd_collections::{BitSet, WordOnes};
use t3dd_reflect::Reflected;

use crate::change::marks::{ChunkMarks, WORD_ROWS};
use crate::entity::EntityHandle;
use crate::entity::observer::{StructureKind, StructureRecord};
use crate::entity::table::EntityTable;
use crate::entity::world::index_of;
use crate::registry::archetype::ArchetypeGraph;
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{BlockIndex, LayoutsGuard, Stores};

/// Where a photo walks the rows of its type: the storage, its layouts and its archetypes, the
/// key of the type, and how an entity is followed.
pub(crate) struct PhotoCx<'a, 'g> {
    /// The stores of the world.
    pub(crate) stores: &'a Stores,
    /// Their layouts, read once for the walk.
    pub(crate) layouts: &'a LayoutsGuard<'g>,
    /// The archetypes of the world.
    pub(crate) archetypes: &'a ArchetypeGraph,
    /// The key of the type of the photo.
    pub(crate) key: ComponentKey,
    /// The switch of the predicted entities that says which are followed, in the scope
    /// `marked`; `None` in the scope `all`, where every entity of a type `predicted` is.
    pub(crate) marked: Option<ComponentKey>,
    /// In the scope `marked`, the entities followed besides those whose switch is on: on at the
    /// last photo (a switch turned off in the step), or turned off in the window, which stay
    /// followed until their step passes under the floor (§3.17.2).
    pub(crate) followed: Option<&'a BitSet>,
    /// The version the walk is made at.
    pub(crate) version: u64,
    /// The share of the rows of a block past which the photo keeps the block whole
    /// (`PhotoCosts::block_share`); `None` keeps the rows alone: without a calibration, and for
    /// a type that records its replacements, whose rows given back each cost a record.
    pub(crate) block_share: Option<f64>,
}

/// What a photo writes when it gives rows back: the entities, and the records of the types
/// `replace_recorded` it gives back (`020-decoupage-en-lots.md` precision 75 point 10).
pub(crate) struct RestoreCx<'a, 'g> {
    /// The stores of the world.
    pub(crate) stores: &'a Stores,
    /// Their layouts.
    pub(crate) layouts: &'a LayoutsGuard<'g>,
    /// The table of the entities.
    pub(crate) entities: &'a EntityTable,
    /// The key of the type of the photo.
    pub(crate) key: ComponentKey,
    /// Whether the type records its replacements (`Replace`).
    pub(crate) replace_recorded: bool,
    /// Whether the type has a switch per row: given back with the value.
    pub(crate) toggle: bool,
    /// The version the rows given back are marked at: a row given back is a write.
    pub(crate) version: u64,
    /// Whether the type places its entity (`Placement`, `GlobalPlacement`): a row given back is a
    /// jump (`World::mark_rollback_jumps`).
    pub(crate) places: bool,
}

/// The photo of one type `predicted`, behind a trait: what the nodes of photo and the going
/// back call without naming the type.
pub(crate) trait PhotoColumn: Send + Sync {
    /// Takes the shadow of every row of the type, the segments emptied: the photo the window
    /// starts from. Marks the photo made at `cx.version`.
    fn fill(&mut self, cx: &PhotoCx<'_, '_>) -> Result<(), EcsError> {
        self.clear();
        self.rebase(cx)
    }
    /// The photo of a step: each row marked since the last photo puts its old value in the
    /// segment when its entity is followed, then its new value in the shadow; then the
    /// segment of the step, and the values of the rows that left (`left`), are closed under
    /// `label`. A type whose version did not move costs one read.
    fn capture(&mut self, cx: &PhotoCx<'_, '_>, label: u64) -> Result<(), EcsError>;
    /// The row of `entity` left the world (a removal, a destruction): its value in the shadow
    /// goes to the segment when the entity is followed, and the shadow forgets it.
    fn left(&mut self, entity: EntityHandle, followed: bool);
    /// Whether the shadow holds a value for the index `index`.
    fn holds(&self, index: usize) -> bool;
    /// The shadow forgets the index `index` (an entity whose birth is undone).
    fn forget(&mut self, index: usize);
    /// The newest label of the segments, if any.
    fn newest(&self) -> Option<u64>;
    /// Gives back the old values of the segment of `label`, the newest first, into the rows of
    /// their entities still in the world with the type; the records `Replace` of a type that
    /// records them go to `records`, the indexes of the entities of a type that places them to
    /// `moved`. Returns the rows given back.
    fn undo(
        &mut self,
        cx: &RestoreCx<'_, '_>,
        label: u64,
        records: &mut Vec<StructureRecord>,
        moved: &mut BitSet,
    ) -> Result<u32, EcsError>;
    /// The shadow takes the rows marked since the last photo, without a segment: after a going
    /// back, so that the shadow holds what was given back.
    fn rebase(&mut self, cx: &PhotoCx<'_, '_>) -> Result<(), EcsError>;
    /// Drops the segments of the labels at or under `floor`.
    fn drop_through(&mut self, floor: u64);
    /// Drops everything and gives the room back: the window closes.
    fn clear(&mut self);
    /// The bytes the segments hold now, by their count of values: what the bound of the
    /// memory is compared with.
    fn segment_bytes(&self) -> u64;
    /// The bytes the shadow and the segments hold, by their room.
    fn room_bytes(&self) -> u64;
}

/// The photo of `T`, made for its declaration.
pub(crate) fn photo_for<T: Reflected + Copy>() -> Box<dyn PhotoColumn> {
    Box::new(TypedPhoto::<T> {
        shadow: Vec::new(),
        entries: VecDeque::new(),
        runs: VecDeque::new(),
        pending: 0,
        since: None,
        archetypes: TypeArchetypes::default(),
    })
}

/// A value of a row and the switch of the row (false for a type without one): what the photo
/// keeps, so that a going back gives both back.
type Kept<T> = (T, bool);

/// The archetypes that hold the type of a photo, found once each: archetypes are only ever
/// added, so each walk looks at the new ones alone.
#[derive(Default)]
struct TypeArchetypes {
    /// The archetypes of the world looked at.
    known: usize,
    /// Those of them that hold the type.
    with_type: Vec<ArchetypeId>,
}

impl TypeArchetypes {
    /// Adds the archetypes of `graph` made since the last call that hold `key`.
    fn refresh(&mut self, graph: &ArchetypeGraph, key: ComponentKey) {
        for (id, archetype) in graph.iter_from(self.known) {
            if archetype.has(key) {
                self.with_type.push(id);
            }
        }
        self.known = graph.len();
    }
}

/// The photo of `T`.
struct TypedPhoto<T> {
    /// The value and the switch of each row at the last photo, by the index of its entity.
    shadow: Vec<Option<Kept<T>>>,
    /// The old values and switches, oldest first: the runs of `runs`, then the `pending` not
    /// closed yet.
    entries: VecDeque<(EntityHandle, Kept<T>)>,
    /// `(label, count)` of each closed segment, oldest first.
    runs: VecDeque<(u64, u32)>,
    /// The values taken since the last close (`left`), at the end of `entries`.
    pending: u32,
    /// The version under the last photo: a row marked after it changed since. A write at the
    /// version of the photo itself is read again by the next one (its old value then equal to
    /// its new one), never lost; `None` reads every row (a photo at the first version).
    since: Option<u64>,
    /// The archetypes that hold the type.
    archetypes: TypeArchetypes,
}

/// The place of the index of `entity` in `shadow`, the shadow grown to hold it.
fn shadow_slot<T: Copy>(
    shadow: &mut Vec<Option<T>>,
    entity: EntityHandle,
) -> Option<&mut Option<T>> {
    let index = index_of(entity);
    if index >= shadow.len() && index != usize::MAX {
        shadow.resize(index + 1, None);
    }
    shadow.get_mut(index)
}

/// Walks every row of the type of `cx` in the archetypes `archetypes` marked after `since`,
/// every row with `None`: `f` receives its entity, its value and its switch, and whether the
/// entity is followed. In a block where the rows marked and followed pass `cx.block_share`,
/// every row, in one straight loop: a row not marked has the value of its shadow, so the photo
/// that keeps it too gives back the same world.
fn walk<T: Reflected + Copy>(
    cx: &PhotoCx<'_, '_>,
    archetypes: &[ArchetypeId],
    since: Option<u64>,
    f: &mut dyn FnMut(EntityHandle, Kept<T>, bool),
) -> Result<(), EcsError> {
    let every = since.is_none();
    let since = since.unwrap_or(0);
    let store = cx.stores.borrow_store(cx.key)?;
    let switches = match cx.marked {
        Some(key) => Some(cx.stores.borrow_store(key)?),
        None => None,
    };
    for &id in archetypes {
        if cx.layouts.rows(id)? == 0 {
            continue;
        }
        if !every && store.column_version(id)? <= since {
            continue;
        }
        let column = store.column::<T>(id)?;
        // In the scope `marked`, an archetype without the switch has no entity followed.
        let switch_metas = match (&switches, cx.marked) {
            (Some(switches), Some(key)) if cx.archetypes.get(id)?.has(key) => {
                Some(switches.meta_column(id)?)
            }
            _ => None,
        };
        let all_followed = cx.marked.is_none();
        let mut failed: Result<(), EcsError> = Ok(());
        cx.layouts
            .chunks_in_order(id, &mut |block: BlockIndex, rows: u32| {
                if failed.is_err() {
                    return;
                }
                failed = (|| {
                    let chunk = column.chunk(block)?;
                    let meta = chunk.meta();
                    let marks = meta.marks();
                    if !every && !marks.changed_since(since) {
                        return Ok(());
                    }
                    let entities = cx.layouts.chunk_entities(id, block)?;
                    let values = chunk.rows();
                    let switch_meta = match &switch_metas {
                        Some(metas) => Some(metas.meta(block)?),
                        None => None,
                    };
                    let len = usize::try_from(rows).unwrap_or(0).min(values.len());
                    let is_followed = |entity: EntityHandle, at: u32| {
                        all_followed
                            || switch_meta.as_ref().is_some_and(|meta| meta.switch(at))
                            || cx
                                .followed
                                .is_some_and(|followed| followed.contains(index_of(entity)))
                    };
                    let mut visit = |offset: usize| {
                        if let (Some(&entity), Some(&value)) =
                            (entities.get(offset), values.get(offset))
                        {
                            let at = u32::try_from(offset).unwrap_or(u32::MAX);
                            f(entity, (value, meta.switch(at)), is_followed(entity, at));
                        }
                    };
                    let whole = every
                        || cx.block_share.is_some_and(|share| {
                            let read = |offset: usize| {
                                let at = u32::try_from(offset).unwrap_or(u32::MAX);
                                entities
                                    .get(offset)
                                    .is_some_and(|entity| is_followed(*entity, at))
                            };
                            let followed: Option<&dyn Fn(usize) -> bool> =
                                if all_followed { None } else { Some(&read) };
                            passes_share(marks, since, len, share, followed)
                        });
                    if whole {
                        (0..len).for_each(visit);
                        return Ok(());
                    }
                    for word in 0..len.div_ceil(WORD_ROWS) {
                        let bits = marks.word_changed_since(word, since, len);
                        WordOnes::new(bits, word * WORD_ROWS).for_each(&mut visit);
                    }
                    Ok(())
                })();
            })?;
        failed?;
    }
    Ok(())
}

/// Whether the rows of a block of `len` rows marked after `since`, and `followed` (every one
/// with `None`), are more than `share` of it. The marks alone are counted first: whether a row
/// is followed is read only when they pass.
fn passes_share(
    marks: &ChunkMarks,
    since: u64,
    len: usize,
    share: f64,
    followed: Option<&dyn Fn(usize) -> bool>,
) -> bool {
    let words = 0..len.div_ceil(WORD_ROWS);
    let least = share * f64::from(t3dd_base::saturated_u32(len));
    let marked: u32 = words
        .clone()
        .map(|word| marks.word_changed_since(word, since, len).count_ones())
        .sum();
    if f64::from(marked) <= least {
        return false;
    }
    let Some(followed) = followed else {
        return true;
    };
    let kept = words
        .flat_map(|word| {
            WordOnes::new(marks.word_changed_since(word, since, len), word * WORD_ROWS)
        })
        .filter(|offset| followed(*offset))
        .count();
    f64::from(t3dd_base::saturated_u32(kept)) > least
}

impl<T: Reflected + Copy> TypedPhoto<T> {
    /// Closes the values taken since the last close under `label`: a label equal to the newest
    /// run's adds to it.
    fn close(&mut self, label: u64) {
        if self.pending == 0 {
            return;
        }
        match self.runs.back_mut() {
            Some((last, count)) if *last == label => *count = count.saturating_add(self.pending),
            _ => self.runs.push_back((label, self.pending)),
        }
        self.pending = 0;
    }
}

impl<T: Reflected + Copy> PhotoColumn for TypedPhoto<T> {
    fn capture(&mut self, cx: &PhotoCx<'_, '_>, label: u64) -> Result<(), EcsError> {
        if self.since.is_none_or(|since| {
            cx.stores
                .type_version(cx.key)
                .is_ok_and(|version| version > since)
        }) {
            let since = self.since;
            let mut taken = 0_u32;
            let Self {
                shadow,
                entries,
                archetypes,
                ..
            } = self;
            archetypes.refresh(cx.archetypes, cx.key);
            walk::<T>(
                cx,
                &archetypes.with_type,
                since,
                &mut |entity, kept, followed| {
                    let Some(slot) = shadow_slot(shadow, entity) else {
                        return;
                    };
                    // A row without a shadow is new to the type: its birth or its addition is
                    // undone by the structure, never by a value.
                    if let Some(old) = slot.replace(kept)
                        && followed
                    {
                        entries.push_back((entity, old));
                        taken = taken.saturating_add(1);
                    }
                },
            )?;
            self.pending = self.pending.saturating_add(taken);
        }
        self.close(label);
        self.since = cx.version.checked_sub(1);
        Ok(())
    }

    fn left(&mut self, entity: EntityHandle, followed: bool) {
        let Some(old) = self.shadow.get_mut(index_of(entity)).and_then(Option::take) else {
            return;
        };
        if followed {
            self.entries.push_back((entity, old));
            self.pending = self.pending.saturating_add(1);
        }
    }

    fn holds(&self, index: usize) -> bool {
        self.shadow.get(index).is_some_and(Option::is_some)
    }

    fn forget(&mut self, index: usize) {
        if let Some(slot) = self.shadow.get_mut(index) {
            *slot = None;
        }
    }

    fn newest(&self) -> Option<u64> {
        self.runs.back().map(|(label, _)| *label)
    }

    fn undo(
        &mut self,
        cx: &RestoreCx<'_, '_>,
        label: u64,
        records: &mut Vec<StructureRecord>,
        moved: &mut BitSet,
    ) -> Result<u32, EcsError> {
        let Some(&(last, count)) = self.runs.back() else {
            return Ok(0);
        };
        if last != label {
            return Ok(0);
        }
        self.runs.pop_back();
        if cx.places {
            moved.reserve(moved.capacity() + 64);
        }
        let store = cx.stores.borrow_store(cx.key)?;
        let mut given = 0_u32;
        for _ in 0..count {
            let Some((entity, (old, on))) = self.entries.pop_back() else {
                break;
            };
            // An entity no longer in the world, or without the type now: its value has
            // nowhere to go (its birth or its addition was undone before).
            let Ok(location) = cx.entities.locate(entity) else {
                continue;
            };
            let Ok(column) = store.column::<T>(location.archetype) else {
                continue;
            };
            let (block, offset) = cx.layouts.block_of(location.archetype, location.row)?;
            let mut chunk = column.chunk_mut(block)?;
            let at = usize::try_from(offset).unwrap_or(usize::MAX);
            let (rows, meta) = chunk.parts_mut();
            let Some(row) = rows.get_mut(at) else {
                continue;
            };
            *row = old;
            let mut marked = false;
            meta.mark_once(at, cx.version, &mut marked);
            if cx.toggle {
                meta.flip_switch(offset, on, cx.version, &mut marked);
            }
            chunk.raise_column_version(cx.version);
            if let Some(slot) = self.shadow.get_mut(index_of(entity)) {
                *slot = Some((old, on));
            }
            if cx.replace_recorded {
                records.push(StructureRecord::new(
                    entity,
                    Some(cx.key),
                    StructureKind::Replace,
                    0,
                ));
            }
            if cx.places {
                moved.insert(index_of(entity));
            }
            given = given.saturating_add(1);
        }
        if given > 0 {
            cx.stores.raise_type_version(cx.key, cx.version);
        }
        Ok(given)
    }

    fn rebase(&mut self, cx: &PhotoCx<'_, '_>) -> Result<(), EcsError> {
        let since = self.since;
        let Self {
            shadow, archetypes, ..
        } = self;
        archetypes.refresh(cx.archetypes, cx.key);
        walk::<T>(cx, &archetypes.with_type, since, &mut |entity, kept, _| {
            if let Some(slot) = shadow_slot(shadow, entity) {
                *slot = Some(kept);
            }
        })?;
        self.since = cx.version.checked_sub(1);
        Ok(())
    }

    fn drop_through(&mut self, floor: u64) {
        while let Some(&(label, count)) = self.runs.front() {
            if label > floor {
                break;
            }
            self.runs.pop_front();
            let count = usize::try_from(count).unwrap_or(usize::MAX);
            let count = count.min(self.entries.len());
            self.entries.drain(..count);
        }
    }

    fn clear(&mut self) {
        self.shadow = Vec::new();
        self.entries = VecDeque::new();
        self.runs = VecDeque::new();
        self.pending = 0;
        self.since = None;
        self.archetypes = TypeArchetypes::default();
    }

    fn segment_bytes(&self) -> u64 {
        let bytes = self
            .entries
            .len()
            .saturating_mul(size_of::<(EntityHandle, Kept<T>)>());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    fn room_bytes(&self) -> u64 {
        let bytes = self
            .entries
            .capacity()
            .saturating_mul(size_of::<(EntityHandle, Kept<T>)>())
            .saturating_add(
                self.shadow
                    .capacity()
                    .saturating_mul(size_of::<Option<Kept<T>>>()),
            )
            .saturating_add(self.runs.capacity().saturating_mul(size_of::<(u64, u32)>()))
            .saturating_add(
                self.archetypes
                    .with_type
                    .capacity()
                    .saturating_mul(size_of::<ArchetypeId>()),
            );
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}
