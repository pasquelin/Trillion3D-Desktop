//! Where the threads come from, and what the scheduler knows of each (§3.11, §3.19,
//! §3.23 point 6, §3.24 point 6). The scheduler never starts a thread itself: it asks a
//! provider, chosen once by the facade — the threads of the system (`NativeThreads`), or
//! none at all (`NoThreads`), where the caller is the only participant. Each thread it
//! starts or attaches is listed with its role, the class asked and the class read back,
//! and whether it occupies a core during the frame.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::AtomicRefCell;
use t3dd_topology::{PinRefusal, ReadBack, ThreadClass};

use crate::participant::{AttachedRole, Family, ParticipantIndex, Shared, TaskError};

/// The provider of threads (§3.24 point 6): called only when a thread is made, never on the
/// path of a task.
pub trait ThreadProvider: Send + Sync {
    /// Starts a thread named `name`, with a stack of `stack_bytes`, that runs `body`.
    ///
    /// # Errors
    ///
    /// `task.thread_spawn_failed` when no thread can be started.
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError>;

    /// The threads it can give: 0 for `NoThreads`.
    fn max_threads(&self) -> u32;

    /// Whether the calling thread may block in a wait: false on the main thread of the
    /// browser, and wherever no other thread exists to end the wait.
    fn caller_may_block(&self) -> bool;
}

/// The threads of the system, by the standard library.
#[derive(Clone, Copy, Debug, Default)]
pub struct NativeThreads;

impl ThreadProvider for NativeThreads {
    #[cfg(not(target_family = "wasm"))]
    fn spawn(
        &self,
        name: &str,
        stack_bytes: usize,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(stack_bytes)
            .spawn(body)
            .map(drop)
            .map_err(|_| TaskError::ThreadSpawnFailed {
                reason: "the system refused a new thread",
            })
    }

    #[cfg(target_family = "wasm")]
    fn spawn(
        &self,
        _name: &str,
        _stack_bytes: usize,
        _body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        Err(TaskError::UnsupportedOnPlatform {
            what: "a thread of the system",
        })
    }

    fn max_threads(&self) -> u32 {
        if cfg!(target_family = "wasm") {
            0
        } else {
            u32::MAX
        }
    }

    fn caller_may_block(&self) -> bool {
        !cfg!(target_family = "wasm")
    }
}

/// No thread at all: the caller, attached as a participant, runs everything, and never
/// blocks, since nobody else could end its wait.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoThreads;

impl ThreadProvider for NoThreads {
    fn spawn(
        &self,
        _name: &str,
        _stack_bytes: usize,
        _body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), TaskError> {
        Err(TaskError::ThreadSpawnFailed {
            reason: "the provider gives no thread (zero worker threads)",
        })
    }

    fn max_threads(&self) -> u32 {
        0
    }

    fn caller_may_block(&self) -> bool {
        false
    }
}

/// Whether a thread that runs no task occupies a core during the frame (§3.19): the rule
/// of the numbers of workers takes it out of the units of the frame family.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CoreOccupancy {
    /// It works during the frame (submission to the GPU, the device of sound).
    DuringFrame,
    /// It sleeps most of the time (the entry point, the conductor).
    Sleeping,
}

/// The role of a dedicated thread (§3.11, §3.23 point 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DedicatedRole {
    /// A thread that blocks in the system for a service (the socket of the entry point).
    Service,
    /// A thread that waits for a device; `clock`: an outer clock that leads the loop.
    Peripheral {
        /// Whether the device's clock leads the loop (frame.md §3.16).
        clock: bool,
    },
}

/// What a dedicated thread is made with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DedicatedSpec {
    /// Its name (`t3dd-link-accept`…).
    pub name: &'static str,
    /// Its role.
    pub role: DedicatedRole,
    /// Its class; `None`: the setting of its role (`task.dedicated_class.*`).
    pub class: Option<ThreadClass>,
    /// Its stack; `None`: `task.stack_bytes.dedicated.<role>`.
    pub stack_bytes: Option<usize>,
    /// Whether it occupies a core during the frame.
    pub occupancy: CoreOccupancy,
}

/// What a thread of the scheduler is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThreadKind {
    /// A worker of a family.
    Worker(Family),
    /// A thread attached, of a role.
    Attached(AttachedRole),
    /// A dedicated thread, of a role.
    Dedicated(DedicatedRole),
}

/// Whether the class of a thread was taken.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThreadState {
    /// The class read back is the one asked, or cannot be read.
    Ok,
    /// The system took another class, or refused it: the thread goes on with what the
    /// system took (`task.thread.class_refused`).
    Refused,
}

/// Whether a worker was fixed to its units (`task.pin_workers`, §3.4).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PinState {
    /// Not asked: `task.pin_workers` is off, or the thread is not a worker.
    NotAsked,
    /// Placed on the units the rule gives it.
    Placed,
    /// Refused, and why: the thread runs where the system puts it.
    Refused(PinRefusal),
}

/// A thread of the scheduler, as `task.thread.list` gives it.
#[derive(Clone, PartialEq, Debug)]
pub struct ThreadRecord {
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: ThreadKind,
    /// The class asked.
    pub requested: ThreadClass,
    /// The class read back.
    pub read_back: ReadBack,
    /// Whether the class was taken.
    pub state: ThreadState,
    /// Its stack, when the scheduler made it.
    pub stack_bytes: Option<usize>,
    /// Whether it occupies a core during the frame.
    pub occupancy: CoreOccupancy,
    /// Its place among the participants, when it runs tasks.
    pub participant: Option<ParticipantIndex>,
    /// Whether it was fixed to its units.
    pub pinned: PinState,
}

/// One place of the list of threads.
struct ThreadEntry {
    record: AtomicRefCell<Option<ThreadRecord>>,
    /// Asked to stop (a dedicated thread reads it through its context).
    stop: AtomicBool,
    /// Moved each time the place is freed: a handle of an older generation reads its
    /// thread ended.
    generation: AtomicU64,
}

/// A place of the list, and the generation it was taken at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Enlisted {
    /// The place.
    pub(crate) at: usize,
    /// Its generation.
    pub(crate) generation: u64,
}

/// The list of the threads of the scheduler: a fixed table, written when a thread starts,
/// changes class or ends; read off the frame.
pub(crate) struct ThreadRegistry {
    entries: Box<[ThreadEntry]>,
}

impl ThreadRegistry {
    /// A list of `places` places.
    pub(crate) fn new(places: usize) -> Self {
        Self {
            entries: (0..places)
                .map(|_| ThreadEntry {
                    record: AtomicRefCell::new(None),
                    stop: AtomicBool::new(false),
                    generation: AtomicU64::new(0),
                })
                .collect(),
        }
    }

    /// Takes a free place for `record`.
    pub(crate) fn enlist(&self, record: ThreadRecord) -> Result<Enlisted, TaskError> {
        for (at, entry) in self.entries.iter().enumerate() {
            if let Ok(mut place) = entry.record.try_borrow_mut()
                && place.is_none()
            {
                *place = Some(record);
                entry.stop.store(false, Ordering::Release);
                return Ok(Enlisted {
                    at,
                    generation: entry.generation.load(Ordering::Acquire),
                });
            }
        }
        Err(TaskError::TooManyThreads {
            places: "the threads of the scheduler",
        })
    }

    /// Changes the record of place `at`.
    pub(crate) fn update(&self, at: usize, change: impl FnOnce(&mut ThreadRecord)) {
        if let Some(entry) = self.entries.get(at)
            && let Ok(mut place) = entry.record.try_borrow_mut()
            && let Some(record) = place.as_mut()
        {
            change(record);
        }
    }

    /// Frees place `at`: its thread ended.
    pub(crate) fn release(&self, at: usize) {
        if let Some(entry) = self.entries.get(at) {
            if let Ok(mut place) = entry.record.try_borrow_mut() {
                *place = None;
            }
            entry.generation.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Asks the thread of place `at` to stop.
    pub(crate) fn ask_stop(&self, at: usize) {
        if let Some(entry) = self.entries.get(at) {
            entry.stop.store(true, Ordering::Release);
        }
    }

    /// Whether the thread of place `at` was asked to stop.
    pub(crate) fn stop_asked(&self, at: usize) -> bool {
        self.entries
            .get(at)
            .is_none_or(|entry| entry.stop.load(Ordering::Acquire))
    }

    /// Whether the thread enlisted as `enlisted` ended.
    pub(crate) fn finished(&self, enlisted: Enlisted) -> bool {
        self.entries
            .get(enlisted.at)
            .is_none_or(|entry| entry.generation.load(Ordering::Acquire) != enlisted.generation)
    }

    /// The threads listed now: off the frame, it allocates.
    pub(crate) fn list(&self) -> Vec<ThreadRecord> {
        self.entries
            .iter()
            .filter_map(|entry| entry.record.try_borrow().ok()?.clone())
            .collect()
    }

    /// The threads listed that occupy a core during the frame (the fact
    /// `cpu.occupied_units`).
    pub(crate) fn occupying(&self) -> u32 {
        let count = self
            .entries
            .iter()
            .filter(|entry| {
                entry.record.try_borrow().ok().is_some_and(|record| {
                    record
                        .as_ref()
                        .is_some_and(|record| record.occupancy == CoreOccupancy::DuringFrame)
                })
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// The dedicated threads listed now.
    pub(crate) fn dedicated(&self) -> u32 {
        let count = self
            .entries
            .iter()
            .filter(|entry| {
                entry.record.try_borrow().ok().is_some_and(|record| {
                    record
                        .as_ref()
                        .is_some_and(|record| matches!(record.kind, ThreadKind::Dedicated(_)))
                })
            })
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

/// What a dedicated thread's body receives.
pub struct DedicatedContext {
    shared: Arc<Shared>,
    place: usize,
    name: &'static str,
}

impl DedicatedContext {
    /// Whether the thread was asked to stop: its body returns soon after.
    pub fn should_stop(&self) -> bool {
        self.shared.threads.stop_asked(self.place)
    }

    /// Its name.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

/// The handle of a dedicated thread: asks it to stop, tells whether it ended.
pub struct DedicatedThread {
    shared: Arc<Shared>,
    place: Enlisted,
}

impl DedicatedThread {
    /// Asks the thread to stop (its module stops): its body reads it by `should_stop`.
    pub fn request_stop(&self) {
        if !self.is_finished() {
            self.shared.threads.ask_stop(self.place.at);
        }
    }

    /// Whether its body returned.
    pub fn is_finished(&self) -> bool {
        self.shared.threads.finished(self.place)
    }
}

/// Starts a dedicated thread through the provider (`Scheduler::spawn_dedicated`).
pub(crate) fn spawn_dedicated(
    shared: &Arc<Shared>,
    spec: DedicatedSpec,
    body: Box<dyn FnOnce(&DedicatedContext) + Send>,
) -> Result<DedicatedThread, TaskError> {
    if shared.threads.dedicated() >= shared.tunables.max_dedicated() {
        return Err(TaskError::TooManyThreads {
            places: "the dedicated threads (`task.max_dedicated_threads`)",
        });
    }
    let class = spec.class.unwrap_or(match spec.role {
        DedicatedRole::Service => shared.config_classes.dedicated,
        DedicatedRole::Peripheral { clock: false } => shared.config_classes.peripheral,
        DedicatedRole::Peripheral { clock: true } => shared.config_classes.peripheral_clock,
    });
    let stack_bytes = spec.stack_bytes.unwrap_or(shared.stack_bytes_dedicated);
    let enlisted = shared.threads.enlist(ThreadRecord {
        name: spec.name.to_owned(),
        kind: ThreadKind::Dedicated(spec.role),
        requested: class,
        read_back: ReadBack::NotReadable,
        state: ThreadState::Ok,
        stack_bytes: Some(stack_bytes),
        occupancy: spec.occupancy,
        participant: None,
        pinned: PinState::NotAsked,
    })?;
    let place = enlisted.at;
    let context = DedicatedContext {
        shared: Arc::clone(shared),
        place,
        name: spec.name,
    };
    let spawned = shared.provider.spawn(
        spec.name,
        stack_bytes,
        Box::new(move || {
            crate::participant::take_class(&context.shared, place, class);
            body(&context);
            context.shared.threads.release(context.place);
        }),
    );
    if let Err(error) = spawned {
        shared.threads.release(place);
        return Err(error);
    }
    Ok(DedicatedThread {
        shared: Arc::clone(shared),
        place: enlisted,
    })
}
