//! What a module opens of the scheduler, and from where (`docs/design/core.md` §3.7, §4): one
//! handle, given at its preparation, that the module clones and keeps — in its prepared value,
//! in its running state, on its own threads. It opens anywhere out of a step: in its
//! preparation, at its installation, at node S3, on its own threads.
//!
//! The handle is `Send` but not `Sync`: what the world holds — a resource, a component, an
//! event — must be `Sync`, so no step can hold it, and a step pays nothing for this rule. The
//! compiler refuses a handle placed straight in the world (`opener_cannot_be_held_by_the_world`):
//!
//! ```compile_fail,E0277
//! // A resource that holds the handle.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Resource)]
//! #[reflect(name = "test.kept_opener")]
//! struct Kept {
//!     #[reflect(skip)]
//!     opener: Option<t3dd_module::ModuleOpener>,
//! }
//! ```
//!
//! ```compile_fail,E0277
//! // A component that holds the handle.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Component)]
//! #[reflect(name = "test.kept_opener")]
//! #[component(no_same_bits)]
//! struct Kept {
//!     #[reflect(skip)]
//!     opener: Option<t3dd_module::ModuleOpener>,
//! }
//! ```
//!
//! ```compile_fail,E0277
//! // An event that holds the handle.
//! #[derive(t3dd_reflect::Reflect, t3dd_ecs::Event)]
//! #[reflect(name = "test.kept_opener")]
//! struct Kept {
//!     #[reflect(skip)]
//!     opener: Option<t3dd_module::ModuleOpener>,
//! }
//! ```
//!
//! What makes a `Send` value shareable — a lock, a queue, a static, a variable of a thread —
//! escapes the compiler: a module never keeps its handle there for a system to read.
//!
//! Every thread and every timer it opens carries the name of the module in the tables of the
//! scheduler: after the stop of the module, or when its prepared value is dropped, the host
//! closes what it still holds there. A lane closes when the value that holds it drops; a task
//! of fixed payload runs once and ends: neither is followed.

use core::cell::Cell;
use core::marker::PhantomData;

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_tasks::{
    Band, DedicatedContext, DedicatedSpec, DedicatedThread, Lane, LaneSpec, TaskError, TaskKind,
    TaskOpener, TaskPayload, TimerHandle, TimerSpec,
};

/// What a module opens of the scheduler, under its own name. Clonable and `Send`, never
/// `Sync`: the module keeps a clone in its prepared value, its running state or one of its
/// threads, never in the world.
#[derive(Clone)]
pub struct ModuleOpener {
    opener: TaskOpener,
    module: ModuleName,
    /// Takes `Sync` away, and nothing else: no step can hold the handle.
    not_shared: PhantomData<Cell<()>>,
}

impl ModuleOpener {
    /// The handle of `module`, over `opener`.
    pub(crate) fn new(opener: TaskOpener, module: ModuleName) -> Self {
        Self {
            opener,
            module,
            not_shared: PhantomData,
        }
    }

    /// The module it opens for.
    pub fn module(&self) -> ModuleName {
        self.module
    }

    /// Opens a lane: it allocates its queue; the lane closes when it drops.
    ///
    /// # Errors
    ///
    /// `task.lane_table_full`, `task.stopping`.
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError> {
        self.opener.open_lane(spec)
    }

    /// Starts a dedicated thread, listed under the name of the module: after its stop, the
    /// host asks it to stop if the module did not.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` past `task.max_dedicated_threads`; `task.thread_spawn_failed`.
    pub fn spawn_dedicated(
        &self,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        self.opener.spawn_dedicated_for(self.module, spec, body)
    }

    /// Arms a timer under the name of the module, whatever `spec.module` says: after its stop,
    /// the host disarms it if the module did not.
    ///
    /// # Errors
    ///
    /// `task.timer_table_full`, `task.timer_period_invalid`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        self.opener.arm_timer(TimerSpec {
            module: self.module,
            ..spec
        })
    }

    /// Changes the period of a timer, from its next due on. Whether it is armed; a period of
    /// zero is refused.
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool {
        self.opener.retime_timer(timer, period)
    }

    /// Disarms a timer: after the return no departure begins; one that runs ends. Whether it
    /// was armed.
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool {
        self.opener.disarm_timer(timer)
    }

    /// Posts a task of fixed payload, on the global shelf of `band`: it runs once, and never
    /// supposes its module still running.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.queue_full`, `task.stopping`.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        self.opener.spawn_fixed(kind, payload, band)
    }
}

impl core::fmt::Debug for ModuleOpener {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModuleOpener")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}
