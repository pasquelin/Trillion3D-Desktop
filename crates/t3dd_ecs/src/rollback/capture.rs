//! The nodes of the photo of a step (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2): one parallel node per store
//! `predicted`, at the end of the step, next to the publication, each taking its own store; then
//! one exclusive node that closes the step: the switches of the scope `marked`, the resources
//! `predicted`, the records of the structure and the graveyard closed under the label of the
//! step, the floor raised by the window, the part of the bound of the memory, a batch of a
//! service or what left the world whole, and what passed under it dropped.
//!
//! Without a scheduler (a test, a tool, a going back that photographs what is not yet),
//! `World::capture_now` plays the same nodes one after the other on the calling thread.

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::Ordering;

use t3dd_tasks::{
    AccessKey, AccessSet, BindError, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphSpec,
    NodeKind, NodeOrigin, NodeSpec, PlanInput, RunInput, TaskContext, TaskFault, WorkPlan,
};

use super::photo::PhotoCx;
use super::{FloorReason, Labelled, RollbackScope, Toggle, close_open, grave::OPEN};
use crate::change::marks::{WORD_ROWS, word_rows};
use crate::entity::world::index_of;
use crate::entity::world::{StorageBinding, StorageShare, World, WorldCells, WorldId};
use crate::registry::ComponentKey;
use crate::registry::error::{BorrowNow, EcsError, codes};
use crate::registry::frozen::FrozenTypes;

/// The nodes of the photo of a step, in their order: one node per store `predicted`, then the
/// node that closes the step.
pub struct CaptureNodes {
    /// The nodes of the stores (parallel), one per type `predicted` with a column.
    pub stores: Vec<NodeSpec>,
    /// The node that closes the step (exclusive).
    pub close: NodeSpec,
}

impl CaptureNodes {
    /// Appends the nodes to `spec` in their order: the node that closes is a barrier, after
    /// every node of store. Returns the places of the nodes in `spec`.
    pub fn append_to(self, spec: &mut GraphSpec) -> Range<usize> {
        let start = spec.nodes.len();
        spec.nodes.extend(self.stores);
        spec.nodes.push(self.close);
        start..spec.nodes.len()
    }
}

/// The nodes of the photo of the world `world`, of the types `types`, for the scope `scope`:
/// compiled without the world, refused at their binding for other types (`ecs.types_changed`).
/// The marker of the option is read here, so that a build holds it if and only if this code is
/// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md §12).
pub fn capture_nodes(world: WorldId, types: &FrozenTypes, scope: RollbackScope) -> CaptureNodes {
    core::hint::black_box(super::OPTION_MARKER);
    let stamp = types.stamp();
    // In the scope `marked` only, a node reads the switch `Predicted` of the rows it walks:
    // said, so that the scheduler orders it with what writes the switch.
    let predicted = match scope {
        RollbackScope::Marked => types.key_of::<crate::identity::Predicted>(),
        RollbackScope::All => None,
    };
    let stores = types
        .keys()
        .filter(|key| {
            types
                .decl(*key)
                .is_ok_and(|decl| decl.predicted && decl.has_column() && decl.ops().photo.is_some())
        })
        .map(|key| {
            let mut node = NodeSpec::new(
                "ecs.rollback.photo.store",
                crate::MODULE_NAME,
                NodeKind::Parallel(Box::new(PhotoNode {
                    world,
                    stamp,
                    key,
                    scope,
                    share: None,
                })),
            );
            let mut access = AccessSet::new().read(AccessKey(u32::from(key.raw())));
            if let Some(predicted) = predicted {
                access = access.read(AccessKey(u32::from(predicted.raw())));
            }
            node.access = access;
            node.origin = NodeOrigin::Template;
            node
        })
        .collect();
    let mut close = NodeSpec::new(
        "ecs.rollback.photo.close",
        crate::MODULE_NAME,
        NodeKind::Exclusive(Box::new(CloseNode { world })),
    );
    close.origin = NodeOrigin::Template;
    CaptureNodes { stores, close }
}

/// The node of the photo of one store.
struct PhotoNode {
    world: WorldId,
    stamp: u64,
    key: ComponentKey,
    /// The scope it was built for: its accesses say the read of `Predicted` for `marked` only.
    scope: RollbackScope,
    share: Option<StorageShare>,
}

impl FrameTask for PhotoNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        let active = self
            .share
            .as_ref()
            .is_some_and(|share| share.cells.rollback.words.active.load(Ordering::Acquire));
        WorkPlan {
            blocks: u32::from(active),
            rows: None,
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        let share = self.share.as_ref().ok_or(TaskFault {
            code: codes::NODE_NOT_BOUND,
        })?;
        let words = &share.cells.rollback.words;
        // A node built for `marked` reads all that one built for `all` does, and the switch
        // `Predicted` beside: it serves the two scopes, so that a track built with it changes its
        // scope without another graph.
        if words.active.load(Ordering::Acquire)
            && self.scope == RollbackScope::All
            && RollbackScope::of_byte(words.scope.load(Ordering::Acquire)) != self.scope
        {
            return Err(EcsError::RollbackScopeChanged.fault());
        }
        let label = label_now(&share.cells);
        share
            .cells
            .capture_store(self.key, label, ctx.version())
            .map_err(EcsError::fault)
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        self.share = Some(StorageBinding::for_node(binding, self.world, self.stamp)?.share());
        Ok(())
    }
}

/// The node that closes the photo of a step.
struct CloseNode {
    world: WorldId,
}

impl ExclusiveTask for CloseNode {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let world = input
            .as_any_mut()
            .downcast_mut::<World>()
            .ok_or(TaskFault {
                code: codes::NODE_INPUT_NOT_WORLD,
            })?;
        if world.id() != self.world {
            return Err(TaskFault {
                code: codes::RUN_WRONG_WORLD,
            });
        }
        let label = label_now(&world.cells);
        world
            .close_capture(label, Closing::Step)
            .map_err(EcsError::fault)?;
        Ok(ExclusiveOutcome::Continue)
    }
}

/// What a close of the photo ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Closing {
    /// A step played.
    Step,
    /// What was not photographed yet, before a going back undoes it.
    BeforeGoingBack,
}

/// The label of the step the photo closes: the step of the track; a step photographed again
/// without a going back between (a step played alone keeps the step of its track) adds to the
/// newest.
fn label_now(cells: &WorldCells) -> u64 {
    let tick = cells.run_versions.tick().0;
    let newest = cells.rollback.words.newest.load(Ordering::Acquire);
    tick.max(newest)
}

impl WorldCells {
    /// The photo of the store of `key` at the version `version`, closed under `label`: what a
    /// node of photo does.
    pub(crate) fn capture_store(
        &self,
        key: ComponentKey,
        label: u64,
        version: u64,
    ) -> Result<(), EcsError> {
        let words = &self.rollback.words;
        if !words.active.load(Ordering::Acquire) {
            return Ok(());
        }
        let Some(Some(photo)) = self.rollback.photos.get(key.index()) else {
            return Ok(());
        };
        let marked = (RollbackScope::of_byte(words.scope.load(Ordering::Acquire))
            == RollbackScope::Marked)
            .then_some(self.predicted_key)
            .flatten();
        let layouts = self.stores.read_layouts()?;
        let archetypes = self.archetypes()?;
        let followed = self.rollback.followed.shared()?;
        let cx = PhotoCx {
            stores: &self.stores,
            layouts: &layouts,
            archetypes: &archetypes,
            key,
            marked,
            followed: marked.map(|_| &*followed),
            version,
            block_share: self.rollback.block_share(self.types.decl(key)?),
        };
        photo.exclusive(&self.rollback.bytes)?.capture(&cx, label)
    }
}

impl World {
    /// The photo of the step, without a scheduler: the nodes of the stores one after the other,
    /// then the node that closes, on this thread; the result is the one of the graph. Nothing
    /// while the window is zero.
    pub fn capture_now(&mut self) -> Result<(), EcsError> {
        if !self.rollback.active {
            return Ok(());
        }
        let label = label_now(&self.cells);
        self.capture_under(label, Closing::Step)
    }

    /// `capture_now`, closed under `label`.
    pub(crate) fn capture_under(&mut self, label: u64, closing: Closing) -> Result<(), EcsError> {
        for key in self.cells.types.keys() {
            self.cells.capture_store(key, label, self.version)?;
        }
        self.close_capture(label, closing)
    }

    /// The node that closes the photo of a step under `label`; the window and the part of the
    /// bound of the memory move the floor only at the close of a step.
    pub(crate) fn close_capture(&mut self, label: u64, closing: Closing) -> Result<(), EcsError> {
        if !self.rollback.active {
            return Ok(());
        }
        if self.rollback.scope == RollbackScope::Marked {
            self.walk_switches(false)?;
            close_open(&mut self.rollback.toggles, label);
        }
        self.capture_resources(label)?;
        // Before the deaths of the step are closed: the links judged read them.
        self.settle_links(label)?;
        self.reserve_moved()?;
        let state = &mut self.rollback;
        close_open(&mut state.structure, label);
        close_open(&mut state.cells, label);
        // The deaths of the step closed: only their bits cleared, never the whole range.
        for death in state.deaths.iter().rev() {
            if death.label != OPEN {
                break;
            }
            state.dead_open.remove(index_of(death.item.entity));
        }
        close_open(&mut state.deaths, label);
        for at in 0..state.graves.keys().len() {
            let Some(&key) = state.graves.keys().get(at) else {
                continue;
            };
            if let Some(mut grave) = self.cells.grave_mut(key)? {
                grave.settle(label);
                state.graves.account(&mut *grave);
            }
        }
        if let Some(owner) = state.service_pending.take()
            && label >= state.floor
        {
            state.floor = label;
            state.floor_reason = FloorReason::ServiceBatch { owner };
        }
        if core::mem::take(&mut state.left_whole_pending) && label >= state.floor {
            state.floor = label;
            state.floor_reason = FloorReason::LeftWhole;
        }
        if closing == Closing::BeforeGoingBack {
            // What was not photographed, undone at once by the going back: neither the newest
            // step nor the floor move.
            self.drop_under_floor()?;
            return Ok(());
        }
        state.newest = state.newest.max(label);
        if state.captures.back() != Some(&label) {
            state.captures.push_back(label);
        }
        let window_floor = state.newest.saturating_sub(u64::from(state.window));
        if window_floor > state.floor {
            state.floor = window_floor;
            state.floor_reason = FloorReason::Window;
        }
        self.drop_under_floor()?;
        // The part of the bound of the memory: the oldest steps given back, one by one, while
        // what is kept passes it.
        let share = self.rollback_share()?;
        while self.rollback_kept_bytes() > share {
            let floor = self.rollback.floor;
            let Some(&next) = self
                .rollback
                .captures
                .iter()
                .find(|label| **label > floor && **label < self.rollback.newest)
            else {
                break;
            };
            self.rollback.floor = next;
            self.rollback.floor_reason = FloorReason::Memory;
            self.rollback.given_back = self.rollback.given_back.saturating_add(1);
            self.drop_under_floor()?;
        }
        self.publish_rollback();
        Ok(())
    }

    /// Drops what lies at or under the floor: the records, the graveyard (each index held given
    /// back), the switches turned (an entity whose switch is still off stops being followed),
    /// the segments of the photos and of the resources.
    pub(crate) fn drop_under_floor(&mut self) -> Result<(), EcsError> {
        let floor = self.rollback.floor;
        let state = &mut self.rollback;
        while state
            .structure
            .front()
            .is_some_and(|record| record.label != OPEN && record.label <= floor)
        {
            state.structure.pop_front();
        }
        while state
            .cells
            .front()
            .is_some_and(|entry| entry.label != OPEN && entry.label <= floor)
        {
            state.cells.pop_front();
        }
        while let Some(death) = state.deaths.front().copied() {
            if death.label == OPEN || death.label > floor {
                break;
            }
            state.deaths.pop_front();
            // Given back already only by a defect: the index then stays where it is.
            let _given = self
                .cells
                .entities_mut()?
                .release_held(death.item.entity.raw().index());
        }
        let state = &mut self.rollback;
        while let Some(toggle) = state.toggles.front().copied() {
            if toggle.label == OPEN || toggle.label > floor {
                break;
            }
            state.toggles.pop_front();
            let index = index_of(toggle.item.entity);
            if !toggle.item.on && !state.on.contains(index) {
                self.cells.rollback.followed.exclusive()?.remove(index);
            }
        }
        let graves = &mut self.rollback.graves;
        for at in 0..graves.keys().len() {
            let Some(&key) = graves.keys().get(at) else {
                continue;
            };
            if let Some(mut grave) = self.cells.grave_mut(key)? {
                grave.drop_through(floor);
                graves.account(&mut *grave);
            }
        }
        for photo in self.cells.rollback.photos.iter().flatten() {
            photo
                .exclusive(&self.cells.rollback.bytes)?
                .drop_through(floor);
        }
        for resource in &mut self.rollback.resources {
            resource.drop_through(floor);
        }
        self.drop_links_through(floor)?;
        let state = &mut self.rollback;
        while state.captures.front().is_some_and(|label| *label < floor) {
            state.captures.pop_front();
        }
        Ok(())
    }

    /// Walks the switches `Predicted` changed since the last walk (every one with `all`): a
    /// switch that turned is noted (`Toggle`, open until the photo closes it); the entities on,
    /// and those turned off in the window, are followed.
    pub(crate) fn walk_switches(&mut self, all: bool) -> Result<(), EcsError> {
        let Some(key) = self.cells.predicted_key else {
            return Ok(());
        };
        let since = if all {
            None
        } else {
            self.rollback.switches_since
        };
        let every = since.is_none();
        let since = since.unwrap_or(0);
        let cells = &self.cells;
        let layouts = cells.stores.read_layouts()?;
        let archetypes = cells.archetypes()?;
        let store = cells.stores.borrow_store(key)?;
        let mut followed = cells.rollback.followed.exclusive()?;
        let state = &mut self.rollback;
        if all {
            state.on.clear();
            followed.clear();
        }
        let mut failed: Result<(), EcsError> = Ok(());
        for (id, archetype) in archetypes.iter() {
            if !archetype.has(key) || layouts.rows(id)? == 0 {
                continue;
            }
            if !every && store.column_version(id)? <= since {
                continue;
            }
            let metas = store.meta_column(id)?;
            layouts.chunks_in_order(id, &mut |block, rows| {
                if failed.is_err() {
                    return;
                }
                failed = (|| {
                    let meta = metas.meta(block)?;
                    let marks = meta.marks();
                    if !every && !marks.changed_since(since) {
                        return Ok(());
                    }
                    let entities = layouts.chunk_entities(id, block)?;
                    let len = usize::try_from(rows).unwrap_or(0).min(entities.len());
                    for word in 0..len.div_ceil(WORD_ROWS) {
                        let bits = if every {
                            word_rows(word, len)
                        } else {
                            marks.word_changed_since(word, since, len)
                        };
                        for offset in t3dd_collections::WordOnes::new(bits, word * WORD_ROWS) {
                            let Some(&entity) = entities.get(offset) else {
                                continue;
                            };
                            let index = index_of(entity);
                            let on = meta.switch(u32::try_from(offset).unwrap_or(u32::MAX));
                            let was = state.on.contains(index);
                            if on {
                                state.on.insert(index);
                                followed.insert(index);
                            } else {
                                state.on.remove(index);
                            }
                            if !all && on != was {
                                state.toggles.push_back(Labelled {
                                    label: OPEN,
                                    item: Toggle { entity, on },
                                });
                            }
                        }
                    }
                    Ok(())
                })();
            })?;
            failed?;
        }
        self.rollback.switches_since = self.version.checked_sub(1);
        Ok(())
    }
}
