//! The settings of the graphs (§9, amendment 12 point 1), resolved by the facade and carried
//! by `SchedulerConfig::graph`: the sizes taken at start, and the values a change applies at
//! once, kept as atomics the workers read without a lock.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

/// What a panic in a system does (`task.panic.on_system`, §3.24 point 1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PanicPolicy {
    /// The system is suspended from the next step; the others go on.
    Suspend,
    /// The run fails in order at the first panic of a system (a bench, a continuous
    /// integration that wants to fail cleanly).
    Stop,
}

/// The settings of the graphs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GraphConfig {
    /// `task.graphs.initial`: the slots of graph made at start; the table then grows by
    /// segments of double size. Applied at start.
    pub graphs_initial: u32,
    /// `task.graphs.limit`: a guard against a loop that would make worlds without end;
    /// at most 16 384, what a reference of a task holds. At once; its value at start sizes
    /// the list of the graphs replaced and not yet freed.
    pub graphs_limit: u32,
    /// `task.ports.max`: the places of port of end. Applied at start.
    pub ports_max: u32,
    /// `task.inline_plans_max`: past this many successors released at once, the rest form
    /// a range of nodes to plan that others steal.
    pub inline_plans_max: u32,
    /// `task.batches_per_participant`.
    pub batches_per_participant: u32,
    /// `task.min_blocks_per_batch`.
    pub min_blocks_per_batch: u32,
    /// `task.chain_exclusive`: the slot of continuation (§3.7); cut only by the bench.
    pub chain_exclusive: bool,
    /// `task.wake_worth_ratio`: a wake is worth it past this many times its calibrated cost.
    pub wake_worth_ratio: f64,
    /// `task.cost_learning_weight`: the weight of a new reading in the cost learnt per row.
    pub cost_learning_weight: f64,
    /// `task.cost_sample_period`: one batch timed out of this many when `node_timing` is off.
    pub cost_sample_period: u32,
    /// `task.node_timing`: every batch and every exclusive node timed (two reads of the
    /// clock), the overruns counted, the time of each node kept; read by a run at its start.
    pub node_timing: bool,
    /// `task.panic.on_system`.
    pub panic_on_system: PanicPolicy,
    /// `task.panic.capture_backtrace` (§3.24 point 1, question 5; amendment 25 point 6): the
    /// stack of a panic captured, unresolved, and written to the journal with its message.
    pub capture_backtrace: bool,
    /// `task.test.shuffle_seed`: the order of the nodes ready together and of the halves of a
    /// range, mixed by this seed (development and tests only).
    pub shuffle_seed: Option<u64>,
}

impl Default for GraphConfig {
    /// The defaults of §9.
    fn default() -> Self {
        Self {
            graphs_initial: 32,
            graphs_limit: MOST_GRAPHS,
            ports_max: 16,
            inline_plans_max: 64,
            batches_per_participant: 4,
            min_blocks_per_batch: 1,
            chain_exclusive: true,
            wake_worth_ratio: 2.0,
            cost_learning_weight: 1.0 / 8.0,
            cost_sample_period: 64,
            // `by_host(development = true, shipped = false)`: the facade sets it by host.
            node_timing: true,
            panic_on_system: PanicPolicy::Suspend,
            capture_backtrace: true,
            shuffle_seed: None,
        }
    }
}

/// The most living graphs: what the 14 bits of slot of a reference of a task hold (§9,
/// constant of structure).
pub const MOST_GRAPHS: u32 = 1 << 14;

/// The values a change of setting moves while graphs run: read by the workers, one relaxed
/// load each.
pub(crate) struct GraphTunables {
    pub(crate) graphs_limit: AtomicU32,
    pub(crate) inline_plans_max: AtomicU32,
    pub(crate) batches_per_participant: AtomicU32,
    pub(crate) min_blocks_per_batch: AtomicU32,
    pub(crate) chain_exclusive: AtomicBool,
    pub(crate) wake_worth_ratio: AtomicU64,
    pub(crate) cost_learning_weight: AtomicU64,
    pub(crate) cost_sample_period: AtomicU32,
    pub(crate) node_timing: AtomicBool,
    pub(crate) panic_stop: AtomicBool,
    /// `task.panic.capture_backtrace` of this scheduler: the switch its threads carry, read by
    /// the hook of panics on the thread that panics (amendment 25 point 13).
    pub(crate) capture_backtrace: Arc<AtomicBool>,
    /// `shuffle_seed`, and whether it is set.
    pub(crate) shuffle_seed: AtomicU64,
    pub(crate) shuffle_on: AtomicU8,
}

impl GraphTunables {
    /// The values of `config`.
    pub(crate) fn new(config: &GraphConfig) -> Self {
        let tunables = Self {
            graphs_limit: AtomicU32::new(0),
            inline_plans_max: AtomicU32::new(0),
            batches_per_participant: AtomicU32::new(0),
            min_blocks_per_batch: AtomicU32::new(0),
            chain_exclusive: AtomicBool::new(false),
            wake_worth_ratio: AtomicU64::new(0),
            cost_learning_weight: AtomicU64::new(0),
            cost_sample_period: AtomicU32::new(0),
            node_timing: AtomicBool::new(false),
            panic_stop: AtomicBool::new(false),
            capture_backtrace: Arc::new(AtomicBool::new(false)),
            shuffle_seed: AtomicU64::new(0),
            shuffle_on: AtomicU8::new(0),
        };
        tunables.apply(config);
        tunables
    }

    /// Applies the values that change at once.
    pub(crate) fn apply(&self, config: &GraphConfig) {
        let relaxed = Ordering::Relaxed;
        self.graphs_limit
            .store(config.graphs_limit.clamp(2, MOST_GRAPHS), relaxed);
        self.inline_plans_max
            .store(config.inline_plans_max.max(1), relaxed);
        self.batches_per_participant
            .store(config.batches_per_participant.max(1), relaxed);
        self.min_blocks_per_batch
            .store(config.min_blocks_per_batch.max(1), relaxed);
        self.chain_exclusive.store(config.chain_exclusive, relaxed);
        self.wake_worth_ratio
            .store(config.wake_worth_ratio.max(0.0).to_bits(), relaxed);
        self.cost_learning_weight.store(
            config.cost_learning_weight.clamp(0.0, 1.0).to_bits(),
            relaxed,
        );
        self.cost_sample_period
            .store(config.cost_sample_period.max(1), relaxed);
        self.node_timing.store(config.node_timing, relaxed);
        self.panic_stop
            .store(config.panic_on_system == PanicPolicy::Stop, relaxed);
        self.capture_backtrace
            .store(config.capture_backtrace, relaxed);
        if config.capture_backtrace {
            crate::diagnostics::install_panic_hook();
        }
        self.shuffle_seed
            .store(config.shuffle_seed.unwrap_or(0), relaxed);
        self.shuffle_on
            .store(u8::from(config.shuffle_seed.is_some()), relaxed);
    }

    /// The seed of the mixed order, when set.
    #[inline]
    pub(crate) fn shuffle(&self) -> Option<u64> {
        (self.shuffle_on.load(Ordering::Relaxed) != 0)
            .then(|| self.shuffle_seed.load(Ordering::Relaxed))
    }

    /// An `f64` kept as bits.
    #[inline]
    pub(crate) fn real(word: &AtomicU64) -> f64 {
        f64::from_bits(word.load(Ordering::Relaxed))
    }
}
