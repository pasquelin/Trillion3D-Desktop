//! The step of a world, seen from its versions (docs/design/ecs.md §3.6, §3.9): open at the
//! base of its versions by node 1, closed by the bilan, which asks whether it wrote, or left
//! by a run that fails; the versions of the nodes that make changes at once; the window of the
//! readers of the structure log.

use core::sync::atomic::Ordering;

use t3dd_collections::BitSet;
use t3dd_tasks::NodeRank;

use crate::change::log::{LogRead, LogReaderId};
use crate::change::{VersionRange, WorldVersion};
use crate::entity::observer::StructureRecord;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::error::{BorrowNow, EcsError};

/// The nodes of a graph that ran in a step, by rank: what the bilan gives `written_in`.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct NodeSet {
    ranks: BitSet,
}

impl NodeSet {
    /// An empty set with room for the ranks of a graph of `nodes` nodes, reserved now: adding
    /// a rank under it never allocates.
    pub fn with_capacity(nodes: u32) -> Self {
        Self {
            ranks: BitSet::with_capacity(usize::try_from(nodes).unwrap_or(usize::MAX)),
        }
    }

    /// Adds the node of rank `node`; whether it was absent.
    pub fn insert(&mut self, node: NodeRank) -> bool {
        self.ranks
            .insert(usize::try_from(node.0).unwrap_or(usize::MAX))
    }

    /// Whether the node of rank `node` is in the set.
    pub fn contains(&self, node: NodeRank) -> bool {
        self.ranks
            .contains(usize::try_from(node.0).unwrap_or(usize::MAX))
    }

    /// Empties the set, its room kept.
    pub fn clear(&mut self) {
        self.ranks.clear();
    }

    /// The count of nodes in the set.
    pub fn len(&self) -> usize {
        self.ranks.len()
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.ranks.is_empty()
    }
}

/// The types each node of the graph of a step writes, by rank, in one flat table: what
/// `written_in` reads for the nodes that ran. Filled when a graph is installed, out of a step.
#[derive(Default, Debug)]
pub(crate) struct NodeWrites {
    /// For each rank, where its types start in `keys` and how many they are.
    spans: Vec<(u32, u32)>,
    keys: Vec<ComponentKey>,
}

impl NodeWrites {
    /// The types the node of rank `rank` writes.
    fn of(&self, rank: usize) -> &[ComponentKey] {
        let Some(&(start, len)) = self.spans.get(rank) else {
            return &[];
        };
        let start = usize::try_from(start).unwrap_or(usize::MAX);
        let end = start.saturating_add(usize::try_from(len).unwrap_or(0));
        self.keys.get(start..end).unwrap_or(&[])
    }
}

impl World {
    /// The current version of the world: the version at which a change made at once is
    /// marked. In a step, the version of the node that runs (`enter_node`); out of a step,
    /// the base of the next one.
    pub fn version(&self) -> WorldVersion {
        WorldVersion(self.version)
    }

    /// The versions of the step open, if one is.
    pub fn step(&self) -> Option<VersionRange> {
        self.step
    }

    /// The version of the last change of the type of `key` in the world: a value written, a
    /// row created, moved or dropped. A system whose types all stay at or below its last
    /// version has nothing to read.
    pub fn type_version(&self, key: ComponentKey) -> Result<WorldVersion, EcsError> {
        self.cells.stores.type_version(key).map(WorldVersion)
    }

    /// Opens a step whose versions are `step` (node 1 of the step, at its step (f)): the
    /// world is in a step until `written_in` or `abandon_step`; no share of the storage is
    /// taken inside it. The segment of the step starts in the structure log, and the oldest
    /// segments past the window go. Refused: `BindingOpen` while a binding of the storage
    /// lives (the step is neither played nor opened); `StepOpen` inside a step;
    /// `VersionOutOfStep` for versions behind the current version of the world.
    pub fn open_step(&mut self, step: VersionRange) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        if step.start.0 < self.version || step.end.0 < step.start.0 {
            return Err(EcsError::VersionOutOfStep);
        }
        let rules = self.cells.rules;
        self.cells.log.exclusive()?.open_step(
            step.start.0,
            rules.log_retained_ticks,
            rules.log_max_bytes,
        );
        self.step = Some(step);
        self.version = step.start.0;
        Ok(())
    }

    /// An exclusive node of the step starts, at `version` (its base plus its rank): what it
    /// changes at once is marked at it. `VersionOutOfStep` for a version behind the current
    /// version, or past the step open.
    pub fn enter_node(&mut self, version: WorldVersion) -> Result<(), EcsError> {
        let past_step = self.step.is_some_and(|step| version.0 >= step.end.0);
        if version.0 < self.version || past_step {
            return Err(EcsError::VersionOutOfStep);
        }
        self.version = version.0;
        Ok(())
    }

    /// Whether the step of versions `step` wrote, for the bilan: for each node of `executed`,
    /// the version of each type it writes (one read each), the first in `step` ending the
    /// search; then the structure log. O(types written by the nodes that ran), at a barrier;
    /// no write shared by the tasks. A system that writes the same values back by a tracked
    /// slice raises no version: the step stays without writing, and the track may sleep. Then
    /// closes the step open: the world is out of a step, the current version at its end.
    pub fn written_in(&mut self, step: VersionRange, executed: &NodeSet) -> bool {
        let written = self.wrote(step, executed);
        self.close_step();
        written
    }

    /// Whether a type written by a node of `executed`, or a record of the log, is in `step`.
    fn wrote(&self, step: VersionRange, executed: &NodeSet) -> bool {
        let stores = &self.cells.stores;
        for rank in executed.ranks.iter() {
            for &key in self.node_writes.of(rank) {
                let version = stores.type_version(key).unwrap_or(0);
                if step.contains(WorldVersion(version)) {
                    return true;
                }
            }
        }
        // A log being read elsewhere cannot be: an exclusive node; said written, so that a
        // track never sleeps on a change it did not see.
        self.cells.log.shared().map_or(true, |log| log.any_in(step))
    }

    /// Leaves the step open without its bilan, after a fault of its run (the port of end of
    /// the run, on the worker): the world is out of a step, a binding can be taken. Out of a
    /// step, nothing changes.
    pub fn abandon_step(&mut self) {
        self.close_step();
    }

    /// The step open ends: the current version is its end, the base of the next one.
    fn close_step(&mut self) {
        if let Some(step) = self.step.take() {
            self.version = self.version.max(step.end.0);
        }
    }

    /// Declares the types the node of rank `node` writes, for `written_in`: when a graph is
    /// bound, out of a step. A second declaration of a rank replaces the first. `StepOpen`
    /// inside a step.
    pub fn declare_node_writes(
        &mut self,
        node: NodeRank,
        keys: &[ComponentKey],
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let rank = usize::try_from(node.0).map_err(|_| EcsError::Full)?;
        let writes = &mut self.node_writes;
        if writes.spans.len() <= rank {
            writes.spans.resize(rank.saturating_add(1), (0, 0));
        }
        let start = u32::try_from(writes.keys.len()).map_err(|_| EcsError::Full)?;
        let len = u32::try_from(keys.len()).map_err(|_| EcsError::Full)?;
        writes.keys.extend_from_slice(keys);
        if let Some(span) = writes.spans.get_mut(rank) {
            *span = (start, len);
        }
        Ok(())
    }

    /// Forgets the types declared by every node: a new graph is bound. `StepOpen` inside a
    /// step.
    pub fn clear_node_writes(&mut self) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.node_writes.spans.clear();
        self.node_writes.keys.clear();
        Ok(())
    }

    /// A reader of the structure log asks it to keep `ticks` steps at least (the replication,
    /// the rollback): the window kept is the greatest of `ecs.log.retained_ticks` and of the
    /// requests, always under `ecs.log.max_bytes`. 0 withdraws the request.
    pub fn require_log_window(&mut self, reader: LogReaderId, ticks: u32) -> Result<(), EcsError> {
        self.cells.log.exclusive()?.require_window(reader, ticks);
        Ok(())
    }

    /// Makes room in the structure log for `records` records more, so that writing them
    /// allocates nothing: a loader before a batch of changes, out of a frame, as
    /// `reserve_rows` for the rows.
    pub fn reserve_log(&mut self, records: u32) -> Result<(), EcsError> {
        let records = usize::try_from(records).map_err(|_| EcsError::Full)?;
        self.cells.log.exclusive()?.reserve(records);
        Ok(())
    }

    /// Calls `f` with each record of the structure log made after `since`, in order, with its
    /// version; the gap, when versions after `since` are lost, is returned and counted
    /// (`log_gaps` of `world.status`). Writes nothing else: a reader outside the game reads it
    /// with its own version.
    pub fn log_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        read_log(&self.cells, since, f)
    }
}

impl StorageShare {
    /// The version of the last change of the type of `key` in the world.
    pub fn type_version(&self, key: ComponentKey) -> Result<WorldVersion, EcsError> {
        self.cells.stores.type_version(key).map(WorldVersion)
    }

    /// Calls `f` with each record of the structure log made after `since`, as
    /// `World::log_since`: what the reactions of a step and the readers of the boundary read.
    pub fn log_since(
        &self,
        since: WorldVersion,
        f: &mut dyn FnMut(WorldVersion, &StructureRecord),
    ) -> Result<LogRead, EcsError> {
        read_log(&self.cells, since, f)
    }
}

/// Reads the structure log of `cells` after `since`; a gap is counted.
fn read_log(
    cells: &WorldCells,
    since: WorldVersion,
    f: &mut dyn FnMut(WorldVersion, &StructureRecord),
) -> Result<LogRead, EcsError> {
    let mut read = cells.log.shared()?.read_since(since, f);
    // Records that could not be written while the log was read elsewhere are a gap too.
    let unwritten = cells.log_unwritten_until.load(Ordering::Acquire);
    if since.0.saturating_add(1) < unwritten {
        let end = read.gap.map_or(unwritten, |gap| gap.end.0.max(unwritten));
        read.gap = Some(VersionRange {
            start: WorldVersion(since.0.saturating_add(1)),
            end: WorldVersion(end),
        });
    }
    if read.gap.is_some() {
        cells.log_gaps.fetch_add(1, Ordering::Relaxed);
    }
    Ok(read)
}
