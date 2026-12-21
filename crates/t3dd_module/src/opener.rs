//! What a module opens of the scheduler, and from where (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7, §4): one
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
//! A work of the background the module posts (`spawn_background`) is played by the scheduler,
//! off the frame, and its end comes back to the module at node S3
//! (`RunningModule::background_done`): the work holds neither this handle nor the outbox, which
//! are not `Sync`.
//!
//! Every thread and every timer it opens carries the name of the module in the tables of the
//! scheduler: after the stop of the module, or when its prepared value is dropped, the host
//! closes what it still holds there. A lane closes when the value that holds it drops; a task
//! of fixed payload runs once and ends: neither is followed.
//!
//! The handle is given to one life of the module, and dies with it. Each opening reads that
//! life before it opens: a life that ended opens nothing (`task.owner_revoked`). A thread, a
//! timer or a lane reads it once more after it opened: one opened while the life ended — the
//! host revoked it, then closed what it found — is closed again by the handle itself, its
//! thread asked to stop, its timer disarmed, its lane dropped, and the opening refused. An
//! ordinary opening pays these two atomic loads; a timer, one fence more between its arming
//! and the second load, which the end of a life pairs with: the walk of the timers by the host
//! and the arming of the handle cannot both miss each other.

use core::cell::Cell;
use core::marker::PhantomData;
use core::sync::atomic::{Ordering, fence};
use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode, ModuleName, NanoDuration};
use t3dd_settings::ReloadTarget;
use t3dd_tasks::{
    AttachedThread, Band, CoreOccupancy, DedicatedClass, DedicatedContext, DedicatedSpec,
    DedicatedThread, JobTraits, Lane, LaneSpec, TaskError, TaskKind, TaskOpener, TaskOwner,
    TaskPayload, TimerHandle, TimerSpec,
};

use crate::background::{
    BackgroundJob, BackgroundTicket, BackgroundWork, OnBoard, PostRefused, names,
};
use crate::codes;
use crate::depot::{LoadingDepot, LoadingDepotIntake, undeclared};
use crate::host::{ModuleBoard, drop_caught};
use crate::loading::{LoadingHold, LoadingWatch, hold_twice};

/// What a module opens of the scheduler, under its own name. Clonable and `Send`, never
/// `Sync`: the module keeps a clone in its prepared value, its running state or one of its
/// threads, never in the world.
#[derive(Clone)]
pub struct ModuleOpener {
    opener: TaskOpener,
    /// The module, and the life of it the handle was given to.
    life: TaskOwner,
    /// The board of the host, and the place of the module on it: where its service is asked.
    board: Arc<ModuleBoard>,
    place: usize,
    /// Takes `Sync` away, and nothing else: no step can hold the handle.
    not_shared: PhantomData<Cell<()>>,
}

impl ModuleOpener {
    /// The handle of the life `life` of the module at `place` on `board`, over `opener`.
    pub(crate) fn new(
        opener: TaskOpener,
        life: TaskOwner,
        board: Arc<ModuleBoard>,
        place: usize,
    ) -> Self {
        Self {
            opener,
            life,
            board,
            place,
            not_shared: PhantomData,
        }
    }

    /// Asks the service of the module: running, node S3 calls its `serve` at the next service
    /// lot of the main track; blocked, its preparation is posted again. From any thread of the
    /// module or from node S3; nothing once its life ended. A request made while it prepares is
    /// kept. A module that asks at each image pays a service lot at each image.
    pub fn request_service(&self) {
        self.board.request_service(self.place, self.life.instance);
    }

    /// Says that `target` — a resource one of the module's settings takes effect at the reload
    /// of (`ReloadTarget::Resource`), or the module itself (`ReloadTarget::Module`) — is made
    /// again with the values that waited for it (`RunningModule::settings_waiting`): node S3
    /// says it to the settings at its next lot, and the values run from the lot after. From any
    /// thread of the module or from node S3. Whether it is noted: false once the life of the
    /// handle ended, or for a target the module's settings do not declare (a scene, the host,
    /// a resource of another). The word carries the life that said it: the life is read again
    /// once it is noted, and a life that ended meanwhile takes its word back, never the word a
    /// later life said since; node S3 pushes only the words of the life that runs. No
    /// allocation, no lock.
    pub fn say_reloaded(&self, target: ReloadTarget) -> bool {
        self.board
            .say_reloaded(self.place, self.life.instance, target)
    }

    /// The board of the host, weakly: what the place of an offer tells when its value comes
    /// back.
    pub(crate) fn board(&self) -> std::sync::Weak<ModuleBoard> {
        Arc::downgrade(&self.board)
    }

    /// The board of the host, the place of the module on it, and the number of the life the
    /// handle was given to: where that life is read.
    pub(crate) fn life_on_board(&self) -> (&Arc<ModuleBoard>, usize, u32) {
        (&self.board, self.place, self.life.instance)
    }

    /// A handle that only asks the service of this life of the module, `Sync`, which the state
    /// of the module in the world may hold for its commands.
    pub fn service_requester(&self) -> ServiceRequester {
        ServiceRequester {
            board: Arc::clone(&self.board),
            place: self.place,
            instance: self.life.instance,
        }
    }

    /// The module it opens for.
    pub fn module(&self) -> ModuleName {
        self.life.module
    }

    /// Whether the life the handle was given to still lives: one atomic load.
    fn lives(&self) -> bool {
        self.board
            .entries
            .get(self.place)
            .is_some_and(|entry| entry.lives(self.life.instance))
    }

    /// Opens by `open` for a life that lives; reads the life again once opened, and, should it
    /// have ended meanwhile, gives what it opened to `close` and refuses.
    fn open_for_life<T>(
        &self,
        open: impl FnOnce() -> Result<T, TaskError>,
        close: impl FnOnce(T),
    ) -> Result<T, TaskError> {
        if !self.lives() {
            return Err(TaskError::OwnerRevoked);
        }
        let opened = open()?;
        if self.lives() {
            Ok(opened)
        } else {
            close(opened);
            Err(TaskError::OwnerRevoked)
        }
    }

    /// Opens a lane: it allocates its queue; the lane closes when it drops.
    ///
    /// # Errors
    ///
    /// `task.owner_revoked` once the life of the handle ended; `task.lane_table_full`,
    /// `task.lane_too_large`, `task.stopping`.
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError> {
        self.open_for_life(|| self.opener.open_lane(spec), drop)
    }

    /// Starts a dedicated thread, listed under the module and its life: after its stop, the
    /// host asks it to stop if the module did not.
    ///
    /// # Errors
    ///
    /// `task.owner_revoked` once the life of the handle ended; `task.too_many_threads` past
    /// `task.max_dedicated_threads`; `task.thread_spawn_failed`.
    pub fn spawn_dedicated(
        &self,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        self.open_for_life(
            || self.opener.spawn_dedicated_for(self.life, spec, body),
            |thread| thread.request_stop(),
        )
    }

    /// Starts one of several dedicated threads of the same spec — one per window, per output,
    /// per device —, as `spawn_dedicated`: the list shows it as `<name>-<index>`, and its body
    /// reads its index (`DedicatedContext::index`).
    ///
    /// # Errors
    ///
    /// As `spawn_dedicated`.
    pub fn spawn_dedicated_indexed(
        &self,
        spec: DedicatedSpec,
        index: u32,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        self.open_for_life(
            || {
                self.opener
                    .spawn_dedicated_indexed_for(self.life, spec, index, body)
            },
            |thread| thread.request_stop(),
        )
    }

    /// Attaches the calling thread, the main thread a module was given through the door of the
    /// main thread (`MainThreadDoor`), in the role `Main` at the class `class`: called by the loop
    /// of the module on that thread, once it runs there, never in a preparation, which never
    /// touches the main thread (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 10 (b); `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.6,
    /// `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). The attachment lives with the value it returns, on that thread.
    ///
    /// # Errors
    ///
    /// `task.owner_revoked` once the life of the handle ended; `task.too_many_threads` past
    /// `task.attached_participants_max`; `task.stopping`.
    pub fn attach_main_thread(
        &self,
        class: DedicatedClass,
        occupancy: CoreOccupancy,
    ) -> Result<AttachedThread, TaskError> {
        self.open_for_life(|| self.opener.attach_main(class.class(), occupancy), drop)
    }

    /// The threads of the earlier lives of the module still running: a read, off a step, of
    /// the list of the threads under its lock.
    pub fn earlier_threads_alive(&self) -> u32 {
        self.opener
            .threads_alive(self.life.module, self.life.instance)
    }

    /// Arms a timer under the name of the module, whatever `spec.module` says: after its stop,
    /// the host disarms it if the module did not.
    ///
    /// # Errors
    ///
    /// `task.owner_revoked` once the life of the handle ended; `task.timer_table_full`,
    /// `task.timer_period_invalid`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        self.open_for_life(
            || {
                let armed = self.opener.arm_timer(TimerSpec {
                    module: self.life.module,
                    ..spec
                });
                // Pairs with the fence of the end of a life: either the walk of the timers by
                // the host sees this one, or the second read below sees the life ended.
                fence(Ordering::SeqCst);
                armed
            },
            |timer| {
                self.opener.disarm_timer(timer);
            },
        )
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
    /// supposes its module still running. The life is read before it is posted only: a task
    /// posted runs, its module living or not.
    ///
    /// # Errors
    ///
    /// `task.owner_revoked` once the life of the handle ended; `task.pool_full`,
    /// `task.queue_full`, `task.stopping`.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        if !self.lives() {
            return Err(TaskError::OwnerRevoked);
        }
        self.opener.spawn_fixed(kind, payload, band)
    }

    /// The opener of the scheduler beneath: what the preparation enlists a priming through.
    pub(crate) fn tasks(&self) -> &TaskOpener {
        &self.opener
    }

    /// Posts `work`, a work of the background of `traits` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`):
    /// the scheduler plays it off every image and off the service lot — an indivisible work
    /// (`JobTraits::indivisible`) never on a frame worker —, and its end comes back at node S3
    /// (`RunningModule::background_done`), its service asked as it ends. Anywhere out of a step:
    /// at node S3, on a thread of the module. Two boxes — the work's, made by the module, and the
    /// job's, made here before the lock of its case —, a lock held for the post alone.
    ///
    /// # Errors
    ///
    /// `module.background_busy` past `module.background_per_module` works held;
    /// `task.owner_revoked` once the life of the handle ended — its life ending during the post,
    /// the work is cancelled —; `task.job_table_full`, `task.blocking_without_worker`,
    /// `task.stopping`. A work refused is dropped, caught.
    pub fn spawn_background(
        &self,
        work: Box<dyn BackgroundWork>,
        traits: JobTraits,
    ) -> Result<BackgroundTicket, EngineError> {
        let counts = &self.board.counts;
        let posted = self.post_background(work, traits);
        let counted = match posted {
            Ok(_) => &counts.background_posted,
            Err(_) => &counts.background_refused,
        };
        counted.fetch_add(1, Ordering::Relaxed);
        posted
    }

    /// The post of `spawn_background`, uncounted.
    fn post_background(
        &self,
        work: Box<dyn BackgroundWork>,
        traits: JobTraits,
    ) -> Result<BackgroundTicket, EngineError> {
        let module = self.life.module;
        if !self.lives() {
            drop_caught(&self.board.counts, module, work);
            return Err(revoked(module, POSTS_BACKGROUND));
        }
        let reserved = self
            .board
            .shelf_made(self.place)
            .and_then(|shelf| Some((shelf, shelf.reserve()?)));
        let Some((shelf, ticket)) = reserved else {
            drop_caught(&self.board.counts, module, work);
            return Err(busy(module));
        };
        let name = work.name();
        let now = self.board.background.clock.now();
        let job = Box::new(BackgroundJob::new(
            work,
            Arc::clone(&self.board),
            (self.place, self.life.instance),
            ticket,
        ));
        let look = OnBoard {
            board: &self.board,
            place: self.place,
        };
        let posted = shelf.post(
            ticket,
            (self.life.instance, name, traits, now),
            || self.opener.spawn_job(job, traits),
            (
                || self.lives(),
                |job| {
                    self.opener.cancel_job(job);
                },
            ),
            &look,
            (
                || self.board.background_closed(),
                |ended| self.board.drop_end(module, ended),
            ),
        );
        match posted {
            Ok(()) => Ok(ticket),
            Err(PostRefused::Scheduler(error)) => Err(EngineError::new(
                error.code(),
                t3dd_base::message!(
                    "the scheduler refused the work of the background {work} of the module {module}",
                    work = name,
                    module = module.0
                ),
            )),
            Err(PostRefused::LifeEnded) => Err(revoked(module, POSTS_BACKGROUND)),
        }
    }

    /// Cancels the work of the background of `ticket`, posted by the life of this handle: its
    /// flag raised — it reads so between two steps —, then its job cancelled in the scheduler — a
    /// work never begun is let go unplayed, one paused for energy is resumed to see it. Its end
    /// comes back `Cancelled`, with what it holds, never `Finished`. Whether the ticket was still
    /// held: false once its end was handed, or for a ticket of another life. Out of a step; the
    /// lock of its case held for one comparison.
    pub fn cancel_background(&self, ticket: BackgroundTicket) -> bool {
        self.board
            .cancel_background(self.place, ticket, self.life.instance, Some(&self.opener))
    }

    /// Cancels the work of the background of `ticket`, posted by the life of this handle, only
    /// while it is at rest: no step of it ran nor runs (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point
    /// 1). True: the work never steps, and its end comes back `Cancelled` with what it was given.
    /// False once a step began — it runs, or it ran and waits for its next one: the work goes to
    /// its end, and `cancel_background` is the way to stop it —, for any end, and for a ticket of
    /// another life. The first step and this cancel dispute one gate of the case by a
    /// compare-and-exchange each: one of the two wins, never both. Out of a step; the lock of its
    /// case held for one comparison.
    pub fn cancel_background_idle(&self, ticket: BackgroundTicket) -> bool {
        self.board.cancel_background_idle(
            self.place,
            ticket,
            self.life.instance,
            Some(&self.opener),
        )
    }

    /// Takes the hold of the window of loading for the life of the handle
    /// (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 2 (b)): every window closes only once it says it
    /// done. One per life: a second is refused while the first is kept. Out of a step.
    ///
    /// # Errors
    ///
    /// `module.loading_hold_twice` while this life keeps a hold; `task.owner_revoked` once the
    /// life of the handle ended.
    pub fn loading_hold(&self) -> Result<LoadingHold, EngineError> {
        let module = self.life.module;
        let Some(entry) = self
            .board
            .entries
            .get(self.place)
            .filter(|entry| entry.lives(self.life.instance))
        else {
            return Err(revoked(module, TAKES_LOADING));
        };
        let base = self.board.loading.draw_rank();
        if !entry.loading.take(self.life.instance, base) {
            return Err(hold_twice(module));
        }
        let hold = LoadingHold::new(Arc::clone(&self.board), self.place, self.life.instance);
        // A life that ended meanwhile: the hold drops, and holds nothing.
        if !self.lives() {
            return Err(revoked(module, TAKES_LOADING));
        }
        self.board.loading_moved();
        Ok(hold)
    }

    /// What the module reads of the window of loading; taking it registers its life to the wakes
    /// of the window: at each opening and each closing, its service is asked. Out of a step.
    pub fn loading_watch(&self) -> LoadingWatch {
        if let Some(entry) = self.board.entries.get(self.place)
            && self.lives()
        {
            entry.loading.watch(self.life.instance);
        }
        LoadingWatch::new(Arc::clone(&self.board))
    }

    /// The posting side of the depot of loading `name`, which the module declared it posts in
    /// (`ModuleDeclarations::loading_depot_posts`). Out of a step.
    ///
    /// # Errors
    ///
    /// `module.loading_depot_undeclared` when the module does not declare it.
    pub fn loading_depot(&self, name: &'static str) -> Result<LoadingDepot, EngineError> {
        let found = self
            .board
            .depots
            .iter()
            .enumerate()
            .filter(|(_, depot)| depot.name == name)
            .find_map(|(at, depot)| {
                let poster = depot
                    .posters
                    .iter()
                    .position(|&place| place == self.place)?;
                Some((at, poster))
            });
        let (depot, poster) =
            found.ok_or_else(|| undeclared(self.life.module, name, "posts in"))?;
        Ok(LoadingDepot::new(Arc::clone(&self.board), depot, poster))
    }

    /// The taking side of the depot of loading `name`, which the module declared it takes from
    /// (`ModuleDeclarations::loading_depot_takes`), for the life of the handle: its values come
    /// from the installation of that life. Out of a step.
    ///
    /// # Errors
    ///
    /// `module.loading_depot_undeclared` when the module does not declare it.
    pub fn loading_depot_intake(
        &self,
        name: &'static str,
    ) -> Result<LoadingDepotIntake, EngineError> {
        let depot = self
            .board
            .depots
            .iter()
            .position(|depot| depot.name == name && depot.taker == Some(self.place))
            .ok_or_else(|| undeclared(self.life.module, name, "takes from"))?;
        Ok(LoadingDepotIntake::new(
            Arc::clone(&self.board),
            depot,
            self.life.module,
            self.life.instance,
        ))
    }

    /// Opens a window of loading of `kind`, for `reason` (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`
    /// point 2 (a)): the module of the scenes at the loading of a level. Its number. Out of a
    /// step.
    ///
    /// # Errors
    ///
    /// `engine.loading_already_open` while a window is open; `task.owner_revoked` once the life
    /// of the handle ended.
    pub fn open_loading(
        &self,
        reason: &'static str,
        kind: t3dd_tasks::WindowKind,
    ) -> Result<u64, EngineError> {
        if !self.lives() {
            return Err(revoked(self.life.module, TAKES_LOADING));
        }
        self.board.open_loading(reason, kind)
    }
}

/// The refusal of a life of `module` that ended, used to `what`: `task.owner_revoked`.
fn revoked(module: ModuleName, what: &str) -> EngineError {
    EngineError::new(
        TaskError::OwnerRevoked.code(),
        t3dd_base::message!(
            "the life of the module {module} ended: it {what}",
            module = module.0,
            what = what
        ),
    )
}

/// What a life that ended no longer posts.
const POSTS_BACKGROUND: &str = "posts no work of the background";
/// What a life that ended no longer takes.
const TAKES_LOADING: &str = "takes nothing of the window of loading";

/// The refusal of a post by `module`, every case of its shelf taken: `module.background_busy`.
fn busy(module: ModuleName) -> EngineError {
    EngineError::new(
        codes::BACKGROUND_BUSY,
        t3dd_base::message!(
            "the module {module} holds as many background works as {setting} allows",
            module = module.0,
            setting = names::BACKGROUND_PER_MODULE;
            hint = "take the ends at the next service, or raise the setting"
        ),
    )
}

/// What asks the service of one life of a module, and nothing else: it opens nothing and
/// publishes nothing, so it may be shared — `Clone`, `Send` and `Sync` — and held by the state
/// of the module in the world, where its commands reach it.
#[derive(Clone)]
pub struct ServiceRequester {
    board: Arc<ModuleBoard>,
    place: usize,
    instance: u32,
}

impl ServiceRequester {
    /// Asks the service of the module, as `ModuleOpener::request_service`: nothing, without
    /// error, once the life it was made for ended. Anywhere, a step included: one atomic load,
    /// one atomic store, one atomic or, and a wake only when the word of demand was empty.
    pub fn request(&self) {
        self.board.request_service(self.place, self.instance);
    }
}

impl core::fmt::Debug for ServiceRequester {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServiceRequester")
            .field("place", &self.place)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

impl core::fmt::Debug for ModuleOpener {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModuleOpener")
            .field("module", &self.life.module)
            .field("instance", &self.life.instance)
            .finish_non_exhaustive()
    }
}
