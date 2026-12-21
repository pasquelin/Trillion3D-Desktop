//! Where the threads come from, and what the scheduler knows of each (§3.11, §3.19,
//! §3.23 point 6, §3.24 point 6). The scheduler never starts a thread itself: it asks a
//! provider, chosen once by the facade — the threads of the system (`NativeThreads`), or
//! none at all (`NoThreads`), where the caller is the only participant. Each thread it
//! starts or attaches is listed with its role, the class asked and the class read back,
//! and whether it occupies a core during the frame.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::Thread;

use t3dd_base::ModuleName;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_topology::{ClassRefusal, PinRefusal, ReadBack, ThreadClass, current_thread_class};

use crate::fixed::TaskPayload;
use crate::participant::{AttachedRole, Family, ParticipantIndex, Shared, TaskError};
use crate::priming::{Priming, PrimingKind, PrimingSpec};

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
    /// It runs during the image, at the lowest priority, and yields to every worker: a helper of
    /// preparation in play (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 5 (c)). Not counted among the
    /// threads that occupy a core (`cpu.occupied_units`): the default `off` of the mode of play
    /// and the measure that turns a mode on hold it.
    Yielding,
}

/// The role of a dedicated thread (§3.11, §3.23 point 6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DedicatedRole {
    /// A thread that blocks in the system for a service (the socket of the entry point).
    Service,
    /// A thread that waits for a device; `clock`: an outer clock that leads the loop.
    Peripheral {
        /// Whether the device's clock leads the loop (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md §3.16).
        clock: bool,
    },
}

impl DedicatedRole {
    /// Fixed (structure): every role, in the order of their places in the tables kept per
    /// role (`index`).
    pub const ALL: [DedicatedRole; 3] = [
        Self::Service,
        Self::Peripheral { clock: false },
        Self::Peripheral { clock: true },
    ];

    /// The roles: the length of every table kept per role.
    pub const COUNT: usize = Self::ALL.len();

    /// Its place in `ALL` and in every table kept per role: a `match` without a joker, so
    /// that a role added fails to build here (a test keeps it in accord with `ALL`).
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Service => SERVICE_PLACE,
            Self::Peripheral { clock: false } => PERIPHERAL_PLACE,
            Self::Peripheral { clock: true } => PERIPHERAL_CLOCK_PLACE,
        }
    }
}

/// Fixed (structure): the place of the role of service in the tables kept per role.
const SERVICE_PLACE: usize = 0;
/// Fixed (structure): the place of the role of a device.
const PERIPHERAL_PLACE: usize = 1;
/// Fixed (structure): the place of the role of a device whose clock leads the loop.
const PERIPHERAL_CLOCK_PLACE: usize = 2;

/// What a dedicated thread is made with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DedicatedSpec {
    /// Its name (`t3dd-link-accept`…).
    pub name: &'static str,
    /// Its role.
    pub role: DedicatedRole,
    /// Its class; `None`: the setting of its role (`task.dedicated_class.*`). For a thread that
    /// works for a person who waits (`waited`), a floor only.
    pub class: Option<ThreadClass>,
    /// Whether it works for a person who waits (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, amendment 57 of the
    /// scheduler): it is then born at the highest of `task.waited_class`, of `class` when given,
    /// and of the class of the thread that makes it, that one taken at `critical` at most — a
    /// dedicated thread is never born real-time unless a setting chose it.
    pub waited: bool,
    /// Its stack; `None`: `task.stack_bytes.dedicated.<role>`.
    pub stack_bytes: Option<usize>,
    /// Whether it occupies a core during the frame.
    pub occupancy: CoreOccupancy,
}

impl DedicatedSpec {
    /// A thread of service named `name`, which sleeps at rest: its class and its stack those
    /// its settings give. The name says the occupation at each call; a thread that occupies a
    /// core during the frame writes its spec in full.
    pub const fn sleeping_service(name: &'static str) -> Self {
        Self {
            name,
            role: DedicatedRole::Service,
            class: None,
            waited: false,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        }
    }
}

/// Fixed (system): the class of a thread the engine never posed, where the system does not read
/// it back (every system but Apple's and Android): the level a new thread starts at, which the
/// tables of the engine read as `prompt` (under Linux, the niceness 0). An assumption, not a
/// reading: a thread whose class was changed outside the engine is not seen (amendment 57 of the
/// scheduler, point 2).
const UNREAD_CLASS: ThreadClass = ThreadClass::Prompt;

/// The class of the calling thread, for a thread it makes for a person who waits: the one the
/// engine posed on it (or the system read back after a refusal), else the one the system reads,
/// else `UNREAD_CLASS`; at `critical` at most, so that no dedicated thread is born real-time but
/// by a setting.
fn maker_class() -> ThreadClass {
    let class = crate::participant::posed_class_here()
        .or_else(|| match current_thread_class() {
            ReadBack::Exact(class) | ReadBack::Differs(class) => Some(class),
            ReadBack::NotReadable => None,
        })
        .unwrap_or(UNREAD_CLASS);
    core::cmp::min_by_key(class, ThreadClass::Critical, |class| class.priority())
}

/// The class of a dedicated thread of `spec` made now by the calling thread, its role giving
/// `role_class`: for a thread that works for a person who waits, the highest of `waited_class`,
/// of the class of the spec and of the class of the maker (`maker_class`); else the class of the
/// spec, or that of its role.
fn dedicated_class(
    spec: &DedicatedSpec,
    role_class: ThreadClass,
    waited_class: ThreadClass,
) -> ThreadClass {
    if !spec.waited {
        return spec.class.unwrap_or(role_class);
    }
    let higher = |one: ThreadClass, other: ThreadClass| {
        core::cmp::max_by_key(one, other, |class| class.priority())
    };
    higher(
        higher(waited_class, spec.class.unwrap_or(waited_class)),
        maker_class(),
    )
}

/// What a thread of the scheduler is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ThreadKind {
    /// A worker of a family.
    Worker(Family),
    /// A waited worker of the service family, at `task.waited_class` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
    /// amendment 42): role `waited`.
    WaitedWorker,
    /// A thread attached, of a role.
    Attached(AttachedRole),
    /// A dedicated thread, of a role.
    Dedicated(DedicatedRole),
    /// The thread of the timekeeper, which sleeps until the deadline of the keeper of time and
    /// fires what is due then.
    Timekeeper,
    /// A helper of preparation of a set (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4): no worker, no
    /// dedicated thread, not counted against `task.max_dedicated_threads`.
    Preparation(crate::preparation::HelperSet),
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
    /// Not asked: `task.pin_workers` is off, or the thread is not a worker; a worker placed
    /// before runs again on every unit the process may use.
    NotAsked,
    /// Placed on the units the rule gives it.
    Placed,
    /// Refused, and why: the thread runs where the system puts it.
    Refused(PinRefusal),
    /// Placed before, and the system refused to move it — to the units of a new rule, or
    /// back to every unit: it stays on the units it had.
    ReleaseRefused(PinRefusal),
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
    /// The timer slack asked for it was refused (amendment 23 point 6): kept apart from the
    /// state of its class, which a later change of class never clears.
    pub slack_refused: bool,
    /// Why the system refused the class asked, when it said (amendment 25 point 4).
    pub refusal: Option<ClassRefusal>,
    /// The class taken instead of a real-time class of sound refused
    /// (`task.realtime_audio_fallback_class`).
    pub fallback: Option<ThreadClass>,
}

/// A place of the list, and the generation it was taken at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Enlisted {
    /// The place.
    pub(crate) at: usize,
    /// Its generation.
    pub(crate) generation: u64,
}

/// The most dedicated threads: the high bound of `task.max_dedicated_threads`, read from its
/// declaration. The list is sized for it, so that the setting takes effect at once, without
/// growing.
pub(crate) fn most_dedicated_threads() -> usize {
    let most = *crate::commands::TaskSettings::MAX_DEDICATED_THREADS_RANGE.end();
    usize::try_from(most).unwrap_or(usize::MAX)
}

/// The life of a module that opened a thread: the module, and the number of its switch-on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskOwner {
    /// The module.
    pub module: ModuleName,
    /// The number of its life: each switch-on of the module has its own, rising.
    pub instance: u32,
}

/// What is kept beside the record of a dedicated thread: the name it was given, who opened it,
/// and its index among the threads of that name (a window, an output, a device).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Opened {
    /// The name of its spec; empty for a thread that is not dedicated.
    pub(crate) name: &'static str,
    /// The life of the module that opened it, when one did.
    pub(crate) owner: Option<TaskOwner>,
    /// Its index, when it was opened as one of several of the same name.
    pub(crate) index: Option<u32>,
}

/// A thread listed: its record, and beside it, under the same lock, what opened it and the
/// thread that waits for its end, when one does (`DedicatedThread::wait_end`).
struct Listed {
    record: ThreadRecord,
    opened: Opened,
    /// The classes whose refusal was said for this thread, one bit per rank in
    /// `ThreadClass::ALL` (amendment 55 of the scheduler): said once per thread and per class.
    said_refused: u8,
    waits_for_end: Option<Thread>,
}

// The mask of the classes said refused holds one bit per class.
const _: () = assert!(ThreadClass::ALL.len() <= u8::BITS as usize);

/// The list of the threads of the scheduler (amendment 6, point 1): a fixed table under an
/// ordinary lock, which serves only off the frame — a thread that starts, changes class or
/// place, or ends; the commands that read it. Whether a dedicated thread was asked to stop,
/// and whether it ended, are atomics of its place, read without the lock. The word of the
/// stop holds one more than the latest generation a stop was asked for, kept by a maximum: a
/// stop asked late for a thread that ended neither reaches the thread that takes its place
/// nor erases a stop asked for it.
pub(crate) struct ThreadRegistry {
    records: Mutex<Box<[Option<Listed>]>>,
    stops: Box<[AtomicU64]>,
    /// Moved, under the lock, each time a place is freed: a handle of an older generation
    /// reads its thread ended.
    generations: Box<[AtomicU64]>,
}

impl ThreadRegistry {
    /// A list of `places` places.
    pub(crate) fn new(places: usize) -> Self {
        Self {
            records: Mutex::new((0..places).map(|_| None).collect()),
            stops: (0..places).map(|_| AtomicU64::new(0)).collect(),
            generations: (0..places).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    /// Takes a free place for `record`.
    pub(crate) fn enlist(&self, record: ThreadRecord) -> Result<Enlisted, TaskError> {
        let mut records = self.records.locked();
        self.take_free(
            &mut records,
            Listed {
                record,
                opened: Opened::default(),
                said_refused: 0,
                waits_for_end: None,
            },
        )
    }

    /// Takes a free place for the dedicated thread `record`, with what opened it beside it,
    /// unless `most` dedicated threads are listed already. The count and the taking happen
    /// under the same lock: two openings at once never pass the bound together.
    fn enlist_dedicated(
        &self,
        record: ThreadRecord,
        opened: Opened,
        most: u32,
    ) -> Result<Enlisted, TaskError> {
        let mut records = self.records.locked();
        let dedicated = records
            .iter()
            .flatten()
            .filter(|listed| matches!(listed.record.kind, ThreadKind::Dedicated(_)))
            .count();
        if dedicated >= usize::try_from(most).unwrap_or(usize::MAX) {
            return Err(TaskError::TooManyThreads {
                places: t3dd_base::joined_text!(
                    "the dedicated threads (`",
                    crate::TaskSettings::MAX_DEDICATED_THREADS_NAME,
                    "`)"
                ),
            });
        }
        self.take_free(
            &mut records,
            Listed {
                record,
                opened,
                said_refused: 0,
                waits_for_end: None,
            },
        )
    }

    /// Puts `listed` in the first free place of `records`, the lock held by the caller.
    fn take_free(
        &self,
        records: &mut [Option<Listed>],
        listed: Listed,
    ) -> Result<Enlisted, TaskError> {
        let (at, place) = records
            .iter_mut()
            .enumerate()
            .find(|(_, place)| place.is_none())
            .ok_or(TaskError::TooManyThreads {
                places: t3dd_base::joined_text!(
                    "the threads of the scheduler (`",
                    crate::TaskThreadsSettings::PER_PLACE_NAME,
                    "`)"
                ),
            })?;
        *place = Some(listed);
        Ok(Enlisted {
            at,
            generation: self
                .generations
                .get(at)
                .map_or(0, |generation| generation.load(Ordering::Acquire)),
        })
    }

    /// Changes the record of place `at`.
    pub(crate) fn update(&self, at: usize, change: impl FnOnce(&mut ThreadRecord)) {
        self.update_said(at, |record, _| change(record));
    }

    /// Changes the record of place `at`, with the classes whose refusal was said for its thread
    /// (`Listed::said_refused`); nothing when the place is free.
    pub(crate) fn update_said(&self, at: usize, change: impl FnOnce(&mut ThreadRecord, &mut u8)) {
        if let Some(listed) = self.records.locked().get_mut(at).and_then(Option::as_mut) {
            change(&mut listed.record, &mut listed.said_refused);
        }
    }

    /// Frees place `at`: its thread ended. Its generation moves first, under the lock; the
    /// thread that waits for its end, if one does, is woken once the place is free.
    pub(crate) fn release(&self, at: usize) {
        let mut records = self.records.locked();
        let waits = match (records.get_mut(at), self.generations.get(at)) {
            (Some(place), Some(generation)) => {
                generation.fetch_add(1, Ordering::AcqRel);
                place.take().and_then(|listed| listed.waits_for_end)
            }
            _ => None,
        };
        drop(records);
        if let Some(waits) = waits {
            waits.unpark();
        }
    }

    /// Notes the calling thread as the one that waits for the end of the thread `enlisted`, while
    /// that thread still holds its place. Under the lock `release` takes: a thread noted is
    /// always woken by the release that follows.
    fn wait_for_end_of(&self, enlisted: Enlisted) {
        // Taken before the lock: nothing more is done under it than the note.
        let waiter = std::thread::current();
        let mut records = self.records.locked();
        if self.finished(enlisted) {
            return;
        }
        if let Some(listed) = records.get_mut(enlisted.at).and_then(Option::as_mut) {
            listed.waits_for_end = Some(waiter);
        }
    }

    /// Asks the thread enlisted as `enlisted` to stop: a thread of a later generation in the
    /// same place does not read it.
    pub(crate) fn ask_stop(&self, enlisted: Enlisted) {
        if let Some(stop) = self.stops.get(enlisted.at) {
            stop.fetch_max(enlisted.generation.saturating_add(1), Ordering::AcqRel);
        }
    }

    /// Whether the thread enlisted as `enlisted` was asked to stop.
    pub(crate) fn stop_asked(&self, enlisted: Enlisted) -> bool {
        self.stops.get(enlisted.at).is_none_or(|stop| {
            stop.load(Ordering::Acquire) == enlisted.generation.saturating_add(1)
        })
    }

    /// Calls `each` under the lock for every thread still listed of the life `owner`, as it was
    /// enlisted, with its static name and whether it was asked to stop. Off the frame.
    fn each_owned(&self, owner: TaskOwner, mut each: impl FnMut(Enlisted, &'static str, bool)) {
        let records = self.records.locked();
        for (at, listed) in records.iter().enumerate() {
            let Some(listed) = listed else {
                continue;
            };
            if listed.opened.owner != Some(owner) {
                continue;
            }
            let generation = self
                .generations
                .get(at)
                .map_or(0, |generation| generation.load(Ordering::Acquire));
            let enlisted = Enlisted { at, generation };
            each(enlisted, listed.opened.name, self.stop_asked(enlisted));
        }
    }

    /// The threads still listed of the module `module` opened by a life before
    /// `before_instance`. Off the frame: one walk of the list, under its lock.
    pub(crate) fn alive_before(&self, module: ModuleName, before_instance: u32) -> u32 {
        let count =
            self.records
                .locked()
                .iter()
                .flatten()
                .filter(|listed| {
                    listed.opened.owner.is_some_and(|owner| {
                        owner.module == module && owner.instance < before_instance
                    })
                })
                .count();
        t3dd_base::saturated_u32(count)
    }

    /// Whether the thread enlisted as `enlisted` ended: one read, without the lock.
    pub(crate) fn finished(&self, enlisted: Enlisted) -> bool {
        self.generations
            .get(enlisted.at)
            .is_none_or(|generation| generation.load(Ordering::Acquire) != enlisted.generation)
    }

    /// The threads listed now: off the frame, it allocates.
    pub(crate) fn list(&self) -> Vec<ThreadRecord> {
        self.records
            .locked()
            .iter()
            .flatten()
            .map(|listed| listed.record.clone())
            .collect()
    }

    /// The threads listed, each with its place in the list — the place a refusal of class
    /// names (`task.thread.class_refused`) — and what opened it.
    pub(crate) fn list_with_places(&self) -> Vec<(usize, ThreadRecord, Opened)> {
        self.records
            .locked()
            .iter()
            .enumerate()
            .filter_map(|(place, listed)| {
                listed
                    .as_ref()
                    .map(|listed| (place, listed.record.clone(), listed.opened))
            })
            .collect()
    }

    /// The threads listed whose record passes `test`.
    fn count_where(&self, test: impl Fn(&ThreadRecord) -> bool) -> u32 {
        let count = self
            .records
            .locked()
            .iter()
            .flatten()
            .filter(|listed| test(&listed.record))
            .count();
        t3dd_base::saturated_u32(count)
    }

    /// The threads listed that occupy a core during the frame (the fact
    /// `cpu.occupied_units`).
    pub(crate) fn occupying(&self) -> u32 {
        self.count_where(|record| record.occupancy == CoreOccupancy::DuringFrame)
    }

    /// The threads listed whose class the system refused now (`task.status`, amendment 55 of
    /// the scheduler).
    pub(crate) fn refused(&self) -> u32 {
        self.count_where(|record| record.state == ThreadState::Refused)
    }
}

/// What a dedicated thread's body receives: the generation of its place, which its stop is
/// read against, its name, its index, and the module that opened it.
///
/// The body receives it by reference, for the time of its call, and cannot clone it: nothing
/// kept beyond the body — a value of the module, a node of a step — reaches it, so a priming
/// enlisted through it is enlisted on this thread, never inside a batch
/// (`dedicated_context_cannot_leave_its_body`):
///
/// ```compile_fail,E0521
/// use t3dd_tasks::{DedicatedContext, DedicatedSpec, TaskOpener};
///
/// // A body that sends its context away, to be used after it returns.
/// fn leave(opener: &TaskOpener, spec: DedicatedSpec) {
///     let (send, _receive) = std::sync::mpsc::channel::<&'static DedicatedContext>();
///     let _ = opener.spawn_dedicated(
///         spec,
///         Box::new(move |context| {
///             let _ = send.send(context);
///         }),
///     );
/// }
/// ```
///
/// Nor can the body keep a copy of it:
///
/// ```compile_fail,E0599
/// // A body that clones its context.
/// fn copy(context: &t3dd_tasks::DedicatedContext) {
///     let _kept = t3dd_tasks::DedicatedContext::clone(context);
/// }
/// ```
///
/// Nor can a reference to it reach another thread, the context not being `Sync`:
///
/// ```compile_fail,E0277
/// fn shared<T: Sync>() {}
/// shared::<t3dd_tasks::DedicatedContext>();
/// ```
///
/// Used inside its body, the same context compiles:
///
/// ```no_run
/// use t3dd_tasks::{DedicatedSpec, Priming, PrimingKind, TaskOpener, TaskPayload};
///
/// static KIND: PrimingKind = PrimingKind {
///     name: "doc.priming",
///     run: |_payload| Ok(()),
/// };
///
/// fn stay(opener: &TaskOpener, spec: DedicatedSpec) {
///     let (send, _receive) = std::sync::mpsc::channel::<Priming>();
///     let _ = opener.spawn_dedicated(
///         spec,
///         Box::new(move |context| {
///             if let Ok(priming) = context.enlist_priming(&KIND, TaskPayload([0; 4])) {
///                 let _ = send.send(priming);
///             }
///         }),
///     );
/// }
/// ```
pub struct DedicatedContext {
    shared: Arc<Shared>,
    place: Enlisted,
    name: &'static str,
    index: Option<u32>,
    /// The module that opened the thread; `NO_MODULE` when none did.
    module: ModuleName,
    /// Not `Sync`, at no cost: a reference to the context never reaches another thread, so that
    /// `pose_class` always poses on the context's own thread. `Send` still: the context goes
    /// with its body to the thread it opens.
    not_shared: core::marker::PhantomData<core::cell::Cell<()>>,
}

/// Fixed (structure): the module of a priming a thread opened by no module enlists — none. It
/// falls with the scheduler, or when its holder drops it.
const NO_MODULE: ModuleName = ModuleName("");

impl DedicatedContext {
    /// Whether the thread was asked to stop: its body returns soon after.
    pub fn should_stop(&self) -> bool {
        self.shared.threads.stop_asked(self.place)
    }

    /// Its name, as its spec gives it.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Its index among the threads of its name, when it was opened as one of several
    /// (`TaskOpener::spawn_dedicated_indexed_for`): the list shows it as `<name>-<index>`.
    pub fn index(&self) -> Option<u32> {
        self.index
    }

    /// Poses `class` on the calling thread, then reads it back, as the thread posed its first
    /// class at its opening, and writes both in the line of this context's thread in
    /// `task.thread.list`; a class refused is said once and counted (amendment 55). The calling
    /// thread is always the context's own: the context never leaves its body, and is neither
    /// `Clone` nor `Sync`, so no other thread holds it while the body runs. What a setting of the
    /// class of a thread changed while it runs asks, at a point of the body where no work waits
    /// (amendment 61). A call to the system and the lock of the list: never on a frame.
    pub fn pose_class(&self, class: ThreadClass) {
        crate::participant::take_class(&self.shared, self.place.at, class);
    }

    /// Enlists a priming task from this thread (§3.11), under the module that opened it — none
    /// for a thread opened by no module, whose enlistment falls with the scheduler. It waits for
    /// no thread to play it, only for another enlistment under way, a few writes. The thread
    /// keeps the `Priming`, or hands it to its module: dropped, it is withdrawn.
    ///
    /// # Errors
    ///
    /// `task.priming_table_full` when every case of `task.priming.max_entries` is taken, or
    /// that setting is 0; `task.stopping`.
    pub fn enlist_priming(
        &self,
        kind: &'static PrimingKind,
        payload: TaskPayload,
    ) -> Result<Priming, TaskError> {
        crate::priming::enlist(
            &self.shared,
            PrimingSpec {
                kind,
                payload,
                module: self.module,
            },
        )
    }
}

/// The context of a dedicated thread, owned by the closure the provider runs: it gives the place
/// back when it drops — the thread ended, its body returned or unwound by a panic, or the closure
/// dropped without ever running (a provider that refused it, or never ran it). A place is thus
/// always given back, and `DedicatedThread::wait_end` never waits for a body that never runs.
struct ReleaseOnEnd(DedicatedContext);

impl Drop for ReleaseOnEnd {
    fn drop(&mut self) {
        self.0.shared.threads.release(self.0.place.at);
    }
}

/// The handle of a dedicated thread: asks it to stop, tells whether it ended.
pub struct DedicatedThread {
    shared: Arc<Shared>,
    place: Enlisted,
    name: &'static str,
}

impl DedicatedThread {
    /// Asks the thread to stop (its module stops): its body reads it by `should_stop`. A
    /// thread that already ended is not touched, nor the one that took its place.
    pub fn request_stop(&self) {
        self.shared.threads.ask_stop(self.place);
    }

    /// Whether its body returned.
    pub fn is_finished(&self) -> bool {
        self.shared.threads.finished(self.place)
    }

    /// Waits, asleep in the system, until the thread gave its place back, and lets the handle
    /// go: once it returns, the place counts no more against `task.max_dedicated_threads`. A
    /// body dropped without running gives its place back as it drops, so the wait ends then
    /// too; a body that never returns is waited for ever: wait only for a body that returns by
    /// itself. Off the frame, never in a task of an image.
    pub fn wait_end(self) {
        self.shared.threads.wait_for_end_of(self.place);
        while !self.is_finished() {
            std::thread::park();
        }
    }

    /// A watch of the same thread, which one may keep apart from this handle.
    pub fn watch(&self) -> ThreadWatch {
        ThreadWatch::of(&self.shared, self.place, self.name)
    }
}

/// A watch of a dedicated thread, clonable: whether it ended, whether it was asked to stop,
/// and the stop itself. It reads the same thread as its handle, never the one that takes its
/// place after it ends. It holds the shared state of the scheduler weakly: a watch kept never
/// keeps the scheduler alive, and once its state is gone the thread reads ended, never asked,
/// and a stop does nothing.
#[derive(Clone)]
pub struct ThreadWatch {
    shared: Weak<Shared>,
    place: Enlisted,
    name: &'static str,
}

impl ThreadWatch {
    /// The watch of the thread enlisted as `place` under `name`.
    fn of(shared: &Arc<Shared>, place: Enlisted, name: &'static str) -> Self {
        Self {
            shared: Arc::downgrade(shared),
            place,
            name,
        }
    }

    /// The name of the thread, as its spec gives it.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Whether its body returned; true once the state of the scheduler is gone.
    pub fn is_finished(&self) -> bool {
        self.shared
            .upgrade()
            .is_none_or(|shared| shared.threads.finished(self.place))
    }

    /// Whether it was asked to stop; false once the state of the scheduler is gone.
    pub fn stop_requested(&self) -> bool {
        self.shared
            .upgrade()
            .is_some_and(|shared| shared.threads.stop_asked(self.place))
    }

    /// Asks it to stop: its body reads it by `should_stop`. Nothing once the state of the
    /// scheduler is gone.
    pub fn request_stop(&self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.threads.ask_stop(self.place);
        }
    }
}

impl core::fmt::Debug for ThreadWatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ThreadWatch")
            .field("name", &self.name)
            .field("place", &self.place.at)
            .field("generation", &self.place.generation)
            .finish_non_exhaustive()
    }
}

/// Closes the threads the life `owner` of a module opened and that still run: each one not
/// asked to stop is asked now and counted in `asked`; a watch of each one, asked by its module
/// or here, goes to `still_running`. The threads of its other lives are left as they are. Off
/// the frame: one walk of the list, under its lock; no allocation while `still_running` has
/// room.
pub(crate) fn close_owned_threads(
    shared: &Arc<Shared>,
    owner: TaskOwner,
    asked: &mut u32,
    still_running: &mut Vec<ThreadWatch>,
) {
    shared
        .threads
        .each_owned(owner, |enlisted, name, already_asked| {
            if !already_asked {
                shared.threads.ask_stop(enlisted);
                *asked = asked.saturating_add(1);
            }
            still_running.push(ThreadWatch::of(shared, enlisted, name));
        });
}

/// Starts a dedicated thread through the provider (`Scheduler::spawn_dedicated`).
pub(crate) fn spawn_dedicated(
    shared: &Arc<Shared>,
    spec: DedicatedSpec,
    body: Box<dyn FnOnce(&DedicatedContext) + Send>,
) -> Result<DedicatedThread, TaskError> {
    spawn_dedicated_for(shared, None, None, spec, body)
}

/// Starts a dedicated thread through the provider, listed as opened by the life `owner` of a
/// module and with an index when they are given (`TaskOpener::spawn_dedicated_for`,
/// `TaskOpener::spawn_dedicated_indexed_for`). An index shows in the list as `<name>-<index>`;
/// the system is given the name of the spec, which bounds its length.
pub(crate) fn spawn_dedicated_for(
    shared: &Arc<Shared>,
    owner: Option<TaskOwner>,
    index: Option<u32>,
    spec: DedicatedSpec,
    body: Box<dyn FnOnce(&DedicatedContext) + Send>,
) -> Result<DedicatedThread, TaskError> {
    // Acquire: pairs with the write of the stop, as for a lane or a timer; once the stop is
    // seen, no thread opens on a scheduler that no longer serves.
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    let rules = *shared.creation.locked();
    // The setting of its own role, never that of another (amendment 26 point 10).
    let role = spec.role.index();
    let class = dedicated_class(
        &spec,
        rules.dedicated_classes[role],
        shared.tunables.waited_class(),
    );
    let stack_bytes = spec.stack_bytes.unwrap_or(rules.dedicated_stacks[role]);
    let enlisted = shared.threads.enlist_dedicated(
        ThreadRecord {
            name: index.map_or_else(
                || spec.name.to_owned(),
                |index| format!("{}-{index}", spec.name),
            ),
            kind: ThreadKind::Dedicated(spec.role),
            requested: class,
            read_back: ReadBack::NotReadable,
            state: ThreadState::Ok,
            stack_bytes: Some(stack_bytes),
            occupancy: spec.occupancy,
            participant: None,
            pinned: PinState::NotAsked,
            slack_refused: false,
            refusal: None,
            fallback: None,
        },
        Opened {
            name: spec.name,
            owner,
            index,
        },
        shared.tunables.max_dedicated(),
    )?;
    let context = ReleaseOnEnd(DedicatedContext {
        shared: Arc::clone(shared),
        place: enlisted,
        name: spec.name,
        index,
        module: owner.map_or(NO_MODULE, |owner| owner.module),
        not_shared: core::marker::PhantomData,
    });
    // The place is given back as the closure drops (`ReleaseOnEnd`): after the body, returned
    // or unwound by a panic, which is not caught — the thread dies, its place and its count
    // return —, or, never run, wherever the provider drops it, a refusal included.
    shared.provider.spawn(
        spec.name,
        stack_bytes,
        Box::new(move || {
            context.0.pose_class(class);
            // Its body may call a command during an image: nothing is left to make there.
            t3dd_command::prime_this_thread();
            body(&context.0);
        }),
    )?;
    Ok(DedicatedThread {
        shared: Arc::clone(shared),
        place: enlisted,
        name: spec.name,
    })
}

#[cfg(test)]
mod enlist_tests {
    use t3dd_topology::{ReadBack, ThreadClass};

    use super::{
        CoreOccupancy, DedicatedRole, Opened, PinState, ThreadKind, ThreadRecord, ThreadRegistry,
        ThreadState,
    };
    use crate::participant::{Family, TaskError};

    /// A record of the kind `kind`.
    fn record(kind: ThreadKind) -> ThreadRecord {
        ThreadRecord {
            name: String::from("test-thread"),
            kind,
            requested: ThreadClass::Standard,
            read_back: ReadBack::NotReadable,
            state: ThreadState::Ok,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
            participant: None,
            pinned: PinState::NotAsked,
            slack_refused: false,
            refusal: None,
            fallback: None,
        }
    }

    /// Whether `taken` is the refusal of the bound of the dedicated threads.
    fn past_the_bound(taken: Result<super::Enlisted, TaskError>) -> bool {
        matches!(taken, Err(TaskError::TooManyThreads { places })
            if places.contains(crate::TaskSettings::MAX_DEDICATED_THREADS_NAME))
    }

    /// The bound of the dedicated threads is read where their place is taken: one taking past
    /// it is refused, while a free place remains; a thread that is not dedicated does not
    /// count; a place given back counts no more.
    #[test]
    fn a_dedicated_place_is_refused_past_its_bound_where_it_is_taken() {
        let registry = ThreadRegistry::new(4);
        let dedicated = || record(ThreadKind::Dedicated(DedicatedRole::Service));
        let worker = registry.enlist(record(ThreadKind::Worker(Family::Service)));
        assert!(worker.is_ok(), "a worker takes a place");
        let first = match registry.enlist_dedicated(dedicated(), Opened::default(), 1) {
            Ok(first) => first,
            Err(error) => panic!("the first dedicated thread is refused: {error}"),
        };
        assert!(
            past_the_bound(registry.enlist_dedicated(dedicated(), Opened::default(), 1)),
            "a second dedicated thread passed a bound of one"
        );
        registry.release(first.at);
        assert!(
            registry
                .enlist_dedicated(dedicated(), Opened::default(), 1)
                .is_ok(),
            "a place given back still counts"
        );
    }
}

/// The wait of the tests the dedicated threads of the tests take.
#[cfg(test)]
use crate::participant::until;

/// The dedicated threads of the tests, shared with the tests beside the crate.
#[cfg(test)]
#[path = "../tests/thread_bodies/mod.rs"]
mod thread_bodies;

/// The topology of the tests: one level of the cores of the tests.
#[cfg(test)]
fn test_cores() -> t3dd_topology::CpuTopology {
    t3dd_topology::test_support::one_level_machine(t3dd_topology::test_support::TEST_CORES)
}

/// A scheduler of `config`, started on the topology of the tests.
#[cfg(test)]
fn started_on_test_cores(config: &crate::SchedulerConfig) -> Result<crate::Scheduler, TaskError> {
    crate::Scheduler::start(config, &test_cores())
}

#[cfg(test)]
mod stop_tests {
    use super::DedicatedSpec;
    use super::thread_bodies::{ended, until_asked, until_released};
    use crate::{Scheduler, SchedulerConfig, TaskError};
    use t3dd_topology::ThreadClass;

    /// A dedicated thread poses another class on itself in its body (amendment 61): its line of
    /// `task.thread.list` says the class asked then, never the class of its opening. Fault seen
    /// failing: a body that cannot pose its class (the list saying `standard` still).
    #[test]
    fn a_dedicated_thread_poses_another_class_in_its_body() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = super::started_on_test_cores(&config)?;
        let checked = (|| {
            let opener = scheduler.task_opener();
            let posed = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
            let seen = std::sync::Arc::clone(&posed);
            let (release, released) = std::sync::mpsc::channel::<()>();
            let spec = DedicatedSpec {
                class: Some(ThreadClass::Standard),
                ..DedicatedSpec::sleeping_service("test-reposed")
            };
            let thread = opener.spawn_dedicated(
                spec,
                Box::new(move |context| {
                    context.pose_class(ThreadClass::Economy);
                    posed.store(true, core::sync::atomic::Ordering::Release);
                    let _ = released.recv();
                }),
            )?;
            let was_posed = super::until(|| seen.load(core::sync::atomic::Ordering::Acquire));
            let asked = scheduler
                .thread_list()
                .into_iter()
                .find(|record| record.name == "test-reposed")
                .map(|record| record.requested);
            drop(release);
            assert!(ended(&thread), "the thread ends");
            assert!(was_posed, "the body posed its class");
            assert_eq!(asked, Some(ThreadClass::Economy));
            Ok(())
        })();
        let _ = scheduler.stop();
        checked
    }

    /// The word of the stop of a place only rises, and each thread reads it against its own
    /// generation, in every order of the race: the first thread of a place is born not asked; a
    /// thread asked, then ended, leaves its successor in the same place not asked; a stop asked
    /// late for an ended thread, before the stop of its successor, does not stop the successor,
    /// and, after it, does not erase it. Each successor is checked to sit in the place of the
    /// thread before it.
    #[test]
    fn stop_requests_in_every_order_reach_only_their_thread() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = super::started_on_test_cores(&config)?;
        let opener = scheduler.task_opener();
        let (release, body) = until_released();
        let first = opener.spawn_dedicated(DedicatedSpec::sleeping_service("test-first"), body)?;
        assert!(
            !first.watch().stop_requested(),
            "the first thread of a place was born asked to stop"
        );
        first.request_stop();
        assert!(first.watch().stop_requested());
        drop(release);
        assert!(ended(&first));

        let (release, body) = until_released();
        let second =
            opener.spawn_dedicated(DedicatedSpec::sleeping_service("test-second"), body)?;
        assert_eq!(second.place.at, first.place.at, "another place was taken");
        assert!(
            !second.watch().stop_requested(),
            "the stop of the thread before reached the one in its place"
        );
        drop(release);
        assert!(ended(&second));

        let successor = opener.spawn_dedicated(
            DedicatedSpec::sleeping_service("test-successor"),
            until_asked(),
        )?;
        assert_eq!(
            successor.place.at, first.place.at,
            "another place was taken"
        );
        first.request_stop();
        second.watch().request_stop();
        assert!(
            !successor.watch().stop_requested(),
            "a late stop of an ended thread reached the one in its place"
        );
        assert!(!successor.is_finished());
        successor.request_stop();
        first.request_stop();
        second.request_stop();
        assert!(
            successor.watch().stop_requested(),
            "a late stop of an ended thread erased the stop of the one in its place"
        );
        assert!(ended(&successor));
        let _ = scheduler.stop();
        Ok(())
    }

    /// Fixed (test): how long the thread of the test of `wait_end` holds its place once the wait
    /// began, so that a wait that returns before the end would be seen.
    const HELD_MS: u64 = 50;

    /// `wait_end` returns only once the thread gave its place back (amendment 57): one
    /// dedicated thread allowed, the wait begins while the thread runs, and the next thread then
    /// takes the place at once. Fault seen failing: a `wait_end` that returns at once, the next
    /// thread refused (`task.too_many_threads`).
    #[test]
    fn a_wait_for_the_end_returns_once_the_place_is_given_back() -> Result<(), TaskError> {
        let config = SchedulerConfig {
            max_dedicated_threads: 1,
            ..SchedulerConfig::for_tests(1, 1)
        };
        let scheduler = super::started_on_test_cores(&config)?;
        let opener = scheduler.task_opener();
        let (release, body) = until_released();
        let held = opener.spawn_dedicated(DedicatedSpec::sleeping_service("test-held"), body)?;
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(core::time::Duration::from_millis(HELD_MS));
            drop(release);
        });
        held.wait_end();
        let next = opener.spawn_dedicated(
            DedicatedSpec::sleeping_service("test-next"),
            Box::new(|_| {}),
        )?;
        next.wait_end();
        assert!(releaser.join().is_ok());
        let _ = scheduler.stop();
        Ok(())
    }

    /// Fixed (test): the name of the dedicated thread whose body the provider of the test drops
    /// without running it.
    const NEVER_RUN: &str = "test-never-run";

    /// The threads of the system, but for the dedicated thread `NEVER_RUN`, whose body it drops
    /// without running it, as a provider that holds it and lets it go.
    struct DropsOneBody;

    impl super::ThreadProvider for DropsOneBody {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            if name == NEVER_RUN {
                drop(body);
                return Ok(());
            }
            super::NativeThreads.spawn(name, stack_bytes, body)
        }

        fn max_threads(&self) -> u32 {
            super::NativeThreads.max_threads()
        }

        fn caller_may_block(&self) -> bool {
            super::NativeThreads.caller_may_block()
        }
    }

    /// A body dropped without running gives its place back as it drops, so `wait_end` never waits
    /// for it (amendment 57): the wait ends, and the next thread takes the place. Fault seen
    /// failing: the release made inside the body, the wait never ending.
    #[test]
    fn a_body_that_never_runs_gives_its_place_back() -> Result<(), TaskError> {
        use core::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let config = SchedulerConfig {
            max_dedicated_threads: 1,
            ..SchedulerConfig::for_tests(1, 1)
        };
        let scheduler =
            Scheduler::start_with(&config, &super::test_cores(), Box::new(DropsOneBody))?;
        let opener = scheduler.task_opener();
        let dropped =
            opener.spawn_dedicated(DedicatedSpec::sleeping_service(NEVER_RUN), Box::new(|_| {}))?;
        let ended = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&ended);
        let waiter = std::thread::spawn(move || {
            dropped.wait_end();
            seen.store(true, Ordering::Release);
        });
        assert!(
            crate::participant::until(|| ended.load(Ordering::Acquire)),
            "the wait for a body never run never ended"
        );
        assert!(waiter.join().is_ok());
        let next = opener.spawn_dedicated(
            DedicatedSpec::sleeping_service("test-next"),
            Box::new(|_| {}),
        )?;
        next.wait_end();
        let _ = scheduler.stop();
        Ok(())
    }

    /// A dedicated thread that works for a person who waits is born at the highest of
    /// `task.waited_class` and of the class of its maker, that one at `critical` at most
    /// (amendment 57): a maker at `economy` gives `prompt`, the waited class; a maker at
    /// `critical` gives `critical`; a maker posed real-time gives `critical`, never real-time.
    /// The class asked is read in the list of the threads, whatever the system took. Faults seen
    /// failing: the maker taken without its bound (`fixed_realtime` asked); the waited class
    /// alone (`prompt` for the maker at `critical`).
    #[test]
    fn a_thread_for_a_waiting_person_takes_the_waited_class_never_real_time()
    -> Result<(), TaskError> {
        let config = SchedulerConfig {
            waited_class: ThreadClass::Prompt,
            ..SchedulerConfig::for_tests(1, 1)
        };
        let scheduler = super::started_on_test_cores(&config)?;
        let checked = (|| {
            for (maker, expected) in [
                (ThreadClass::Economy, ThreadClass::Prompt),
                (ThreadClass::Critical, ThreadClass::Critical),
                (ThreadClass::FixedRealtime, ThreadClass::Critical),
            ] {
                let opener = scheduler.task_opener();
                // A thread of its own, whose class the engine says posed: the maker.
                let made = std::thread::spawn(move || {
                    crate::participant::note_posed_class(maker);
                    let (release, body) = until_released();
                    let spec = DedicatedSpec {
                        waited: true,
                        ..DedicatedSpec::sleeping_service("test-waited")
                    };
                    opener
                        .spawn_dedicated(spec, body)
                        .map(|thread| (thread, release))
                })
                .join();
                // A panic of the maker is the failure of the test, as it panicked.
                let (thread, release) = match made {
                    Ok(spawned) => spawned?,
                    Err(panic) => std::panic::resume_unwind(panic),
                };
                let asked = scheduler
                    .thread_list()
                    .into_iter()
                    .find(|record| record.name == "test-waited")
                    .map(|record| record.requested);
                drop(release);
                thread.wait_end();
                assert_eq!(asked, Some(expected), "{maker:?}");
            }
            Ok(())
        })();
        // Stopped before the test returns, its result whatever it is.
        let _ = scheduler.stop();
        checked
    }
}

/// The enlistments of the tests of the crate: those of a dedicated thread, and what the tests of
/// the opener share with them.
#[cfg(test)]
pub(crate) mod priming_tests {
    use core::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;

    use t3dd_base::{ErrorCode, ModuleName};

    use super::DedicatedSpec;
    use super::thread_bodies::ended;
    use super::until;
    use crate::priming::primings_of;
    use crate::{
        Priming, PrimingKind, PrimingState, Scheduler, SchedulerConfig, TaskError, TaskOwner,
        TaskPayload,
    };

    /// The workers of frame of the scheduler of the test: each plays the enlistment once.
    const FRAME_WORKERS: u32 = 1;
    /// Its workers of service: each plays the enlistment once.
    const SERVICE_WORKERS: u32 = 1;

    /// The plays of the priming task of the module thread.
    static MODULE_PLAYS: AtomicU32 = AtomicU32::new(0);

    fn count_module_play(_payload: TaskPayload) -> Result<(), ErrorCode> {
        MODULE_PLAYS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    static MODULE_PRIMING: PrimingKind = PrimingKind {
        name: "test.thread.module_priming",
        run: count_module_play,
    };

    fn play_nothing(_payload: TaskPayload) -> Result<(), ErrorCode> {
        Ok(())
    }

    /// A priming task that does nothing.
    pub(crate) static PLAY_NOTHING: PrimingKind = PrimingKind {
        name: "test.priming.nothing",
        run: play_nothing,
    };

    /// The module of the enlistment `task` in the table of `scheduler`, when it is there.
    pub(crate) fn module_of(scheduler: &Scheduler, task: &str) -> Option<String> {
        primings_of(scheduler)
            .primings
            .into_iter()
            .find(|entry| entry.task == task)
            .map(|entry| entry.module)
    }

    /// Runs on a new dedicated thread, opened by `owner` when given, a body that enlists `kind`
    /// through its context and hands the enlistment back.
    fn enlisted_on_a_thread(
        scheduler: &Scheduler,
        owner: Option<TaskOwner>,
        kind: &'static PrimingKind,
    ) -> Result<Priming, TaskError> {
        let opener = scheduler.task_opener();
        let (send, receive) = mpsc::channel::<Result<Priming, TaskError>>();
        let body = Box::new(move |context: &super::DedicatedContext| {
            let _ = send.send(context.enlist_priming(kind, TaskPayload([0; 4])));
        });
        let thread = match owner {
            Some(owner) => opener.spawn_dedicated_for(
                owner,
                DedicatedSpec::sleeping_service("test-priming-thread"),
                body,
            )?,
            None => opener
                .spawn_dedicated(DedicatedSpec::sleeping_service("test-priming-thread"), body)?,
        };
        assert!(ended(&thread), "the thread did not end");
        receive
            .recv()
            .unwrap_or_else(|_| panic!("the thread handed nothing back"))
    }

    /// A thread opened for a life of a module enlists a priming through its context, under that
    /// module: every worker plays it, and dropped by its holder it leaves the table. A thread
    /// opened by no module enlists under no module.
    #[test]
    fn a_module_thread_enlists_a_priming() -> Result<(), TaskError> {
        let config = SchedulerConfig::for_tests(FRAME_WORKERS, SERVICE_WORKERS);
        let scheduler = super::started_on_test_cores(&config)?;
        let owner = TaskOwner {
            module: ModuleName("test.thread_module"),
            instance: 1,
        };

        let priming = enlisted_on_a_thread(&scheduler, Some(owner), &MODULE_PRIMING)?;
        assert_eq!(
            module_of(&scheduler, MODULE_PRIMING.name).as_deref(),
            Some("test.thread_module"),
            "the enlistment is not under the module of the thread"
        );
        assert!(
            until(|| priming.state() == PrimingState::Played),
            "the workers did not play it: {:?}",
            priming.state()
        );
        assert!(
            MODULE_PLAYS.load(Ordering::Relaxed) >= FRAME_WORKERS + SERVICE_WORKERS,
            "a worker missed it"
        );
        drop(priming);
        assert_eq!(
            module_of(&scheduler, MODULE_PRIMING.name),
            None,
            "a dropped enlistment stays in the table"
        );

        let lone = enlisted_on_a_thread(&scheduler, None, &PLAY_NOTHING)?;
        assert_eq!(
            module_of(&scheduler, PLAY_NOTHING.name).as_deref(),
            Some(""),
            "a thread of no module enlisted under a module"
        );
        drop(lone);
        let _ = scheduler.stop();
        Ok(())
    }
}

#[cfg(test)]
mod role_tests {
    use super::{CoreOccupancy, DedicatedRole, DedicatedSpec};

    /// A sleeping service is the spec the sites wrote by hand: of service, its class and its
    /// stack from its settings, asleep at rest. A wrong occupation would take a worker of frame
    /// away (§3.19).
    #[test]
    fn a_sleeping_service_is_a_service_that_sleeps() {
        let written = DedicatedSpec {
            name: "test-sleeper",
            role: DedicatedRole::Service,
            class: None,
            waited: false,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        assert_eq!(DedicatedSpec::sleeping_service("test-sleeper"), written);
    }

    /// The `match` of `index` in accord with `ALL`: each role at its place (amendment 26
    /// point 19 (g)).
    #[test]
    fn each_role_sits_at_its_place() {
        for (at, role) in DedicatedRole::ALL.iter().enumerate() {
            assert_eq!(role.index(), at, "{role:?}");
        }
    }
}
