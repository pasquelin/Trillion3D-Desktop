//! The conductor and its cycle (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5): read the clock once, take back
//! the lots that came back, launch the lots due, sleep until the next deadline.

use core::num::{NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::{
    ErrorCode, FrameIndex, HasErrorCode, ModuleName, MonotonicClock, NameKey, NanoDuration, Nanos,
    Rate, TickIndex, TrackId,
};
use t3dd_command::InvocationId;
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_ecs::{AuthorityCheck, World};
use t3dd_profiling::{CpuZone, ZoneSite};
use t3dd_settings::commands::{SettingsService, UserSave};
use t3dd_settings::{
    Address, Lookup, PublishTarget, PublishedCopies, ReloadTarget, Reloaded, SettingsEntry,
};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, BoundGraph, Family, GraphError, GraphSlot, LoopPlayer,
    ModulePresence, PortId, PumpReport, RunInput, RunOutcome, RunReport, Scheduler, TaskError,
    TaskOwner, TaskTraits, VersionBase,
};

use super::activity::{
    ActivityReleaser, GraphRequest, OutputActivity, OutputBoard, StageRequest, StageRequestCounts,
    room,
};
use super::config::{ConductorDrive, FrameSettings, TrackClockSettings};
use super::consumers::{
    CONSUMERS_ACCOUNT, ConsumerEnd, ConsumerHall, ConsumerRequest, StageOfRequest, account_refused,
    consumer_settings, say_channel_losses,
};
use super::errors;
use super::hook::{LotChoice, TrackHook};
use super::lot::{
    ClockReload, HistoryReserve, ImageInput, ImageRings, MainServiceLoad, SleepRequest,
    SpareOwnerLists, TrackLot, reloads_for,
};
use super::mail::{RETURNS_PER_MAILBOX_SLOT, RouteEntry, SettingsReturns, reserve_total};
use super::output::{
    FrameLoad, FrameLoadCell, GraphSwap, ImageGroup, ImageReason, ImageReport, ImageRequest,
    OutputId, OutputRedraw, OutputStage, swap_image_graph,
};
use super::peak::PeakWatch;
use super::port::{FrameCompletionPort, LotKind, LotKinds, RetiredPort, Returned, RunEndHook};
use super::request::ImageRequestHandle;
use super::service::{RunOwner, ServiceBundle, ServiceDemand, ServiceSource};
use super::waiter::{ConductorWaiter, WaitMethod, WaitPrecision, WakeCause, WakeHandle};
use super::waiter_choice::WaitChange;
use crate::cadence::DELAY_WINDOW;
use crate::clock::{CatchupLimits, ClockMode, Due, LotPlan, StepMode};
use crate::clock_source::{ClockSourceState, ExternalClockFeed, ExternalClockSource, SourceChange};
use crate::commands::{
    ConductorEvents, ConductorHolds, CycleTally, OnceTable, StatusBoard, StepSystems, TouchedMarks,
    TrackAsked, TrackCounts, count_of,
};
use crate::commands::{
    ControlAsk, ControlOrder, Fault, StepHold, TrackControl, apply_order, view_of,
};
use crate::history::{
    FRAME_HISTORY, HistoryLimits, HistoryPost, HistoryWaits, ImageHistory, ImageRecord,
    PrintHistory, PrintRecord, QuotaHistory, QuotaRecord, StepHistory, case_rank, every_ticks,
    images_for, steps_for,
};
use crate::idle::{
    AwakeBy, ImagesWanted, Rest, due_to_wake, skip_turn, sleeps_until, source_wakes,
    wakes_with_images,
};
use crate::pacing::{PacingMarker, PacingMarkers, PresentationClock};
use crate::publish::{ConsumerTracks, FreeTask, GoneLanes, PublishCursor};
use crate::ring::{FrameRing, FrameSlot, RingOrder};
use crate::service::{BornTrack, ServiceGraph, ServiceHook, TrackBirth};
use crate::settings::{
    FrameHistorySettings, FrameInterpolationSettings, FrameOutputSettings, FrameRunSettings,
    FrameServiceSettings, FrameSimSettings, FrameTimeSettings, OutputBoardSettings, read_copy,
};
use crate::step::{CLOCK_RELOADS, ClockWaits, FRAME_SLOTS, TRACK_CLOCK, TrackBoundary};
use crate::track::{FrameError, GroupId, SimTrack, TrackGroup, TrackSpec, TrackState, TrackTable};
use hold::{GroupHold, MemberHold, take_group_lent};
use lend::Lending;

#[cfg(feature = "rollback")]
mod burst;
mod hold;
mod lend;
mod limit;

/// The graphs a track is born with, compiled off the frame and bound: its steps, its service,
/// and any other (the graph of resimulation of a predicting track): the conductor installs
/// them all before the track's first lot. A track never exists without its graphs.
pub struct TrackGraphs {
    /// The graph of its steps.
    pub step: BoundGraph,
    /// The graph of its service lot, and whether it is the main one.
    pub service: ServiceGraph,
    /// Its other graphs, which its hook may name.
    pub more: Vec<BoundGraph>,
}

/// The slots of the graphs of a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackSlots {
    /// The graph of its steps.
    pub step: GraphSlot,
    /// The graph of its service lot.
    pub service: GraphSlot,
    /// Its other graphs, in the order they were given.
    pub more: Vec<GraphSlot>,
    /// The graphs that play its steps again, once it predicted in the scope of each.
    #[cfg(feature = "rollback")]
    pub replay: burst::ReplaySlots,
}

impl TrackSlots {
    /// Every slot: the step's, the service's, then the others.
    fn all(&self) -> impl Iterator<Item = GraphSlot> {
        #[cfg(feature = "rollback")]
        let replay = self.replay.all();
        #[cfg(not(feature = "rollback"))]
        let replay = core::iter::empty();
        [self.step, self.service]
            .into_iter()
            .chain(self.more.iter().copied())
            .chain(replay)
    }
}

/// A lot in flight.
#[derive(Clone, Copy, Debug)]
struct Flight {
    kind: LotKind,
    plan: LotPlan,
}

/// Why a track's steps wait for an image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Blocked {
    /// Its steps may leave.
    No,
    /// Its published steps fill `max_pending_ticks`: it plans again at the instant its lag
    /// would pass `max_backlog_ticks`, to drop it, or when an image comes back.
    Room,
    /// Every slot of its ring is in a lot: it waits for an image to give one back.
    Slot,
}

/// What a track removed leaves, let go where it is dropped — on a worker of the background, or
/// on the conductor when the background refuses it
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A46.9): the calls its table of commands holds and the reads of its world are
/// answered first (`close_for_good`, in the generation of that table only: a track born at its
/// place since keeps its own), then its graphs bound to its world are dropped (its graph of steps,
/// of service, the one kept for a mode, and the others, rare, in the list made when the track was
/// added), then its entry, its world and its rings.
struct Departed {
    step: Option<BoundGraph>,
    service: Option<BoundGraph>,
    kept: Option<BoundGraph>,
    more: Vec<BoundGraph>,
    entry: TrackEntry,
}

impl Drop for Departed {
    fn drop(&mut self) {
        if let Some(lot) = track_lot(&mut self.entry.carrier) {
            lot.boundary.close_for_good(&lot.world);
        }
        // Its graphs bound to its world before the world, which drops with its entry after.
        drop((self.step.take(), self.service.take(), self.kept.take()));
        self.more.clear();
    }
}

/// What the conductor keeps of a track beside its `SimTrack`.
struct TrackEntry {
    carrier: Option<Box<dyn RunInput>>,
    slots: TrackSlots,
    ring: FrameRing,
    version_base: VersionBase,
    flight: Option<Flight>,
    hook: Option<Box<dyn TrackHook>>,
    /// The steps it plays again, once it went back (`burst`).
    #[cfg(feature = "rollback")]
    burst: Option<burst::Burst>,
    waits_on: Option<TrackId>,
    fell_back: bool,
    lockstep_done: bool,
    variable_image: u64,
    blocked: Blocked,
    left_over_half: bool,
    /// The bounds of catching up that wait for a ring, and the ring reserved for their
    /// `max_pending_ticks`, raised by lockstep when a stage was added or read from the settings
    /// of the track: they take their place together once every slot of the ring is home.
    pending_raise: Option<(CatchupLimits, FrameRing)>,
    /// The rings it replaced, the one it ran and the one reserved that waited, kept until the
    /// next reload of its clock or the next change off the frame drops them. Its room, the rings
    /// one reload retires, is reserved when the track is added: never grown in a cycle.
    old_rings: Vec<FrameRing>,
    /// After a lot of steps refused, when it is tried again at the latest: the conductor
    /// never spins on a full queue.
    retry_at: Option<Retry>,
    /// Whether its last lot was a lot of service: its next point of service comes after its
    /// next lot of steps, if steps are due (§3.8).
    served_last: bool,
    lots: [u64; LotKind::TRACK_KINDS],
    refused: [u64; LotKind::TRACK_KINDS],
    /// Its lots that failed, by kind: what `frame.stage_failed` says of it.
    failed: [u64; LotKind::TRACK_KINDS],
    steps: u64,
    /// The sleeps it asked that the loop held awake: in lockstep before a step of its next
    /// turn, or while it owes a stage what it lost.
    sleeps_held: u64,
    /// The rows its steps published sheared since its birth, as its last lot of steps brought
    /// them (`TrackLot::sheared_rows`).
    sheared_rows: u64,
    /// At a variable step, what its deadlines need of the images of the master, from its last
    /// lot of steps (`TrackLot::images_wanted`).
    images_wanted: ImagesWanted,
    /// In lockstep, whether it slept when the steps of the turn ended and its image began to
    /// wait: it played none of that turn, which it skips when that image leaves, asleep still or
    /// woken meanwhile, whatever woke it. Written for every track as the turn switches to its
    /// image, read by that image as it leaves.
    asleep_at_image: bool,
    /// The step a replay held it at when it last reached it, and until when it waits there
    /// (`Registry::plan_steps`); none before.
    replay_wait: Option<ReplayWait>,
    /// The step a replay held it at when the last lot of service of the main track left, whose
    /// version of the settings is dated there: it plans no step from there on before it has that
    /// version, though the replay let it go meanwhile. None without a replay.
    version_hold: Option<TickIndex>,
    /// Whether its graph of service is the main one: only then may it be the main track.
    main_service: bool,
    /// The flag of presence of the nodes of the trim of the stores of its graph of service
    /// installed (`ServiceGraph::trim`): present only while a lot that trims is out.
    trim_nodes: Option<ModulePresence>,
    /// Whether its lot of service out trims: the free slots lent, the nodes of the stores
    /// present and the request of the world raised, all let down when the lot comes back.
    trimming: bool,
    /// The reload of its clock its settings asked, waiting for its next lot of service.
    clock_reload: Option<ClockReload>,
    /// The measure of the costs of the propagation its world took last: when it is not the
    /// conductor's, its next lot of service gives the world the new one.
    costs_seen: u64,
    /// The reserve of the rings of the history its lots carry: when it is not the conductor's
    /// (`history_generation`), its next lot of service reserves them anew.
    history_seen: u64,
    /// The steps the ring of its history holds; none without a history.
    history_steps: Option<NonZeroUsize>,
    /// Its lots of service that failed in a row: the next one waits `fail_wait`, a wait that
    /// doubles at each failure (`frame.service.fail_retry_ms`, `fail_retry_max_ms`).
    service_failures: u32,
    /// The instant before which no lot of service of the track leaves, after a lot of service
    /// that failed; none once one served it.
    fail_wait: Option<Nanos>,
    /// Whether the ring of its history holds other steps than its span at the rate it runs:
    /// its next lot of service reserves it anew for that track alone. Looked at only when a
    /// reserve or a reload of its clock came back.
    history_resteps: bool,
    /// Whether its graph of steps is retired, for a mode of authority its world waits for:
    /// no lot of steps leaves until the graphs of that mode are installed.
    step_retired: bool,
    /// Whether a resume judged on the graph a lot of service brought waits, its order back in the
    /// cell of the track: the world could not take the mode of that graph yet. Judged on the next
    /// lot of service that installs a graph, is refused one, or fails.
    resume_waits: bool,
    /// The graph of steps bound for that mode that the scheduler refused to install in the
    /// emptied slot: kept with the code of the refusal, the track paused, installed again at its
    /// next lot of service.
    step_kept: Option<(BoundGraph, ErrorCode)>,
    /// Whether the journal said that its world, still bound to the graph before, refused the
    /// mode of the graphs brought for it: said once per change of mode.
    mode_wait_said: bool,
    /// The mode of authority its world waits for, as the facade was last told it: told again
    /// only when what node S6 reads changes.
    authority_told: Option<AuthorityCheck>,
    /// The values of the settings of its clock that wait for the reload of its ring or of its
    /// clock, over what node 1 reads in its copies, until they are said reloaded.
    clock_waits: ClockWaits,
    /// Whether values came in `clock_waits` that no reload of its clock carries yet.
    clock_fresh: bool,
    /// In lockstep, the rate of the phase master (none: a master without a cadence) a stage
    /// added while its lot was out gave: its steps per image follow it when the lot comes back.
    master_moved: Option<Option<Rate>>,
    /// Whether `frame.clock_mode` changed since its clock took it: it takes the mode at its next
    /// cycle at home, before its next lot of steps, which is its next boundary (§9).
    mode_moved: bool,
    /// Whether `frame.clock_mode` asked lockstep while no stage was held: refused, the track kept
    /// its mode (`frame.lockstep_needs_output`); asked again when a stage is added.
    lockstep_refused: bool,
    /// Asleep until a step, the instant it wakes, as its lot of steps found it: the cycle
    /// (`ConductorStatus::cycles`), the step, the instant. Read again by the deadline of that
    /// cycle only.
    wake_seen: Option<(u64, TickIndex, Nanos)>,
    /// The real instant the end of its last step that changed something is reached at: a stage
    /// that draws on demand draws until its image shows that instant
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.2 (a)). Read at the publication of each slot, never compared with what it
    /// holds.
    changed_until: Option<Nanos>,
    /// Whether an image that came back read a slot of its ring: its slots of nothing held
    /// behind are let pass once, after the image's slots.
    read_back: bool,
    /// The resume of its run of publications, once
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4 (c), A38.2 (e)): « never » for a view added or that asks
    /// the scene again, the last `through` for a graph of steps installed. Every merge by
    /// `PublishCursor::older`.
    resume: Option<PublishCursor>,
    /// The call that paused the track last, the null invocation for a pause of the host or on
    /// a fault: what `frame.paused` says
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A17.161 (b)).
    paused_by: InvocationId,
    /// Where the last steps played under a control ended: its next step when the control ended
    /// them; none while they play, and before any. What `frame.stepped` says (`TrackHold`).
    steps_ended_at: Option<TickIndex>,
    /// The values of the settings of its clock that may be `auto`, as asked: what `frame.status`
    /// says beside the values in effect
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (b)). Taken at its birth and each time a lot of steps brings the settings of its clock read
    /// again.
    asked: TrackAsked,
    /// The systems present that kept it awake at the last decision of its node 10, as its last
    /// lot of steps brought them (`010-reglages.md` A14.137 (a)).
    awake_by: AwakeBy,
    /// By stage, its run of publications on the track (`004-point-de-service-et-publication.md` A38.2 (a)), read for a
    /// stage that may skip. One place per stage, made when the stage or the track is added.
    runs: Vec<ViewRun>,
    /// By stage, the complete publications its run opened on, as `frame.status` says them. One
    /// place per stage, made with `runs`.
    completes: Vec<u64>,
    /// What the image out of a stage that may skip read of its run, applied when the image
    /// leaves, dropped when it is refused.
    run_read: Option<RunRead>,
    /// The version the last slot back from a lot of steps published through: where the graph of
    /// steps installed next goes on publishing from.
    through: Option<PublishCursor>,
    /// Whether its removal was accepted
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.3): no lot of it leaves any more, and it is removed once its lot and its
    /// slots are home.
    removing: bool,
    /// The room of its graphs other than its graph of steps and of service, made when it is
    /// added: they leave in it when it is removed, nothing allocated then.
    leaving: Vec<BoundGraph>,
    /// The steps of a `frame.step` it plays, alone
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A14.124):
    /// its lots capped at their last step, its sleep held.
    hold: Option<StepHold>,
    /// Whether its cell of control holds ends of calls to give back: its next lot opens no step
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A17.156 (c)).
    /// Counted in `finishes_due`.
    finish_due: bool,
    /// What a hold of its group asks of it (`hold::MemberHold`); empty without a group.
    group: MemberHold,
    /// Since when no lot of it leaves, of steps or of service, a call of node S2 waiting for its
    /// world (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A40.2 (b)); none for a track no call waits for. Counted in `Lending`.
    held_for_lending: Option<Nanos>,
    /// The watch of the memory its publication keeps after a peak.
    peak: PeakWatch,
}

impl TrackEntry {
    /// The code of the refusal of its graph of steps, kept to be installed again; none otherwise.
    #[inline]
    fn step_refusal(&self) -> Option<ErrorCode> {
        self.step_kept.as_ref().map(|(_, code)| *code)
    }

    /// The bounds of catching up its track will run, `running` being those in force: those that
    /// wait with the ring reserved, when one waits.
    #[inline]
    fn limits_to_run(&self, running: CatchupLimits) -> CatchupLimits {
        self.pending_raise
            .as_ref()
            .map_or(running, |(waiting, _)| *waiting)
    }

    /// The graph of steps refused that `lot`, back or not left, was to let go and did not (node S6
    /// not reached): kept again with its refusal, so that the track never loses it. One test of an
    /// `Option` for any other lot.
    fn keep_superseded(&mut self, lot: &mut TrackLot) {
        if let Some(superseded) = lot.service.superseded_graph.take() {
            self.step_kept = Some(superseded);
        }
    }

    /// A lot of service that trims leaves with `lot`: the free slots lent to it and, when it trims
    /// the world too (`whole`), the nodes of the trim of the stores present and the request of the
    /// world raised; asked by a peak of publication gone, the lot says so to node S5. On the
    /// thread of the conductor: exchanges of lists and stores of flags, nothing given back. The
    /// lists of the room of the joins the lot carries grow, and the room of a channel is made,
    /// only when they hold more than ever before (`FrameRing::lend_room`); never at the return of
    /// an image.
    fn begin_trim(&mut self, lot: &mut TrackLot, whole: bool) {
        lot.service.after_peak = self.peak.due();
        self.ring
            .lend_free(&mut lot.service.trim_slots, &mut lot.reserves);
        self.ring.lend_room(&mut lot.service.join_room);
        if let Some(nodes) = self.trim_nodes.as_ref().filter(|_| whole) {
            nodes.set_present();
            lot.world.set_trim_requested(true);
        }
        self.trimming = true;
    }

    /// The lot that trimmed came back, or was refused: the slots free again, the nodes of the
    /// stores absent and the request of the world let down. Nothing for a lot that did not trim.
    /// Back at the instant `back`, none when it was refused, which leaves the trim after a peak
    /// asked.
    fn end_trim(&mut self, lot: &mut TrackLot, back: Option<Nanos>) {
        if !core::mem::take(&mut self.trimming) {
            return;
        }
        self.ring.take_back_lent(&mut lot.service.trim_slots);
        self.ring.take_back_room(&mut lot.service.join_room);
        if let Some(nodes) = self.trim_nodes.as_ref() {
            nodes.set_absent();
        }
        lot.world.set_trim_requested(false);
        // Node S5 let the flag down: raised still, the lot never reached it.
        let reached = !core::mem::take(&mut lot.service.after_peak);
        if let Some(now) = back.filter(|_| self.peak.due()) {
            self.peak
                .came_back(reached, &mut lot.reserves, &lot.world, now);
        }
    }
}

/// What the conductor keeps of an output stage.
struct StageEntry {
    name: NameKey,
    /// The number of its name, interned when it was added (off the frame): what `frame.status`
    /// says of it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (c));
    /// none past the names the conductor keeps (`StageNames`).
    name_number: Option<u32>,
    stage: Box<dyn OutputStage>,
    /// The slot of the graph of its image, which the conductor reserved and holds
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.6).
    graph: GraphSlot,
    /// The graph a module deposited to take the place of the one in `graph`, taken and not
    /// exchanged yet, with the rank of its case of answer
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.5).
    next_graph: Option<(u16, BoundGraph)>,
    /// The exchanges of its graph done.
    graphs_replaced: u64,
    /// The generation of its place.
    generation: u32,
    /// Its lease dropped: no image is asked of it any more, and it leaves once its image is
    /// home.
    leaving: bool,
    /// A lease of a consumer dropped while its image was out: its consumers are looked at again
    /// once its image is home, and only then.
    consumers_leaving: bool,
    /// A track was removed since its consumers last forgot those gone: done once its image is home.
    tracks_gone: bool,
    /// The rank of the entry of its group of images, if it has one.
    group: Option<u16>,
    carrier: Option<Box<dyn RunInput>>,
    launched: Option<Nanos>,
    next_image: u64,
    last_start: Option<Nanos>,
    load: Arc<FrameLoadCell>,
    images: u64,
    refused: u64,
    /// Its images that failed: what `frame.stage_failed` says of it.
    failed: u64,
    left_over_half: bool,
    /// After an image refused, when it is tried again at the latest.
    retry_at: Option<Retry>,
    /// A list of slots reserved off the frame while its image was out, for as many slots as
    /// an image may take: the image that comes back takes it in exchange for its own, so that
    /// nothing is reserved in a cycle.
    spare_taken: Vec<FrameSlot>,
    /// Whether it must show every step: it holds the track rather than skip one.
    every_step: bool,
    /// The steps it skipped: their placements left the slots before it read them.
    skipped: u64,
    /// Those it had skipped as its last image left: what the history of the next one says.
    skipped_noted: u64,
    /// Whether the system asked it for an image since its last one left: its next image leaves
    /// with `redraw` set, even without a new step.
    system_asked: bool,
    /// How it draws (`OutputStage::redraw`), read when it is added and after each image.
    redraw: OutputRedraw,
    /// The delay of display it says (`OutputStage::shown_delay`), read with `redraw`.
    shown_delay: NanoDuration,
    /// Since when the conductor put it at rest, a stage that draws on demand whose due image it
    /// refused for want of news
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (a)).
    rested_at: Option<Nanos>,
    /// The time of display asked of it (`request_at`) that no image that left has served yet:
    /// while it holds one, its `next_due` counts at rest (A22.10 (a) (3)).
    dated: Option<Nanos>,
    /// Why its last image left.
    reason: Option<ImageReason>,
    /// When its last image left.
    last_image: Option<Nanos>,
    /// When it was last shown: added, out of its rest, or by every image launched
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)); what says it hidden, with its rest.
    shown_at: Nanos,
    /// The writer of the history of its images; none when its place's box could not be set.
    history: Option<ImageHistory>,
    /// The reserve of its ring of images: when it is not the conductor's, the next lot of
    /// service of the main track reserves it anew.
    history_seen: u64,
    /// What its image out took, noted as it left: the record of the history is ended with the
    /// load when it comes back.
    noted: ImageRecord,
    /// The changes of the case of its cadences its last image said, and that case by its rank:
    /// what `frame.cadence_changed` follows.
    case_changes: u64,
    case: Option<u8>,
}

impl StageEntry {
    /// The system asks the stage
    /// for an image: out of its rest, told, and its next image leaves with `redraw` set. Whether
    /// it left its rest.
    fn ask_image(&mut self, resting: &mut u32, now: Nanos) -> bool {
        let woken = self.wake_from_rest(resting, now);
        self.stage.system_image_requested();
        self.system_asked = true;
        woken
    }

    /// Takes the stage out of the rest, if it rests: told once (`rest(false)`), and one stage
    /// fewer in `resting`. Whether it rested.
    #[inline]
    fn wake_from_rest(&mut self, resting: &mut u32, now: Nanos) -> bool {
        if self.rested_at.take().is_none() {
            return false;
        }
        self.shown_at = now;
        self.stage.rest(false);
        *resting = resting.saturating_sub(1);
        true
    }
}

/// A group of images as the conductor keeps it
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.7):
/// whether one of its images is out, its stages in the order they were added, and
/// which of them left last.
struct ImageGroupEntry {
    id: ImageGroup,
    /// An image of the group is out: no stage of it is asked.
    out: bool,
    /// The places of its stages, in the order they were added. Grows only when a stage is added.
    members: Vec<u16>,
    /// The rank in `members` of the stage whose image left last: the next turn starts after it.
    last: Option<usize>,
    /// The number of the last pass of the images that asked the group: asked once per pass.
    asked: u64,
}

impl ImageGroupEntry {
    /// The entry of `id`, without a stage yet.
    fn new(id: ImageGroup) -> Self {
        Self {
            id,
            out: false,
            members: Vec::new(),
            last: None,
            asked: 0,
        }
    }
}

/// Fixed (structure): the lists of returns each owner, a track or a stage, puts in circulation:
/// its own, and the spare one its adding made.
const LISTS_PER_OWNER: usize = 2;

/// The places of stages given back, by the bound of their table of activity: a stage added
/// takes one of its bound again, never by a search
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5).
/// Off the frame, by the conductor alone. Each bound keeps room for every place of
/// that bound ever made, reserved when a place is made: a place given back never allocates, a
/// removal in a cycle included.
#[derive(Default)]
struct FreePlaces(Vec<FreeOfBound>);

/// The places given back of one bound, and the places of that bound made.
struct FreeOfBound {
    bound: u32,
    places: Vec<u16>,
    made: usize,
}

impl FreePlaces {
    /// The entry of `bound`, if a place of that bound was ever made.
    fn of(&mut self, bound: u32) -> Option<&mut FreeOfBound> {
        self.0.iter_mut().find(|entry| entry.bound == bound)
    }

    /// A place given back of the bound `bound`, to take again: the last given back.
    fn take(&mut self, bound: u32) -> Option<u16> {
        self.of(bound).and_then(|entry| entry.places.pop())
    }

    /// A place of `bound` was made: room kept for it to come back, the entry of `bound` made the
    /// first time. Off the frame, at an adding.
    fn made(&mut self, bound: u32) {
        if self.of(bound).is_none() {
            self.0.push(FreeOfBound {
                bound,
                places: Vec::new(),
                made: 0,
            });
        }
        if let Some(entry) = self.of(bound) {
            entry.made = entry.made.saturating_add(1);
            reserve_doubling(&mut entry.places, entry.made);
        }
    }

    /// Keeps `place`, given back, under its bound `bound`: within the room its making reserved.
    fn keep(&mut self, bound: u32, place: u16) {
        let entry = self.of(bound);
        debug_assert!(
            entry.is_some(),
            "a place given back of a bound no place was made of"
        );
        if let Some(entry) = entry {
            entry.places.push(place);
        }
    }
}

/// Room in `list` for `need` items at least, grown by doubling, to the power of two at or above
/// `need`: a list that grows by one place at each stage added is reserved a logarithmic number of
/// times, never at each place.
fn reserve_doubling<T>(list: &mut Vec<T>, need: usize) {
    if list.capacity() < need {
        let room = need.checked_next_power_of_two().unwrap_or(need);
        list.reserve(room.saturating_sub(list.len()));
    }
}

/// Why an adding of a stage was refused: small, the error its caller reads made only when asked.
#[derive(Debug)]
enum StageRefused {
    /// The scheduler refused the port, a slot of graph or the installation: nothing kept.
    Graph(GraphError),
    /// Every place of a stage held: nothing kept.
    PlacesFull,
    /// The tracks in lockstep could not take the steps per image of the phase master the stage
    /// made (`setting.out_of_range`, the ring their steps ask): the stage taken out again,
    /// nothing kept, nothing said.
    Lockstep(Box<FrameError>),
}

impl StageRefused {
    /// The code the case of the request says.
    fn code(&self) -> ErrorCode {
        match self {
            Self::Graph(error) => error.code(),
            Self::PlacesFull => super::codes::OUTPUT_PLACES_FULL,
            Self::Lockstep(error) => error.code,
        }
    }

    /// The error `add_output_stage` gives: a refusal of the scheduler said by
    /// `frame.scheduler_refused`, its code in the message.
    fn error(self) -> FrameError {
        match self {
            Self::Graph(error) => errors::graph(&error),
            Self::PlacesFull => errors::output_places_full(),
            Self::Lockstep(error) => *error,
        }
    }
}

/// Why a stage left, as `frame.output_removed` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StageEnd {
    /// Its lease dropped.
    LeaseDropped,
    /// The conductor closed.
    ConductorClosed,
}

// The causes in the order of their words in the event: 0 `lease_dropped`, 1 `conductor_closed`.
t3dd_base::define_choice_table!(pub(crate) StageEnd {
    LeaseDropped,
    ConductorClosed
} wide);

/// The new names of stages a conductor may still put in the table of names of the process
/// (`frame.output.names_limit`).
struct StageNames {
    new: t3dd_collections::NewNames,
    /// Whether a name not kept was said in the journal: the first one only.
    said: bool,
}

impl StageNames {
    /// The number of the name `name` of a stage added: the one it has, or a new one while some are
    /// left; none past them, or when the table cannot keep it, the first time said in the journal.
    /// Off the frame.
    fn number(&mut self, name: NameKey) -> Option<u32> {
        let text = name.as_str();
        let why = match self.new.name(text) {
            Ok(number) => return Some(number.raw()),
            Err(t3dd_collections::NewNameError::NoneLeft) => FrameOutputSettings::NAMES_LIMIT_NAME,
            Err(t3dd_collections::NewNameError::Refused(refused)) => refused.code().as_str(),
        };
        self.say_not_kept(text, why);
        None
    }

    /// Says in the journal, once, that the name `name` is not kept, and why: the setting that
    /// bounds the names, or the code of the refusal of the table of names.
    fn say_not_kept(&mut self, name: &str, why: &'static str) {
        if core::mem::replace(&mut self.said, true) {
            return;
        }
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the name of the output stage {} is not kept ({}): frame.status counts them",
            name,
            why
        );
    }
}

/// The drawing of an output stage, as the conductor keeps it (`FrameConductor::output_drawing`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OutputDrawing {
    /// How it draws.
    pub redraw: OutputRedraw,
    /// Why its last image left.
    pub reason: Option<ImageReason>,
    /// When its last image left.
    pub last_image: Option<Nanos>,
    /// Since when it rests, if it does.
    pub rested_at: Option<Nanos>,
    /// The time of display asked of it that no image served yet.
    pub dated: Option<Nanos>,
    /// The instant after which it counts as hidden if no image shows it before, for a stage that
    /// may skip and does not rest
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (i)); none otherwise.
    pub hidden_after: Option<Nanos>,
}

/// The run of publications of a view on a track, as `frame.status` says it
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (a), point 15 (e)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ViewRunState {
    /// It holds every change of the track published in the slots it read, and is owed nothing.
    Open,
    /// It is late: every lot of steps of the track publishes again what changed since the last
    /// slot it read, until it reads it.
    Owing,
    /// A complete publication is asked for it, or on its way to it.
    Awaiting,
    /// It holds nothing sure and costs nothing: it asks the scene again at its next image.
    Closed,
}

t3dd_base::define_choice_table!(pub(crate) ViewRunState {
    Open,
    Owing,
    Awaiting,
    Closed
} read wide);

impl ViewRunState {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Owing => "owing",
            Self::Awaiting => "awaiting",
            Self::Closed => "closed",
        }
    }
}

/// Where the lockstep cycle is (§3.16): the steps of an image, then the image, then
/// the steps of the next.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LockstepPhase {
    /// The tracks in lockstep play their steps of the next image.
    Steps,
    /// The phase master shows them: no step leaves until it is back.
    Image,
}

/// What one cycle did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct CycleReport {
    /// The lots taken back.
    pub returned: u32,
    /// The lots launched.
    pub launched: u32,
    /// The images launched.
    pub images: u32,
    /// The steps the lots launched will play.
    pub steps: u32,
    /// The instant to sleep until; `None`: until woken.
    pub deadline: Option<Nanos>,
    /// Whether `frame.run.stop_after_ticks` or `frame.run.stop_after_ms` ended the run in this
    /// cycle, outside `run`: the caller stops, or goes on with a new run, counted from its next
    /// cycle. Under `run`, the loop stops by itself and this stays false.
    pub run_ended: bool,
}

/// What `run_one_image` did: the image launched, if any, and the steps launched before it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageOutcome {
    /// The image launched by the phase master; `None` when its last one was still in flight.
    pub image: Option<FrameIndex>,
    /// The steps the lots launched by this call will play.
    pub steps: u32,
    /// The lots taken back.
    pub returned: u32,
    /// Whether `frame.run.stop_after_ticks` or `frame.run.stop_after_ms` ended the run at this
    /// call: the host stops calling, or goes on with a new run, counted from its next call.
    pub run_ended: bool,
}

/// The counts the conductor keeps (`FrameConductor::status`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ConductorStatus {
    /// Its cycles, its wakes at a deadline and before one, and the sleeps it skipped because a
    /// lot was already back, or, at rest, because the system had asked for an image already.
    pub tally: CycleTally,
    /// Its lots refused by the scheduler, by kind of lot (`frame.run_refused`).
    pub run_refused: [u64; LotKind::ALL.len()],
    /// What held its lots back, and the lots it launched for settings.
    pub holds: ConductorHolds,
    /// The lots that failed, by kind (`frame.stage_failed`).
    pub stage_failed: [u64; LotKind::ALL.len()],
    /// The service lots launched for the deadline of the service of the main track: the nearer
    /// of the deadline of the settings service and of the due of service of the modules
    /// (`MainServiceLoad::modules_due`).
    pub service_due_lots: u64,
    /// The questions to track hooks.
    pub hook_calls: u64,
    /// The pacing markers set.
    pub markers: u64,
    /// The waits of the conductor's own loop.
    pub waits: u64,
    /// The births, the clocks, the images asked by the system and the output stages.
    pub events: ConductorEvents,
    /// The cycles at which a stage due waited for the image of its group out (`007-temps-du-film-et-horloges.md` A39.7),
    /// counted once per group.
    pub group_waits: u64,
}

/// Why the lot of service of the main track was launched, kept while it is out: said in the
/// journal if it comes back with nothing done.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct ServiceReasons {
    /// The reasons of the facade, and `COMMANDS` for the global work.
    demand: ServiceDemand,
    /// The deadline of the service was due, and whose it was: the modules' when their due had
    /// passed, the settings service's when its own had; none when only the deadline of rings or
    /// clocks said reloaded was due, which is `reloaded`.
    due: Option<&'static str>,
    /// Rings or clocks said reloaded waited for node S1: the deadline they set, apart from the
    /// one of the settings service and of the modules.
    reloaded: bool,
    /// A node of a lot of steps asked for it.
    asked: bool,
    /// A lot asked again for a mode of authority or a graph kept, its retry due.
    retry: bool,
    /// A measure of the costs of the propagation its world had not taken.
    costs_stale: bool,
    /// The memory of a peak of publication to give back.
    after_peak: bool,
    /// Rings of the history not of the reserve in force
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8).
    history_stale: bool,
    /// Entries the full queue of the settings service refused at the lot before.
    refused: bool,
    /// A list of returns over half full at home: said only when it is the one reason, not
    /// looked at when another one launched the lot.
    returns_half: bool,
    /// Tracks removed whose values node S2 takes out of the registry, or removals the facade
    /// asked
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A46.8).
    tracks: bool,
    /// The worlds a call of node S2 waits for, home, or one that will never be lent.
    lends: bool,
}

/// What a track at home may play at a cycle: the one rule of the
/// passages of the fixed and of the variable steps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum StepsRule {
    /// Its steps, when they are due.
    Play,
    /// A lot of no step that empties its mailbox: the main track whose own full mailbox
    /// holds its service back.
    MailOnly,
    /// Nothing: its service comes first.
    Hold,
}

/// What `launch_tracks` reads of a track at home, in one search and one look at its input, for
/// its lot of steps in the same cycle.
#[derive(Clone, Copy, Debug)]
struct HomeRead {
    /// Whether its last lot was a lot of service.
    served_last: bool,
    /// What its input says, if it is a lot of a track.
    lot: Option<LotRead>,
}

/// What `launch_tracks` reads of the input of a track at home.
#[derive(Clone, Copy, Debug)]
struct LotRead {
    /// It asks for its lot of service (`TrackLot::wants_service`).
    wants_service: bool,
    /// Its lot of service is asked again once its retry is due (`TrackLot::wait_retry`).
    wait_retry: bool,
    /// Its mailbox holds buffers.
    mail: bool,
}

impl LotRead {
    /// It asks for its lot of service, for any reason (`TrackLot::asks_service`).
    #[inline]
    fn asks_service(self) -> bool {
        super::lot::asks_service(self.wants_service, self.wait_retry)
    }
}

/// What paces the phase master's images in a cycle, read once per cycle: the steps of a track
/// in lockstep that plays, or that sleeps until a deadline its turns reach; the beats in
/// `external`; otherwise its own schedule. At a variable step, where only the master's images
/// play the steps, what the deadlines of the tracks need of them, asleep or awake, whatever
/// the rule of drawing: `images`, a deadline in steps, each image at the master's cadence;
/// `images_at`, a deadline in simulated time alone, an image once the real time reaches it,
/// the earliest of them.
#[derive(Clone, Copy)]
struct Paced {
    lockstep: bool,
    /// Whether a track is in lockstep, whether it plays or not.
    turns: bool,
    beats: bool,
    images: bool,
    images_at: Option<Nanos>,
}

impl Paced {
    /// Whether the deadline of a track at a variable step asks the master an image at `now`.
    #[inline]
    fn wants_image(self, now: Nanos) -> bool {
        self.images || self.images_at.is_some_and(|at| at <= now)
    }
}

/// What leads the images of a pass, read once per pass: its instant, the image a host forces,
/// what paces the phase master, and the master.
#[derive(Clone, Copy)]
struct ImageLead {
    now: Nanos,
    forced: Option<ImageRequest>,
    paced: Paced,
    master: Option<OutputId>,
}

/// Fixed (format): the bit of the word of the requests that asks the loop to stop.
const ASK_STOP: u32 = 1;
/// Fixed (format): the bit of the word of the requests that asks the loop to publish its state
/// (`frame.state_published`).
const ASK_PUBLISH: u32 = 1 << 1;

/// The request to stop a conductor's loop, from any thread.
#[derive(Clone, Debug)]
pub struct ConductorStop {
    asks: Arc<AtomicU32>,
    wake: WakeHandle,
}

impl ConductorStop {
    /// Asks the loop to stop: it takes back every lot in flight, then returns.
    pub fn request(&self) {
        self.asks.fetch_or(ASK_STOP, Ordering::Release);
        self.wake.wake();
    }
}

/// The request that the loop publish its state, from a wait whose condition was not true when
/// it counted itself among the readers of its topics
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A19.176): the next cycle says `frame.state_published` after the records of the
/// board, which the wait judges again. Off any frame: a `fetch_or` and a wake.
#[derive(Clone, Debug)]
pub(crate) struct PublishRequest {
    asks: Arc<AtomicU32>,
    wake: WakeHandle,
}

impl PublishRequest {
    /// Asks the next cycle to publish the state, the loop woken if it sleeps. Its `Release`
    /// follows the count of the wait among the readers: the cycle that reads the bit
    /// (`Acquire`) reads that count, and the event it says reaches the wait.
    pub(crate) fn ask(&self) {
        self.asks.fetch_or(ASK_PUBLISH, Ordering::Release);
        self.wake.wake();
    }
}

/// The conductor of the frame loop (§3.5): on the thread that calls `run`, attached to the
/// scheduler as its conductor, presently asleep.
pub struct FrameConductor {
    settings: FrameSettings,
    drive: ConductorDrive,
    waiter: Box<dyn ConductorWaiter>,
    /// The method and the margin the wait in force was asked with, once a change made it: the
    /// wait the conductor is made with says neither for sure (a park then spin of no margin reads
    /// as a park), so that the first change of method or margin makes the wait again.
    wait_asked: Option<(WaitMethod, u32)>,
    attached: AttachedThread,
    /// Its thread attached a second time as a participant, to play its lots itself while the
    /// frame has no worker (§3.5, `002-architecture-conducteur-et-lots.md` A34): attached the first time it has none, kept until a
    /// panic not taken up.
    player: LoopPlayer,
    clock: MonotonicClock,
    port: Arc<FrameCompletionPort>,
    port_id: PortId,
    /// The lots in flight that come back through `port`.
    port_flight: usize,
    /// Ports replaced by another, until their lots came back, then until a lot of service of the
    /// main track takes them, to be dropped by its node S6.
    retired: Vec<RetiredPort>,
    /// The ports of `retired` unregistered, which wait for a lot of service of the main track:
    /// one is given to each, and the lot is asked for while one waits.
    retired_released: usize,
    /// The reload of `frame.tracks.limit` under way: the value that waits and the port of end
    /// ordered for it.
    limit_reload: limit::LimitReload,
    /// The tracks and stages every container of the main service lot holds, and the slots an
    /// image holds: reserved again when a lot that carries them comes back.
    owners_target: usize,
    slots_target: usize,
    /// Whether the main service lot was asked and held back at the last cycle.
    service_held: bool,
    /// Whether the main track's steps wait for its service, held back, at the last cycle.
    main_steps_held: bool,
    /// Whether a lot of steps of the main track left at this cycle: its `SimStart` is set
    /// once the images of the cycle left, with the image that shows it.
    sim_started: bool,
    /// Whether a lot of steps whose boundaries sample the inputs left at this cycle, with
    /// markers placed.
    inputs_sampled: bool,
    /// Whether `close` ran: dropped without it, the conductor says so in the journal.
    closed: bool,
    /// The order of the stages in the rings: the phase master first,
    /// then the stages that must show every step, then those that may skip.
    ring_order: RingOrder,
    /// Whether a track in lockstep keeps the phase master from skipping steps, in that order.
    master_kept: bool,
    /// The rank in the rings of each stage, by its rank of declaration.
    ring_rank: Vec<u16>,
    /// The stage at each rank of the rings, by its rank of declaration.
    ring_stages: Vec<u16>,
    tracks: TrackTable,
    entries: Vec<Option<TrackEntry>>,
    /// The pairs formed (`pair_tracks`), few: one per authority; one ended stays until its worlds
    /// carry its mark no more (`mark_pairs`).
    #[cfg(feature = "paired-tracks")]
    pub(crate) pairs: Vec<crate::pairing::FormedPair>,
    main_track: Option<TrackId>,
    main_load: Option<Box<MainServiceLoad>>,
    /// The hook of the service lot placed while the main service state was out in a lot:
    /// placed in it when it comes back.
    kept_service_hook: Option<Option<ServiceHook>>,
    /// The settings of the main track given while the main service state was out in a lot:
    /// placed in it when it comes back.
    pub(crate) kept_settings: Option<crate::service::MainSettings>,
    /// The board its cycles write their state on, read by `frame.status`; none: nothing.
    status_board: Option<Box<StatusBoard>>,
    /// The boxes of the history of the tracks, one per number, set at the first birth there:
    /// shared with the board, which reads them for `frame.history.read`.
    history: Arc<OnceTable<Arc<HistoryPost>>>,
    /// The limits of the reads of the history, global settings, kept once: shared with the
    /// writers of the tracks, which follow their copies, and with the board.
    history_limits: Arc<HistoryLimits>,
    /// The boxes of the history of the images of the stages, one per place, set when a stage is
    /// first added there: shared with the board, which reads them for `frame.history.read`.
    image_history: Arc<OnceTable<Arc<HistoryPost<ImageRecord>>>>,
    /// The boxes of the history of the quotas of the families of the tracks, one per number,
    /// set at the first birth there of a track with families.
    quota_history: Arc<OnceTable<Arc<HistoryPost<QuotaRecord>>>>,
    /// The box of the history of the fingerprints of each track, by its number.
    print_history: Arc<OnceTable<Arc<HistoryPost<PrintRecord>>>>,
    /// `frame.history.span_ms` and `frame.history.image_rate_ceiling_hz` in force, as the
    /// copies of the last track born or of the main track last said them: what the ring of the
    /// images of a stage added is reserved for.
    history_spans: (u32, u32),
    /// The waits of those two values for the reload of the rings (`FRAME_HISTORY`), as the lots
    /// of service of the main track told them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8).
    history_waits: HistoryWaits,
    /// The reserve of the rings of the history in force: each track and each stage whose rings
    /// are of another reserve has them reserved anew. Zero until the first reload: the copies of
    /// a track born say `history_spans` until then.
    history_generation: u64,
    /// What the rings of the reserve `history_generation` are reserved for, while some are not
    /// yet: said reloaded once none is left.
    history_target: Option<(u32, u32)>,
    /// The tracks, then the stages, whose rings are not of the reserve in force: none, and no
    /// track nor stage is looked at for it.
    history_owed: (u32, u32),
    /// Whether each cycle reads the clock again at its end, for its time: `frame.history.
    /// step_times`, as the main track last said it.
    cycle_times: bool,
    /// The time of the last cycle, from its instant to its end, when `cycle_times` is on.
    cycle_ns: Option<u64>,
    /// The tracks and stages changed since the board last read them.
    touched: TouchedMarks,
    service_due: Option<Nanos>,
    /// Why the lot of service of the main track in flight was launched.
    main_reasons: ServiceReasons,
    /// The last lot of service of the main track came back with nothing done: the next one
    /// that does is counted, not said again.
    idle_series: bool,
    /// The stages, by their place: a place given back holds none, and is taken again by a stage
    /// added later
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5).
    stages: Vec<Option<StageEntry>>,
    /// The stages held: the places of `stages` that hold one.
    held_stages: usize,
    /// The board told news of its stages that the conductor has not applied yet: the load of the
    /// main track was out, or the image of a stage that leaves came back (`002-architecture-conducteur-et-lots.md` A39.3).
    stage_news: bool,
    /// The stages that hold a graph taken and not exchanged yet (`StageEntry::next_graph`): none,
    /// and no stage is looked at for it.
    graphs_waiting: u32,
    /// News of the consumers of the slots the conductor has not applied yet: a request deposited,
    /// a lease dropped, a reserve found short, a channel presented late that overflowed
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.2 (c)). Applied between two cycles, the input of each stage home.
    consumer_news: bool,
    /// The consumers inscribed, as the conductor judges the conflicts by, and the requests that
    /// wait for the image of their stage to be home.
    consumer_hall: ConsumerHall,
    /// The account of the channels presented late of the stages.
    consumers_account: MemoryAccount,
    /// The groups of images of the stages (`007-temps-du-film-et-horloges.md` A39.7), one entry per group known,
    /// reserved when a stage is added: at most one per stage.
    groups: Vec<ImageGroupEntry>,
    /// The number of the pass of the images: what says a group already asked in the pass.
    image_pass: u64,
    /// The slots of graph of stages removed that the scheduler still said busy: given back at the
    /// next cycle.
    graphs_to_release: Vec<GraphSlot>,
    /// The places of stages given back, by their bound, to take again.
    free_places: FreePlaces,
    /// The names of stages it may still put in the table of names of the process.
    stage_names: StageNames,
    /// Whether a stage was ever kept: until then, a track in lockstep refuses the start.
    stage_added: bool,
    /// The mode `frame.clock_mode` asked just before its last switch to lockstep; `None` before
    /// any switch (a start in lockstep). A track born while that switch is refused takes it.
    mode_before_lockstep: Option<ClockMode>,
    /// Whether lockstep is in force: asked, and taken. True at a start in lockstep, and when
    /// lockstep is asked with a stage held, at the switch or at a stage added while the switch is
    /// refused; false when lockstep is asked with no stage held (the switch refused), or left.
    /// A stage that leaves never changes it: the tracks in lockstep then wait as paused
    /// (A42.8). Written only by the switch of mode and the stage added, never by the return of a
    /// track.
    lockstep_in_force: bool,
    /// Whether the journal said, since the last stage added, that tracks in lockstep wait for a
    /// stage: said once per wait, by the stage that leaves or by the tracks that enter.
    lockstep_wait_said: bool,
    /// The lists `order_stages` exchanges with the order in force, kept with room for every
    /// place: the order, the ranks by place, the ranks moved.
    order_spare: Vec<u16>,
    rank_spare: Vec<u16>,
    moved_spare: Vec<u16>,
    /// The tracks in lockstep: read while no stage was ever kept.
    lockstep_tracks: u32,
    /// A track was added, a track lent to a test (`track_mut`), or a track took a new clock
    /// mode: `lockstep_tracks` is counted again, while no stage was ever kept.
    lockstep_recount: bool,
    /// The lists of returns a stage removed took with it while its spares were out in a lot:
    /// paid by the lists that come back (`spare_back`).
    returns_owed: usize,
    /// The tests of the crate: the next ring the lockstep asks is refused, as a ring out of the
    /// bounds of its settings would be, which no setting in force makes.
    #[cfg(test)]
    refuse_next_ring: bool,
    master: Option<(OutputId, bool)>,
    spare_returns: Vec<SettingsReturns>,
    /// The lists of returns of the master gathered when its image comes back: poured into the
    /// next lot of service. Reserved off the frame.
    gathered_returns: Vec<SettingsReturns>,
    /// The lists of the main service state, reserved while it is out.
    spare_owner_lists: SpareOwnerLists,
    in_flight: usize,
    /// The tracks whose steps wait on the lot of another track (`TrackEntry::waits_on`): none,
    /// and no track is looked at for it.
    waiting: u32,
    /// The tracks whose steps wait for an image (`TrackEntry::blocked`).
    blocked: u32,
    /// The tracks and stages at home whose list of returns is over half full: kept as their
    /// inputs leave and come home, and as the lot of service takes their lists.
    returns_over_half: u32,
    /// The tracks and stages out whose lot left with its list of returns over half full
    /// (`left_over_half`): what holds the main service lot back, with a route that waits.
    out_over_half: u32,
    /// The tracks whose cell of control holds ends to give back (`TrackEntry::finish_due`): at
    /// zero, no launch looks at any
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A17.156 (c)).
    finishes_due: u32,
    /// The holds of the groups under a control (`hold::GroupHold`), at most one per track: room
    /// for one per track reserved when a track is added, never grown in a cycle. Empty, no
    /// cycle looks at any.
    holds: Vec<GroupHold>,
    /// The tracks alone that play the steps of a `frame.step` (`TrackEntry::hold`): none, no
    /// cycle looks at them for a stall.
    alone_holds: u32,
    /// The tracks held for the calls that wait for their worlds (`lend`).
    lending: Lending,
    /// An input at home was lent out of the conductor (`track_lot`, `image_input`):
    /// `returns_over_half` is made again at the next cycle.
    returns_recount: bool,
    source: Option<ExternalClockFeed>,
    /// The image of the last beat of the external source not yet launched: in `external`,
    /// the phase master's image leaves at the beat (§3.16).
    beat_image: Option<ImageRequest>,
    markers: Option<Box<dyn PacingMarkers>>,
    presentation: Option<Box<dyn PresentationClock>>,
    target_period: Option<NanoDuration>,
    /// Whether the period of an image may have changed since it was computed: the main track
    /// set, a stage that took another cadence as its image came back.
    period_stale: bool,
    lockstep: LockstepPhase,
    host_anchored: bool,
    last_now: Nanos,
    /// The word of the requests to the loop, from any thread: stop (`ConductorStop`), publish
    /// the state (`PublishRequest`).
    asks: Arc<AtomicU32>,
    /// The requests the cycle read at its start, once: what the loop of a conduct of its own
    /// reads for the stop, and the board for the publication.
    asked: u32,
    /// The timer slack its thread has, as the system took it (`frame.wait.timer_slack_ns`); 0,
    /// the slack of the process: a slack refused is never said in force.
    timer_slack_posed: u32,
    /// `frame.run.stop_after_ticks` and `frame.run.stop_after_ms`, as the copies of the main
    /// track last said them: both 0, nothing is looked at.
    run_stop: (u64, u64),
    /// Whether the copies of the main track named another phase master, to find again once
    /// the lot that read it is home.
    master_named_anew: bool,
    /// The instant the run started, from which `frame.run.stop_after_ms` counts: when `run`
    /// starts its loop, or, for a conductor a host drives, at its first cycle and at the first
    /// cycle after a stop said to the host. None until then.
    run_started: Option<Nanos>,
    /// The steps the main track had played when the run started, from which
    /// `frame.run.stop_after_ticks` counts: the count is the run's, never the conductor's.
    run_steps_from: u64,
    /// Whether `run` is looping: only then does a stop by `frame.run.*` ask the loop to stop
    /// (`ASK_STOP`); otherwise the stop is said to whoever called the cycle (`run_ended`).
    in_run: bool,
    /// A stop `frame.run.*` asked of a cycle not under `run`, not yet said in its report.
    run_end_unsaid: bool,
    status: ConductorStatus,
    /// The costs of the propagation measured on this machine, as the facade gave them last:
    /// kept, so that they are completed again when the number of the frame workers changes.
    measured: Option<PropagationCosts>,
    /// The measure given last is not complete yet.
    measure_new: bool,
    /// The number of the frame workers the costs were last made or taken back for, and whether
    /// those workers share the work: read again only when the number changes.
    costs_workers: Option<(u32, bool)>,
    /// That the scheduler gives no calibrated wake to complete the measure with was said: once.
    wake_missing_said: bool,
    /// The costs complete, with the frame workers and the wake of the scheduler, and the
    /// number of that measure: each world takes them at its next lot of service.
    costs: Option<PropagationCosts>,
    costs_measure: u64,
    /// The tracks whose world has not taken the last measure yet: none, and no track is
    /// compared with the measure any more.
    costs_owed: u32,
    /// The tracks whose values that wait for a reload of their clock no reload carries yet:
    /// none, and no track is looked at for them.
    clock_fresh: u32,
    /// The ring or the clock of a track reloaded with the values that waited (`Reloaded`), for
    /// node S1 of the next lot of service of the main track to push: it changes places with
    /// `MainServiceLoad::reloaded` when that lot leaves. Room for every reload of every track,
    /// reserved when a track is added.
    reloaded: Vec<SettingsEntry>,
    /// The board of the outputs: the images the system asks for, by stage, read once per cycle,
    /// and the places of activity of each stage.
    board: OutputBoard,
    /// By rank in the rings, whether the stage there draws only on news: a slot that changed
    /// nothing passes it (`FrameRing::publish`). Grows only with the stages.
    news_only: Vec<bool>,
    /// Whether a stage draws only on news, kept with `news_only`: none, and no ring is walked
    /// for its slots of nothing when an image comes back.
    any_news_only: bool,
    /// The stages at rest: none, and no stage is looked at for news at a cycle.
    resting: u32,
    /// The wake of the log armed while no lot is in flight and no track plays.
    rest: Rest,
    /// The tracks whose removal was accepted and that are not removed yet: one comparison per
    /// cycle while none is
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.3).
    removing: u32,
    /// The tracks removed whose values node S2 of the next lot of the main track takes out of the
    /// registry of the settings: its room reserved when a removal is accepted.
    removed: Vec<TrackId>,
    /// The places of the tracks removed whose values the registry of the settings still holds,
    /// those a lot of service out is taking out included: free for a birth, whose lot takes them
    /// out first, and never given to a track the host adds (`add_track`).
    vacated: Vec<TrackId>,
    /// The site of the zone of a cycle, built with the conductor: a site allocates when it is
    /// built, and no cycle of the steady state allocates on the conductor, the first one included.
    /// Nothing without instrumentation.
    cycle_zone: ZoneSite,
}

/// Fixed (structure): the name of the participant the conductor's thread attaches as, to play
/// its lots itself while the frame has no worker; named for the diagnostics.
const PLAYER_NAME: &str = "conductor-player";

/// The stage held at `place` of `stages`, if one is.
#[inline]
fn held_at(stages: &[Option<StageEntry>], place: usize) -> Option<&StageEntry> {
    stages.get(place)?.as_ref()
}

/// The stage held at `place` of `stages`, if one is, to change.
#[inline]
fn held_at_mut(stages: &mut [Option<StageEntry>], place: usize) -> Option<&mut StageEntry> {
    stages.get_mut(place)?.as_mut()
}

/// The input of a track's lots, from its carrier.
#[inline]
fn track_lot(carrier: &mut Option<Box<dyn RunInput>>) -> Option<&mut TrackLot> {
    carrier.as_mut()?.as_any_mut().downcast_mut::<TrackLot>()
}

/// What a track at home, without a lot of service to launch now, may play: nothing while its
/// lot asks for its service, which comes first, unless its last lot was a lot of service (§3.8:
/// the next service then comes after its steps); the main track held back that way
/// (`main_held`) plays a lot of no step when its mailbox is not empty, so that its own buffers
/// never hold its service for ever. Nothing without its input.
#[inline]
fn steps_rule(main_held: bool, home: HomeRead) -> StepsRule {
    let Some(lot) = home.lot else {
        return StepsRule::Hold;
    };
    if !lot.asks_service() || (home.served_last && !main_held) {
        StepsRule::Play
    } else if main_held && lot.mail {
        StepsRule::MailOnly
    } else {
        StepsRule::Hold
    }
}

/// Whether calls wait in the table of `track`, its lot at home.
fn calls_at_home(entry: &mut TrackEntry, track: TrackId) -> bool {
    track_lot(&mut entry.carrier).is_some_and(|lot| lot.boundary.calls_waiting(track))
}

/// Sets the track whose lot of steps `entry` waits on, `waiting` counting the tracks that wait
/// on one.
#[inline]
fn wait_on(entry: &mut TrackEntry, waiting: &mut u32, on: Option<TrackId>) {
    count_change(waiting, entry.waits_on.is_some(), on.is_some());
    entry.waits_on = on;
}

/// Sets what the steps of `entry` wait for, `blocked` counting the tracks that wait for an image.
#[inline]
fn block(entry: &mut TrackEntry, blocked: &mut u32, on: Blocked) {
    count_change(blocked, entry.blocked != Blocked::No, on != Blocked::No);
    entry.blocked = on;
}

/// Moves `count`, the things counted, as one of them goes from `was` (counted before) to `is`
/// (counted now): the waiting tracks, the blocked tracks, the lists of returns at home over
/// half full, the tracks and stages in flight that left with their list over half full.
#[inline]
fn count_change(count: &mut u32, was: bool, is: bool) {
    match (was, is) {
        (false, true) => *count = count.saturating_add(1),
        (true, false) => *count = count.saturating_sub(1),
        _ => {}
    }
}

/// Every track of `entries` that waits on the lot of `track` is asked again: a pass over the
/// tracks only while one waits, `waiting` counting them.
fn release_waiting_on(entries: &mut [Option<TrackEntry>], waiting: &mut u32, track: TrackId) {
    if *waiting == 0 {
        return;
    }
    for entry in entries.iter_mut().flatten() {
        if entry.waits_on == Some(track) {
            wait_on(entry, waiting, None);
        }
    }
}

/// The input of a stage's images, from its carrier.
#[inline]
fn image_input(carrier: &mut Option<Box<dyn RunInput>>) -> Option<&mut ImageInput> {
    carrier.as_mut()?.as_any_mut().downcast_mut::<ImageInput>()
}

/// The index of the steps a package of a consumer holds: the most steps a slot of a track of
/// `tracks` holds (`frame.pipeline.max_pending_ticks`), so that an exchange never grows it.
fn steps_room(tracks: &TrackTable) -> usize {
    tracks
        .iter()
        .map(|(_, track)| room(track.clock.limits().max_pending_ticks))
        .max()
        .unwrap_or(0)
}

/// Takes the consumer at `at` out of `input` (`ConsumerHall::take_out`), says why when `end`
/// names it (`frame.consumer_removed` `{output, consumer, generation, cause}`; none for a
/// consumer never said added), and lets it fall here, on the conductor's thread, waiting for
/// nothing; the memory of its reserve is left in `gone`, for a worker of the background. Off the
/// image.
fn take_out_consumer(
    hall: &mut ConsumerHall,
    board: &OutputBoard,
    input: &mut ImageInput,
    at: usize,
    end: Option<ConsumerEnd>,
    gone: &mut GoneLanes,
) {
    let Some(entry) = hall.take_out(board.consumers(), input, at, gone) else {
        return;
    };
    let Some(end) = end else {
        return;
    };
    board.emit(
        crate::commands::CONSUMER_REMOVED.name,
        [
            u64::from(input.output().0),
            u64::from(entry.place),
            u64::from(entry.generation),
            end.wide_word(),
            0,
            0,
        ],
    );
}

/// The track at `place` among the `len` places of the entries, and `place` moved past it;
/// `None` at the end of the places, or past the places a track number holds. The walk of the
/// tracks by their places, without a list of them: nothing allocated, one comparison a place.
#[inline]
fn next_track(place: &mut usize, len: usize) -> Option<TrackId> {
    if *place >= len {
        return None;
    }
    let raw = u16::try_from(*place).ok()?;
    *place += 1;
    Some(TrackId::from_raw(raw))
}

/// The birth of the track born at `place` in `bundle`.
fn birth_at(bundle: Option<&mut ServiceBundle>, place: TrackId) -> Option<&mut TrackBirth> {
    bundle?
        .births
        .iter_mut()
        .find(|birth| birth.place == Some(place))
}

/// The entry of `track` among `entries`: a borrow of the entries alone, beside the table of
/// tracks or the stages.
#[inline]
fn entry_in(entries: &mut [Option<TrackEntry>], track: TrackId) -> Option<&mut TrackEntry> {
    entries.get_mut(usize::from(track.to_raw()))?.as_mut()
}

/// The main service state `load` comes home, from a lot back or refused: a hook and settings
/// placed while it was out (`kept`, `settings`) are placed in it. A borrow of these fields
/// alone, beside the entries.
fn home_main_load(
    home: &mut Option<Box<MainServiceLoad>>,
    kept: &mut Option<Option<ServiceHook>>,
    settings: &mut Option<crate::service::MainSettings>,
    mut load: Box<MainServiceLoad>,
) {
    if let Some(hook) = kept.take() {
        load.hook = hook;
    }
    if let Some(settings) = settings.take() {
        settings.place(&mut load);
    }
    *home = Some(load);
}

/// The steps a run played, from how it ended.
#[inline]
fn steps_played(plan: &LotPlan, report: &RunReport, outcome: RunOutcome) -> u32 {
    let played = match outcome {
        RunOutcome::Done if plan.ticks > 0 => report.steps.saturating_add(1),
        RunOutcome::Done => 0,
        RunOutcome::Ended {
            steps_completed, ..
        } => steps_completed,
        RunOutcome::Failed { .. } => report.steps,
    };
    played.min(plan.ticks)
}

/// The stages a pass of `launch_images` looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ImagePass {
    /// The phase master alone, before the lots of the cycle.
    Master,
    /// Every stage still at home, after the lots.
    All,
}

/// A track that reached the step a replay of `script.run` holds it at
/// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md, §3.11,
/// point 379): it plans no step until the replay gives the line of that step, `script.hold_max_ms`
/// at most.
#[derive(Clone, Copy, Debug)]
struct ReplayWait {
    /// The step it is held at.
    at: TickIndex,
    /// When it stops waiting there: its lots then plan their steps whole while the hold stays at
    /// that step.
    until: Nanos,
    /// Whether its last lot of steps was held back at that step: the deadline of the conductor
    /// is then `until`, not the step due.
    held: bool,
}

/// When a lot or an image refused by the scheduler is tried again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Retry {
    /// At this instant at the latest, or sooner when a lot comes back and wakes the loop.
    At(Nanos),
    /// At the next wake of the loop, by no deadline: without a step nor a period, nothing
    /// says when.
    OnWake,
}

impl Retry {
    /// Whether it still holds back at `now`.
    #[inline]
    fn holds(self, now: Nanos) -> bool {
        match self {
            Self::At(at) => at > now,
            Self::OnWake => false,
        }
    }
}

/// What `launch_steps` did, for the turn of a track between its steps and its service.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StepsLaunch {
    /// No lot: nothing due, or the track may not play.
    Nothing,
    /// A lot left.
    Left,
    /// Refused, the queue of the band full: a lot of service would be refused too.
    QueueFull,
    /// Refused for its graph (unknown, busy): a lot of service may still leave.
    Refused,
}

/// When a lot refused by the scheduler is tried again: at the
/// latest after the shortest of `step` and of `period`, the period of an image given to the
/// scheduler; one rule for the three kinds of lots. Without either, at the next wake.
#[inline]
fn retry_at(now: Nanos, step: Option<NanoDuration>, period: Option<NanoDuration>) -> Retry {
    retry_wait(step, period).map_or(Retry::OnWake, |wait| Retry::At(now.saturating_add(wait)))
}

/// The wait of `retry_at`: the shortest of `step` and of `period`; none without either.
#[inline]
fn retry_wait(step: Option<NanoDuration>, period: Option<NanoDuration>) -> Option<NanoDuration> {
    match (step, period) {
        (Some(step), Some(period)) => Some(step.min(period)),
        (Some(wait), None) | (None, Some(wait)) => Some(wait),
        (None, None) => None,
    }
}

/// Fixed (math): the factor the wait after a lot of service that failed grows by at each
/// failure in a row: a doubling, the classic exponential back-off, which reaches the ceiling in
/// a number of tries that grows only as the logarithm of the ratio of the ceiling to the first
/// wait. The first wait and the ceiling are the settings; the factor is the shape of the rule.
const FAIL_WAIT_GROWTH: u64 = 2;

/// The wait before the next lot of service after `failures` lots of service failed in a row:
/// `first`, grown by `FAIL_WAIT_GROWTH` at each failure after the first, `most` at most.
fn fail_wait_after(first: NanoDuration, most: NanoDuration, failures: u32) -> NanoDuration {
    let growth = FAIL_WAIT_GROWTH
        .checked_pow(failures.saturating_sub(1))
        .unwrap_or(u64::MAX);
    NanoDuration(first.0.saturating_mul(growth)).min(most)
}

/// Lets `what` fall on a worker of the background, never on the thread of the conductor: how long
/// the system takes to take its memory back follows its size. Off the steady state.
///
/// # Errors
///
/// The background refused the task: `what` fell here.
fn drop_apart(scheduler: &Scheduler, what: impl Send + 'static) -> Result<(), TaskError> {
    post_apart(scheduler, Box::new(move |_context| drop(what)))
}

/// Lets `graph`, given up by the stage it was deposited for (refused, superseded, cancelled, or its
/// stage gone), fall on a worker of the background (`drop_apart`). Off the steady state.
fn drop_graph_apart(scheduler: &Scheduler, graph: BoundGraph) {
    if let Err(refused) = drop_apart(scheduler, graph) {
        // Said, never hidden.
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "a graph deposited for an output stage and given up was freed on the conductor: the background refused it ({})",
            refused.code().as_str()
        );
    }
}

/// Posts `body`, made already, to the background. Nothing allocated.
///
/// # Errors
///
/// The background refused the task: what `body` held fell here.
fn post_apart(scheduler: &Scheduler, body: FreeTask) -> Result<(), TaskError> {
    scheduler
        .spawn_boxed(Band::Service, TaskTraits::default(), body)
        .map(drop)
}

/// Fixed (structure): the places of the graphs of a track that play its steps again, one per scope.
#[cfg(feature = "rollback")]
const REPLAY_PLACES: usize = burst::ReplaySlots::LEN;
/// Fixed (structure): none in a build where no track goes back.
#[cfg(not(feature = "rollback"))]
const REPLAY_PLACES: usize = 0;

/// The graph `graph` of `world` is installed in `slot`: its systems take the place of those of
/// the graph before in the table `system.*` reads (`StepSystems::installed`), which fall apart.
fn step_systems_installed(
    scheduler: &Scheduler,
    world: &mut World,
    graph: t3dd_ecs::GraphSlot,
    slot: GraphSlot,
) {
    if let Some(before) = StepSystems::installed(world, scheduler, graph, slot)
        && let Err(refused) = drop_apart(scheduler, before)
    {
        // Said, never hidden.
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the systems of a graph of steps replaced were let go on the conductor: the background refused it ({})",
            refused.code().as_str()
        );
    }
}

/// Posts the task `gone` that frees what was given up (`GoneLanes::into_task`); one test when there
/// is none.
fn free_lanes_apart(scheduler: &Scheduler, gone: Option<FreeTask>) {
    let Some(body) = gone else {
        return;
    };
    if let Err(refused) = post_apart(scheduler, body) {
        // Said, never hidden.
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the memory given up off the steps (a trim, a publication, a consumer) was freed on the conductor: the background refused it ({})",
            refused.code().as_str()
        );
    }
}

/// `frame.service.fail_retry_ms` and `frame.service.fail_retry_max_ms` as the copies of `world`
/// say them, the declared values where they hold none: the first wait (none: the rule of a lot
/// refused) and the longest. After a lot of service that failed only.
fn fail_retry_of(world: &World) -> (Option<NanoDuration>, NanoDuration) {
    let defaults = FrameServiceSettings::default();
    let (first, most) = read_copy(world, FrameServiceSettings::DECL, |copy| {
        let read =
            |setting: t3dd_settings::SettingRef| crate::step::whole(&copy.read(setting.field));
        Some((
            read(FrameServiceSettings::FAIL_RETRY_MS),
            read(FrameServiceSettings::FAIL_RETRY_MAX_MS),
        ))
    })
    .unwrap_or((None, None));
    let first = first.unwrap_or(defaults.fail_retry_ms);
    let most = most.unwrap_or(defaults.fail_retry_max_ms);
    (
        (first != 0).then(|| NanoDuration::from_millis(u64::from(first))),
        NanoDuration::from_millis(u64::from(most)),
    )
}

/// A duration of no length is no duration: a step or a period unknown.
#[inline]
fn some_duration(ns: u64) -> Option<NanoDuration> {
    (ns > 0).then_some(NanoDuration(ns))
}

/// The earlier of two deadlines.
#[inline]
fn earlier(deadline: Option<Nanos>, other: Nanos) -> Option<Nanos> {
    Some(deadline.map_or(other, |deadline| deadline.min(other)))
}

/// The steps of a track at `rate` in one image of a master at `master`, at least one: the
/// ceiling of the quotient of the two cadences, exact.
fn steps_per_image(rate: Rate, master: Rate) -> usize {
    // rate / master = (rate.num × master.den) / (rate.den × master.num).
    let num = u64::from(rate.num()).saturating_mul(u64::from(master.den()));
    let den = u64::from(rate.den()).saturating_mul(u64::from(master.num()));
    if den == 0 {
        return 1;
    }
    usize::try_from(num.div_ceil(den))
        .unwrap_or(usize::MAX)
        .max(1)
}

/// The period of `rate`, in nanoseconds.
#[inline]
fn period_of(rate: Rate) -> NanoDuration {
    NanoDuration(u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX).max(1))
}

impl FrameConductor {
    /// A conductor on `attached`, the thread attached to `scheduler` as its conductor, that
    /// sleeps by `waiter`: its port of end is registered now, for `frame.tracks.limit` lots
    /// in flight plus one image (a larger port takes its place when stages are added); the
    /// table of tracks has room for `frame.tracks.initial`.
    ///
    /// # Errors
    ///
    /// A value of `settings` outside the bounds of its setting (`setting.out_of_range`, the
    /// bounds cited: `FrameSettings::check`); `frame.tracks.initial` above
    /// `frame.tracks.limit` (`setting.invalid_combination`, both named); the table of ports is
    /// full (`task.port_table_full`).
    pub fn new(
        settings: &FrameSettings,
        waiter: Box<dyn ConductorWaiter>,
        attached: AttachedThread,
        scheduler: &Scheduler,
        drive: ConductorDrive,
    ) -> Result<Self, FrameError> {
        let board = OutputBoard::new(
            waiter.wake_handle(),
            scheduler.clock(),
            0,
            &OutputBoardSettings::default(),
        );
        Self::with_output_board(settings, waiter, attached, scheduler, drive, board)
    }

    /// The same, on `board`, the board of the outputs the host made before it, on the thread
    /// that leads it, with the wake of `waiter`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A24.4):
    /// the modules installed before took their handles from it.
    ///
    /// # Errors
    ///
    /// Those of `new`; `frame.board_of_another_wait` when `board` wakes another wait than
    /// `waiter`'s, whose requests would never wake this conductor; `frame.board_served` when
    /// another conductor served `board` already.
    pub fn with_output_board(
        settings: &FrameSettings,
        waiter: Box<dyn ConductorWaiter>,
        attached: AttachedThread,
        scheduler: &Scheduler,
        drive: ConductorDrive,
        board: OutputBoard,
    ) -> Result<Self, FrameError> {
        settings.check()?;
        let wake = waiter.wake_handle();
        let player = LoopPlayer::new(scheduler, PLAYER_NAME, Family::Frame, wake.to_waker());
        // Attached as a participant, it plays on its own attachment (`slice_of`).
        attached.woken_by(wake.to_waker());
        if !board.requests().wakes_through(&wake) {
            return Err(errors::board_of_another_wait());
        }
        // The account of the channels presented late of the stages: declared once, before
        // anything is made.
        let consumers_account =
            declare_account(CONSUMERS_ACCOUNT).map_err(|error| account_refused(error.code()))?;
        // A board another conductor served is refused, its desk closed for ever: read first, so
        // that nothing is made for it.
        if board.graph_compiler().is_some() {
            return Err(errors::board_served());
        }
        let capacity =
            NonZeroUsize::new(settings.tracks_limit.saturating_add(1)).unwrap_or(NonZeroUsize::MIN);
        let port = Arc::new(FrameCompletionPort::new(capacity, wake.clone()));
        let port_id = scheduler
            .register_port(Arc::clone(&port) as Arc<dyn t3dd_tasks::CompletionPort>)
            .map_err(|error| errors::graph(&error))?;
        // What the modules compile the graph of a stage they ask with
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.2),
        // lent once the last step that can fail is passed: a conductor refused never
        // leaves the board served. Lent meanwhile by another conductor: its port given back.
        if !board.lend_compiler(scheduler.graph_compiler()) {
            let _ = scheduler.unregister_port(port_id);
            return Err(errors::board_served());
        }
        let clock = scheduler.clock();
        let owners = settings.tracks_initial.saturating_add(1);
        let mut touched = TouchedMarks::default();
        touched.reserve(settings.tracks_initial, 0);
        let mut conductor = Self {
            settings: *settings,
            drive,
            waiter,
            wait_asked: None,
            attached,
            player,
            clock,
            port,
            port_id,
            port_flight: 0,
            retired: Vec::new(),
            retired_released: 0,
            owners_target: owners,
            slots_target: 0,
            service_held: false,
            main_steps_held: false,
            sim_started: false,
            inputs_sampled: false,
            closed: false,
            ring_order: RingOrder::default(),
            master_kept: false,
            ring_rank: Vec::new(),
            ring_stages: Vec::new(),
            tracks: TrackTable::new(settings.tracks_initial, settings.tracks_limit),
            entries: Vec::with_capacity(settings.tracks_initial),
            #[cfg(feature = "paired-tracks")]
            pairs: Vec::new(),
            main_track: None,
            main_load: Some(Box::new(MainServiceLoad {
                output: Some(board.clone()),
                ..MainServiceLoad::new(owners, settings.tracks_initial)
            })),
            kept_service_hook: None,
            kept_settings: None,
            status_board: None,
            history: Arc::new(OnceTable::new()),
            history_limits: Arc::new(HistoryLimits::new()),
            image_history: Arc::new(OnceTable::new()),
            quota_history: Arc::new(OnceTable::new()),
            print_history: Arc::new(OnceTable::new()),
            history_spans: {
                let defaults = FrameHistorySettings::default();
                (defaults.span_ms, defaults.image_rate_ceiling_hz)
            },
            history_waits: HistoryWaits::default(),
            history_generation: 0,
            history_target: None,
            history_owed: (0, 0),
            limit_reload: limit::LimitReload::default(),
            cycle_times: false,
            cycle_ns: None,
            touched,
            service_due: None,
            main_reasons: ServiceReasons::default(),
            idle_series: false,
            stages: Vec::new(),
            held_stages: 0,
            stage_news: false,
            graphs_waiting: 0,
            consumer_news: false,
            consumer_hall: ConsumerHall::default(),
            consumers_account,
            groups: Vec::new(),
            image_pass: 0,
            graphs_to_release: Vec::new(),
            free_places: FreePlaces::default(),
            stage_names: StageNames {
                new: t3dd_collections::NewNames::at_most(settings.output_names_limit),
                said: false,
            },
            stage_added: false,
            mode_before_lockstep: None,
            lockstep_in_force: settings.clock_mode == ClockMode::Lockstep,
            lockstep_wait_said: false,
            order_spare: Vec::new(),
            rank_spare: Vec::new(),
            moved_spare: Vec::new(),
            lockstep_tracks: 0,
            lockstep_recount: false,
            returns_owed: 0,
            #[cfg(test)]
            refuse_next_ring: false,
            master: None,
            spare_returns: Vec::with_capacity(owners),
            gathered_returns: Vec::with_capacity(owners),
            spare_owner_lists: SpareOwnerLists::default(),
            in_flight: 0,
            waiting: 0,
            blocked: 0,
            returns_over_half: 0,
            out_over_half: 0,
            finishes_due: 0,
            holds: Vec::new(),
            alone_holds: 0,
            lending: Lending::default(),
            returns_recount: false,
            source: None,
            beat_image: None,
            markers: None,
            presentation: None,
            target_period: None,
            period_stale: false,
            lockstep: LockstepPhase::Steps,
            host_anchored: false,
            last_now: clock.now(),
            asks: Arc::new(AtomicU32::new(0)),
            asked: 0,
            timer_slack_posed: 0,
            run_stop: (0, 0),
            master_named_anew: false,
            run_started: None,
            run_steps_from: 0,
            in_run: false,
            run_end_unsaid: false,
            status: ConductorStatus::default(),
            measured: None,
            measure_new: false,
            costs_workers: None,
            wake_missing_said: false,
            costs: None,
            costs_measure: 0,
            costs_owed: 0,
            clock_fresh: 0,
            reloaded: Vec::with_capacity(reloads_for(settings.tracks_initial)),
            board,
            news_only: Vec::new(),
            any_news_only: false,
            resting: 0,
            rest: Rest::new(),
            removing: 0,
            removed: Vec::with_capacity(settings.tracks_initial),
            vacated: Vec::with_capacity(settings.tracks_initial),
            cycle_zone: Self::cycle_zone_site(),
        };
        // The hook of end of the lots of steps: a step a failed run leaves is closed
        // on the worker, before its world comes back. Placed here, so that no host forgets it;
        // the port is new, so the placing holds.
        let _ = crate::step::place_step_hooks(&mut conductor);
        conductor.pose_timer_slack();
        Ok(conductor)
    }

    /// Poses `frame.wait.timer_slack_ns`, the slack asked, on the conductor's thread when it is
    /// not the slack the thread has (`timer_slack_posed`): 0 gives the thread back the slack of
    /// its process. A system without a timer slack, or one that refuses it, leaves the slack as
    /// it was, said in the journal: what is in force stays what the system took. When the
    /// conductor is made, and after a change of the settings of the wait: off the steady state.
    fn pose_timer_slack(&mut self) {
        let slack = self.settings.wait_timer_slack_ns;
        if slack == self.timer_slack_posed {
            return;
        }
        match self
            .attached
            .set_timer_slack(NonZeroU64::new(u64::from(slack)))
        {
            Ok(()) => self.timer_slack_posed = slack,
            Err(refused) => t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "frame.wait.timer_slack_ns is not posed on the thread of the conductor: {}",
                refused.to_string()
            ),
        }
    }

    /// Places the hook of the service lot of the main track; none removes it.
    /// Placed at once when the main service state is at home, otherwise kept and placed when
    /// it comes back: it follows the main track, never a world.
    pub fn set_service_hook(&mut self, hook: Option<ServiceHook>) {
        match self.main_load.as_deref_mut() {
            Some(load) => {
                load.hook = hook;
                self.kept_service_hook = None;
            }
            None => self.kept_service_hook = Some(hook),
        }
    }

    /// The board each cycle writes its state on, from the next cycle; none: nothing written.
    /// A board set is written whole at its first cycle, and reads the lateness of the wakes.
    pub fn set_status_board(&mut self, mut board: Option<Box<StatusBoard>>) {
        if let Some(board) = board.as_deref_mut() {
            board.read_lateness(self.waiter.lateness());
            board.read_requests(self.publish_request());
            board.read_history(
                Arc::clone(&self.history),
                Arc::clone(&self.image_history),
                Arc::clone(&self.quota_history),
                Arc::clone(&self.print_history),
                Arc::clone(&self.history_limits),
            );
            self.touched.every_track(&self.tracks);
            self.touched.every_stage(self.stages.len());
        }
        self.status_board = board;
    }

    /// The time of the last cycle, from its instant to its end, when `frame.history.step_times`
    /// asks for it.
    pub(crate) fn cycle_ns(&self) -> Option<u64> {
        self.cycle_ns
    }

    /// The call that paused `track` last, the null invocation for a pause of the host or on a
    /// fault, or for a track that is not there.
    pub(crate) fn paused_by(&self, track: TrackId) -> InvocationId {
        self.entries
            .get(usize::from(track.to_raw()))
            .and_then(Option::as_ref)
            .map_or(InvocationId::NONE, |entry| entry.paused_by)
    }

    /// The tracks and stages changed since the board last read them.
    pub(crate) fn touched(&self) -> &TouchedMarks {
        &self.touched
    }

    /// The tests of the board: `track`, at home, as if node 1 had read `clock` in the copies of
    /// its world and a lot of service of the main track had told waits for it; its clock is
    /// read again at its next cycle at home. Whether the track is at home.
    #[cfg(test)]
    pub(crate) fn read_clock_again(&mut self, track: TrackId, clock: TrackClockSettings) -> bool {
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return false;
        };
        let Some(lot) = track_lot(&mut entry.carrier) else {
            return false;
        };
        lot.boundary = TrackBoundary::new(clock);
        mark_clock_fresh(entry, &mut self.clock_fresh);
        true
    }

    /// The time of the last cycle, or of the start: what a track added now is anchored at.
    pub fn time(&self) -> Nanos {
        self.last_now
    }

    /// The instant now, off a cycle: the conductor's own clock, never before the last cycle, or
    /// the host's last time when it drives.
    fn present(&self) -> Nanos {
        match self.drive {
            ConductorDrive::Owned => self.last_now.max(self.clock.now()),
            ConductorDrive::Host => self.last_now,
        }
    }

    /// The handle that wakes the conductor: for the commands, the journal, the sources.
    pub fn wake_handle(&self) -> WakeHandle {
        self.waiter.wake_handle()
    }

    /// The handle that asks the conductor for images of its stages, for the modules that ask on
    /// behalf of the system: the window, the presentation, the graphics card. Taken at their
    /// installation, off the frame.
    pub fn image_requests(&self) -> ImageRequestHandle {
        self.board.image_requests()
    }

    /// The activity of `module` on `stage` of `generation`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.3): a view of its board (`OutputBoard::output_activity`).
    ///
    /// # Errors
    ///
    /// Those of `OutputBoard::output_activity`.
    pub fn output_activity(
        &self,
        stage: OutputId,
        generation: u32,
        module: ModuleName,
    ) -> Result<OutputActivity, FrameError> {
        self.board.output_activity(stage, generation, module)
    }

    /// Gives back every place of activity of `module`, after the host stopped it: the places
    /// given back (`ActivityReleaser::release`).
    pub fn release_activities(&self, module: ModuleName) -> u32 {
        self.board.activity_releaser().release(module)
    }

    /// The handle that gives back the places of a module without holding the conductor.
    pub fn activity_releaser(&self) -> ActivityReleaser {
        self.board.activity_releaser()
    }

    /// The board of its outputs, to publish for the commands `frame.output.activity.*`.
    pub fn output_board(&self) -> OutputBoard {
        self.board.clone()
    }

    /// The instant `frame.run.stop_after_ms` stops the loop at: from the start of the run.
    fn run_stop_due(&self, now: Nanos) -> Nanos {
        self.run_started
            .unwrap_or(now)
            .saturating_add(NanoDuration::from_millis(self.run_stop.1))
    }

    /// A run starts at `now`: `frame.run.stop_after_ms` counts from there, and
    /// `frame.run.stop_after_ticks` from the steps the main track played so far.
    fn begin_run(&mut self, now: Nanos) {
        self.run_started = Some(now);
        self.follow_main_track();
    }

    /// The main track is set, or a run starts: `frame.run.stop_after_ticks` counts the steps of
    /// the main track from now, never the steps of the one before against it, and the limits of
    /// the reads of the history follow its copies. Off the steady state.
    fn follow_main_track(&mut self) {
        self.history_limits.follow_main(self.main_track);
        self.run_steps_from = self
            .main_track
            .and_then(|main| self.track_steps(main))
            .unwrap_or(0);
    }

    /// The run ends by itself, for `setting`. Under `run`, as a stop asked (`ConductorStop`):
    /// the cycle under way ends, then the lots in flight are taken back. Otherwise (a host that
    /// drives the conductor, or a caller of `cycle`), nothing is asked of a loop that is not
    /// there: the report of the cycle says it (`CycleReport::run_ended`), once, and the next
    /// cycle starts a new run. Said in the journal.
    fn stop_by_itself(&mut self, setting: &str) {
        if self.in_run {
            if self.asked & ASK_STOP != 0 {
                return;
            }
            self.ask_stop();
        } else {
            if self.run_end_unsaid {
                return;
            }
            self.run_end_unsaid = true;
        }
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "the run ends by itself, as {} asks",
            setting
        );
    }

    /// `frame.run.*` as the copies of `world`, the main track's, say them, after a version was
    /// applied there. A value the copies do not hold stays.
    fn follow_run(&mut self, world: &World) {
        let read = read_copy(world, FrameRunSettings::DECL, |copy| {
            let word = |setting: t3dd_settings::SettingRef| copy.read(setting.field).as_unsigned();
            Some((
                word(FrameRunSettings::STOP_AFTER_TICKS),
                word(FrameRunSettings::STOP_AFTER_MS),
            ))
        });
        if let Some((ticks, ms)) = read {
            self.run_stop = (
                ticks.unwrap_or(self.run_stop.0),
                ms.unwrap_or(self.run_stop.1),
            );
        }
    }

    /// `frame.output.phase_master` as the copies of `world`, the main track's, say it, after a
    /// version was applied there: another name than the one in force is taken, and the master
    /// is found again once the lot is home (`phase_master_moved`). A value the copies do not hold
    /// stays.
    fn follow_phase_master(&mut self, world: &World) {
        // The key packed in place: no text, no heap.
        let named = read_copy(world, FrameOutputSettings::DECL, |copy| {
            <NameKey as t3dd_settings::SettingType>::from_value(
                &copy.read(FrameOutputSettings::PHASE_MASTER.field),
            )
            .ok()
        });
        if let Some(name) = named
            && name != self.settings.phase_master
        {
            self.settings.phase_master = name;
            self.master_named_anew = true;
        }
    }

    /// `frame.clock_mode` as the copies of `world`, the main track's, say it, after a version was
    /// applied there: another mode than the one in force is taken, by the tracks added from now
    /// on, and by each track at its next cycle at home, before its next lot of steps
    /// (`follow_clock_waits`): the next boundary of each track (§9). A value the copies do not
    /// hold stays. No allocation: a word per track.
    fn follow_clock_mode(&mut self, world: &World) {
        let read = read_copy(world, FrameTimeSettings::DECL, |copy| {
            <ClockMode as t3dd_settings::SettingType>::from_value(
                &copy.read(FrameTimeSettings::CLOCK_MODE.field),
            )
            .ok()
        });
        let Some(mode) = read else {
            return;
        };
        if mode == self.settings.clock_mode {
            return;
        }
        if mode == ClockMode::Lockstep {
            // What a track born while the switch is refused takes (`insert_track`).
            self.mode_before_lockstep = Some(self.settings.clock_mode);
        }
        self.lockstep_in_force = mode == ClockMode::Lockstep && self.held_stages != 0;
        self.settings.clock_mode = mode;
        for entry in self.entries.iter_mut().flatten() {
            entry.mode_moved = true;
            mark_clock_fresh(entry, &mut self.clock_fresh);
        }
    }

    /// The phase master was named anew
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A14.135): it is found again, or falls back on `main`, and each track takes
    /// its steps per image and the order of the stages again by the reload of its ring at its next
    /// service point, as when a stage is added. A ring the lockstep could not take is said in the
    /// journal, the ring as it was. Off the steady state: only after a change.
    fn phase_master_moved(&mut self, scheduler: &Scheduler) {
        if let Err(error) = self.stages_changed(scheduler) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the steps per image of the tracks in lockstep could not follow the phase master named anew ({}): their ring stays as it was",
                error.code.as_str()
            );
        }
    }

    /// The loop asks itself to stop: in the word, for a read off the cycle, and in what the
    /// cycle under way read.
    fn ask_stop(&mut self) {
        self.asks.fetch_or(ASK_STOP, Ordering::Release);
        self.asked |= ASK_STOP;
    }

    /// Whether a stop is asked now, read again: between the slices of a play without a worker
    /// of the frame, off the cycle.
    fn stop_asked(&self) -> bool {
        self.asks.load(Ordering::Acquire) & ASK_STOP != 0
    }

    /// Whether the cycle under way was asked to publish the state (`frame.state_published`).
    pub(crate) fn publication_asked(&self) -> bool {
        self.asked & ASK_PUBLISH != 0
    }

    /// The request a wait makes the loop publish its state by.
    fn publish_request(&self) -> PublishRequest {
        PublishRequest {
            asks: Arc::clone(&self.asks),
            wake: self.waiter.wake_handle(),
        }
    }

    /// The request that stops `run`.
    pub fn stop_handle(&self) -> ConductorStop {
        ConductorStop {
            asks: Arc::clone(&self.asks),
            wake: self.waiter.wake_handle(),
        }
    }

    /// Places the hook of end of the runs of `kind`: once only, `false` when one is already
    /// placed.
    pub fn set_run_end_hook(&mut self, kind: LotKind, hook: RunEndHook) -> bool {
        // A port replaced keeps lots in flight: they end through the same hook.
        for retired in &self.retired {
            let _ = retired.port.set_hook(kind, hook);
        }
        self.port.set_hook(kind, hook)
    }

    /// The pacing markers; none by default.
    pub fn set_pacing_markers(&mut self, markers: Option<Box<dyn PacingMarkers>>) {
        self.markers = markers;
    }

    /// The presentation clock P2 fills, or the simulated one of the test stage; none by
    /// default.
    pub fn set_presentation_clock(&mut self, clock: Option<Box<dyn PresentationClock>>) {
        self.presentation = clock;
    }

    /// The presentation clock, if one was given.
    pub fn presentation_clock(&self) -> Option<&dyn PresentationClock> {
        self.presentation.as_deref()
    }

    /// The hook of `track`; none removes it.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`.
    pub fn set_track_hook(
        &mut self,
        track: TrackId,
        hook: Option<Box<dyn TrackHook>>,
    ) -> Result<(), FrameError> {
        self.tracks.find(track)?;
        if let Some(entry) = entry_in(&mut self.entries, track) {
            entry.hook = hook;
            wait_on(entry, &mut self.waiting, None);
            // What the hook says of its clock, taken at its next cycle at home.
            entry.mode_moved = true;
            mark_clock_fresh(entry, &mut self.clock_fresh);
        }
        Ok(())
    }

    /// The main track: the first added whose graph of service is the main one, unless set. Its
    /// service lot carries the settings service and the hook of the service lot. Set, its step
    /// gives the period of an image from the next cycle, when no stage has a cadence of its
    /// own.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`; `frame.main_service_missing`, a track whose graph of service is
    /// not the main one.
    pub fn set_main_track(&mut self, track: TrackId) -> Result<(), FrameError> {
        self.tracks.find(track)?;
        // Already the main track: nothing changes, the count of `frame.run.stop_after_ticks`
        // included.
        if self.main_track == Some(track) {
            return Ok(());
        }
        // A track whose removal was accepted never becomes the main track.
        if self.entry(track).is_some_and(|entry| entry.removing) {
            return Err(errors::removed_track_unknown(track));
        }
        if !self.entry(track).is_some_and(|entry| entry.main_service) {
            return Err(t3dd_base::EngineError::new(
                crate::service::codes::MAIN_SERVICE_MISSING,
                t3dd_base::message!("the track {track} has no main graph of service: it cannot be the main track", track = track.to_raw();
                                    hint = "add the track with the graph of ServiceTemplate::main"),
            ));
        }
        self.main_track = Some(track);
        self.follow_main_track();
        // Its step may give the period: computed again at the next cycle.
        self.period_stale = true;
        Ok(())
    }

    /// The main track.
    pub fn main_track(&self) -> Option<TrackId> {
        self.main_track
    }

    /// The state of the main track's settings service, at home between two of its lots:
    /// what the host fills before `run` (the service, the global ring of the record).
    pub fn main_service_load(&mut self) -> Option<&mut MainServiceLoad> {
        self.main_load.as_deref_mut()
    }

    /// The table of tracks.
    pub fn tracks(&self) -> &TrackTable {
        &self.tracks
    }

    /// The pauses of `track` said from now on to `registry`, where its table of commands is open;
    /// nothing without one.
    pub(crate) fn say_pauses_of(
        &mut self,
        track: TrackId,
        registry: Option<Arc<t3dd_command::Registry>>,
    ) {
        if let Some(registry) = registry
            && let Some(sim) = self.tracks.get_mut(track)
        {
            sim.say_pauses_to(registry, track);
        }
    }

    /// The track `track`, to change it from outside the conductor in a test: pause, resume, clock.
    /// What the conductor counts of the tracks is counted again. Never in a shipped build: a host
    /// changes a track by the commands, which wake it and end its lot first.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn track_mut(&mut self, track: TrackId) -> Option<&mut SimTrack> {
        self.rest.recount();
        self.lockstep_recount = true;
        self.period_stale = true;
        self.touched.every_track(&self.tracks);
        self.tracks.get_mut(track)
    }

    /// The board of the state of the loop, when the host gave one.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn status_board(&self) -> Option<&StatusBoard> {
        self.status_board.as_deref()
    }

    /// Whether the clock of `track` is to be read again with a new rate that waits for it.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn new_rate_waits(&self, track: TrackId) -> bool {
        self.entry(track)
            .is_some_and(|entry| entry.clock_fresh && entry.clock_waits.rate())
    }

    /// Gives `track` the role `role`, when a pair forms or ends; nothing for a track it does not
    /// have.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn set_role(&mut self, track: TrackId, role: crate::track::TrackRole) {
        if let Some(sim) = self.tracks.get_mut(track) {
            sim.role = role;
        }
    }

    /// The turn a call left in the lot of steps of `track` that just came home, if any: one test of an
    /// empty field otherwise.
    #[cfg(feature = "rollback")]
    fn follow_turn_left(&mut self, scheduler: &Scheduler, track: TrackId) {
        let turn = entry_in(&mut self.entries, track)
            .and_then(|entry| track_lot(&mut entry.carrier))
            .and_then(|lot| lot.control.take_turn());
        if let Some(turn) = turn {
            self.follow_turn(scheduler, track, turn);
        }
    }

    /// The turn a call left in a lot of `track`, back home: the track takes its role, or plays from
    /// the step its world went back to. Rare: never on an ordinary return.
    #[cfg(feature = "rollback")]
    #[cold]
    fn follow_turn(&mut self, scheduler: &Scheduler, track: TrackId, turn: crate::resim::Turn) {
        use crate::resim::Turn;
        let now = self.last_now;
        match turn {
            Turn::Again(again) => return self.begin_burst(scheduler, track, again),
            Turn::Predict(true) => self.follow_replay(scheduler, track),
            Turn::Predict(false) | Turn::Back { .. } => {}
        }
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return;
        };
        match turn {
            Turn::Predict(predicts) => {
                sim.predict(predicts);
                self.count_predicting();
            }
            Turn::Back { next, start } => {
                let (from, before) = (sim.clock.next_tick(), sim.state);
                sim.go_back(next, start, now);
                entry.ring.go_back(from, next);
                self.rest.moved(before, sim.state);
                if let Some(lot) = track_lot(&mut entry.carrier) {
                    lot.boundary.planned_up_to(track, next);
                }
            }
            // Followed above.
            Turn::Again(_) => {}
        }
        self.touched.track(track);
    }

    /// Tells each track how many of them predict. A walk of the tracks, when one began or ended.
    #[cfg(feature = "rollback")]
    fn count_predicting(&mut self) {
        let predicts =
            |sim: &SimTrack| matches!(sim.role, crate::track::TrackRole::Predicting { .. });
        let count = self.tracks.iter().filter(|(_, sim)| predicts(sim)).count();
        for (_, sim) in self.tracks.iter_mut() {
            sim.predicting = t3dd_base::saturated_u32(count);
        }
    }

    /// Groups the tracks of `group` (`TrackTable::form_group`), between two cycles. Each track is
    /// marked changed, and the next cycle counts the tracks awake again. The steps of a
    /// `frame.step` a track played alone end there, cut short, the track paused: a group is
    /// controlled whole.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`; `frame.group_invalid`: no track, one named twice, or one already in
    /// a group.
    pub fn form_group(&mut self, group: TrackGroup) -> Result<GroupId, FrameError> {
        self.rest.recount();
        self.touched.every_track(&self.tracks);
        let tracks = group.tracks.clone();
        let formed = self.tracks.form_group(group)?;
        for track in tracks.iter() {
            self.end_alone_steps(*track, self.last_now);
        }
        Ok(formed)
    }

    /// Dissolves the group `group`, between two cycles: its tracks are alone again, and the
    /// commands that held them together end at their next boundary. `None` when no group has this
    /// identifier.
    pub fn dissolve_group(&mut self, group: GroupId) -> Option<TrackGroup> {
        self.rest.recount();
        self.touched.every_track(&self.tracks);
        self.tracks.dissolve_group(group)
    }

    /// The slots of the graphs of `track`.
    pub fn track_slots(&self, track: TrackId) -> Option<&TrackSlots> {
        Some(&self.entry(track)?.slots)
    }

    /// The ring of `track`.
    pub fn ring(&self, track: TrackId) -> Option<&FrameRing> {
        Some(&self.entry(track)?.ring)
    }

    /// The input of `track`'s lots, when it is home.
    ///
    /// An accessor for the host, not for a use at each image: each call makes the next cycle
    /// count the lists of returns of every track and stage again, by a walk at its head.
    pub fn track_lot(&mut self, track: TrackId) -> Option<&mut TrackLot> {
        // What is done with it is not known here: the lists of returns are counted again.
        self.returns_recount = true;
        self.lot_home(track)
    }

    /// The input of `output`'s images, when it is home.
    ///
    /// An accessor for the host, not for a use at each image: each call makes the next cycle
    /// count the lists of returns of every track and stage again, by a walk at its head.
    pub fn image_input(&mut self, output: OutputId) -> Option<&mut ImageInput> {
        self.returns_recount = true;
        image_input(&mut held_at_mut(&mut self.stages, usize::from(output.0))?.carrier)
    }

    /// The input of `track`'s lots, when it is home, for the conductor itself: what it does
    /// with it keeps the count of the lists of returns over half full.
    pub(crate) fn lot_home(&mut self, track: TrackId) -> Option<&mut TrackLot> {
        track_lot(&mut self.entry_mut(track)?.carrier)
    }

    /// The lots of steps and of service launched for `track`, and those refused.
    pub fn track_lots(
        &self,
        track: TrackId,
    ) -> Option<([u64; LotKind::TRACK_KINDS], [u64; LotKind::TRACK_KINDS])> {
        let entry = self.entry(track)?;
        Some((entry.lots, entry.refused))
    }

    /// The steps `track` played.
    pub fn track_steps(&self, track: TrackId) -> Option<u64> {
        Some(self.entry(track)?.steps)
    }

    /// The steps `track` skipped asleep, as if they were played.
    pub fn steps_slept(&self, track: TrackId) -> Option<u64> {
        self.tracks.get(track).map(SimTrack::steps_slept)
    }

    /// The sleeps `track` asked that the loop held awake: in lockstep before a step of its
    /// next turn, which it plays whole, or while it owes a stage what it lost.
    pub fn sleeps_held(&self, track: TrackId) -> Option<u64> {
        Some(self.entry(track)?.sleeps_held)
    }

    /// Whether `track` has a lot in flight.
    pub fn in_flight_of(&self, track: TrackId) -> bool {
        self.entry(track)
            .is_some_and(|entry| entry.flight.is_some())
    }

    /// The lots in flight.
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// The lots back in the ports and not yet taken: a host that drives the conductor reads
    /// it to know its lots ended, without waiting.
    pub fn lots_back(&self) -> usize {
        self.ports().map(FrameCompletionPort::waiting).sum()
    }

    /// Every port lots come back through: the port of end, then those it replaced.
    fn ports(&self) -> impl Iterator<Item = &FrameCompletionPort> {
        core::iter::once(&*self.port).chain(self.retired.iter().map(|retired| &*retired.port))
    }

    /// Whether `track` must publish again for a stage: what it owes a stage that may skip, or a
    /// resume waiting for its next lot of steps. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn owes_publication(&self, track: TrackId) -> bool {
        self.entry(track).is_some_and(|entry| {
            entry.resume.is_some()
                || self
                    .views_of(entry)
                    .any(|run| run == ViewRun::Open { owes: true })
        })
    }

    /// Whether a view of `track` waits for a complete publication
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (a)). Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn awaits_complete(&self, track: TrackId) -> bool {
        self.entry(track)
            .is_some_and(|entry| self.views_of(entry).any(|run| run == ViewRun::Awaiting))
    }

    /// The runs of the views on the track of `entry`, in the order of the rings.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    fn views_of(&self, entry: &TrackEntry) -> impl Iterator<Item = ViewRun> {
        let views = self.skipping_stages().iter();
        views.filter_map(|&stage| entry.runs.get(usize::from(stage)).copied())
    }

    /// The lots the port of end holds: `frame.tracks.limit`, or the tracks that live past a limit
    /// lowered, plus one per stage.
    pub fn port_capacity(&self) -> usize {
        self.port.capacity()
    }

    /// The counts of the conductor.
    pub fn status(&self) -> ConductorStatus {
        ConductorStatus {
            events: ConductorEvents {
                system_image_wakes: self.board.requests().wakes(),
                ..self.status.events
            },
            ..self.status
        }
    }

    /// The precision of its waits.
    pub fn wait_precision(&self) -> WaitPrecision {
        self.waiter.precision()
    }

    /// The longest it plays in one go what has no worker (`frame.wait.play_slice_us`), as in
    /// force now: taken at the boundary after a change. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn play_slice_in_force(&self) -> NanoDuration {
        self.settings.play_slice()
    }

    /// The timer slack posed on its thread (`frame.wait.timer_slack_ns`), as in force now: taken
    /// at the boundary after a change, and only when the system took it; 0, the slack of the
    /// process. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn timer_slack_in_force(&self) -> u32 {
        self.timer_slack_posed
    }

    /// The reserves of the rings of the history opened since the conductor was made: one per
    /// new span. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn history_reserves(&self) -> u64 {
        self.history_generation
    }

    /// The tracks and the stages whose rings of the history are not of the reserve in force yet.
    /// Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn history_owed(&self) -> (u32, u32) {
        self.history_owed
    }

    /// The steps the ring of the history of `track` holds. Read by the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn history_steps(&self, track: TrackId) -> Option<usize> {
        self.entry(track)?.history_steps.map(NonZeroUsize::get)
    }

    /// The period of an image given to the scheduler: the shortest period of the stages, or
    /// without a stage of a cadence the nominal step of the main track, or without it the
    /// shortest step of the tracks.
    pub fn target_frame_period(&self) -> Option<NanoDuration> {
        self.target_period
    }

    /// The images of `output` launched, and refused by the scheduler.
    pub fn output_images(&self, output: OutputId) -> Option<(u64, u64)> {
        let stage = held_at(&self.stages, usize::from(output.0))?;
        Some((stage.images, stage.refused))
    }

    /// The changes of the case of the cadences of `output` its last image said, that case by its
    /// rank, and its period: what `frame.cadence_changed` follows.
    pub(crate) fn output_cadence(
        &self,
        output: OutputId,
    ) -> Option<(u64, Option<u8>, Option<u64>)> {
        let stage = held_at(&self.stages, usize::from(output.0))?;
        let period = stage.stage.rate().map(|rate| period_of(rate).0);
        Some((stage.case_changes, stage.case, period))
    }

    /// The images of `output` that failed: what `frame.stage_failed` says of it.
    pub(crate) fn output_failed(&self, output: OutputId) -> Option<u64> {
        Some(held_at(&self.stages, usize::from(output.0))?.failed)
    }

    /// The lots of service of the track `id` that failed in a row, its next one held back by a
    /// wait; 0 where it has no entry.
    pub(crate) fn service_failures(&self, id: TrackId) -> u32 {
        self.entry(id).map_or(0, |entry| entry.service_failures)
    }

    /// Whether the slot of steps of the track `id` is empty while its mode of authority changes:
    /// it plays no step until a lot of service brings the graph of that mode.
    pub(crate) fn waits_for_graph(&self, id: TrackId) -> bool {
        self.entry(id).is_some_and(|entry| entry.step_retired)
    }

    /// The lots of the track `id` that failed, by kind (steps, service): what
    /// `frame.stage_failed` says of it; none where it has no entry.
    pub(crate) fn track_failed(&self, id: TrackId) -> [u64; LotKind::TRACK_KINDS] {
        self.entry(id)
            .map_or([0; LotKind::TRACK_KINDS], |entry| entry.failed)
    }

    /// The steps `output` skipped (`frame.output.steps_skipped`).
    pub fn steps_skipped(&self, output: OutputId) -> Option<u64> {
        Some(held_at(&self.stages, usize::from(output.0))?.skipped)
    }

    /// What `frame.status` says of the drawing of `output`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.2): why its last image left and when, and since when it rests, if it
    /// does.
    pub fn output_drawing(&self, output: OutputId) -> Option<OutputDrawing> {
        let stage = held_at(&self.stages, usize::from(output.0))?;
        Some(OutputDrawing {
            redraw: stage.redraw,
            reason: stage.reason,
            last_image: stage.last_image,
            rested_at: stage.rested_at,
            dated: stage.dated,
            hidden_after: self
                .skips(usize::from(output.0))
                .then(|| hidden_after(stage, &self.settings))
                .flatten(),
        })
    }

    /// The slot of the graph of the image of `output`, which the conductor holds
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.6):
    /// what a test empties to have the scheduler refuse its images.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn output_graph(&self, output: OutputId) -> Option<GraphSlot> {
        held_at(&self.stages, usize::from(output.0)).map(|stage| stage.graph)
    }

    /// What `frame.status` says of the life of `output`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A39.10):
    /// the generation of its place, whether it leaves, and its group of images; none for
    /// a place no stage holds.
    pub(crate) fn output_life(&self, output: OutputId) -> Option<(u32, bool, Option<u32>)> {
        let stage = held_at(&self.stages, usize::from(output.0))?;
        let group = stage
            .group
            .and_then(|group| self.groups.get(usize::from(group)))
            .map(|group| group.id.0);
        Some((stage.generation, stage.leaving, group))
    }

    /// The number of the name of the stage of `output`, interned when it was added: what
    /// `frame.status` says of it
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (c)); none for a place no stage holds, or a name not kept (`StageNames`).
    pub(crate) fn output_name(&self, output: OutputId) -> Option<u32> {
        held_at(&self.stages, usize::from(output.0))?.name_number
    }

    /// What `frame.status` says of the requests of stages of its board.
    pub(crate) fn stage_request_counts(&self) -> StageRequestCounts {
        self.board.stage_request_counts()
    }

    /// What `frame.status` says of the requests that replace the graph of a stage.
    pub(crate) fn graph_request_counts(&self) -> StageRequestCounts {
        self.board.graphs().counts()
    }

    /// The exchanges of the graph of `output` done, and whether a graph taken waits for its own.
    pub(crate) fn output_graph_swaps(&self, output: OutputId) -> Option<(u64, bool)> {
        held_at(&self.stages, usize::from(output.0))
            .map(|stage| (stage.graphs_replaced, stage.next_graph.is_some()))
    }

    /// The run of publications of the view `output` on `track`, and the complete publications it
    /// opened on, as `frame.status` says them; none for a stage that never skips, or a track or
    /// a stage that does not exist
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.15 (e)). Off the frame: the board reads it for a track marked.
    pub(crate) fn view_run(&self, track: TrackId, output: usize) -> Option<(ViewRunState, u64)> {
        if !self.skips(output) {
            return None;
        }
        let entry = self.entry(track)?;
        let state = match *entry.runs.get(output)? {
            ViewRun::Open { owes: false } => ViewRunState::Open,
            ViewRun::Open { owes: true } => ViewRunState::Owing,
            ViewRun::Awaiting => ViewRunState::Awaiting,
            ViewRun::Closed => ViewRunState::Closed,
        };
        Some((
            state,
            entry.completes.get(output).copied().unwrap_or_default(),
        ))
    }

    /// The stages that may skip steps, by their index, in the order of the rings: the views,
    /// each with a run on every track.
    pub(crate) fn skipping_stages(&self) -> &[u16] {
        self.ring_stages
            .get(usize::from(self.ring_order.kept())..)
            .unwrap_or_default()
    }

    /// Whether the stage of index `output` may skip steps: a view, with a run on each track.
    fn skips(&self, output: usize) -> bool {
        self.ring_rank
            .get(output)
            .is_some_and(|&rank| self.ring_order.skips(rank))
    }

    /// Orders the stages in the rings: the stages that must show every step, then those that may
    /// skip, the phase master the first of them, each in the order they were added. While a track
    /// is in lockstep the phase master never skips a step, and comes first of all: each of its
    /// images shows the steps of its turn. The slots waiting in the rings follow: each waits for the
    /// first stage that has not read it. When a stage is added, or the first track enters lockstep
    /// or the last one leaves it; off the steady state.
    fn order_stages(&mut self) {
        self.master_kept = self
            .tracks
            .iter()
            .any(|(_, track)| track.clock.mode() == ClockMode::Lockstep);
        let turns = self.master_kept;
        let master = self.master.map(|(master, _)| master.0);
        // The places that hold a stage, in their order.
        let ranks = || {
            self.stages
                .iter()
                .enumerate()
                .filter(|(_, stage)| stage.is_some())
                .filter_map(|(rank, _)| u16::try_from(rank).ok())
        };
        let every_step = |rank: u16| {
            held_at(&self.stages, usize::from(rank)).is_some_and(|stage| stage.every_step)
        };
        // The lists of the new order are the spare ones, kept with room for every place when a
        // stage is added (`room_to_order`): ordering, a stage removed in a cycle included,
        // allocates nothing.
        let mut order = core::mem::take(&mut self.order_spare);
        order.clear();
        let first = master.filter(|&master| turns || every_step(master));
        order.extend(first);
        order.extend(ranks().filter(|&rank| Some(rank) != first && every_step(rank)));
        let kept = t3dd_base::saturated_u16(order.len());
        order.extend(master.filter(|_| first.is_none()));
        order.extend(ranks().filter(|&rank| Some(rank) != master && !every_step(rank)));
        let stages = t3dd_base::saturated_u16(order.len());
        // By place: a place that holds no stage has no rank.
        let mut rank_of = core::mem::take(&mut self.rank_spare);
        rank_of.clear();
        rank_of.resize(self.stages.len(), u16::MAX);
        for (at, &stage) in order.iter().enumerate() {
            if let (Some(rank), Ok(at)) = (rank_of.get_mut(usize::from(stage)), u16::try_from(at)) {
                *rank = at;
            }
        }
        // The new rank of the stage of each old one; past the stages when it was removed.
        let mut moved = core::mem::take(&mut self.moved_spare);
        moved.clear();
        moved.extend(
            self.ring_stages
                .iter()
                .map(|&stage| rank_of.get(usize::from(stage)).copied().unwrap_or(u16::MAX)),
        );
        self.ring_order = RingOrder::new(stages, kept);
        self.order_spare = core::mem::replace(&mut self.ring_stages, order);
        self.rank_spare = core::mem::replace(&mut self.ring_rank, rank_of);
        let ring_order = self.ring_order;
        for entry in self.entries.iter_mut().flatten() {
            entry.ring.reorder(ring_order, &moved);
            if let Some((_, ring)) = entry.pending_raise.as_mut() {
                ring.reorder(ring_order, &moved);
            }
            if let Some((_, asked)) = asked_ring(entry) {
                *asked = ring_order;
            }
        }
        self.moved_spare = moved;
    }

    /// Room for an order of every place in the lists `order_stages` exchanges: when a stage is
    /// added, off the steady state.
    fn room_to_order(&mut self) {
        let places = self.stages.len();
        for list in [
            &mut self.ring_stages,
            &mut self.ring_rank,
            &mut self.order_spare,
            &mut self.rank_spare,
            &mut self.moved_spare,
        ] {
            reserve_doubling(list, places);
        }
    }

    /// Says to the rings which stages draw only on news, by their rank in the rings, when a stage
    /// is added or one changes its rule: the slots that changed nothing and wait for such a stage
    /// pass it. Grows only when a stage is added.
    fn tell_news_only(&mut self) {
        self.news_only.clear();
        self.news_only.extend(self.ring_stages.iter().map(|&stage| {
            held_at(&self.stages, usize::from(stage))
                .is_some_and(|stage| stage.redraw == OutputRedraw::OnDemand)
        }));
        self.any_news_only = self.news_only.contains(&true);
        for entry in self.entries.iter_mut().flatten() {
            entry.ring.pass_unchanged(&self.news_only);
            if let Some((_, ring)) = entry.pending_raise.as_mut() {
                ring.pass_unchanged(&self.news_only);
            }
        }
    }

    /// The rank of `output` in the rings.
    #[inline]
    fn ring_rank(&self, output: OutputId) -> u16 {
        self.ring_rank
            .get(usize::from(output.0))
            .copied()
            .unwrap_or(u16::MAX)
    }

    /// The load of `output` at its last image, read without a lock.
    pub fn frame_load(&self, output: OutputId) -> Option<FrameLoad> {
        Some(held_at(&self.stages, usize::from(output.0))?.load.read())
    }

    /// The stage that sets the phase of the simulation: the one `frame.output.phase_master`
    /// names, `main` when it names none, the first stage when no stage is called `main`;
    /// whether the name fell back (`frame.phase_master_fallback`).
    pub fn phase_master(&self) -> Option<(OutputId, bool)> {
        self.master
    }

    /// The name `frame.output.phase_master` asks, as the conductor last read it: the stage it
    /// names may be absent, and the master then falls back (`phase_master`).
    pub(crate) fn phase_master_asked(&self) -> NameKey {
        self.settings.phase_master
    }

    /// Finds the phase master among the stages: when a stage is added, off the steady state.
    fn find_phase_master(&self) -> Option<(OutputId, bool)> {
        let find = |name: NameKey| {
            self.stages
                .iter()
                .position(|stage| stage.as_ref().is_some_and(|stage| stage.name == name))
        };
        let first = || self.stages.iter().position(Option::is_some);
        let (rank, fell_back) = match find(self.settings.phase_master) {
            Some(rank) => (rank, false),
            None => (find(super::config::MAIN_OUTPUT).or_else(first)?, true),
        };
        let raw = u16::try_from(rank).ok()?;
        Some((OutputId(raw), fell_back))
    }

    /// Where the lockstep cycle is.
    pub fn lockstep_phase(&self) -> LockstepPhase {
        self.lockstep
    }

    /// The state of the external source, if one drives the loop.
    pub fn clock_source(&self) -> Option<ClockSourceState> {
        self.source.as_ref().map(ExternalClockFeed::state)
    }

    /// The lots that found the port full: zero, by construction.
    pub fn port_lost(&self) -> u64 {
        self.ports().map(FrameCompletionPort::lost).sum()
    }

    fn entry(&self, track: TrackId) -> Option<&TrackEntry> {
        self.entries.get(usize::from(track.to_raw()))?.as_ref()
    }

    fn entry_mut(&mut self, track: TrackId) -> Option<&mut TrackEntry> {
        entry_in(&mut self.entries, track)
    }

    /// The stage of the phase master, if there is a stage.
    fn master_stage(&self) -> Option<&StageEntry> {
        let (master, _) = self.phase_master()?;
        held_at(&self.stages, usize::from(master.0))
    }

    /// The rate of the phase master, if it has one.
    fn master_rate(&self) -> Option<Rate> {
        self.master_stage()?.stage.rate()
    }

    /// The number of the next image of the phase master, if there is a stage.
    fn master_next_image(&self) -> Option<u64> {
        self.master_stage().map(|stage| stage.next_image)
    }

    /// Whether a track in lockstep plays, whether one follows the external source while a
    /// source is posed and not lost, and whether one at a variable step sleeps until a
    /// deadline: one pass over the tracks, once per cycle, after the beats are read. A track in
    /// lockstep that does not play (paused, asleep without a deadline) paces nothing: with none
    /// playing, the phase master follows its own cadence, and its next image bounds the sleep.
    /// One asleep until a deadline paces as if it played: only the turns, or the images, wake it.
    /// One awake whose systems suspended changed since its last step wants the next image: a system
    /// resumed runs at the step played there, which decides again.
    fn paced(&mut self, scheduler: &Scheduler) -> Paced {
        let mut paced = Paced {
            lockstep: false,
            turns: false,
            beats: false,
            images: false,
            images_at: None,
        };
        for (id, track) in self.tracks.iter() {
            let called_back = matches!(track.state, TrackState::Asleep { until: Some(_), .. });
            match track.clock.mode() {
                ClockMode::Lockstep => {
                    paced.turns = true;
                    paced.lockstep |= track.state == TrackState::Awake || called_back;
                }
                ClockMode::External => paced.beats = true,
                ClockMode::Realtime | ClockMode::AsFastAsPossible => {}
            }
            if !wakes_with_images(&track.clock) || matches!(track.state, TrackState::Paused { .. })
            {
                continue;
            }
            // A deadline in simulated time is reached at an instant only in real time; under a
            // source, each variable step lasts the nominal step: each image plays one of the
            // steps before it.
            let Some(entry) = entry_in(&mut self.entries, id) else {
                continue;
            };
            match entry.images_wanted {
                ImagesWanted::At(sim) if track.clock.mode() == ClockMode::Realtime => {
                    paced.images_at = earlier(paced.images_at, track.clock.variable_reach(sim));
                }
                ImagesWanted::Each | ImagesWanted::At(_) => paced.images = true,
                ImagesWanted::None => {}
            }
            paced.images = paced.images
                || (track.state == TrackState::Awake
                    && track_lot(&mut entry.carrier)
                        .and_then(|lot| lot.suspensions)
                        .is_some_and(|seen| scheduler.suspensions_moved(seen)));
        }
        let beating = self
            .source
            .as_ref()
            .is_some_and(|feed| !feed.state().standing.lost);
        paced.beats &= beating;
        paced
    }

    /// The mode in lockstep asks an output stage to start (§3.16): with a track in lockstep and no
    /// stage ever kept, the start is refused. Once a stage was kept, a track in lockstep without
    /// a stage waits for the next one, as a paused track (`007-temps-du-film-et-horloges.md`,
    /// A42.8): one flag read. Before, the tracks in lockstep are counted again only after a
    /// track was added, a track lent to a test, or a track took a new clock mode
    /// (`follow_clock_waits`).
    ///
    /// # Errors
    ///
    /// `frame.lockstep_needs_output`.
    fn lockstep_has_an_output(&mut self) -> Result<(), FrameError> {
        if self.stage_added {
            return Ok(());
        }
        if core::mem::take(&mut self.lockstep_recount) {
            self.lockstep_tracks = t3dd_base::saturated_u32(
                self.tracks
                    .iter()
                    .filter(|(_, track)| track.clock.mode() == ClockMode::Lockstep)
                    .count(),
            );
        }
        if self.lockstep_tracks > 0 {
            return Err(errors::lockstep_needs_output());
        }
        Ok(())
    }

    /// The room of a list of returns: `RETURNS_PER_MAILBOX_SLOT` times the places of a mailbox.
    fn returns_room(&self) -> usize {
        self.settings
            .settings_mailbox_slots
            .saturating_mul(RETURNS_PER_MAILBOX_SLOT)
    }

    /// Whether a track's steps wait for an image.
    fn any_blocked(&self) -> bool {
        self.blocked != 0
    }

    /// Adds a track with its `world` and its `graphs`, anchored at the time of the last
    /// cycle: the table grows when it must, the graphs are installed in slots reserved now,
    /// and its ring, its mailbox and its list of returns are reserved. Off the steady state:
    /// a command adds a track, never a step.
    ///
    /// # Errors
    ///
    /// `frame.track_limit`; the scheduler refused a slot or an installation.
    pub fn add_track(
        &mut self,
        scheduler: &Scheduler,
        spec: TrackSpec,
        world: World,
        graphs: TrackGraphs,
    ) -> Result<TrackId, FrameError> {
        let boundary = TrackBoundary::new(self.settings.track_clock);
        self.insert_track(scheduler, None, spec, world, graphs, boundary)
    }

    /// Keeps the number of a track this conductor does not run: the track a program holds beside
    /// it and plays on a thread of its own. No track of the conductor takes that number; no lot, no
    /// stage and no cycle knows it. Off the steady state, at the start.
    ///
    /// # Errors
    ///
    /// Every number of a track has its place.
    pub fn set_aside_track(&mut self) -> Result<TrackId, FrameError> {
        self.tracks.set_aside()
    }

    /// The writer of the history of the track `id`, born with `world` at `rate`: its ring holds
    /// `frame.history.span_ms` of its steps, as the copies of its world say it until the
    /// conductor first reloaded the rings, the declared value where they hold none, then as the
    /// conductor reloaded them last (a copy may not hold the value said reloaded yet); its box
    /// posted once at its number; and the steps its ring holds. None for a number past the
    /// table. Off the steady state: the ring is reserved here.
    fn step_history(
        &mut self,
        id: TrackId,
        world: &World,
        rate: Rate,
    ) -> Option<(StepHistory, NonZeroUsize)> {
        let defaults = FrameHistorySettings::default();
        if self.history_generation == 0 {
            // One read of the copies for both values.
            let (span_ms, ceiling) = read_copy(world, FrameHistorySettings::DECL, |copy| {
                let read = |setting: t3dd_settings::SettingRef| {
                    crate::step::whole(&copy.read(setting.field))
                };
                Some((
                    read(FrameHistorySettings::SPAN_MS),
                    read(FrameHistorySettings::IMAGE_RATE_CEILING_HZ),
                ))
            })
            .unwrap_or((None, None));
            let span_ms = span_ms.unwrap_or(defaults.span_ms);
            let ceiling = ceiling.unwrap_or(defaults.image_rate_ceiling_hz);
            // Global settings: what the ring of the images of a stage added next is reserved
            // for.
            self.history_spans = (span_ms, ceiling);
        }
        let (span_ms, _) = self.history_spans;
        let post = self
            .history
            .get_or_set(usize::from(id.to_raw()), || Arc::new(HistoryPost::new()))?;
        let steps = steps_for(span_ms, rate);
        let mut history =
            StepHistory::new(steps, Arc::clone(post), self.clock, defaults.step_times);
        history.with_limits(Arc::clone(&self.history_limits), id);
        // Its hours and the limits of all reads, as its copies say them.
        history.follow(world);
        // The history of the quotas of its families, reserved with it: an empty ring without a
        // family, posted all the same, so that the box of its number never shows the quotas of
        // a track that left it; grown when a graph of steps binds families (node S6).
        let families = crate::family::FamilySteps::count_in(world);
        if let Some(post) = self
            .quota_history
            .get_or_set(usize::from(id.to_raw()), || Arc::new(HistoryPost::new()))
        {
            history.with_quotas(QuotaHistory::new(steps, families, Arc::clone(post)));
        }
        // The history of the fingerprints of its world, reserved with it for the interval its
        // copies say: one record, never written, at 0. Copies that do not hold the interval
        // take 0, the value of a game shipped: no fingerprint, never the value of development.
        if let Some(post) = self
            .print_history
            .get_or_set(usize::from(id.to_raw()), || Arc::new(HistoryPost::new()))
        {
            let every = every_ticks(world).unwrap_or_default();
            history.with_prints(PrintHistory::new(steps, every, Arc::clone(post)));
        }
        Some((history, steps))
    }

    /// The reserve of the rings of the history of a track (`track`) or of a stage added now:
    /// that in force, or, while a reload of the rings is under way, the one before, counted
    /// owed, so that the reload reserves its rings anew too.
    fn history_seen_at_birth(&mut self, track: bool) -> u64 {
        if self.history_target.is_none() {
            return self.history_generation;
        }
        let owed = if track {
            &mut self.history_owed.0
        } else {
            &mut self.history_owed.1
        };
        *owed = owed.saturating_add(1);
        self.history_generation.wrapping_sub(1)
    }

    /// Adds a track at `place`, reserved for it, or at the first free place: its clock reads
    /// the settings of the clock of its boundary. Born while a switch to lockstep is refused
    /// (lockstep asked, not in force), it takes the mode asked before lockstep, refused, and
    /// takes lockstep with the others at the next stage. Born while lockstep is in force, it is
    /// born in lockstep, and waits as paused while no stage is held. A start in lockstep is no
    /// refusal: it fails the cycle while no stage was ever kept.
    fn insert_track(
        &mut self,
        scheduler: &Scheduler,
        place: Option<TrackId>,
        spec: TrackSpec,
        mut world: World,
        graphs: TrackGraphs,
        boundary: TrackBoundary,
    ) -> Result<TrackId, FrameError> {
        let master = self.master_rate();
        let clock = boundary.clock_settings();
        // Lockstep asked and not in force: the switch refused, the mode before it taken.
        let refused_mode = self
            .mode_before_lockstep
            .filter(|_| self.settings.clock_mode == ClockMode::Lockstep && !self.lockstep_in_force);
        let mode = refused_mode.unwrap_or(self.settings.clock_mode);
        let settings = clock.clock_settings(mode, spec.rate, master);
        let raise = clock.lockstep_raise(mode, spec.rate, master);
        let spec_rate = spec.rate;
        let mailbox_slots = self.settings.settings_mailbox_slots;
        let returns_room = self.returns_room();
        // The queue of the track, the one its lots fill, reserved to its list of returns, which
        // bounds what it holds; the queue of the lot, exchanged at each launch, receives nothing
        // in a step.
        let mut sim =
            SimTrack::new(spec, settings, self.last_now).with_queue_capacity(returns_room);
        let mut fell_back = false;
        if let Some(source) = &self.source {
            let state = source.state();
            sim.clock.set_external_source(state.standing.cadence);
            if state.standing.lost && sim.clock.mode() == ClockMode::External {
                // Born while the source is lost: in real time like the others, back to the
                // source at its return.
                sim.clock.set_mode(ClockMode::Realtime, self.last_now);
                fell_back = true;
            }
        }
        say_step_mode_refused(&sim);
        let anchor = sim.clock.anchor();
        let step = sim.clock.step();
        let pending = usize::try_from(settings.limits.max_pending_ticks).unwrap_or(usize::MAX);
        let id = match place {
            Some(place) => {
                self.tracks.fill(place, sim)?;
                place
            }
            // Never at a place whose values of before are still to be taken out: the lot that
            // takes them would take those of the track added. Another place is made, past the
            // limit if it must: a track removed leaves room for one at once.
            None => self.tracks.add_apart(sim, &self.vacated)?,
        };
        self.touched
            .reserve(self.tracks.capacity(), self.stages.len());
        self.touched.track(id);
        self.say_pauses_of(id, boundary.registry());
        let main_service = graphs.service.main;
        let trim_nodes = graphs.service.trim.clone();
        // The most nodes a graph of steps of the track holds, its hook naming any: the room of
        // the systems `frame.idle.verify` names, reserved here, off the steps.
        let writer_nodes = graphs
            .more
            .iter()
            .map(BoundGraph::node_count)
            .fold(graphs.step.node_count(), u32::max);
        // A failure gives back all it took: the track, and the slots of graph reserved.
        let slots = match Self::install_all(scheduler, graphs) {
            Ok(slots) => slots,
            Err(error) => {
                let _ = self.tracks.remove(id);
                return Err(error);
            }
        };
        let ring = self
            .ensure_port(scheduler, self.held_stages)
            .map_err(|error| errors::graph(&error))
            .and_then(|()| FrameRing::new(id, self.slots_for(spec_rate), pending, self.ring_order));
        let ring = match ring {
            Ok(ring) => ring,
            Err(error) => {
                Self::release_slots(scheduler, slots.all());
                let _ = self.tracks.remove(id);
                return Err(error);
            }
        };
        step_systems_installed(scheduler, &mut world, crate::step::STEP_GRAPH, slots.step);
        let (history, history_steps) = self.step_history(id, &world, spec_rate).unzip();
        let mut lot = TrackLot::new(id, world, boundary, anchor, step, mailbox_slots);
        lot.reserve_writers(writer_nodes);
        lot.history = history;
        let carrier: Box<dyn RunInput> = Box::new(lot);
        // A measure of costs in force: the world of the track is to take it at its first lot of
        // service. Costs taken back, or none ever given: the world, born without, has nothing
        // to take.
        let costs_seen = if self.costs.is_some() {
            self.costs_owed = self.costs_owed.saturating_add(1);
            0
        } else {
            self.costs_measure
        };
        let slots_more = slots.more.len();
        let entry = TrackEntry {
            carrier: Some(carrier),
            slots,
            ring,
            version_base: VersionBase::default(),
            flight: None,
            hook: None,
            #[cfg(feature = "rollback")]
            burst: None,
            waits_on: None,
            fell_back,
            lockstep_done: false,
            variable_image: 0,
            blocked: Blocked::No,
            left_over_half: false,
            pending_raise: None,
            old_rings: Vec::with_capacity(RINGS_A_RELOAD_RETIRES),
            retry_at: None,
            served_last: false,
            lots: [0; LotKind::TRACK_KINDS],
            refused: [0; LotKind::TRACK_KINDS],
            failed: [0; LotKind::TRACK_KINDS],
            steps: 0,
            sleeps_held: 0,
            sheared_rows: 0,
            images_wanted: ImagesWanted::None,
            asleep_at_image: false,
            replay_wait: None,
            version_hold: None,
            main_service,
            trim_nodes,
            trimming: false,
            clock_reload: None,
            costs_seen,
            history_seen: self.history_seen_at_birth(true),
            history_steps,
            service_failures: 0,
            fail_wait: None,
            history_resteps: false,
            step_retired: false,
            resume_waits: false,
            step_kept: None,
            mode_wait_said: false,
            authority_told: None,
            clock_waits: ClockWaits::default(),
            clock_fresh: false,
            master_moved: None,
            mode_moved: false,
            lockstep_refused: refused_mode.is_some(),
            wake_seen: None,
            changed_until: None,
            read_back: false,
            resume: None,
            through: None,
            paused_by: InvocationId::NONE,
            steps_ended_at: None,
            asked: TrackAsked::of(&clock),
            awake_by: AwakeBy::default(),
            runs: vec![ViewRun::Awaiting; self.stages.len()],
            completes: vec![0; self.stages.len()],
            run_read: None,
            removing: false,
            leaving: Vec::with_capacity(slots_more + REPLAY_PLACES),
            hold: None,
            finish_due: false,
            group: MemberHold::default(),
            held_for_lending: None,
            peak: PeakWatch::default(),
        };
        let place = usize::from(id.to_raw());
        while self.entries.len() <= place {
            self.entries.push(None);
        }
        if let Some(slot) = self.entries.get_mut(place) {
            *slot = Some(entry);
        }
        self.spare_returns.push(SettingsReturns::new(returns_room));
        // One hold at most per track: room for this one, never grown in a cycle.
        self.holds
            .reserve(self.tracks.len().saturating_sub(self.holds.len()));
        self.reserve_owners();
        // The main track by default: the first added whose graph of service is the main one.
        if self.main_track.is_none() && main_service {
            self.main_track = Some(id);
            self.follow_main_track();
        }
        self.retarget(scheduler);
        if let Some((asked, raised)) = raise {
            // Off the frame, once the track exists: a command adds a track, never a step.
            journal_raise(asked, raised, true);
        }
        self.lockstep_recount = true;
        self.rest.recount();
        Ok(id)
    }

    /// Gives back the slots of graph `slots` to the scheduler; one already given back, or
    /// refused, is passed over.
    fn release_slots(scheduler: &Scheduler, slots: impl IntoIterator<Item = GraphSlot>) {
        for slot in slots {
            let _ = scheduler.release_graph_slot(slot);
        }
    }

    /// A port of end of `frame.tracks.limit` lots, or one per track that lives past a limit
    /// lowered, plus one per stage, for `stages` stages (`port_room`): when it is smaller, a
    /// larger one takes its place; the smaller one stays until its lots came back, then is
    /// unregistered. Off the steady state.
    fn ensure_port(&mut self, scheduler: &Scheduler, stages: usize) -> Result<(), GraphError> {
        let wanted = self.port_room(self.tracks.limit(), stages);
        if self.port.capacity() >= wanted {
            return Ok(());
        }
        let capacity = NonZeroUsize::new(wanted).unwrap_or(NonZeroUsize::MIN);
        let port = Arc::new(FrameCompletionPort::with_hooks_of(
            capacity,
            self.waiter.wake_handle(),
            &self.port,
        ));
        let id =
            scheduler.register_port(Arc::clone(&port) as Arc<dyn t3dd_tasks::CompletionPort>)?;
        if let Err(retired) = self.replace_port(scheduler, port, id) {
            self.retired.push(retired);
        }
        Ok(())
    }

    /// Puts `port`, registered as `id`, in the place of the port of end. The port before comes
    /// back when it is unregistered now, nothing able to come back through it any more (a lot
    /// waiting in it still counts in its flight); otherwise, or while a worker still ends a lot
    /// through it (`task.graph_busy`), it comes back retired, for the caller to keep until its
    /// lots are back. No allocation.
    fn replace_port(
        &mut self,
        scheduler: &Scheduler,
        port: Arc<FrameCompletionPort>,
        id: PortId,
    ) -> Result<Arc<FrameCompletionPort>, RetiredPort> {
        let old = core::mem::replace(&mut self.port, port);
        let old_id = core::mem::replace(&mut self.port_id, id);
        let flight = core::mem::take(&mut self.port_flight);
        if flight == 0 && scheduler.unregister_port(old_id).is_ok() {
            Ok(old)
        } else {
            Err(RetiredPort {
                port: old,
                id: old_id,
                flight,
                released: false,
            })
        }
    }

    /// Reserves slots for `graphs` and installs them; on a refusal, every slot it reserved is
    /// given back before the error.
    fn install_all(scheduler: &Scheduler, graphs: TrackGraphs) -> Result<TrackSlots, FrameError> {
        // One graph for each kind of lot of a track, then the others.
        let mut taken = Vec::with_capacity(graphs.more.len() + LotKind::TRACK_KINDS);
        let installed = Self::install_each(scheduler, graphs, &mut taken);
        if installed.is_err() {
            Self::release_slots(scheduler, taken);
        }
        installed
    }

    /// Reserves a slot for each of `graphs` and installs it there, in order, up to the first
    /// refusal: every slot reserved, installed or not, is noted in `taken`.
    fn install_each(
        scheduler: &Scheduler,
        graphs: TrackGraphs,
        taken: &mut Vec<GraphSlot>,
    ) -> Result<TrackSlots, FrameError> {
        let mut install = |graph: BoundGraph| -> Result<GraphSlot, FrameError> {
            let slot = scheduler
                .reserve_graph_slot()
                .map_err(|error| errors::graph(&error))?;
            taken.push(slot);
            scheduler
                .install_graph(slot, graph)
                .map_err(|refused| errors::graph(&refused.error))?;
            Ok(slot)
        };
        Ok(TrackSlots {
            step: install(graphs.step)?,
            service: install(graphs.service.graph)?,
            more: graphs
                .more
                .into_iter()
                .map(install)
                .collect::<Result<_, _>>()?,
            #[cfg(feature = "rollback")]
            replay: burst::ReplaySlots::default(),
        })
    }

    /// The slots one image may take: every slot of as many tracks as the table holds.
    fn image_slots(&self) -> usize {
        let most = self
            .entries
            .iter()
            .flatten()
            .map(|entry| entry.ring.slots())
            .max()
            .unwrap_or(self.settings.pipeline_slots);
        self.tracks.capacity().saturating_mul(most)
    }

    /// Room for every track and stage in what the main service lot and the images carry:
    /// when a track or a stage is added, off the steady state.
    ///
    /// What is out gets its room now too, in lists it takes in exchange when it comes back:
    /// an image its list of slots, the main service state its lists.
    /// Nothing is reserved in a cycle.
    fn reserve_owners(&mut self) {
        // The rings replaced since the last change are dropped here, off the frame.
        for entry in self.entries.iter_mut().flatten() {
            entry.old_rings.clear();
        }
        self.owners_target = self.tracks.capacity().saturating_add(self.held_stages);
        // The spare lists of returns, and those gathered from the master: never grown when a
        // lot of service brings its lists back.
        reserve_total(&mut self.spare_returns, self.owners_target);
        // Every list in circulation, each owner's and its spare: the lists of stages removed
        // gathered never grow them in a cycle.
        reserve_total(
            &mut self.gathered_returns,
            self.owners_target.saturating_mul(LISTS_PER_OWNER),
        );
        let tracks = self.tracks.capacity();
        reserve_total(&mut self.reloaded, reloads_for(tracks));
        // The tracks removed whose values node S2 takes out: never more than the table holds.
        reserve_total(&mut self.removed, tracks);
        reserve_total(&mut self.vacated, tracks);
        // The places reserved for tracks being born: never more than the table holds.
        self.tracks.reserve_places_room();
        // The slots of graph a removal may leave to give back later: those waiting already, and
        // every slot a track or a stage holds now, fixed when it was added — a removal in a cycle
        // never grows the list (`graphs_to_release`).
        let held = self
            .entries
            .iter()
            .flatten()
            .map(|entry| entry.slots.all().count())
            .sum::<usize>()
            .saturating_add(self.stages.len());
        let waiting = self.graphs_to_release.len();
        reserve_total(&mut self.graphs_to_release, waiting.saturating_add(held));
        self.slots_target = self.image_slots();
        if let Some(load) = self.main_load.as_deref_mut() {
            load.reserve_for(self.owners_target, tracks);
            // Home: the lists left from an exchange are dropped now, off the frame.
            self.spare_owner_lists = SpareOwnerLists::default();
        } else {
            // Out in a lot of service: the lists it takes in exchange when it comes back.
            self.spare_owner_lists
                .reserve_for(self.owners_target, tracks);
        }
        let slots = self.slots_target;
        for stage in self.stages.iter_mut().flatten() {
            if let Some(input) = image_input(&mut stage.carrier) {
                reserve_total(&mut input.taken, slots);
                for consumer in &mut input.consumers {
                    consumer.reserve_tracks(slots);
                }
                // Home: the list left from an exchange is dropped now, off the frame.
                stage.spare_taken = Vec::new();
            } else if stage.spare_taken.capacity() < slots {
                // Its image is out: the list it will take in exchange when it comes back.
                stage.spare_taken = Vec::with_capacity(slots);
            }
        }
    }

    /// Adds an output stage named `name`, the graph of its image `graph`, bound, installed in a
    /// slot the conductor reserves and holds while the stage lives
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A39.6):
    /// the copies of the settings of its scope are made now (`output_born`) by the settings
    /// service the conductor holds, if any; its place, its mailbox, its list of returns and its
    /// flag of image requests are reserved. Off the steady state, by whoever holds the conductor;
    /// while it runs, a module asks through `OutputBoard::add_stage` instead.
    ///
    /// The stage and the generation of its place: what its activities are taken with
    /// (`output_activity`).
    ///
    /// # Errors
    ///
    /// The scheduler refused the larger port the stage needs, a slot of graph or the installation
    /// of the graph (`frame.scheduler_refused`, its code said); every one of the 65 536 places of a
    /// stage is held (`frame.output_places_full`); in lockstep, the ring the steps per image of the
    /// new master ask is refused (`setting.out_of_range`): nothing of the stage is kept.
    pub fn add_output_stage(
        &mut self,
        scheduler: &Scheduler,
        name: NameKey,
        stage: Box<dyn OutputStage>,
        graph: BoundGraph,
    ) -> Result<(OutputId, u32), FrameError> {
        self.install_stage(scheduler, name, stage, graph)
            .map_err(StageRefused::error)
    }

    /// The one writing of the adding of a stage (`add_output_stage`, and the requests of the board,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` A39.3 and 6): the port, the copies, the place, the
    /// slot of the graph and its installation, each step undone in the reverse order when one after
    /// it is refused, the stage's box falling here, on the thread of the conductor; then the stage
    /// in the rings, its group, the phase master, the cadence in lockstep and the runs of
    /// publications. Its place and the generation of the place. Off the steady state: it allocates.
    fn install_stage(
        &mut self,
        scheduler: &Scheduler,
        name: NameKey,
        stage: Box<dyn OutputStage>,
        graph: BoundGraph,
    ) -> Result<(OutputId, u32), StageRefused> {
        let every_step = stage.every_step();
        let group = stage.image_group();
        // The port first: refused, nothing of the stage is made.
        self.ensure_port(scheduler, self.held_stages.saturating_add(1))
            .map_err(StageRefused::Graph)?;
        let copies = self
            .main_load
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
            .map_or_else(PublishedCopies::default, |service: &mut SettingsService| {
                service.registry_mut().output_born(name)
            });
        // The places of activity of the stage: the bound of its scope, or the board's.
        let holders = copies
            .get(OutputBoardSettings::DECL)
            .and_then(|set| {
                set.read(OutputBoardSettings::ACTIVITY_HOLDERS_MAX.field)
                    .as_unsigned()
            })
            .and_then(|holders| u32::try_from(holders).ok());
        // Refused, its copies go, unless a stage of the same name holds them (`copies_removed`).
        let refused = |this: &mut Self, refused: StageRefused| {
            this.copies_removed(name);
            Err(refused)
        };
        let again = self.free_places.take(self.board.places_bound(holders));
        let Some((place, generation)) = self.board.take_place(holders, again) else {
            return refused(self, StageRefused::PlacesFull);
        };
        if again != Some(place) {
            // A place made: room kept for it to come back.
            self.free_places.made(self.board.places_bound(holders));
        }
        let slot = match scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => {
                let _ = self.give_place_back(place);
                return refused(self, StageRefused::Graph(error));
            }
        };
        if let Err(install) = scheduler.install_graph(slot, graph) {
            // The graph refused falls with `install`, the slot is given back.
            let _ = scheduler.release_graph_slot(slot);
            let _ = self.give_place_back(place);
            return refused(self, StageRefused::Graph(install.error));
        }
        let output = OutputId(place);
        // Its consumers and its channel presented late, reserved now at the settings of its
        // scope (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md`
        // A55.9).
        let consumers = consumer_settings(&copies, &self.board.consumers().settings);
        let mut input = ImageInput::new(
            output,
            copies,
            self.settings.settings_mailbox_slots,
            (
                self.image_slots(),
                room(consumers.max_per_stage),
                (self.consumers_account, room(consumers.late_reserve)),
            ),
        );
        input.generation = generation;
        let group = group.map(|group| self.join_group(group, place));
        let redraw = stage.redraw();
        let shown_delay = stage.shown_delay();
        // The ring of its images, reserved once for `span_ms` at the ceiling of the rate of the
        // images, so that no change of the rate of its display grows it.
        let (span_ms, ceiling) = self.history_spans;
        let history = self
            .image_history
            .get_or_set(usize::from(place), || Arc::new(HistoryPost::new()))
            .map(|post| ImageHistory::new(images_for(span_ms, ceiling), Arc::clone(post)));
        let name_number = self.stage_names.number(name);
        let entry = StageEntry {
            name,
            name_number,
            graph: slot,
            next_graph: None,
            graphs_replaced: 0,
            generation,
            leaving: false,
            consumers_leaving: false,
            tracks_gone: false,
            group,
            stage,
            carrier: Some(Box::new(input)),
            launched: None,
            next_image: 0,
            last_start: None,
            load: Arc::new(FrameLoadCell::default()),
            images: 0,
            refused: 0,
            failed: 0,
            left_over_half: false,
            retry_at: None,
            spare_taken: Vec::new(),
            every_step,
            skipped: 0,
            skipped_noted: 0,
            system_asked: false,
            redraw,
            shown_delay,
            rested_at: None,
            dated: None,
            reason: None,
            last_image: None,
            shown_at: self.present(),
            history,
            history_seen: self.history_seen_at_birth(false),
            noted: ImageRecord::default(),
            case_changes: 0,
            case: None,
        };
        let at = usize::from(place);
        if self.stages.len() <= at {
            self.stages.resize_with(at + 1, || None);
        }
        if let Some(held) = self.stages.get_mut(at) {
            *held = Some(entry);
        }
        self.held_stages += 1;
        self.room_to_order();
        self.touched
            .reserve(self.tracks.capacity(), self.stages.len());
        // Its spare list of returns: one owed is one already circulating.
        if self.returns_owed > 0 {
            self.returns_owed -= 1;
        } else {
            self.spare_returns
                .push(SettingsReturns::new(self.returns_room()));
        }
        if let Err(error) = self.stages_changed(scheduler) {
            // Taken out again, as if never added: no count, no event.
            if self.detach_stage(scheduler, at, None) {
                self.stages_removed(scheduler);
            }
            return Err(StageRefused::Lockstep(Box::new(error)));
        }
        self.open_runs_for_a_stage(at);
        self.status.events.stages_added += 1;
        self.status.events.stage_names_not_kept += u64::from(name_number.is_none());
        self.stage_added = true;
        self.lockstep_wait_said = false;
        if self.settings.clock_mode == ClockMode::Lockstep {
            self.lockstep_in_force = true;
        }
        // The tracks that asked lockstep without a stage take it now, at their next cycle.
        for entry in self.entries.iter_mut().flatten() {
            if entry.lockstep_refused {
                entry.mode_moved = true;
                mark_clock_fresh(entry, &mut self.clock_fresh);
            }
        }
        self.board.emit(
            crate::commands::OUTPUT_ADDED.name,
            [
                u64::from(place),
                u64::from(generation),
                name_number.map_or(u64::MAX, u64::from),
                0,
                0,
                0,
            ],
        );
        Ok((output, generation))
    }

    /// Gives back the place `place` (`OutputBoard::give_place_back`), kept by its bound for the
    /// next stage added: the generation it held. Off the frame.
    fn give_place_back(&mut self, place: u16) -> Option<u32> {
        let (generation, bound) = self.board.give_place_back(place)?;
        self.free_places.keep(bound, place);
        Some(generation)
    }

    /// What follows stages added or removed, off the frame, once for all of them: every stage and
    /// track marked, the phase master found again, the stages ordered in the rings and the rings
    /// told which draw only on news, the rings grown to their effective count, the room of the
    /// owners reserved, the period of an image given again, and, in lockstep, the steps per image
    /// of each track following the master.
    ///
    /// # Errors
    ///
    /// In lockstep, the ring the steps per image of the master ask (`setting.out_of_range`):
    /// everything else is done.
    fn stages_changed(&mut self, scheduler: &Scheduler) -> Result<(), FrameError> {
        // The phase master may change: every stage says whether it is, every track its views.
        self.touched.every_stage(self.stages.len());
        self.touched.every_track(&self.tracks);
        let master = self.find_phase_master();
        let master_gone = self
            .master
            .is_some_and(|(master, _)| held_at(&self.stages, usize::from(master.0)).is_none());
        if master_gone {
            // The master removed, another paces the lockstep from its next image: the turn in
            // course ends.
            self.lockstep = LockstepPhase::Steps;
            for entry in self.entries.iter_mut().flatten() {
                entry.lockstep_done = false;
            }
        }
        self.master = master;
        self.order_stages();
        self.tell_news_only();
        self.grow_rings();
        self.reserve_owners();
        self.retarget(scheduler);
        self.follow_master_in_lockstep()
    }

    /// What follows stages removed (`stages_changed`): a removal is never refused, so a ring the
    /// lockstep could not take is said in the journal, the ring as it was.
    fn stages_removed(&mut self, scheduler: &Scheduler) {
        if let Err(error) = self.stages_changed(scheduler) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the steps per image of the tracks in lockstep could not follow the phase master after a stage was removed ({}): their ring stays as it was",
                error.code.as_str()
            );
        }
    }

    /// A stage added has received nothing of any track: each track that published opens a run of
    /// publications for it with a complete one at its next lot of steps (a resume « never »),
    /// and, asleep, is woken for it, its game time unchanged
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4 (c) and (e)); a track that never published opens with a complete one
    /// anyway. A paused track keeps its resume until its next step. Each track makes the place of
    /// the stage's run (`TrackEntry::runs`) at `place`, or takes it again after a stage that left,
    /// which waits for that complete publication; each is marked, for `frame.status`. Off the
    /// steady state.
    fn open_runs_for_a_stage(&mut self, place: usize) {
        let (now, stages) = (self.last_now, self.stages.len());
        for (id, track) in self.tracks.iter_mut() {
            let Some(entry) = entry_in(&mut self.entries, id) else {
                continue;
            };
            entry.runs.resize(stages, ViewRun::Awaiting);
            entry.completes.resize(stages, 0);
            if let Some(run) = entry.runs.get_mut(place) {
                *run = ViewRun::Awaiting;
            }
            if let Some(completes) = entry.completes.get_mut(place) {
                *completes = 0;
            }
            self.touched.track(id);
            let published = entry.through.is_some();
            if published {
                entry.resume = Some(PublishCursor::NEVER);
            }
            if published {
                // Asleep, it wakes; awake, a step the sleep would have skipped ends there.
                self.rest.wake(track, now);
            }
        }
    }

    /// The entry of the group `group`, the stage at `place` joined to it as its last: the entry of
    /// a group known, or one left empty, or a new one. Its rank. Off the frame, when a stage is
    /// added.
    fn join_group(&mut self, group: ImageGroup, place: u16) -> u16 {
        let found = self
            .groups
            .iter()
            .position(|entry| entry.id == group && !entry.members.is_empty())
            .or_else(|| {
                self.groups
                    .iter()
                    .position(|entry| entry.members.is_empty())
            });
        let rank = match found {
            Some(rank) => rank,
            None => {
                self.groups.push(ImageGroupEntry::new(group));
                self.groups.len().saturating_sub(1)
            }
        };
        if let Some(entry) = self.groups.get_mut(rank) {
            if entry.members.is_empty() {
                *entry = ImageGroupEntry::new(group);
            }
            entry.members.push(place);
        }
        t3dd_base::saturated_u16(rank)
    }

    /// Takes the stage at `place` out of the group of rank `group`: the turn goes on from the
    /// stage after it. Off the frame, when a stage is removed.
    fn leave_group(&mut self, group: u16, place: u16) {
        let Some(entry) = self.groups.get_mut(usize::from(group)) else {
            return;
        };
        let Some(at) = entry.members.iter().position(|&member| member == place) else {
            return;
        };
        entry.members.remove(at);
        // The last that left keeps its turn: the one after the stage removed is asked next.
        entry.last = match entry.last {
            Some(last) if last >= at => last.checked_sub(1),
            last => last,
        };
        if entry.members.is_empty() {
            // Left empty, for the next group known.
            entry.out = false;
            entry.last = None;
        }
    }

    /// Whether the group of `stage` has an image out: the stage waits for it.
    #[inline]
    fn group_out(&self, stage: &StageEntry) -> bool {
        stage
            .group
            .and_then(|group| self.groups.get(usize::from(group)))
            .is_some_and(|group| group.out)
    }

    /// Gives back the copies of the settings of the scope `name`, when the settings service is
    /// home: a stage refused or removed. A name another stage holds keeps them.
    fn copies_removed(&mut self, name: NameKey) {
        if self.stages.iter().flatten().any(|held| held.name == name) {
            return;
        }
        if let Some(service) = self
            .main_load
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
        {
            service.registry_mut().output_removed(name);
        }
    }

    /// Applies the news of the stages the board told
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A39.3 and 4), the load of the main track home: each stage whose lease
    /// dropped asks no image any more and leaves once its image is home; then each request
    /// deposited is applied in its order, its answer written in its case; last, each graph that
    /// replaces the one of a stage is taken (`take_graph`). Off the steady state: a stage added or
    /// removed allocates; a cycle without news never comes here.
    fn apply_stage_news(&mut self, scheduler: &Scheduler) {
        self.stage_news = false;
        let mut removed = false;
        for place in 0..self.stages.len() {
            let Ok(raw) = u16::try_from(place) else {
                break;
            };
            let Some(stage) = held_at_mut(&mut self.stages, place) else {
                continue;
            };
            if !stage.leaving {
                if !self.board.leaving(raw, stage.generation) {
                    continue;
                }
                stage.leaving = true;
                self.touched.stage(place);
            }
            // Its image out: it leaves when the image is home.
            if stage.launched.is_none() {
                removed |= self.detach_stage(scheduler, place, Some(StageEnd::LeaseDropped));
            }
        }
        // Every stage gone, then the order, the master and the rings computed again once.
        if removed {
            self.stages_removed(scheduler);
        }
        while let Some((case, request)) = self.board.next_stage_request() {
            if self.board.request_cancelled(case) {
                // Its lease dropped before it was applied: nothing added, the request falls here.
                continue;
            }
            let StageRequest { name, stage, graph } = request;
            match self.install_stage(scheduler, name, stage, graph) {
                Ok((output, generation)) => {
                    if !self.board.answer_added(case, output.0, generation) {
                        // Its lease dropped as it was added: it leaves at once, without an image.
                        self.remove_stage(scheduler, usize::from(output.0), StageEnd::LeaseDropped);
                    }
                }
                Err(refused) => self.board.answer_refused(case, refused.code()),
            }
        }
        while let Some((case, request)) = self.board.graphs().next() {
            self.take_graph(scheduler, case, request);
        }
    }

    /// Takes one request that replaces the graph of a stage
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.5): the graph waits in the entry of its
    /// stage for the exchange (`swap_graphs`). A graph that waited there gives way, answered
    /// `frame.output_graph_superseded`; a request cancelled by its lease, or whose stage left or
    /// whose generation is past, gives its graph up. Nothing allocated but for a graph given up.
    fn take_graph(&mut self, scheduler: &Scheduler, case: u16, request: GraphRequest) {
        let GraphRequest {
            output,
            generation,
            graph,
        } = request;
        let desk = self.board.graphs();
        if desk.cancelled_given_back(case) {
            drop_graph_apart(scheduler, graph);
            return;
        }
        let place = usize::from(output.0);
        let Some(stage) = held_at_mut(&mut self.stages, place)
            .filter(|stage| stage.generation == generation && !stage.leaving)
        else {
            desk.answer_refused(case, super::codes::UNKNOWN_OUTPUT);
            drop_graph_apart(scheduler, graph);
            return;
        };
        self.touched.stage(place);
        match stage.next_graph.replace((case, graph)) {
            None => self.graphs_waiting += 1,
            Some((before, superseded)) => {
                desk.answer_refused(before, super::codes::OUTPUT_GRAPH_SUPERSEDED);
                drop_graph_apart(scheduler, superseded);
            }
        }
    }

    /// Exchanges the graph of each stage that holds a new one and whose image is home
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.5 to F1.8), between two images of the stage: said
    /// in its case, counted, `frame.output_graph_replaced` emitted, then one image of the stage
    /// asked by the route of the system, so that a scene at rest shows the new graph. Put off by
    /// the scheduler, the new graph waits for the next cycle, at the latest after
    /// `frame.output.graph_retry_ms`; refused, it is given up. The graph before draws in both
    /// cases. Called only while a graph waits; an exchange allocates nothing and locks nothing.
    fn swap_graphs(&mut self, scheduler: &Scheduler) {
        let desk = self.board.graphs();
        for (place, stage) in self.stages.iter_mut().enumerate() {
            let Some(stage) = stage else {
                continue;
            };
            // Its image out: exchanged at its return. Leaving: its graph is given up with it.
            if stage.launched.is_some() || stage.leaving {
                continue;
            }
            let Some((case, graph)) = stage.next_graph.take() else {
                continue;
            };
            if desk.cancelled_given_back(case) {
                // Let go by its lease, for a graph deposited since: it never draws.
                drop_graph_apart(scheduler, graph);
            } else {
                match swap_image_graph(scheduler, stage.graph, graph) {
                    GraphSwap::Done => {
                        let output = t3dd_base::saturated_u16(place);
                        // Let go by its lease meanwhile: its case is given back, the graph draws
                        // all the same.
                        let _ = desk.answer_added(case, output, stage.generation);
                        stage.graphs_replaced += 1;
                        self.board.emit(
                            crate::commands::OUTPUT_GRAPH_REPLACED.name,
                            [
                                u64::from(output),
                                u64::from(stage.generation),
                                stage.graphs_replaced,
                                stage.next_image,
                                0,
                                0,
                            ],
                        );
                        stage.ask_image(&mut self.resting, self.last_now);
                    }
                    GraphSwap::PutOff(graph) => {
                        stage.next_graph = Some((case, graph));
                        self.status.events.graph_swaps_put_off += 1;
                        continue;
                    }
                    GraphSwap::Refused(code, graph) => {
                        desk.answer_refused(case, code);
                        t3dd_journal::journal!(
                            warn,
                            crate::CHANNEL,
                            "the graph deposited for the output stage {} is refused ({}): the one before goes on drawing",
                            place,
                            code.as_str()
                        );
                        drop_graph_apart(scheduler, graph);
                    }
                }
            }
            self.graphs_waiting = self.graphs_waiting.saturating_sub(1);
            self.touched.stage(place);
        }
    }

    /// Applies the news of the consumers of the slots
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// and `005-scene-immobile-et-latence.md`, `002-architecture-conducteur-et-lots.md` A55.2 to 4, 7): each consumer whose
    /// lease dropped leaves, each request that waited for the image of its stage and each request
    /// deposited since is applied in its order, and each reserve found short and each channel
    /// presented late that overflowed grows, for every stage whose image is home; what touches a
    /// stage whose image is out waits for its return. Off the steady state: a consumer inscribed or
    /// a reserve grown allocates; a cycle without news never comes here. The buffers the reserves
    /// give up as they come down are freed by a worker of the background, never on this thread.
    fn apply_consumer_news(&mut self, scheduler: &Scheduler) {
        self.consumer_news = false;
        let mut gone = GoneLanes::default();
        let board = self.board.clone();
        let desk = board.consumers();
        let leaving = desk.take_leaving();
        let steps = steps_room(&self.tracks);
        for place in 0..self.stages.len() {
            let Some(stage) = held_at_mut(&mut self.stages, place) else {
                continue;
            };
            stage.consumers_leaving |= leaving;
            let Some(input) = image_input(&mut stage.carrier) else {
                // Its image out: its consumers are looked at again when it is home.
                continue;
            };
            if core::mem::take(&mut stage.consumers_leaving) {
                let mut at = 0;
                while let Some(entry) = input.consumers.get(at) {
                    if desk.leaving(entry.place, entry.generation) {
                        take_out_consumer(
                            &mut self.consumer_hall,
                            &board,
                            input,
                            at,
                            Some(ConsumerEnd::LeaseDropped),
                            &mut gone,
                        );
                    } else {
                        at += 1;
                    }
                }
            }
            if core::mem::take(&mut stage.tracks_gone) {
                for entry in &mut input.consumers {
                    entry.keep_tracks(&|track| self.tracks.get(track).is_some());
                }
            }
            // A reserve short grows by the margin, one image at least (a margin of 0 asks none at
            // the inscription, never none to a reserve short), never past its bound; and the
            // steps an image lends with it.
            // A reserve whose packages only want the shape of the family a slot keeps grows by
            // none
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
            // `010-reglages.md` A71).
            let mut growth = None;
            for entry in &mut input.consumers {
                let short = entry.short_now();
                if short || entry.reshape_now() {
                    let (margin, most) = *growth.get_or_insert_with(|| {
                        let settings = consumer_settings(&input.copies, &desk.settings);
                        (
                            room(settings.reserve_margin_images).max(1),
                            room(settings.reserve_growth_max_images),
                        )
                    });
                    entry.grow(if short { margin } else { 0 }, steps, most);
                    entry.take_gone(&mut gone);
                }
            }
            if growth.is_some() {
                input.feed.reserve(input.taken.capacity(), steps);
            }
            let over = input.late.over();
            if over > 0 {
                input.late.grow(room(over));
            }
            if input.window_moved()
                && let Some(placing) = input.placing.as_deref_mut()
            {
                placing.reload_window();
            }
        }
        let waiting = core::mem::take(&mut self.consumer_hall.waiting);
        for (case, request) in waiting
            .into_iter()
            .chain(core::iter::from_fn(|| desk.desk.next()))
        {
            self.apply_consumer_request(case, request, steps, &mut gone);
        }
        free_lanes_apart(scheduler, gone.into_task());
    }

    /// Applies one request of inscription (`apply_consumer_news`): dropped when its lease
    /// cancelled it; refused by `frame.unknown_output` when its stage left or its generation is
    /// past; kept for later when the image of its stage is out; otherwise inscribed or refused by
    /// `ConsumerHall::inscribe`. Inscribed, each track it follows that published opens a run of
    /// publications for it with a complete one at its next lot (`002-architecture-conducteur-et-lots.md` A55.7), and
    /// `frame.consumer_added` says it. Off the steady state.
    fn apply_consumer_request(
        &mut self,
        case: u16,
        request: ConsumerRequest,
        steps: usize,
        gone: &mut GoneLanes,
    ) {
        let board = self.board.clone();
        let desk = board.consumers();
        if desk.desk.cancelled_given_back(case) {
            // Its lease dropped before it was applied: the consumer falls here.
            return;
        }
        let output = request.stage;
        let place = usize::from(output.0);
        // One slot per track an image, as the port of end holds them (`port_room`).
        let tracks_most = self.tracks_room(self.settings.tracks_limit);
        let Some(stage) = held_at_mut(&mut self.stages, place)
            .filter(|stage| stage.generation == request.generation && !stage.leaving)
        else {
            desk.desk.answer_refused(case, super::codes::UNKNOWN_OUTPUT);
            return;
        };
        let Some(input) = image_input(&mut stage.carrier) else {
            // Its image out: it waits for its return, never inscribed during an image.
            self.consumer_hall.waiting.push((case, request));
            return;
        };
        let settings = consumer_settings(&input.copies, &desk.settings);
        let stage_of = StageOfRequest {
            input,
            registry: board.channels(),
            tracks_most,
            steps,
            settings,
        };
        match self.consumer_hall.inscribe(desk, request, stage_of) {
            Ok((consumer, generation, tracks)) => {
                if !desk.desk.answer_added(case, consumer, generation) {
                    // Its lease dropped as it was inscribed: it leaves at once, fed nothing; never
                    // said added, it is never said removed either. It is the last of its stage,
                    // just pushed.
                    if let Some(input) = held_at_mut(&mut self.stages, place)
                        .and_then(|stage| image_input(&mut stage.carrier))
                        && let Some(at) = input.consumers.len().checked_sub(1)
                    {
                        take_out_consumer(&mut self.consumer_hall, &board, input, at, None, gone);
                    }
                    return;
                }
                self.ready_placing(place);
                self.touched.stage(place);
                board.emit(
                    crate::commands::CONSUMER_ADDED.name,
                    [
                        u64::from(output.0),
                        u64::from(consumer),
                        u64::from(generation),
                        0,
                        0,
                        0,
                    ],
                );
                self.resume_for_a_consumer(tracks);
                self.await_complete(place);
            }
            Err(refused) => {
                desk.desk.answer_refused(case, refused.code);
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
                    "a consumer of the stage {} is refused: {}",
                    output.0,
                    refused.to_string().as_str()
                );
            }
        }
    }

    /// The stage at `place`, its image home, has a consumer: what places its images is made at the
    /// first one (`ImageInput::ready_placing`), at the rate of the main track, the declared one
    /// while there is none. Off the image: it allocates.
    fn ready_placing(&mut self, place: usize) {
        let steps = self
            .main_steps()
            .map_or(FrameSimSettings::RATE_HZ_DEFAULT, |(_, steps)| steps);
        let Some(input) =
            held_at_mut(&mut self.stages, place).and_then(|stage| image_input(&mut stage.carrier))
        else {
            return;
        };
        if let Err(refused) = input.ready_placing(steps) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the images of the stage {} are not placed between the steps: {}",
                place,
                refused.to_string().as_str()
            );
        }
    }

    /// The main track and the rate of its steps: what an image that feeds consumers is placed by.
    #[inline]
    fn main_steps(&self) -> Option<(TrackId, Rate)> {
        let main = self.main_track?;
        Some((main, self.tracks.get(main)?.clock.rate()))
    }

    /// The consumer just inscribed on the stage at `place`, the last there, is given nothing of a
    /// track that published before the complete publication asked for it
    /// (`resume_for_a_consumer`): a lot on its way, or a slot that waits for the stage, says only
    /// what moved. Off the steady state.
    fn await_complete(&mut self, place: usize) {
        let Some(consumer) = held_at_mut(&mut self.stages, place)
            .and_then(|stage| image_input(&mut stage.carrier))
            .and_then(|input| input.consumers.last_mut())
        else {
            return;
        };
        for (id, _) in self.tracks.iter() {
            if entry_in(&mut self.entries, id).is_some_and(|entry| entry.through.is_some()) {
                consumer.await_complete(id);
            }
        }
    }

    /// A consumer inscribed has received nothing of the tracks it follows: each that published
    /// opens a run of publications for it with a complete one at its next lot of steps (a resume
    /// « never »), and, asleep, is woken for it, its game time unchanged
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.7, as for a stage added, `004-point-de-service-et-publication.md` A21.4 (c) and (e)); a track that
    /// never published opens with a complete one anyway. Off the steady state.
    fn resume_for_a_consumer(&mut self, tracks: ConsumerTracks) {
        let now = self.last_now;
        for (id, track) in self.tracks.iter_mut() {
            if !tracks.follows(id) {
                continue;
            }
            let Some(entry) = entry_in(&mut self.entries, id) else {
                continue;
            };
            if entry.through.is_none() {
                continue;
            }
            entry.resume = Some(PublishCursor::NEVER);
            self.touched.track(id);
            // Asleep, it wakes; awake, a step the sleep would have skipped ends there.
            self.rest.wake(track, now);
        }
    }

    /// Removes the stage at `place` (`detach_stage`), then computes the order, the master and the
    /// rings again (`stages_removed`). Off the steady state.
    fn remove_stage(&mut self, scheduler: &Scheduler, place: usize, end: StageEnd) {
        if self.detach_stage(scheduler, place, Some(end)) {
            self.stages_removed(scheduler);
        }
    }

    /// Takes the stage at `place` out, its image home and the load of the main track home
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A39.4): its runs of publications close with them, its copies, its graph and
    /// its slot, its lists of returns, its flag of requests and its places of activity are given
    /// back, it leaves its group, its box falls here, the generation of its place goes up, and
    /// `frame.output_removed` says why. The order of the rings, the phase master and the
    /// back-pressure are left to `stages_removed`, once for every stage taken out together: the
    /// slots waiting for it go on to the stages after it there. Whether a stage was there. Off the
    /// steady state.
    ///
    /// `end` none: a stage refused as it was added, never counted nor said.
    fn detach_stage(&mut self, scheduler: &Scheduler, place: usize, end: Option<StageEnd>) -> bool {
        let Some(entry) = self.stages.get_mut(place).and_then(Option::take) else {
            return false;
        };
        let StageEntry {
            name,
            graph,
            next_graph,
            group,
            mut carrier,
            rested_at,
            stage,
            history,
            history_seen,
            ..
        } = entry;
        // The next stage at its place numbers the history of its images after this one's.
        if let Some(history) = &history {
            history.retire();
        }
        if history_seen != self.history_generation {
            self.history_owed.1 = self.history_owed.1.saturating_sub(1);
        }
        self.held_stages = self.held_stages.saturating_sub(1);
        // A stage refused as it was added (`end` none) never was, and a conductor that closes
        // leaves no track to wait: nothing to say then; a wait already said is not said again.
        if self.held_stages == 0
            && end == Some(StageEnd::LeaseDropped)
            && !self.lockstep_wait_said
            && self
                .tracks
                .iter()
                .any(|(_, track)| track.clock.mode() == ClockMode::Lockstep)
        {
            // The last stage left: a track in lockstep waits as a paused track until the next
            // one (`007-temps-du-film-et-horloges.md`, A42.8), and the journal says why, once.
            self.lockstep_wait_said = true;
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the last output stage left: the tracks in lockstep wait, as paused, for the next one ({})",
                super::codes::LOCKSTEP_NEEDS_OUTPUT.as_str()
            );
        }
        if rested_at.is_some() {
            self.resting = self.resting.saturating_sub(1);
        }
        // Its two lists of returns leave with it, its own and the spare one its adding made. What
        // its own holds goes to the next lot of service first, always: exchanged for an empty
        // list, which reserves nothing and falls with the stage, and gathered, within the room
        // kept for every list (`reserve_owners`); it comes back as a spare once poured, so a spare
        // one more goes. Each spare that goes and is out in a lot is owed: the first lists to come
        // back pay it. Its mailbox falls with it.
        if let Some(input) = image_input(&mut carrier) {
            count_change(
                &mut self.returns_over_half,
                input.returns.over_half(),
                false,
            );
            if !input.returns.is_empty() {
                let returns = core::mem::replace(&mut input.returns, SettingsReturns::new(0));
                self.gathered_returns.push(returns);
                self.drop_a_spare();
            }
            self.drop_a_spare();
            // Its consumers leave with it, each said, and fall here, but the memory of their reserves.
            let mut gone = GoneLanes::default();
            while !input.consumers.is_empty() {
                let last = input.consumers.len() - 1;
                take_out_consumer(
                    &mut self.consumer_hall,
                    &self.board,
                    input,
                    last,
                    Some(ConsumerEnd::StageRemoved),
                    &mut gone,
                );
            }
            free_lanes_apart(scheduler, gone.into_task());
        }
        drop(carrier);
        self.copies_removed(name);
        // A graph taken for it and not exchanged yet goes with it; its lease let its case go.
        if let Some((case, graph)) = next_graph {
            self.graphs_waiting = self.graphs_waiting.saturating_sub(1);
            self.board
                .graphs()
                .answer_refused(case, super::codes::UNKNOWN_OUTPUT);
            drop_graph_apart(scheduler, graph);
        }
        // Its graph emptied and its slot given back; a worker that ended its last image through
        // the port may still hold the slot an instant: given back at the next cycle then.
        match scheduler.clear_graph(graph) {
            Ok(_) => {
                if scheduler.release_graph_slot(graph).is_err() {
                    self.graphs_to_release.push(graph);
                }
            }
            Err(_) => self.graphs_to_release.push(graph),
        }
        if let Some(group) = group {
            self.leave_group(group, t3dd_base::saturated_u16(place));
        }
        // Its runs of publications close (`frame-suite-publication`).
        for entry in self.entries.iter_mut().flatten() {
            if let Some(run) = entry.runs.get_mut(place) {
                *run = ViewRun::Closed;
            }
            if let Some(completes) = entry.completes.get_mut(place) {
                *completes = 0;
            }
        }
        // A track that waited for a slot this stage held tries again.
        if self.blocked != 0 {
            for entry in self.entries.iter_mut().flatten() {
                entry.blocked = Blocked::No;
            }
            self.blocked = 0;
        }
        let generation = u16::try_from(place)
            .ok()
            .and_then(|raw| self.give_place_back(raw))
            .unwrap_or_default();
        // The box of the stage falls here, on the thread of the conductor.
        drop(stage);
        let Some(end) = end else {
            return true;
        };
        self.status.events.stages_removed += 1;
        self.board.emit(
            crate::commands::OUTPUT_REMOVED.name,
            [
                u64::try_from(place).unwrap_or(u64::MAX),
                u64::from(generation),
                end.wide_word(),
                0,
                0,
                0,
            ],
        );
        true
    }

    /// A list of returns of a stage removed goes: a spare one, or, all out in a lot, one owed,
    /// paid by the first that comes back (`spare_back`).
    fn drop_a_spare(&mut self) {
        if self.spare_returns.pop().is_none() {
            self.returns_owed = self.returns_owed.saturating_add(1);
        }
    }

    /// A list of returns back from a lot: a spare one again, unless a list is owed, then it goes.
    /// Never past the room of the spares.
    fn spare_back(&mut self, list: SettingsReturns) {
        if self.returns_owed > 0 {
            self.returns_owed -= 1;
            drop(list);
        } else {
            self.spare_returns.push(list);
        }
    }

    /// Gives back the slots of graph of stages removed that the scheduler said busy: at the next
    /// cycle, until it takes them.
    fn release_graphs(&mut self, scheduler: &Scheduler) {
        self.graphs_to_release.retain(|&slot| {
            let cleared = scheduler.clear_graph(slot).is_ok();
            !(cleared && scheduler.release_graph_slot(slot).is_ok())
        });
    }

    /// In lockstep, the steps per image of each track follow the phase master when a stage is
    /// added (§3.5): a track added before its stage does not run at a fraction of its speed.
    /// They are read from the settings of the clock of the track — its copies, the values that
    /// wait over them — and an asleep track is woken first. `max_pending_ticks` is raised with
    /// them, once the ring of the track is home (its slots are reserved again then), and the
    /// journal says so; a ring put in place says reloaded the values that waited for it. A
    /// track whose lot is out takes its steps per image when the lot is back, and its ring by a
    /// reload (`follow_clock_waits`).
    fn follow_master_in_lockstep(&mut self) -> Result<(), FrameError> {
        #[cfg(test)]
        if core::mem::take(&mut self.refuse_next_ring) {
            // The refusal of a ring of too few slots: `setting.out_of_range`, as a ring asks it.
            FrameRing::new(TrackId::MAIN, 0, 0, self.ring_order)?;
        }
        let master = self.master_rate();
        let (order, now) = (self.ring_order, self.last_now);
        for (id, track) in self.tracks.iter_mut() {
            if track.clock.mode() != ClockMode::Lockstep {
                continue;
            }
            let Some(entry) = entry_in(&mut self.entries, id) else {
                continue;
            };
            let Some(clock) =
                track_lot(&mut entry.carrier).map(|lot| lot.boundary.clock_settings())
            else {
                entry.master_moved = Some(master);
                mark_clock_fresh(entry, &mut self.clock_fresh);
                continue;
            };
            let (substeps, dropped) =
                follow_master((track, entry, &mut self.rest), clock, master, now);
            self.touched.track(id);
            if dropped {
                mark_clock_fresh(entry, &mut self.clock_fresh);
            }
            let running = track.clock.limits();
            let mut limits = entry.limits_to_run(running);
            if substeps <= limits.max_pending_ticks {
                continue;
            }
            let raised = usize::try_from(substeps).unwrap_or(usize::MAX);
            // A ring that lives has its slots checked: the same count is never refused.
            let ring = FrameRing::new(id, entry.ring.slots(), raised, order)?;
            limits.max_pending_ticks = substeps;
            if let Some((_, replaced)) = entry.pending_raise.replace((limits, ring)) {
                entry.old_rings.push(replaced);
            }
            let placed = take_raised_ring(track, entry);
            // Replaced here, off the frame: the old rings go at once.
            entry.old_rings.clear();
            journal_raise(running.max_pending_ticks, substeps, placed);
            if placed && entry.clock_reload.is_none() {
                say_reloaded(id, entry, &mut self.reloaded);
            }
        }
        reloaded_due(&self.reloaded, &mut self.service_due, now);
        Ok(())
    }

    /// Drives the tracks in the external mode by `source`, started now on a peripheral
    /// thread; replaces the source in place. `owner`: the life of the module the source comes
    /// from, which its thread is opened for, so that the stop of the module ends it; `None` for a
    /// source of the host, whose thread ends with the feed or the engine.
    ///
    /// # Errors
    ///
    /// The scheduler refused the thread.
    pub fn set_clock_source(
        &mut self,
        scheduler: &Scheduler,
        owner: Option<TaskOwner>,
        source: Box<dyn ExternalClockSource>,
    ) -> Result<(), FrameError> {
        // The delay of loss counts from now, in the conductor's own time: the host's when it
        // drives.
        let now = self.present();
        let feed = ExternalClockFeed::start(
            scheduler,
            owner,
            source,
            self.waiter.wake_handle(),
            self.settings.external_timeout_periods,
            now,
        )?;
        let cadence = feed.state().standing.cadence;
        self.source = Some(feed);
        self.touched.every_track(&self.tracks);
        // The beat of a source replaced is spent; the tracks that fell back to real time
        // follow the new source.
        self.beat_image = None;
        for (id, track) in self.tracks.iter_mut() {
            track.clock.set_external_source(cadence);
            if let Some(entry) = entry_in(&mut self.entries, id)
                && core::mem::take(&mut entry.fell_back)
            {
                // Woken first, in the mode it slept in: a mode never changes under a sleep.
                self.rest.wake(track, now);
                track.clock.set_mode(ClockMode::External, now);
            }
        }
        Ok(())
    }

    /// Recomputes the period of an image given to the scheduler, and gives it when it
    /// changed: the shortest period of the stages, or the nominal step of the main track, or
    /// without it the shortest step of the tracks. With a track, never none: a lot refused,
    /// an image of the master in lockstep among them, always has its retry by a deadline.
    fn retarget(&mut self, scheduler: &Scheduler) {
        let shortest = self
            .stages
            .iter()
            .flatten()
            .filter_map(|stage| stage.stage.rate())
            .map(period_of)
            .min();
        let step = |track: &SimTrack| NanoDuration(track.clock.step().duration_ns.max(1));
        let period = shortest
            .or_else(|| self.tracks.get(self.main_track?).map(step))
            .or_else(|| self.tracks.iter().map(|(_, track)| step(track)).min());
        if period != self.target_period {
            self.target_period = period;
            if let Some(period) = period {
                scheduler.set_target_frame_period(period);
            }
        }
    }

    /// The loop of a conductor that owns it: cycles and sleeps until `stop_handle` asks it to
    /// stop, then takes back every lot in flight and returns.
    ///
    /// # Errors
    ///
    /// `frame.wrong_drive` for a conductor a host drives; `frame.lockstep_needs_output`.
    pub fn run(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<ConductorStatus, FrameError> {
        if self.drive != ConductorDrive::Owned {
            return Err(errors::wrong_drive());
        }
        // An end said to a caller of `cycle` before this run is not this run's.
        self.run_end_unsaid = false;
        // However the cycles end, by the stop or on an error, the lots in flight come back; the
        // run lasts until they are back, so that an end `frame.run.*` reads while they come is
        // the stop already asked, never said to the next run.
        self.in_run = true;
        let cycled = self.cycles(scheduler, services);
        let drained = self.drain(scheduler, services);
        self.in_run = false;
        // The run is over: a cycle called after it starts another.
        self.run_started = None;
        // The stop is spent once the loop ended, whatever ended it: a run after it starts
        // again, and a stop asked before a run is kept.
        self.asks.fetch_and(!ASK_STOP, Ordering::Release);
        self.asked &= !ASK_STOP;
        let ended = cycled.and(drained);
        // However the loop ended, it no longer rests.
        self.leave_rest();
        self.rest.quit();
        ended.map(|()| self.status())
    }

    /// The cycles of `run`, each followed by its sleep, until the stop is asked or a cycle,
    /// or the play of its lots without a worker of the frame, fails.
    fn cycles(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<(), FrameError> {
        // The run starts here: `frame.run.*` count from now, whenever their values come.
        self.begin_run(self.clock.now());
        // Read before each cycle: a stop asked while the loop slept ends it before another
        // cycle plays.
        while !self.stop_asked() {
            let now = self.clock.now();
            let report = self.cycle(scheduler, services, now)?;
            // A stop the cycle read ends the loop before it sleeps.
            if self.asked & ASK_STOP != 0 {
                break;
            }
            self.sleep(scheduler, services, report.deadline)?;
        }
        Ok(())
    }

    /// Takes back every lot in flight, sleeping until each comes back: what the end of the
    /// loop and `close` do, off the frame. Without a worker of the frame, it plays them itself.
    ///
    /// # Errors
    ///
    /// The play of its lots refused (`play_alone`): the lots left in flight stay so.
    fn drain(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<(), FrameError> {
        self.ask_stop();
        while self.in_flight > 0 {
            let now = self.clock.now();
            self.take_back(scheduler, services, now);
            if self.in_flight > 0 {
                self.sleep(scheduler, services, None)?;
            }
        }
        Ok(())
    }

    /// The output stages held: those added, less those removed.
    pub fn stage_count(&self) -> usize {
        self.held_stages
    }

    /// The places of the stages, held or not: every identifier of a stage is under it; read by
    /// the guard of the status board, a construction of debugging.
    #[cfg(debug_assertions)]
    pub(crate) fn stage_places(&self) -> usize {
        self.stages.len()
    }

    /// The slots of the ring of `track`: the value of `frame.pipeline.slots` asked, and the
    /// value in effect.
    pub fn pipeline_slots(&self, track: TrackId) -> Option<(usize, usize)> {
        let entry = self.entry(track)?;
        Some((self.settings.pipeline_slots, entry.ring.slots()))
    }

    /// The limits in effect of the track `id`, `track` in the table, its counts and its lots, as
    /// the board of the state keeps them: those of its clock and its queue, then those of its
    /// entry, found once; zero where it has no entry.
    pub(crate) fn track_counts(&self, id: TrackId, track: &SimTrack) -> TrackCounts {
        let clock = &track.clock;
        let limits = clock.limits();
        let dropped = clock.dropped();
        let entry = self.entry(id);
        let narrow = |count: usize| t3dd_base::saturated_u32(count);
        TrackCounts {
            max_ticks_per_job: limits.max_ticks_per_job,
            max_backlog_ticks: limits.max_backlog_ticks,
            max_pending_ticks: limits.max_pending_ticks,
            lockstep_substeps: clock.lockstep_substeps(),
            drops: dropped.events,
            dropped_ticks: dropped.ticks,
            dropped_ns: dropped.real_ns,
            steps_played: entry.map_or(0, |entry| entry.steps),
            steps_slept: track.steps_slept(),
            sleeps_held: entry.map_or(0, |entry| entry.sleeps_held),
            pipeline_slots_asked: entry.map_or(0, |_| narrow(self.settings.pipeline_slots)),
            pipeline_slots: entry.map_or(0, |entry| narrow(entry.ring.slots())),
            in_flight: entry.is_some_and(|entry| entry.flight.is_some()),
            waits_for_output: clock.mode() == ClockMode::Lockstep && self.stage_count() == 0,
            step_lots: entry.map_or(0, |entry| count_of(&entry.lots, LotKind::Step)),
            service_lots: entry.map_or(0, |entry| count_of(&entry.lots, LotKind::Service)),
            step_lots_refused: entry.map_or(0, |entry| count_of(&entry.refused, LotKind::Step)),
            service_lots_refused: entry
                .map_or(0, |entry| count_of(&entry.refused, LotKind::Service)),
            dated_entries: narrow(track.queue.len()),
            sheared_rows: entry.map_or(0, |entry| entry.sheared_rows),
        }
    }

    /// The values of the settings of the clock of the track `id` that may be `auto`, as asked,
    /// and the systems present that kept it awake at its last decision, as the board keeps them
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (a) and (b)); defaults where it has no entry.
    pub(crate) fn track_asked(&self, id: TrackId) -> (TrackAsked, AwakeBy) {
        self.entry(id)
            .map_or_else(Default::default, |entry| (entry.asked, entry.awake_by))
    }

    /// The slots the ring of a track at `rate` needs: at least one
    /// free in reserve, the steps of one image of the phase master, and one per stage, so that
    /// the reserve never delays an image in steady state; the value asked is a floor. The
    /// steps of an image come from the exact cadences; a master without a cadence counts one.
    /// Without a stage, the slot is free again as soon as it is published: the value asked.
    fn slots_for(&self, rate: Rate) -> usize {
        let asked = self.settings.pipeline_slots;
        if self.held_stages == 0 {
            return asked;
        }
        let per_image = self
            .master_rate()
            .map_or(1, |master| steps_per_image(rate, master));
        asked.max(
            1usize
                .saturating_add(per_image)
                .saturating_add(self.held_stages)
                // For each stage, one slot in its image and one that waits for it, what waits for
                // a view being joined: however late a view is, a lot of steps finds a slot.
                .max(self.held_stages.saturating_mul(SLOTS_PER_STAGE)),
        )
    }

    /// Grows the ring of every track to the slots its cadence needs under the phase master,
    /// off the frame: when a stage is added. The ring a raise holds and the ring a reload that
    /// waits asks for grow with it; a ring a reload out brings back grows as it is put in place.
    fn grow_rings(&mut self) {
        // By the places of the tracks, without a list of them: a stage removed in a cycle
        // allocates nothing here.
        let mut place = 0;
        while let Some(id) = next_track(&mut place, self.entries.len()) {
            let Some(rate) = self.tracks.get(id).map(|track| track.clock.rate()) else {
                continue;
            };
            let slots = self.slots_for(rate);
            self.touched.track(id);
            if let Some(entry) = self.entry_mut(id) {
                entry.ring.grow_to(slots);
                if let Some((_, ring)) = entry.pending_raise.as_mut() {
                    ring.grow_to(slots);
                }
                // A ring a reload that waits asks is reserved with these slots.
                if let Some((asked, _)) = asked_ring(entry) {
                    *asked = (*asked).max(slots);
                }
            }
        }
    }

    /// The port of end the conductor registered at its start.
    pub fn port_id(&self) -> PortId {
        self.port_id
    }

    /// Closes the conductor (§3.5): every lot in flight is taken back
    /// (waiting for it, off the frame), then its port of end is unregistered and the slots of
    /// the graphs of its tracks are given back to the scheduler. The worlds go with the
    /// conductor. Gives its last counts.
    ///
    /// # Errors
    ///
    /// The scheduler refused to unregister the port or to give back a slot (a run of it
    /// still in flight, which the drain rules out).
    pub fn close(
        mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<ConductorStatus, FrameError> {
        // No request of a stage waits from now on
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A39.4).
        self.board.close_requests();
        let drained = self.drain(scheduler, services);
        self.closed = true;
        self.end_stages(scheduler);
        // To the end, whatever is refused: every place it can give back is given back, and the
        // first refusal is said.
        let mut first = drained;
        for slot in core::mem::take(&mut self.graphs_to_release) {
            first = first.and(once_free(|| {
                scheduler.clear_graph(slot).map(|_| ())?;
                scheduler.release_graph_slot(slot)
            }));
        }
        // A port already unregistered is not unregistered twice.
        for retired in self.retired.drain(..).filter(|retired| !retired.released) {
            first = first.and(once_free(|| scheduler.unregister_port(retired.id)));
        }
        first = first.and(once_free(|| scheduler.unregister_port(self.port_id)));
        for entry in self.entries.iter_mut().flatten() {
            entry.old_rings.clear();
            for slot in entry.slots.all() {
                first = first.and(once_free(|| scheduler.release_graph_slot(slot)));
            }
        }
        first.map(|()| self.status())
    }

    /// At the close, its lots back: each request of a stage or of a graph still waiting is refused
    /// (`frame.conductor_closed`), and each stage held leaves, with the cause `conductor_closed`
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A39.4). A lease dropped after finds a final case or a place whose generation
    /// went up, and does nothing.
    fn end_stages(&mut self, scheduler: &Scheduler) {
        self.refuse_waiting(Some(scheduler));
        let mut removed = false;
        for place in 0..self.stages.len() {
            removed |= self.detach_stage(scheduler, place, Some(StageEnd::ConductorClosed));
        }
        if removed {
            self.stages_removed(scheduler);
        }
    }

    /// Refuses each request of a stage still in the queue (`frame.conductor_closed`), the board
    /// closed before: at the close, and when the conductor is dropped without it. Likewise each
    /// request of a consumer, and each graph that replaces the one of a stage, in the queue or
    /// taken: the graphs fall on a worker of the background, here without `scheduler`.
    fn refuse_waiting(&mut self, scheduler: Option<&Scheduler>) {
        while let Some((case, request)) = self.board.next_stage_request() {
            if !self.board.request_cancelled(case) {
                self.board
                    .answer_refused(case, super::codes::CONDUCTOR_CLOSED);
            }
            // The stage and its graph fall here.
            drop(request);
        }
        let desk = self.board.graphs();
        let taken = self
            .stages
            .iter_mut()
            .flatten()
            .filter_map(|stage| stage.next_graph.take());
        let queued =
            core::iter::from_fn(|| desk.next()).map(|(case, request)| (case, request.graph));
        for (case, graph) in taken.chain(queued) {
            // A case its lease cancelled is given back.
            desk.answer_refused(case, super::codes::CONDUCTOR_CLOSED);
            match scheduler {
                Some(scheduler) => drop_graph_apart(scheduler, graph),
                None => drop(graph),
            }
        }
        self.graphs_waiting = 0;
        // The consumers asked, those that waited for an image and those in the queue, likewise.
        let desk = &self.board.consumers().desk;
        let waiting = core::mem::take(&mut self.consumer_hall.waiting);
        for (case, request) in waiting
            .into_iter()
            .chain(core::iter::from_fn(|| desk.next()))
        {
            if !desk.cancelled_given_back(case) {
                desk.answer_refused(case, super::codes::CONDUCTOR_CLOSED);
            }
            drop(request);
        }
    }

    /// The due of the stop of the host held back by calls stuck before it for want of room
    /// (`Registry::stop_due_or_wake`), read through the main track at home: by then a lot of the
    /// main track looks again at that blocking; past, the lot is asked now by its mark, and
    /// `None`. A lot of the main track in flight: none, read again at the cycle after its return.
    /// One atomic read when no stop waits so.
    fn main_stop_due(&mut self) -> Option<Nanos> {
        let main = self.main_track?;
        let entry = entry_in(&mut self.entries, main)?;
        track_lot(&mut entry.carrier)?.boundary.stop_due_or_wake()
    }

    /// Sleeps until `deadline`: before, it asks every lot that comes back to wake it if one in
    /// flight would change what it does before then, and looks at the port once more, so that a lot
    /// that came back meanwhile is never missed. Without a worker of the frame or without a worker
    /// of the service, it first plays what has no worker itself (`play_alone`) — unless a lot
    /// already came back, which the next cycle takes first —, and sleeps only once nothing is left
    /// for it to play. Otherwise one read of the counts of the workers. The work of the service a
    /// person waits for is never played here: the waited workers of the service take it
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`),
    /// and nothing blocks an image.
    ///
    /// Last, the facade is told the wait (`ServiceSource::before_wait`): what it wants by then —
    /// the events a task it played on this thread emitted, which woke nobody — ends the wait
    /// earlier, or, due already, skips it; told again once the wait ended (`after_wait`).
    ///
    /// It sleeps among the sleepers of each family without a worker (`LoopPlayer::falls_asleep`): a
    /// task of that family another thread posts ends the wait, a lot in flight or not; without a
    /// worker of the service, so does a timer it arms, and the wait lasts until the deadline of the
    /// timers at most. With a worker in both, its player, which has nothing left to play, gives its
    /// place back.
    ///
    /// # Errors
    ///
    /// The play of its lots refused (`play_alone`).
    fn sleep(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        deadline: Option<Nanos>,
    ) -> Result<(), FrameError> {
        let (wanted, until) = self.wakes_awaited(deadline);
        for port in self.ports() {
            port.set_wake_on_return(wanted);
        }
        let workers = scheduler.worker_counts();
        if workers.frame == 0 || workers.service == 0 {
            if self.ports().any(FrameCompletionPort::has_returned) {
                self.status.tally.sleeps_skipped += 1;
                return Ok(());
            }
            if self.play_alone(scheduler, until)? {
                // Its budget spent with work left: the next cycle comes first, then it plays on.
                self.status.tally.sleeps_skipped += 1;
                return Ok(());
            }
        } else {
            self.player.leave();
        }
        if self.ports().any(FrameCompletionPort::has_returned) {
            self.status.tally.sleeps_skipped += 1;
            return Ok(());
        }
        let mut until = until;
        if self
            .rest
            .before_wait(self.in_flight, &self.tracks, &mut self.attached)
        {
            // A drain refused: tried again by the retry of a refused lot, at the latest.
            let step = self
                .main_track
                .and_then(|main| self.tracks.get(main))
                .and_then(|sim| some_duration(sim.clock.step().duration_ns));
            if let Retry::At(retry) = retry_at(self.last_now, step, self.target_period) {
                until = earlier(until, retry);
            }
        }
        if self.rest.armed() && self.board.requests().rest() {
            // At rest, the system asked for an image since the cycle read the summary: served at
            // once, by the next cycle.
            self.status.tally.sleeps_skipped += 1;
            return Ok(());
        }
        // Told after every other look: the facade looks at its own work once more, after it
        // said the wait to who may wake it, so that what came meanwhile is never missed.
        let a_return_wakes = wanted != LotKinds::NONE && self.in_flight > 0;
        if let Some(facade_due) = services.before_wait(until, a_return_wakes) {
            if facade_due <= self.clock.now() {
                services.after_wait();
                self.status.tally.sleeps_skipped += 1;
                return Ok(());
            }
            until = earlier(until, facade_due);
        }
        // Last, just before the wait: a task of a family without a worker posted from here on ends
        // it.
        let asleep = if matches!(self.attached.role(), AttachedRole::Participant(_)) {
            self.attached.falls_asleep(until)
        } else {
            self.player.falls_asleep(until)
        };
        let Some(asleep) = asleep else {
            // Work without a worker came since it played: the next cycle comes first, then it
            // plays.
            services.after_wait();
            self.status.tally.sleeps_skipped += 1;
            return Ok(());
        };
        self.status.waits += 1;
        match self.waiter.wait_until(asleep.until()) {
            WakeCause::Deadline => self.status.tally.wakes_at_deadline += 1,
            WakeCause::Woken => self.status.tally.wakes_woken += 1,
        }
        drop(asleep);
        services.after_wait();
        Ok(())
    }

    /// Plays on the conductor's own thread what has no worker (§3.5 `002-architecture-conducteur-et-lots.md` A34): the lots in
    /// flight and the tasks of a frame another thread posts while the frame has none
    /// (`task.frame_workers` at 0), the tasks of the service between two images while the service
    /// has none (`task.service_workers` at 0, "the service passes on the caller between two
    /// images"). It takes the tasks as a participant — the bands of the image, and every band
    /// without a worker of the service — by slices of at most `frame.wait.play_slice_us`, until
    /// none is left, or until `until`, the instant it would wake at, so that the next cycle is
    /// never later than its sleep would make it: after each slice it reads its clock again, and a
    /// task that ran past `until` ends the play before another slice. Between two slices it looks
    /// at its ports and at the stop: a lot that came back, or a stop asked, ends the play, even
    /// while tasks keep coming. Without `until`, one slice: its budget is always bounded. A
    /// conductor attached as a participant plays on its own attachment; otherwise its thread
    /// attaches once more as its player, on the place the scheduler keeps for it, the first time,
    /// off the frame, and keeps it until a panic not taken up, or until each family has a worker
    /// (`sleep`). Whether work is left: its budget was spent, or a lot came back, or the stop was
    /// asked, before none was.
    ///
    /// # Errors
    ///
    /// The scheduler refused the attachment (the place kept and every place of attached thread
    /// taken) or the play (`task.wait_inside_task`, never from the loop): said, never swallowed.
    fn play_alone(
        &mut self,
        scheduler: &Scheduler,
        until: Option<Nanos>,
    ) -> Result<bool, FrameError> {
        let slice = self.settings.play_slice();
        loop {
            let left = until.map(|until| until.saturating_since(self.clock.now()));
            let budget = left.map_or(slice, |left| NanoDuration(left.0.min(slice.0)));
            if self.slice_of(scheduler, budget, false)?.idle {
                return Ok(false);
            }
            // Work left. No deadline, or the deadline within this slice: its budget is spent.
            if left.is_none_or(|left| left.0 <= slice.0) {
                return Ok(true);
            }
            // A task that ran past the deadline lets no other slice go: the clock read again,
            // since a turn of the pump plays one task before it reads its budget.
            if until.is_some_and(|until| self.clock.now() >= until) {
                return Ok(true);
            }
            if self.stop_asked() || self.ports().any(FrameCompletionPort::has_returned) {
                return Ok(true);
            }
        }
    }

    /// Plays one slice of at most `frame.wait.play_slice_us` of the work of the service, whatever
    /// workers of the service exist, on the same attachment as `play_alone`: what the facade
    /// does while it waits on work of the service it posted — the preparations of the start
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7, the facade waits cooperatively), and, at the stop (`stop_in_order` of
    /// the engine), the pump of the scheduler and the application of `task.*` —, so that its
    /// wait never hangs on a worker of the service the system keeps off the cores for its class.
    /// Like every play of the conductor, it takes the bands `Urgent` and `Frame` first, then
    /// those of the service. Off the frame: before the first lot, or once the loop ended.
    /// Whether it played any task.
    ///
    /// # Errors
    ///
    /// Those of `play_alone`.
    pub fn help_service(&mut self, scheduler: &Scheduler) -> Result<bool, FrameError> {
        let slice = self.settings.play_slice();
        self.slice_of(scheduler, slice, true)
            .map(|report| report.ran > 0)
    }

    /// One slice of `play_alone` and of `help_service`: the player attached the first time, then
    /// one turn of its pump over `budget`; `serving` makes it take the bands of the service
    /// whatever workers of the service exist. What its turn of pump did.
    fn slice_of(
        &mut self,
        scheduler: &Scheduler,
        budget: NanoDuration,
        serving: bool,
    ) -> Result<PumpReport, FrameError> {
        let own = matches!(self.attached.role(), AttachedRole::Participant(_));
        match (own, serving) {
            (true, true) => self.attached.pump_service(budget),
            (true, false) => self.attached.pump(budget),
            (false, true) => self.player.pump_service(scheduler, budget),
            (false, false) => self.player.pump(scheduler, budget),
        }
        .map_err(|refused| errors::scheduler(&refused))
    }

    /// Applies, at the stop of the host, the calls of the main track, the global commands and the
    /// ends of jobs that wait, on this thread and without a step, until `ended`, given the settings
    /// service when it is at home, says that nothing is left to wait for or until `until` (§3.7.1
    /// of the commands, « L'arrêt de l'hôte dit la fin de chaque travail »). With `starts_saves`,
    /// each pass first starts the write of every file of the player that waits, its delay ended.
    /// It looks at least once, and sleeps between two looks: the registry wakes it when work
    /// comes. Without a worker of the service it plays the tasks of the service itself. Off the
    /// frame, once the loop ended; a main track not at home applies nothing.
    ///
    /// # Errors
    ///
    /// Those of `play_alone`.
    pub fn end_global_work(
        &mut self,
        scheduler: &Scheduler,
        commands: &t3dd_command::Registry,
        until: Nanos,
        starts_saves: bool,
        ended: &mut dyn FnMut(Option<&SettingsService>) -> bool,
    ) -> Result<(), FrameError> {
        loop {
            let served = self.global_pass_at_the_stop(commands, until, starts_saves);
            let load = self.main_load.as_deref();
            let service = load.and_then(|load| load.settings.as_deref());
            if ended(service) || self.clock.now() >= until {
                return Ok(());
            }
            let saves = service.map_or(&[][..], SettingsService::user_saves);
            let to_write = starts_saves && saves.iter().any(UserSave::waits_for_the_stop);
            if scheduler.worker_counts().service == 0 && self.play_alone(scheduler, Some(until))? {
                continue;
            }
            // What the pass left within its budget goes on now, as a file of the player it changed
            // once the writes had started: nothing wakes this thread for them.
            if served
                && (to_write
                    || commands.calls_waiting(TrackId::MAIN)
                    || commands.global_work()
                    || commands.lends_to_end())
            {
                continue;
            }
            let _woken = self.waiter.wait_until(Some(until));
        }
    }

    /// One pass of `end_global_work`, the main track and its load at home; whether it served them.
    fn global_pass_at_the_stop(
        &mut self,
        commands: &t3dd_command::Registry,
        until: Nanos,
        starts_saves: bool,
    ) -> bool {
        let Some(main) = self.main_track else {
            return false;
        };
        let now = self.clock.now();
        let plan = self
            .tracks
            .get(main)
            .map(|sim| LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step()));
        let Some(mut load) = self.main_load.take() else {
            return false;
        };
        let mut served = false;
        if let Some(lot) = self.lot_home(main) {
            // The boundary of a lot without a step: it carries the step still to open.
            if let Some(plan) = plan {
                lot.plan = plan;
            }
            let span = (now, until);
            served = crate::service::global_pass_at_the_stop(
                &mut load,
                lot,
                commands,
                span,
                starts_saves,
            );
        }
        self.main_load = Some(load);
        served
    }

    /// Plays, without a worker of the service, every task left until none is (`play_alone`
    /// without a deadline, slice after slice): what a host does before a stop that awaits a task
    /// of the service it posted, which no other thread would play (§3.5 `002-architecture-conducteur-et-lots.md` A34). Between
    /// two slices it looks at the stop: a stop asked ends the play, tasks left. With a worker of
    /// the service: one read of the counts, nothing played. Off the frame. Whether none is left
    /// to the conductor: `false` when the stop ended the play first.
    ///
    /// # Errors
    ///
    /// Those of `play_alone`.
    pub fn play_service_left(&mut self, scheduler: &Scheduler) -> Result<bool, FrameError> {
        if scheduler.worker_counts().service != 0 {
            return Ok(true);
        }
        while self.play_alone(scheduler, None)? {
            if self.stop_asked() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The conductor leaves the rest, if it rested: the wake of the log disarmed, and the bit of
    /// rest of the image requests lowered. Nothing in play.
    #[inline]
    fn leave_rest(&mut self) {
        if self.rest.leave() {
            self.board.requests().leave_rest();
        }
    }

    /// What a sleep after the last cycle, until `deadline` (its `CycleReport::deadline`), would
    /// be woken by, read without sleeping: what the loop asks
    /// before it sleeps, public so that its waits are proven in simulated time. Read just after
    /// a cycle: it is from the instant of the last one.
    ///
    /// The kinds of lots in flight whose return would change what the conductor does before
    /// `deadline`: a lot of service; a lot of steps whose next step is due by then or that
    /// another track waits on; an image whose stage is due again by then, or that a blocked
    /// track or a beat waits on; every kind while the main service lot is held back, or when the
    /// loop stops. And the instant to sleep to: `deadline`, or sooner the next pass of a stage
    /// whose image is awaited, past the last cycle: an image longer than its period never
    /// delays the steps.
    pub fn wakes_awaited(&self, deadline: Option<Nanos>) -> (LotKinds, Option<Nanos>) {
        let now = self.last_now;
        if self.asked & ASK_STOP != 0 || (self.service_held && self.in_flight > 0) {
            return (LotKinds::ALL, deadline);
        }
        let mut kinds = LotKinds::NONE;
        // One pass over the images in flight: an image awaited wakes the loop by its return,
        // before its stage is due again, so a lot of steps due only after that wakes nothing.
        let mut images_flying = false;
        let mut images_due = false;
        let mut images_back = None;
        for stage in self
            .stages
            .iter()
            .flatten()
            .filter(|stage| stage.launched.is_some())
        {
            images_flying = true;
            // Its return ends a stage that leaves, lets the graph that waits for it take its place,
            // or lets the stage after it in its group go. Each read only while nothing before it
            // said so.
            images_due = images_due
                || stage.leaving
                || stage.next_graph.is_some()
                || self.group_awaits(stage, deadline);
            if let Some(next) = stage.stage.next_due()
                && deadline.is_none_or(|deadline| next <= deadline)
            {
                // Its return is awaited; only a pass still to come bounds the sleep and holds
                // the lots of steps.
                images_due = true;
                if next > now {
                    images_back = earlier(images_back, next);
                }
            }
        }
        // `images_back` is never after `deadline`.
        let horizon = images_back.or(deadline);
        for (id, track) in self.tracks.iter() {
            let Some(flight) = self.entry(id).and_then(|entry| entry.flight) else {
                continue;
            };
            // Held for a loan, its return is what the loan waits for.
            let held = self
                .entry(id)
                .is_some_and(|entry| entry.held_for_lending.is_some());
            let wakes = flight.kind == LotKind::Service
                || held
                || track.clock.mode() != ClockMode::Realtime
                || horizon.is_none_or(|horizon| track.clock.due_at(flight.plan.end()) <= horizon);
            if wakes {
                kinds = kinds.with(flight.kind);
            }
        }
        // A lot of steps another track waits on: one pass over the tracks, only while one waits.
        let waited_on = self.waiting != 0
            && self
                .entries
                .iter()
                .flatten()
                .filter_map(|entry| entry.waits_on)
                .any(|track| self.in_flight_of(track));
        if waited_on {
            kinds = kinds.with(LotKind::Step);
        }
        // A blocked track, or a beat whose image waits, waits on any image in flight.
        let blocked = self.any_blocked() || self.beat_image.is_some();
        if images_flying && (blocked || deadline.is_none() || images_due) {
            kinds = kinds.with(LotKind::Image);
        }
        // It sleeps at most to that pass: an image late past it no longer holds the steps.
        (kinds, horizon)
    }

    /// One image, at the time `host_time` the host gives (§3.17): the lots that came
    /// back are taken, the steps due by then leave, the phase master's image leaves, and the
    /// call returns. It never waits.
    ///
    /// # Errors
    ///
    /// `frame.wrong_drive` for a conductor that owns its loop; `frame.lockstep_needs_output`, at
    /// the end of any cycle while no stage was ever kept and a track is in lockstep. The cycle
    /// was done whole before it; a host that drives the conductor itself and receives it calls
    /// `close`, whose `drain` takes back the lots of the cycle refused.
    pub fn run_one_image(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        host_time: Nanos,
        display_at: Option<Nanos>,
    ) -> Result<ImageOutcome, FrameError> {
        if self.drive != ConductorDrive::Host {
            return Err(errors::wrong_drive());
        }
        // It never sleeps of its own: its player, attached since it helped the service, says here
        // that it holds no graph replaced.
        self.player.rest();
        if !self.host_anchored {
            // The host's time has its own origin: the tracks start from its first call.
            for (_, track) in self.tracks.iter_mut() {
                track.clock.re_anchor(host_time);
            }
            self.touched.every_track(&self.tracks);
            // The delay of loss of a source posed before counts in the host's time too.
            if let Some(feed) = self.source.as_mut() {
                feed.count_loss_from(host_time);
            }
            self.host_anchored = true;
        }
        let image = self.master_next_image();
        let request = ImageRequest {
            at: host_time,
            display_at,
            redraw: true,
        };
        let report = self.cycle_with(scheduler, services, host_time, Some(request))?;
        let launched = image.is_some() && self.master_next_image() != image;
        Ok(ImageOutcome {
            image: launched.then_some(FrameIndex(image.unwrap_or(0))),
            steps: report.steps,
            returned: report.returned,
            run_ended: report.run_ended,
        })
    }

    /// One cycle at `now` (§3.5): what `run` does at each wake, without the sleep. A host or
    /// a test may call it with its own time.
    ///
    /// # Errors
    ///
    /// `frame.lockstep_needs_output`, at the end of any cycle while no stage was ever kept and a
    /// track is in lockstep: the cycle was done whole before it. A caller that drives the
    /// conductor itself and receives it calls `close`, whose `drain` takes back the lots of the
    /// cycle refused.
    pub fn cycle(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
    ) -> Result<CycleReport, FrameError> {
        self.cycle_with(scheduler, services, now, None)
    }

    /// The site of the zone of `cycle_with`. Written beside it: a profiler shows the place where
    /// a site is written, not the place that enters it.
    fn cycle_zone_site() -> ZoneSite {
        t3dd_profiling::zone_site!("frame conductor cycle")
    }

    fn cycle_with(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
        forced: Option<ImageRequest>,
    ) -> Result<CycleReport, FrameError> {
        let _zone = CpuZone::enter(self.cycle_zone);
        self.status.tally.cycles += 1;
        self.last_now = now;
        // The requests, read once: the stop, for the loop of a conduct of its own; a
        // publication of the state, taken off the word by the cycle that finds it, for the board
        // to say after its records. No barrier: an `Acquire` read of a word no step writes.
        let asked = self.asks.load(Ordering::Acquire);
        if asked & ASK_PUBLISH != 0 {
            self.asks.fetch_and(!ASK_PUBLISH, Ordering::AcqRel);
        }
        self.asked = asked;
        // A cycle outside `run` with no run under way starts one: a host's first, or its first
        // after a stop said to it. One test of an `Option`.
        if self.run_started.is_none() {
            self.begin_run(now);
        }
        // `frame.run.stop_after_ms`: one test of a word while it is 0.
        if self.run_stop.1 != 0 && now >= self.run_stop_due(now) {
            self.stop_by_itself("frame.run.stop_after_ms");
        }
        // Before any lot leaves: a conductor that rested disarms the wake of the log, and no
        // request of an image wakes it any more.
        self.leave_rest();
        if self.returns_recount {
            self.returns_recount = false;
            self.returns_over_half = t3dd_base::saturated_u32(self.returns_over_half_counted());
        }
        let mut report = CycleReport {
            returned: self.take_back(scheduler, services, now),
            ..CycleReport::default()
        };
        if self.removing != 0 {
            // Tracks whose removal was accepted: each removed once its lot and its slots are
            // home. One comparison per cycle while none is.
            self.finish_removals(scheduler, services);
        }
        // A track added, born from a lot just taken back, or the table lent since the last
        // cycle: the tracks awake counted again, so that the images of this cycle read the
        // count, whoever drives the conductor. No track is added later in the cycle.
        self.rest.count_again(&self.tracks);
        if self.measured.is_some() {
            // Once a measure of the costs of the propagation came: completed when it is new or
            // when the number of the frame workers changed, taken back from the worlds when
            // they no longer share the work — one atomic read per cycle, and a second while the
            // scheduler gives no calibrated wake —; nothing before a measure.
            self.complete_costs(scheduler);
        }
        if core::mem::take(&mut self.period_stale) {
            // A stage took another cadence from its settings, or the main track changed: the
            // scheduler is told only when the period changes. Nothing changed, nothing is
            // computed again.
            self.retarget(scheduler);
        }
        self.follow_source(now);
        // Read after the beats: a source lost at this cycle no longer paces the images.
        let paced = self.paced(scheduler);
        if paced.turns != self.master_kept {
            // The first track in lockstep, or the last one out of it: the phase master stops
            // skipping steps, or may skip them again.
            self.touched.every_stage(self.stages.len());
            self.touched.every_track(&self.tracks);
            self.order_stages();
            self.tell_news_only();
        }
        if !paced.beats {
            self.beat_image = None;
        }
        self.deliver_route(now);
        if self.board.requests().raised() {
            // The system asked for images, or the board has news of its stages: one atomic read
            // per cycle while nothing is asked.
            self.serve_image_requests();
        }
        if self.stage_news && self.main_load.is_some() {
            // Stages asked or left, the load of the main track home: applied between two cycles
            // of images
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
            // A39.3). A cycle without news reads one flag.
            self.apply_stage_news(scheduler);
        }
        if self.graphs_waiting != 0 {
            // Graphs that replace the one of a stage, taken: exchanged before any image of the
            // cycle leaves. One comparison per cycle while none waits.
            self.swap_graphs(scheduler);
        }
        if self.consumer_news {
            // Consumers asked or left, reserves short, channels presented late overflowed:
            // applied between two cycles, each stage whose image is home
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
            // A55.2 (c)). A cycle without news reads one flag.
            self.apply_consumer_news(scheduler);
        }
        // A channel whose writers lost values, said between two cycles
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A57.6 (c)). One word read per cycle while nothing was lost.
        say_channel_losses(&self.board);
        if !self.graphs_to_release.is_empty() {
            self.release_graphs(scheduler);
        }
        if self.resting != 0 {
            // Stages at rest: each looked at for the news the conductor holds itself.
            self.wake_resting();
        }
        // The master's image first: it takes what is published before the lots of the cycle
        // take their slots, so that a lot never continues the slot it was about to read; it loses
        // nothing, a lot of this cycle has published nothing yet.
        self.launch_images(now, forced, paced, ImagePass::Master, &mut report);
        // A variable step due as the master's image leaves goes with these lots; were the
        // master's image to leave only in the second pass, the deadline of the cycle is then at
        // once, and the step leaves at the next cycle, at the same instant.
        if self.clock_fresh != 0 {
            // Values of the settings of a clock that wait for its reload came back with the
            // last lot of service of the main track: one comparison per cycle while none came.
            self.follow_clock_waits(now);
        }
        // The holds of the groups under a control, looked at only while one exists (`hold`).
        if !self.holds.is_empty() {
            self.sweep_holds(now);
        }
        // The steps of a `frame.step` on a track alone, looked at only while one plays.
        if self.alone_holds != 0 {
            self.sweep_alone_holds(now);
        }
        // The worlds of the pairs say whether their pair plays, before a lot takes one out.
        #[cfg(feature = "paired-tracks")]
        self.mark_pairs();
        self.launch_tracks(scheduler, services, now, &mut report);
        self.launch_images(now, forced, paced, ImagePass::All, &mut report);
        if core::mem::take(&mut self.sim_started) {
            // Set once the images of the cycle left: the next image of the master shows the
            // steps launched at this cycle.
            let image = self.next_shown();
            self.mark(PacingMarker::SimStart, image);
        }
        if core::mem::take(&mut self.inputs_sampled) {
            let image = self.next_shown();
            self.mark(PacingMarker::InputSample, image);
        }
        // The records written since the last cycle go to the history of the log, off the image.
        self.rest.drain_in_play(self.in_flight, &mut self.attached);
        // Where the conductor decides to sleep, once every lot of the cycle left: the facade's
        // work that asks no lot, and the instant it wants the next cycle by.
        let facade_due = services.at_cycle_end(now);
        // What the owner's loop sleeps until, and what the board says; an image a host asks for
        // (`run_one_image`) sleeps by none: without a board, it is not computed.
        report.deadline = if forced.is_none() || self.status_board.is_some() {
            let mut deadline = self.deadline(now, paced);
            // A hold that waits for nothing ends at its delay, even when nothing else is due.
            if (!self.holds.is_empty() || self.alone_holds != 0)
                && let Some(stall) = self.stall_deadline()
            {
                deadline = earlier(deadline, stall);
            }
            // The stop of the host held back by calls stuck before it: the loop sleeps until its
            // due at the latest; past, its lot is asked by its mark.
            for due in [self.main_stop_due(), facade_due].into_iter().flatten() {
                deadline = earlier(deadline, due.max(now));
            }
            // The end `frame.run.stop_after_ms` asks: one more deadline, while it is set.
            if self.run_stop.1 != 0 {
                let due = self.run_stop_due(now);
                deadline = earlier(deadline, due.max(now));
            }
            deadline
        } else {
            None
        };
        // The time of the cycle, one read of the clock more when its setting asks it.
        self.cycle_ns = self
            .cycle_times
            .then(|| self.clock.now().0.saturating_sub(now.0));
        if let Some(mut board) = self.status_board.take() {
            board.publish(self, now, report.deadline);
            self.touched.clear();
            self.status_board = Some(board);
        }
        debug_assert!(
            self.counts_agree(),
            "a count kept beside the tracks differs from them"
        );
        // A stop `frame.run.*` asked outside `run`: said once, and the next cycle starts a
        // new run.
        if core::mem::take(&mut self.run_end_unsaid) {
            report.run_ended = true;
            self.run_started = None;
        }
        // The start only, read at the end of the cycle, once the stages deposited before it are
        // applied and the lots back are taken: the cycle written whole before the refusal.
        self.lockstep_has_an_output()?;
        Ok(report)
    }

    /// Whether the counts kept beside the tracks say what a pass over them would say: checked
    /// after each cycle by the builds that keep their assertions, never by a build shipped.
    fn counts_agree(&mut self) -> bool {
        let over_half = self.returns_over_half_counted();
        let tracks = || self.entries.iter().flatten();
        let waiting = tracks().filter(|entry| entry.waits_on.is_some()).count();
        let blocked = tracks()
            .filter(|entry| entry.blocked != Blocked::No)
            .count();
        let out = tracks()
            .filter(|entry| entry.flight.is_some() && entry.left_over_half)
            .count()
            + self
                .stages
                .iter()
                .flatten()
                .filter(|stage| stage.launched.is_some() && stage.left_over_half)
                .count();
        usize::try_from(self.waiting).is_ok_and(|kept| kept == waiting)
            && usize::try_from(self.blocked).is_ok_and(|kept| kept == blocked)
            && usize::try_from(self.returns_over_half).is_ok_and(|kept| kept == over_half)
            && usize::try_from(self.out_over_half).is_ok_and(|kept| kept == out)
            && self.rest.count_agrees(&self.tracks)
    }

    /// Serves the images the system asked for, before any stage is asked for its image: the
    /// summary lowered, then each stage asked called once, and marked, so that its next image
    /// leaves with `redraw` set, even without a new step, and wakes no track.
    ///
    /// A stage at rest asked an image leaves the rest first (`rest(false)`); a time of display
    /// asked (`request_at`) is given to the stage, the nearest kept, and does not take it out of
    /// the rest
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (a) (5), (c)); one the stage does not keep is served as an image asked
    /// at once (`008-api-publique.md` A36.7).
    fn serve_image_requests(&mut self) {
        let requests = self.board.requests();
        let summary = requests.take();
        // News of the stages: applied once the load of the main track is home.
        self.stage_news |= summary.stage_news;
        self.consumer_news |= summary.stage_news;
        if !summary.cases {
            return;
        }
        let every = summary.every;
        self.status.events.system_image_requests += 1;
        // Each flag is taken in every case: a request for every stage answers its own. The walk
        // stops with the places; a place that holds no stage lets its flag go.
        for (rank, (stage, taken)) in self
            .stages
            .iter_mut()
            .zip(requests.take_in_order())
            .enumerate()
        {
            let Some(stage) = stage else {
                continue;
            };
            // A time of display the stage does not keep is a request for an image at once.
            let mut at_once = taken.asked || every;
            if let Some(at) = taken.dated {
                if stage.stage.system_image_requested_at(at) {
                    stage.dated = Some(stage.dated.map_or(at, |held| held.min(at)));
                } else {
                    at_once = true;
                }
            }
            if at_once && stage.ask_image(&mut self.resting, self.last_now) {
                self.touched.stage(rank);
            }
        }
    }

    /// Takes out of the rest each stage at rest that has news the conductor holds itself
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A22.10 (a) (4)): a slot that changed something waiting for it, an input for
    /// its image, an activity held. A request takes a stage out of the rest where it is served.
    fn wake_resting(&mut self) {
        for (rank, stage) in self.stages.iter_mut().enumerate() {
            let Some(stage) = stage else {
                continue;
            };
            if stage.rested_at.is_none() {
                continue;
            }
            let in_ring = self.ring_rank.get(rank).copied().unwrap_or(u16::MAX);
            let news = image_input(&mut stage.carrier)
                .is_some_and(|input| !input.mailbox.is_empty())
                || self
                    .entries
                    .iter()
                    .flatten()
                    .any(|entry| entry.ring.has_changed_for(in_ring))
                || self.board.activity_total(rank) > 0;
            if news && stage.wake_from_rest(&mut self.resting, self.last_now) {
                self.touched.stage(rank);
            }
        }
    }

    /// Gives the conductor the costs of the propagation of the placement measured on this
    /// machine (`t3dd_ecs::spatial::calibrate_propagation`), off the frame: completed with the
    /// frame workers and the calibrated wake of the scheduler, then given to each world at its
    /// next lot of service, and to each track born; completed again, and given again, each time
    /// the number of the frame workers changes, or taken back from every world while they are
    /// fewer than two, its propagation then in series. While the scheduler gives no calibrated
    /// wake (a start that could not calibrate it), no world takes them, and their propagation
    /// goes in series.
    pub fn set_propagation_costs(&mut self, costs: PropagationCosts) {
        self.measured = Some(costs);
        self.measure_new = true;
    }

    /// The costs of the propagation the worlds take, once complete.
    pub fn propagation_costs(&self) -> Option<PropagationCosts> {
        self.costs
    }

    /// The measure kept completed by the frame workers in force and the calibrated wake of
    /// `scheduler`, when it is new or when the number of the frame workers changed: a new
    /// measure, which every world takes at its next lot of service. Under two frame workers
    /// (`Scheduler::shares_work`, read only when their number changes), no costs: those
    /// given are taken back from every world, which goes back to its propagation in series, and
    /// given again, completed, once the workers share the work again. Without a calibrated wake,
    /// nothing, said once: the worlds keep their propagation in series.
    fn complete_costs(&mut self, scheduler: &Scheduler) {
        let workers = scheduler.frame_workers();
        let changed = self.costs_workers.is_none_or(|(seen, _)| seen != workers);
        if changed {
            self.costs_workers = Some((workers, Scheduler::shares_work(workers)));
        }
        if !changed && !self.measure_new {
            return;
        }
        if self.costs_workers.is_some_and(|(_, shares)| !shares) {
            if self.costs.take().is_some() {
                self.new_costs_measure();
            }
            return;
        }
        let Some(wake) = scheduler.wake_cost() else {
            if !self.wake_missing_said {
                self.wake_missing_said = true;
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
                    "the costs of the propagation are not given to the worlds: the wake of the scheduler is not yet calibrated, their propagation goes in series"
                );
            }
            return;
        };
        let Some(mut costs) = self.measured else {
            return;
        };
        self.measure_new = false;
        costs.workers = workers;
        // A wake of a few microseconds: a count of nanoseconds of 32 bits holds it.
        costs.wake_ns = f64::from(t3dd_base::saturated_u32_of(wake.0));
        self.costs = Some(costs);
        self.new_costs_measure();
    }

    /// A new measure of the costs in force, given or taken back: every track is to take it at
    /// its next lot of service, off the frame, once per measure.
    fn new_costs_measure(&mut self) {
        self.costs_measure = self.costs_measure.saturating_add(1);
        self.costs_owed = t3dd_base::saturated_u32(self.entries.iter().flatten().count());
    }

    /// The removals of tracks the lot of service of the main track carries as it leaves
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.2): each accepted — no lot of the track leaves any more — or refused, the
    /// main track and a track the table does not hold. The tracks removed since its last lot go in
    /// `load`, for node S2; a main track without a settings service has no values to take out of a
    /// registry. Nothing allocated: the list of the conductor and the one of `load` are reserved
    /// for every place of the table when it grows (`reserve_owners`), and a track is in one of them
    /// at most once. The removals accepted, for the progress of the lot.
    fn accept_removals(
        &mut self,
        bundle: &mut ServiceBundle,
        load: Option<&mut MainServiceLoad>,
    ) -> u32 {
        let mut accepted = 0_u32;
        for removal in bundle
            .removals
            .iter_mut()
            .filter(|removal| !removal.accepted && removal.refused.is_none())
        {
            let track = removal.track;
            if self.main_track == Some(track) {
                removal.refused = Some(errors::main_track_removed(track));
                continue;
            }
            let Some(entry) = entry_in(&mut self.entries, track) else {
                removal.refused = Some(errors::removed_track_unknown(track));
                continue;
            };
            if !entry.removing {
                entry.removing = true;
                self.removing = self.removing.saturating_add(1);
            }
            removal.accepted = true;
            accepted = accepted.saturating_add(1);
        }
        if let Some(load) = load
            && !self.removed.is_empty()
        {
            if load.settings.is_some() {
                load.removed.append(&mut self.removed);
            } else {
                self.removed.clear();
            }
        }
        accepted
    }

    /// Removes each track whose removal was accepted and whose lot and slots are home.
    fn finish_removals(&mut self, scheduler: &Scheduler, services: &mut dyn ServiceSource) {
        for place in 0..self.entries.len() {
            let ready = self
                .entries
                .get(place)
                .and_then(Option::as_ref)
                .is_some_and(|entry| {
                    entry.removing
                        && entry.flight.is_none()
                        && entry.carrier.is_some()
                        && entry.ring.nothing_out()
                        && entry
                            .pending_raise
                            .as_ref()
                            .is_none_or(|(_, ring)| ring.nothing_out())
                        && entry.old_rings.iter().all(FrameRing::nothing_out)
                });
            if ready {
                self.remove_track(scheduler, services, place);
            }
        }
    }

    /// Takes the track at `place` out
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.3): the counts kept beside the tracks let it go, the tracks that waited
    /// on it wait no more, its table of commands closes, its list of returns goes to the next lot
    /// of service, its slots of graph are given back, its place is free, the board says it gone,
    /// node S2 of the next lot of the main track takes its values out of the registry, and the
    /// facade is told. Its world, its graphs and its rings are let go on a worker of the
    /// background, the graphs before the world; the thread of the conductor only moves them. Off
    /// the steady state.
    fn remove_track(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        place: usize,
    ) {
        let (Ok(raw), Some(mut entry)) = (
            u16::try_from(place),
            self.entries.get_mut(place).and_then(Option::take),
        ) else {
            return;
        };
        let track = TrackId::from_raw(raw);
        self.removing = self.removing.saturating_sub(1);
        #[cfg(feature = "paired-tracks")]
        self.forget_pair_of(track);
        wait_on(&mut entry, &mut self.waiting, None);
        release_waiting_on(&mut self.entries, &mut self.waiting, track);
        block(&mut entry, &mut self.blocked, Blocked::No);
        if entry.clock_fresh {
            self.clock_fresh = self.clock_fresh.saturating_sub(1);
        }
        // Ends it had to give back go with its table, closed: no launch waits for them.
        if entry.finish_due {
            self.finishes_due = self.finishes_due.saturating_sub(1);
        }
        if entry.hold.is_some() {
            self.alone_holds = self.alone_holds.saturating_sub(1);
        }
        if entry.held_for_lending.is_some() {
            self.lending.one_less();
        }
        if entry.costs_seen != self.costs_measure {
            self.costs_owed = self.costs_owed.saturating_sub(1);
        }
        if entry.history_seen != self.history_generation {
            self.history_owed.0 = self.history_owed.0.saturating_sub(1);
        }
        if let Some(lot) = track_lot(&mut entry.carrier) {
            // The next track born at its number numbers its history after this one.
            if let Some(history) = &lot.history {
                history.retire();
            }
            // Its calls are refused from now on; those it holds are answered with its world, off
            // this thread (`Departed`). A table found already closed in its generation is said:
            // nothing else closes it.
            if lot.boundary.is_open() && !lot.boundary.refuse_calls(track) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the table of the commands of the track {} removed was not open in its generation",
                    track
                );
            }
            // Its list of returns goes as a stage's does (`detach_stage`): what it holds to the
            // next lot of service, and a spare one less.
            count_change(&mut self.returns_over_half, lot.returns.over_half(), false);
            if !lot.returns.is_empty() {
                let returns = core::mem::replace(&mut lot.returns, SettingsReturns::new(0));
                self.gathered_returns.push(returns);
                self.drop_a_spare();
            }
        }
        self.drop_a_spare();
        // Its graphs leave their slots, which go back to the scheduler at once, unless the
        // scheduler says a slot busy an instant (a worker that ended its last run may still hold
        // it): that slot is given back at a later cycle (`graphs_to_release`). The graph of steps
        // and of service, and the one kept for a mode, in places of their own; the other graphs,
        // rare, in the list made when the track was added (`TrackEntry::leaving`).
        let mut graphs = [None, None];
        // The room of its other graphs, made when it was added: nothing allocated here.
        let mut more = core::mem::take(&mut entry.leaving);
        for (rank, slot) in entry.slots.all().enumerate() {
            match scheduler.clear_graph(slot) {
                Ok(graph) => {
                    match graphs.get_mut(rank) {
                        Some(place) => *place = graph,
                        None => more.extend(graph),
                    }
                    if scheduler.release_graph_slot(slot).is_err() {
                        self.graphs_to_release.push(slot);
                    }
                }
                Err(_) => self.graphs_to_release.push(slot),
            }
        }
        let [step, service] = graphs;
        let kept = entry.step_kept.take().map(|(graph, _)| graph);
        // Its group, if any, is dissolved; the tracks awake are counted again this cycle. Its
        // place is free at once: what it leaves acts later only in its own generation of the
        // table of commands (`TrackCommands`), never on a track born at its place.
        let _gone = self.tracks.remove(track);
        #[cfg(feature = "rollback")]
        self.count_predicting();
        self.removed.push(track);
        self.vacated.push(track);
        // The consumers keep no memory for it.
        for stage in self.stages.iter_mut().flatten() {
            stage.tracks_gone = true;
        }
        self.consumer_news = true;
        self.touched.track(track);
        self.lockstep_recount = true;
        self.period_stale = true;
        self.rest.recount();
        let departed = Departed {
            step,
            service,
            kept,
            more,
            entry,
        };
        if let Err(refused) = drop_apart(scheduler, departed) {
            // The world fell with the task refused, here, its calls answered: said, never hidden.
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the world of the track {} removed was let go, and its calls answered, on the conductor: the background refused it ({})",
                track,
                refused.code().as_str()
            );
        }
        services.track_removed(track);
    }

    /// Whether `track` is at home: no lot in flight, its input here.
    fn at_home(&self, track: TrackId) -> bool {
        self.entry(track)
            .is_some_and(|entry| entry.flight.is_none() && entry.carrier.is_some())
    }

    /// Takes back every lot that came back, and ends the stage of the arenas if one did.
    fn take_back(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
    ) -> u32 {
        let mut returned = 0;
        while let Some(back) = self.port.take() {
            returned += 1;
            self.in_flight = self.in_flight.saturating_sub(1);
            self.port_flight = self.port_flight.saturating_sub(1);
            self.returned(scheduler, services, back, now);
        }
        let mut at = 0;
        while let Some(retired) = self.retired.get_mut(at) {
            if retired.released {
                at += 1;
            } else if let Some(back) = retired.port.take() {
                retired.flight = retired.flight.saturating_sub(1);
                returned += 1;
                self.in_flight = self.in_flight.saturating_sub(1);
                self.returned(scheduler, services, back, now);
            } else if retired.flight == 0 && scheduler.unregister_port(retired.id).is_ok() {
                // A port replaced whose lots all came back is unregistered, then kept until the
                // next lot of service of the main track takes it, for its node S6 to drop it: the
                // thread of the conductor drops no port. Kept registered while a lot is in
                // flight, or while a worker still ends its last lot through it
                // (`task.graph_busy`): asked again at the next cycle. Without a main track, no lot
                // may take it, and a main track once named stays: dropped here at once, as a port
                // a stage added replaces with no lot in flight (off the steady state).
                if self.main_track.is_none() {
                    let _ = self.retired.swap_remove(at);
                } else {
                    retired.released = true;
                    self.retired_released += 1;
                    at += 1;
                }
            } else {
                at += 1;
            }
        }
        if returned != 0 {
            // A lot back is a stage that ended: each worker resets its arena before its next task,
            // and serves there a trim asked, even one that never rests. Once per cycle however
            // many lots came back: one write, and none in a cycle that takes back nothing.
            scheduler.advance_stage();
        }
        returned
    }

    /// A lot came back: its input goes home, its results are applied.
    fn returned(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        mut back: Returned,
        now: Nanos,
    ) {
        let any = back.input.as_any_mut();
        if let Some(lot) = any.downcast_mut::<TrackLot>() {
            let track = lot.track();
            if matches!(back.outcome, RunOutcome::Failed { .. }) {
                services.run_failed(RunOwner::Track(track), back.outcome);
            }
            match lot.kind() {
                LotKind::Step => {
                    #[cfg(feature = "rollback")]
                    let Err(back) = self.burst_back(track, back) else {
                        return;
                    };
                    self.step_back(track, back);
                    #[cfg(feature = "rollback")]
                    self.follow_turn_left(scheduler, track);
                    if core::mem::take(&mut self.master_named_anew) {
                        self.phase_master_moved(scheduler);
                    }
                }
                LotKind::Service | LotKind::Image => {
                    self.service_back(scheduler, services, track, back)
                }
            }
        } else if let Some(image) = any.downcast_mut::<ImageInput>() {
            let output = image.output();
            if matches!(back.outcome, RunOutcome::Failed { .. }) {
                services.run_failed(RunOwner::Output(output), back.outcome);
            }
            self.image_back(output, back, now);
        }
    }

    /// A lot of steps came back: its clock moves on, its slot is published, its queue goes
    /// home, its sleep is applied.
    fn step_back(&mut self, track: TrackId, mut back: Returned) {
        let stages = self.held_stages;
        let markers = self.settings.pacing_markers;
        let is_main = self.main_track == Some(track);
        let (order, now) = (self.ring_order, self.last_now);
        let Some(lot) = back.input.as_any_mut().downcast_mut::<TrackLot>() else {
            return;
        };
        // The settings of the clock node 1 read again, at the boundary of a version that moved
        // them; the rate of the phase master is looked for only then.
        let clock = lot.boundary.take_clock();
        // `frame.run.*`, the phase master and the clock mode, read in the copies of the main
        // track only after a version.
        if is_main && lot.boundary.take_globals_moved() {
            self.follow_run(&lot.world);
            self.follow_phase_master(&lot.world);
            self.follow_clock_mode(&lot.world);
        }
        let master = if clock.is_some() {
            self.master_rate()
        } else {
            None
        };
        // A run ended with steps left to play ended inside an open step: paused as a failure,
        // unless node 1 cut it for an order of control, before it opened the step. The cell is
        // read only from a lot that ended so
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A17.150).
        let ended = matches!(back.outcome, RunOutcome::Ended { .. });
        let failed = matches!(back.outcome, RunOutcome::Failed { .. })
            || (ended && lot.plan.ticks > 0 && !lot.control.was_cut());
        let fault = fault_code(&back.outcome);
        // A lot whose node 1 failed after a call left its order leaves it too: judged with the
        // fault, never kept for a later lot.
        let mut control_order = if ended || failed {
            lot.control.take_order()
        } else {
            None
        };
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return;
        };
        let Some(flight) = entry.flight.take() else {
            return;
        };
        // Back: counted out by what it left with.
        count_change(&mut self.out_over_half, entry.left_over_half, false);
        self.touched.track(track);
        // At a variable step, the duration node 1 played: the one a replay gave in place of the
        // one planned, carried back by the plan of the lot.
        let mut plan = flight.plan;
        if plan.variable_ns.is_some() {
            plan.variable_ns = lot.plan.variable_ns;
        }
        let played = steps_played(&plan, &back.report, back.outcome);
        sim.clock.complete_lot(&plan, played);
        // Steps planned and not played are planned no more: the first turn of a replay starts
        // from the step the track plays next (`Registry::planned_next`).
        if played < plan.ticks {
            lot.boundary.planned_up_to(track, sim.clock.next_tick());
        }
        if let Some(moved) = entry.master_moved.take() {
            // A stage added while the lot was out: its steps per image now, as a track at home
            // took them; its clock is already marked to be read again, for its ring.
            let clock = lot.boundary.clock_settings();
            follow_master((sim, entry, &mut self.rest), clock, moved, now);
        }
        // What takes effect at the next boundary now, the rest at the next lot of service; a
        // reload the clock no longer asks for leaves the values that waited for it running,
        // said reloaded.
        entry.awake_by = lot.awake_by;
        entry.sheared_rows = lot.sheared_rows;
        if let Some(clock) = clock {
            let waits = entry.clock_waits;
            if follow_clock(
                (sim, entry, &mut self.rest),
                waits.over(clock),
                (master, order),
                now,
            ) {
                lot.wants_service = true;
            } else {
                say_reloaded(track, entry, &mut self.reloaded);
                reloaded_due(&self.reloaded, &mut self.service_due, now);
            }
        }
        core::mem::swap(&mut sim.queue, &mut lot.queue);
        if let Some(mut slot) = lot.slot.take() {
            // A lot in fault that closed no step since node 1 gave its resume: the slot says
            // again what it said before, and the resume goes back to the track, for the next lot
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
            // A38.7 and 15).
            if failed && let Some(resume) = slot.take_back_resume() {
                entry.resume = Some(PublishCursor::merge(entry.resume, resume));
            }
            // Where a graph of steps installed next goes on publishing from: one word.
            if let Some(through) = slot.publication().through() {
                entry.through = Some(through);
            }
            // Two flags and a comparison per slot: the end of its last step that changed
            // something, which a stage that draws on demand draws until.
            if let Some(step) = slot.last_change() {
                let until = step.real.map_or(now, |real| real.real_at(step.clock.end));
                entry.changed_until = Some(entry.changed_until.map_or(until, |was| was.max(until)));
            }
            entry.ring.publish(slot, &self.news_only);
            count_folded(
                entry,
                &self.ring_stages,
                &mut self.stages,
                &mut self.touched,
            );
        }
        entry.version_base = back.report.version_base_end;
        entry.steps = entry.steps.saturating_add(u64::from(played));
        // `frame.run.stop_after_ticks`: one test of a word while it is 0.
        let run_ended = is_main
            && self.run_stop.0 != 0
            && entry.steps.saturating_sub(self.run_steps_from) >= self.run_stop.0;
        // A lot of no step plays none of the steps of the image.
        let stepped = flight.plan.ticks > 0;
        if stepped && sim.clock.mode() == ClockMode::Lockstep {
            entry.lockstep_done = true;
        }
        if stepped && let Some(wanted) = lot.images_wanted {
            entry.images_wanted = wanted;
        }
        let before = sim.state;
        // A track paused meanwhile stays paused: only an awake track falls asleep, never by a
        // lot that failed (it is paused below); in lockstep, not until a step of its next turn,
        // which it plays whole.
        let sleep = match core::mem::take(&mut lot.sleep) {
            SleepRequest::Awake => SleepRequest::Awake,
            _ if failed || sim.state != TrackState::Awake => SleepRequest::Awake,
            // An order of control is applied below; a track that plays the steps of a
            // `frame.step` never sleeps
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md`
            // A17.151).
            _ if control_order.is_some() || entry.hold.is_some() || entry.group.held => {
                SleepRequest::Awake
            }
            // A track whose steps another track counts (`TrackHook::may_sleep`).
            _ if entry.hook.as_deref().is_some_and(|hook| !hook.may_sleep()) => SleepRequest::Awake,
            // A track asked a complete publication plays until it gives it (`004-point-de-service-et-publication.md` A38.2
            // (h)).
            _ if entry.resume.is_some() => {
                entry.sleeps_held = entry.sleeps_held.saturating_add(1);
                SleepRequest::Awake
            }
            SleepRequest::Until(until) if !sleeps_until(&sim.clock, until) => {
                entry.sleeps_held = entry.sleeps_held.saturating_add(1);
                SleepRequest::Awake
            }
            asked => asked,
        };
        match sleep {
            SleepRequest::Awake => {}
            SleepRequest::Indefinitely => {
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: None,
                };
            }
            SleepRequest::Until(until) => {
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: Some(until),
                };
            }
        }
        if failed {
            self.status.stage_failed[LotKind::Step.rank()] += 1;
            entry.failed[LotKind::Step.rank()] += 1;
            sim.pause(self.last_now);
            entry.paused_by = InvocationId::NONE;
        }
        // A track of a group with an order or a fault, or one a hold of its group counts, or one
        // paused at its fault, is judged by the hold of its group (`hold`), once its lot is home:
        // an ordinary return of a track of a group tests four fields.
        let grouped = sim.group().is_some();
        let group = entry.group.held || entry.group.stop.is_some() || entry.group.faulted;
        let group_back = group || (grouped && (control_order.is_some() || failed));
        let group_order = if grouped { control_order.take() } else { None };
        // The order of control the lot carried, and the steps of a `frame.step`: a test of two
        // empty fields on an ordinary return.
        if control_order.is_some() || entry.hold.is_some() {
            control_alone(
                (sim, entry),
                &mut lot.control,
                (control_order, failed, fault.map(Fault::Lot)),
                (track, now),
                (&mut self.finishes_due, &mut self.alone_holds),
            );
        }
        self.rest.moved(before, sim.state);
        count_change(&mut self.returns_over_half, false, lot.returns.over_half());
        entry.carrier = Some(back.input);
        if let Some(hook) = entry.hook.as_deref_mut() {
            hook.lot_back(track, sim.clock.next_tick());
        }
        // Every track that waited on this one is asked again.
        release_waiting_on(&mut self.entries, &mut self.waiting, track);
        if group_back {
            if stepped {
                self.hold_advanced(track);
            }
            self.group_lot_back(track, group_order, (failed, fault.map(Fault::Lot)), now);
        }
        if is_main {
            if markers && stepped {
                let image = self.next_shown();
                self.mark(PacingMarker::SimEnd, image);
            }
            if stages == 0 {
                // Without a stage, the profiler's frame is a step of the main track (§3.13).
                t3dd_profiling::mark_frame();
            }
        }
        if run_ended {
            self.stop_by_itself("frame.run.stop_after_ticks");
        }
    }

    /// A lot of service came back: its graphs are installed, its reload of the clock taken, the
    /// tracks it made added at their place, what the facade lent goes back, and the main
    /// track's state comes home with its route and its deadline.
    fn service_back(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        track: TrackId,
        mut back: Returned,
    ) {
        let failed = matches!(back.outcome, RunOutcome::Failed { .. });
        let fault = fault_code(&back.outcome);
        let (now, period) = (self.last_now, self.target_period);
        let Some(lot) = back.input.as_any_mut().downcast_mut::<TrackLot>() else {
            return;
        };
        // The waits after a failure, as the copies of its world say them: read only then.
        let fail_retry = failed.then(|| fail_retry_of(&lot.world));
        let progress = lot.service.progress;
        free_lanes_apart(scheduler, lot.service.gone.take());
        let mut bundle = lot.service.bundle.take();
        let step_graph = lot.service.next_step_graph.take();
        let graph = lot.service.next_service_graph.take();
        let mut main = lot.service.main.take();
        // `frame.history.step_times`, as the copies of the main track say it: whether a cycle
        // reads the clock a second time, at its end
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A17.163).
        if main.is_some()
            && let Some(history) = &lot.history
        {
            self.cycle_times = history.step_times();
        }
        if let Some(load) = main.as_deref_mut() {
            // The worlds lent to the lot go home first, before anything is launched or read.
            self.follow_lends(load, now);
            // Before the reload of the lot is taken: a wait it ended or changed leaves nothing
            // said reloaded with a value no longer waiting.
            self.follow_told_waits(&mut load.clock_waits);
            #[cfg(feature = "paired-tracks")]
            self.date_settings_of_pairs(&mut load.route, false);
            self.follow_history_waits(&mut load.history_waits);
            self.take_image_rings(&mut load.image_rings);
            self.follow_limit_wait(&mut load.limit_wait, services);
            if let Some(settings) = load.settings.as_deref() {
                self.follow_window_waits(settings);
            }
            self.take_port(&mut load.port_order, scheduler, services);
        }
        let reload = lot.service.clock_reload.take();
        let history_reserve = lot.service.history_reserve.take();
        let new_ring = lot.service.new_ring.take();
        let authority = lot.service.authority_waiting.take();
        // The costs the tracks born in this lot took.
        let born_costs = lot.service.costs.take();
        // Empty but after a lot that made tracks: no allocation for a lot that made none.
        let born = core::mem::take(&mut lot.service.born);
        // What a lot that checked a group was lent, and what node S0 found.
        let group_lent = take_group_lent(lot);
        let verdict = lot.service.group_verdict.take();
        // The order of control a call left in this lot: read only from a lot that played calls.
        #[cfg(feature = "rollback")]
        let turn = lot
            .service
            .plays_calls
            .then(|| lot.control.take_turn())
            .flatten();
        let mut control_order = if core::mem::take(&mut lot.service.plays_calls) {
            lot.control.take_order()
        } else {
            None
        };
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            entry_in(&mut self.entries, track),
        ) else {
            return;
        };
        count_change(
            &mut self.out_over_half,
            entry.flight.is_some() && entry.left_over_half,
            false,
        );
        entry.flight = None;
        self.touched.track(track);
        // The ends it left with, given back by one of its nodes.
        if entry.finish_due && !lot.control.has_finish() && entry.group.finishes.is_empty() {
            entry.finish_due = false;
            self.finishes_due -= 1;
        }
        // Its rings of the history reserved anew by node S6, for the reserve in force or for its
        // rate. A lot that did not reach node S6 (it failed) is not sent again for a reserve
        // owed, never in a loop: the track keeps the rings it had, said in the journal.
        // Node S6 changes `held` only when it reserves: a lot that failed brings back what the
        // track held.
        if let Some(reserve) = &history_reserve {
            entry.history_steps = reserve.held;
            if reserve.owed
                && reserve.generation == self.history_generation
                && entry.history_seen != reserve.generation
            {
                entry.history_seen = reserve.generation;
                self.history_owed.0 = self.history_owed.0.saturating_sub(1);
                if !reserve.done {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the rings of the history of the track {} keep their size: its lot of service ended before node S6",
                        track.to_raw()
                    );
                }
            }
        }
        // The free slots a lot that trimmed carried are free again, before a reload of the ring
        // waits for its slots at home; its nodes of the stores absent again and the request of
        // the world let down, whether the lot ended or failed (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `015-plan-de-tests-et-de-mesures.md` precision 31 point 31
        // (c)), before a new graph of service is installed.
        entry.end_trim(lot, Some(now));
        // The base a lot reached is the base of the next, of steps or of service (§3.6).
        entry.version_base = back.report.version_base_end;
        // A stage added while the lot was out: its steps per image now, as a track at home took
        // them; a reload it carried with other steps per image is dropped, never applied over
        // them, its clock already marked to be read again.
        let stale = entry.master_moved.take().is_some_and(|moved| {
            let clock = lot.boundary.clock_settings();
            follow_master((sim, entry, &mut self.rest), clock, moved, now).1
        });
        // The graph of steps the lot bound; else the one kept from a refusal, installed again.
        entry.keep_superseded(lot);
        let kept = entry.step_kept.take().map(|(graph, _)| graph);
        let retried = step_graph.is_none() && kept.is_some();
        // The code of a refusal that paused the track, its slot of steps empty.
        let mut unplaced = None;
        // Whether a graph of steps was installed.
        let mut installed = false;
        if let Some(step) = step_graph.or(kept) {
            let nodes = step.node_count();
            let refused = Self::install_step(
                scheduler,
                track,
                (sim, entry),
                step,
                retried,
                (&mut self.status, &mut self.rest, now),
                &mut lot.world,
            );
            match refused {
                // Carried by this lot, or kept for a mode of authority and installed again: the
                // facade learns the graph in force either way. Its publication, born « never »,
                // goes on from the last version published, without a complete publication,
                // unless a resume already waits
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
                // A21.4 (c)).
                None => {
                    installed = true;
                    // The one that plays its steps again was made of the systems before: the world
                    // holds the new one, bound when it is asked.
                    #[cfg(feature = "rollback")]
                    burst::let_replay_go(scheduler, &entry.slots.replay, &mut lot.world);
                    if entry.resume.is_none() && !lot.resume_waits() {
                        entry.resume = entry.through;
                    }
                    // Its room of the systems `frame.idle.verify` names, off the steps.
                    lot.reserve_writers(nodes);
                    services.step_graph_installed(track);
                }
                Some(refused) => {
                    unplaced = entry.step_refusal();
                    if let Some(bundle) = bundle.as_mut() {
                        bundle.step_graph_refused = Some(refused);
                    }
                }
            }
        }
        // Graphs that came back with their mode of authority: the world, still bound to the
        // graph before until the scheduler frees its body, refused the mode at node S6. The
        // mode stays waiting and the track keeps its place.
        let mode_waits = bundle
            .as_ref()
            .and_then(|bundle| bundle.graphs.as_deref())
            .is_some_and(|graphs| graphs.authority.is_some());
        if mode_waits && !entry.mode_wait_said {
            entry.mode_wait_said = true;
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the world of the track {} is still bound to its graph of steps before: the mode of authority of its new graphs is set at its next lot of service",
                track.to_raw()
            );
        }
        if entry.step_retired || mode_waits {
            // Its next lot of service tries again, at the latest one step or one image later:
            // the track plays no step meanwhile, and the conductor never spins on it. That lot
            // plays the calls that wait for the track too, whatever its slot of steps waits for.
            lot.wait_retry = true;
            let step = some_duration(sim.clock.step().duration_ns);
            entry.retry_at = Some(retry_at(now, step, period));
        }
        if let Some(graph) = graph {
            if !graph.main && self.main_track == Some(track) {
                // The main track keeps a main graph: the one before stays.
                self.status.holds.service_graphs_refused += 1;
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "a graph of service that is not the main one was refused for the main track {}: the graph before stays",
                    track.to_raw()
                );
            } else {
                let ServiceGraph {
                    graph: bound,
                    main,
                    trim,
                } = graph;
                if scheduler.install_graph(entry.slots.service, bound).is_err() {
                    // Between two lots of the track no run of its graph of service is in flight;
                    // a refusal (a thread's inbox too small) keeps the graph before, and is
                    // counted.
                    self.status.holds.service_graphs_refused += 1;
                } else {
                    entry.main_service = main;
                    entry.trim_nodes = trim;
                }
            }
        }
        let reload_back = reload.is_some();
        if let Some(reload) = reload
            && !stale
        {
            let rate = sim.clock.rate();
            Self::take_reload(
                track,
                (sim, entry),
                (reload, new_ring, self.ring_order),
                (&mut self.status, &mut self.reloaded, &mut self.rest, now),
            );
            // A new rate may give the period of an image (`retarget`), computed again at the
            // next cycle.
            if sim.clock.rate() != rate {
                self.period_stale = true;
            }
        }
        // The steps its ring of the history holds against those its span covers at the rate it
        // runs now: another number, its next lot of service reserves it anew, for this track
        // alone (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md`
        // A69.17). Only when a reserve or a reload came back.
        if history_reserve.is_some() || reload_back {
            let span_ms = self.history_target.unwrap_or(self.history_spans).0;
            entry.history_resteps = entry
                .history_steps
                .is_some_and(|held| held != steps_for(span_ms, sim.clock.rate()));
        }
        count_change(&mut self.returns_over_half, false, lot.returns.over_half());
        if let Some((first, most)) = fail_retry {
            self.status.stage_failed[LotKind::Service.rank()] += 1;
            entry.failed[LotKind::Service.rank()] += 1;
            let before = sim.state;
            // At the instant of this cycle: an asleep track leaves its sleep first.
            sim.pause(self.last_now);
            entry.paused_by = InvocationId::NONE;
            self.rest.moved(before, sim.state);
            // Its next lot of service waits, longer at each failure in a row: never at each
            // cycle, never given up
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md`
            // A69.18).
            let first = first
                .or_else(|| retry_wait(some_duration(sim.clock.step().duration_ns), period))
                .unwrap_or(most);
            // The wait before this failure: none at the first of a row.
            let before = (entry.service_failures != 0)
                .then(|| fail_wait_after(first, most, entry.service_failures));
            entry.service_failures = entry.service_failures.saturating_add(1);
            let failures = entry.service_failures;
            let wait = fail_wait_after(first, most, failures);
            entry.fail_wait = Some(now.saturating_add(wait));
            if before.is_none_or(|before| wait > before) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the lot of service of the track {} failed ({} in a row): its next lot of service waits {} µs",
                    track.to_raw(),
                    failures,
                    wait.0 / t3dd_base::NS_PER_US
                );
            }
        } else if entry.service_failures != 0 {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the track {} is served again after {} failed lots of service",
                track.to_raw(),
                entry.service_failures
            );
            entry.service_failures = 0;
            entry.fail_wait = None;
        }
        // Paused, by the fault of the lot or by its graph of steps refused, it plays no more of the
        // steps of a `frame.step`: they end there, the call answered, as at a lot of steps failed.
        let stopped = failed || unplaced.is_some();
        let fault = if failed {
            fault.map(Fault::Lot)
        } else {
            unplaced.map(Fault::Graph)
        };
        let group_order = if sim.group().is_some() {
            control_order.take()
        } else {
            None
        };
        // A resume that waits for the graph (`TrackEntry::resume_waits`), taken back from the cell.
        let waited = core::mem::take(&mut entry.resume_waits);
        if waited && control_order.is_none() {
            control_order = lot.control.take_order();
        }
        // The graphs came back with their mode, neither installed nor refused, or this lot brought
        // none: a resume judged on them waits for them, its order back in the cell, which refuses
        // any other control. Judged on the lot that installs a graph, is refused one, or fails.
        if (mode_waits || (waited && !installed))
            && !stopped
            && control_order.is_some_and(|order| order.ask == ControlAsk::Resume)
            && let Some(order) = control_order.take()
        {
            lot.control.place(order);
            entry.resume_waits = true;
        }
        if control_order.is_some() || (stopped && entry.hold.is_some()) {
            let before = sim.state;
            control_alone(
                (sim, entry),
                &mut lot.control,
                (control_order, stopped, fault),
                (track, now),
                (&mut self.finishes_due, &mut self.alone_holds),
            );
            self.rest.moved(before, sim.state);
        }
        // A module switched on, or a graph installed: its systems run a first time at the next
        // step, as on a track that never slept, and nothing else is there to wake it. At a variable
        // step, that step waits for an image, which a master that draws on demand makes only if
        // asked. Paused, the track plays that step once resumed.
        if !matches!(sim.state, TrackState::Paused { .. }) && StepSystems::came_in(&lot.world) {
            self.rest.wake(sim, now);
            if wakes_with_images(&sim.clock) {
                entry.images_wanted = ImagesWanted::Each;
            }
        }
        entry.carrier = Some(back.input);
        #[cfg(feature = "rollback")]
        if let Some(turn) = turn {
            self.follow_turn(scheduler, track, turn);
        }
        #[cfg(feature = "rollback")]
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return;
        };
        if authority != entry.authority_told {
            entry.authority_told = authority;
            if let Some(mode) = authority {
                services.authority_waits(track, mode);
            }
        }
        for born in born {
            self.add_born(scheduler, born, bundle.as_mut(), born_costs);
        }
        if let Some(mut bundle) = bundle {
            // A place reserved for a track that was not born is free again.
            for birth in &mut bundle.births {
                let Some(place) = birth.place else {
                    // A birth handed to a lot whose node S2 makes no track.
                    if birth.refused.is_none() {
                        birth.refused = Some(crate::service::birth_not_prepared());
                        self.status.events.births_refused += 1;
                    }
                    continue;
                };
                if self.tracks.get(place).is_none() {
                    self.tracks.release(place);
                    if birth.refused.is_none() {
                        birth.refused = Some(crate::service::birth_not_prepared());
                    }
                    self.status.events.births_refused += 1;
                }
            }
            services.give_back(bundle);
        }
        if let Some(mut load) = main {
            // A new measure of the costs of the propagation the facade took off the frame,
            // asked at each return of the main lot: a lot that brings one did something.
            let costs = services.propagation_costs();
            // A lot that failed did not run to its end: what it did not do says nothing of
            // why it was launched.
            if !failed {
                self.note_progress(progress.saturating_add(u32::from(costs.is_some())));
            }
            self.service_due = load.due.0;
            // The lists S1 emptied are spare again; one it left full waits for the next lot.
            let mut kept = 0;
            while kept < load.returned.len() {
                if load
                    .returned
                    .get(kept)
                    .is_some_and(SettingsReturns::is_empty)
                {
                    let spare = load.returned.swap_remove(kept);
                    self.spare_back(spare);
                } else {
                    kept += 1;
                }
            }
            // Tracks or stages added while it was in flight: the lists reserved then, in
            // exchange for its own.
            load.exchange_room(&mut self.spare_owner_lists);
            // What node S2 took out is free for a track added; what it left, or a track removed
            // since, is not. Within the room reserved: each place once, in one list or the other.
            self.vacated.clear();
            self.vacated.extend_from_slice(&self.removed);
            self.vacated.extend_from_slice(&load.removed);
            home_main_load(
                &mut self.main_load,
                &mut self.kept_service_hook,
                &mut self.kept_settings,
                load,
            );
            // The lot that put new settings of the wait in force: taken now, at the boundary
            // it reached; the wait made again only for another method or margin.
            if let Some(change) = services.wait_change()
                && !self.take_wait_change(scheduler, &change)
            {
                services.wait_refused();
            }
            // The measure completed at the next cycle, then taken by each world at its next lot
            // of service.
            if let Some(costs) = costs {
                self.set_propagation_costs(costs);
            }
        }
        self.say_history_reloaded();
        reloaded_due(&self.reloaded, &mut self.service_due, self.last_now);
        let stopped = match group_lent {
            Some(lent) => {
                self.group_check_back(track, lent, verdict, (stopped, fault), now);
                false
            }
            None => stopped,
        };
        if stopped || group_order.is_some() {
            self.group_service_back(track, group_order, (stopped, fault), now);
        }
    }

    /// The waits of the settings of the rings of the history a lot of service of the main
    /// track told (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8): a value that changes what the rings are to be reserved for starts a
    /// new reserve, which every track and every stage takes at its next lot of service, then said
    /// reloaded. A reload already said and not pushed is taken back: the registry would put in
    /// force a value no ring holds. Nothing when nothing was told.
    fn follow_history_waits(&mut self, told: &mut HistoryWaits) {
        if *told == HistoryWaits::default() {
            return;
        }
        self.history_waits.follow(core::mem::take(told));
        let target = self.history_waits.over(self.history_spans);
        if target == self.history_target.unwrap_or(self.history_spans) {
            return;
        }
        self.unsay_common_reloaded(FRAME_HISTORY);
        self.reserve_history_anew(target);
        self.say_history_reloaded();
    }

    /// Says the window of the delays reloaded (`frame.interpolation.delay_window_ticks`) while a
    /// value of it waits in `settings`, the common one or that of a stage: the copies
    /// of each stage then take its own value, and the stage reserves its ring anew off its image
    /// (`apply_consumer_news`), the ring before measuring until then. Read as a lot of service of
    /// the main track comes back: two values a stage, nothing said when none waits.
    fn follow_window_waits(&mut self, settings: &SettingsService) {
        let registry = settings.registry();
        let name = FrameInterpolationSettings::DELAY_WINDOW_TICKS_NAME;
        let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
            return;
        };
        let waits = |at: Address| registry.effective(key, at) != registry.running(key, at);
        let stages = self.stages.iter().flatten();
        if waits(Address::Common) || stages.map(|stage| Address::Output(stage.name)).any(waits) {
            self.unsay_common_reloaded(DELAY_WINDOW);
            self.say_common_reloaded(DELAY_WINDOW);
        }
    }

    /// `target`, a resource common to every track, said reloaded, for node S1 of the main track
    /// to push. No allocation: the list said reloaded has room for it (`reloads_for`).
    fn say_common_reloaded(&mut self, target: ReloadTarget) {
        self.reloaded.push(SettingsEntry::Reloaded(Reloaded {
            target,
            module: None,
            track: None,
        }));
    }

    /// The reload of `target`, a resource common to every track, said and not pushed yet, taken
    /// back: the registry would put in force a value it was not said for.
    fn unsay_common_reloaded(&mut self, target: ReloadTarget) {
        self.reloaded.retain(
            |said| !matches!(said, SettingsEntry::Reloaded(reloaded) if reloaded.target == target),
        );
    }

    /// Opens a new reserve of the rings of the history, for `target` (the span and the ceiling):
    /// every track and every stage takes it at its next lot of service. For a new span only: a
    /// new rate reserves anew the ring of its track alone (`history_resteps`). Off the steady
    /// state.
    fn reserve_history_anew(&mut self, target: (u32, u32)) {
        self.history_generation = self.history_generation.wrapping_add(1);
        self.history_target = Some(target);
        self.history_owed = (
            t3dd_base::saturated_u32(self.entries.iter().flatten().count()),
            t3dd_base::saturated_u32(self.stages.iter().flatten().count()),
        );
    }

    /// The rings of images node S6 of the main track reserved, handed to the stages whose ring
    /// is not of the reserve in force; the rings they give back, and those no stage took, go
    /// back to the lot, which drops them: no ring dropped on this thread. Rings asked of a lot
    /// that ended before node S6 leave the stages their rings, counted done. A test of an
    /// `Option` and of a list when none was asked.
    fn take_image_rings(&mut self, rings: &mut ImageRings) {
        let generation = self.history_generation;
        // Rings asked and not reserved: the lot ended before node S6 (it failed). The stages
        // keep the rings they have, counted done, never asked again in a loop, said in the
        // journal, as a track is. A test of an `Option` when none was asked.
        if rings.wanted.take().is_some() && rings.generation == generation {
            let mut kept = 0_u32;
            for stage in self.stages.iter_mut().flatten() {
                if stage.history_seen != generation {
                    stage.history_seen = generation;
                    self.history_owed.1 = self.history_owed.1.saturating_sub(1);
                    kept += 1;
                }
            }
            if kept != 0 {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the rings of the history of {} output stages keep their size: the lot of service of the main track ended before node S6",
                    kept
                );
            }
        }
        if rings.fresh.is_empty() {
            return;
        }
        if rings.generation == generation {
            for stage in self.stages.iter_mut().flatten() {
                if stage.history_seen == generation {
                    continue;
                }
                let Some(ring) = rings.fresh.pop() else {
                    break;
                };
                let given_back = match stage.history.as_mut() {
                    Some(history) => history.take_anew(ring),
                    None => ring,
                };
                rings.retired.push(given_back);
                stage.history_seen = generation;
                self.history_owed.1 = self.history_owed.1.saturating_sub(1);
            }
        }
        // Room for every ring reserved, kept by node S6.
        rings.retired.append(&mut rings.fresh);
    }

    /// Once every track and every stage has its rings of the reserve in force, the values it
    /// was made for run (`history_spans`) and the rings are said reloaded, for node S1 of the
    /// main track to push. A test of an `Option` when no reload is under way.
    fn say_history_reloaded(&mut self) {
        let Some(target) = self.history_target else {
            return;
        };
        if self.history_owed != (0, 0) {
            return;
        }
        self.history_target = None;
        self.history_spans = target;
        self.history_waits = HistoryWaits::default();
        self.say_common_reloaded(FRAME_HISTORY);
    }

    /// The settings of the wait of `change` taken: the slice of the play
    /// (`frame.wait.play_slice_us`) and the timer slack (`frame.wait.timer_slack_ns`) at once; the wait made again (`change_wait`) only when its
    /// method, or its margin under `park_then_spin`, is not the one in force. Refused, nothing
    /// changes, the slice included. Only after a change: off the steady state. Whether it was
    /// taken.
    fn take_wait_change(&mut self, scheduler: &Scheduler, change: &WaitChange) -> bool {
        if let Err(refused) = change.check_play() {
            say_wait_kept(&refused);
            return false;
        }
        let (method, margin) = (change.wait.method, change.wait.spin_margin_us);
        let remade = match self.wait_asked {
            Some((asked, asked_margin)) => {
                method != asked || (method == WaitMethod::ParkThenSpin && margin != asked_margin)
            }
            None => method != self.waiter.lateness().method() || method == WaitMethod::ParkThenSpin,
        };
        if remade {
            if !self.change_wait(scheduler, change) {
                return false;
            }
            self.wait_asked = Some((method, margin));
        }
        self.settings.wait_play_slice_us = change.wait.play_slice_us;
        self.settings.wait_timer_slack_ns = change.wait.timer_slack_ns;
        self.pose_timer_slack();
        true
    }

    /// The wait of `change` in place of the one in force, made over its handle: the handles
    /// already given out wake the new one, and a wake not yet taken ends its first wait. The
    /// window of lateness passes to the new wait, so that the board goes on reading it, with the
    /// new method. Refused (a method the system does not carry, a helper refused a thread), the
    /// wait in force stays and the refusal is said in the journal. Only after a change: off the
    /// steady state. Whether the new wait is in force.
    fn change_wait(&mut self, scheduler: &Scheduler, change: &WaitChange) -> bool {
        let made =
            change
                .wait
                .make_waiter_over(&change.helpers, scheduler, self.waiter.wake_handle());
        let mut waiter = match made {
            Ok(waiter) => waiter,
            Err(refused) => {
                say_wait_kept(&refused);
                return false;
            }
        };
        if let (Some(kept), Some(fresh)) = (self.waiter.window_mut(), waiter.window_mut()) {
            core::mem::swap(kept, fresh);
        }
        // The old wait dropped here: helpers asked to stop, never joined.
        self.waiter = waiter;
        if let Some(board) = self.status_board.as_deref_mut() {
            board.read_lateness(self.waiter.lateness());
        }
        true
    }

    /// A lot of service of the main track came back having done `progress`: none, it is counted
    /// idle, and the first of a series is said in the journal with the reasons it ran for;
    /// something, the series ends. One comparison for a lot that did something; no allocation.
    fn note_progress(&mut self, progress: u32) {
        if progress != 0 {
            self.idle_series = false;
            return;
        }
        self.status.events.service_lots_idle += 1;
        if self.idle_series {
            return;
        }
        self.idle_series = true;
        let ServiceReasons {
            demand,
            due,
            reloaded,
            asked,
            retry,
            costs_stale,
            after_peak,
            history_stale,
            refused,
            returns_half,
            tracks,
            lends,
        } = self.main_reasons;
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "a lot of service of the main track did nothing: launched for the demand of bits {}, the deadline of {}, rings or clocks reloaded {}, asked by a lot {}, a retry due {}, costs to give {}, the memory of a peak to give back {}, rings of the history to reserve {}, entries refused {}, returns over half {}, tracks born or removed {}, worlds to lend {}; the next ones that do nothing are counted in service_lots_idle",
            demand.bits(),
            due.unwrap_or("none"),
            reloaded,
            asked,
            retry,
            costs_stale,
            after_peak,
            history_stale,
            refused,
            returns_half,
            tracks,
            lends
        );
    }

    /// Installs the graph of steps node S6 bound for `track` in its slot, emptied or not for a
    /// mode of authority: the track never loses its place. No run of the graph is in flight
    /// between two lots of the track. A refusal is counted as a refusal of a graph of steps and
    /// given back: the slot holding a graph, the graph before stays; the slot emptied, the graph
    /// is kept for the next lot of service and the track paused, said in the journal once
    /// (`retried`: the graph is the one kept). The systems switched off in `world` are so in the
    /// new graph, before its first run.
    fn install_step(
        scheduler: &Scheduler,
        track: TrackId,
        (sim, entry): (&mut SimTrack, &mut TrackEntry),
        graph: BoundGraph,
        retried: bool,
        (status, rest, now): (&mut ConductorStatus, &mut Rest, Nanos),
        world: &mut World,
    ) -> Option<FrameError> {
        let refused = match scheduler.install_graph(entry.slots.step, graph) {
            Ok(()) => {
                step_systems_installed(scheduler, world, crate::step::STEP_GRAPH, entry.slots.step);
                entry.step_retired = false;
                entry.mode_wait_said = false;
                return None;
            }
            Err(refused) => refused,
        };
        status.events.step_graphs_refused += 1;
        let code = t3dd_base::HasErrorCode::code(&refused.error);
        if entry.step_retired {
            entry.step_kept = Some((refused.graph, code));
            let before = sim.state;
            sim.pause(now);
            entry.paused_by = InvocationId::NONE;
            rest.moved(before, sim.state);
            if !retried {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the graph of steps of the new mode of authority of the track {} was refused ({}): the track is paused, and the graph installed again at its next lot of service",
                    track.to_raw(),
                    code.as_str()
                );
            }
        } else {
            StepSystems::refused(world);
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the graph of steps a lot of service bound for the track {} was refused ({}): the graph before stays",
                track.to_raw(),
                code.as_str()
            );
        }
        Some(errors::graph(&refused.error))
    }

    /// The reload of the clock of `track`, back from its lot of service: when node S6 took
    /// it, the clock takes its bounds and its steps per image, and the ring node S6 reserved
    /// takes the place of the ring before once its slots are home, with the new
    /// `max_pending_ticks`; the values that waited for it are then said reloaded, into
    /// `reloaded`. Refused, it stays waiting for the next lot of service, counted. The ring is
    /// given the slots of the ring that runs and the order of the stages `order` first: a stage
    /// added since it was asked loses nothing.
    fn take_reload(
        track: TrackId,
        (sim, entry): (&mut SimTrack, &mut TrackEntry),
        (reload, ring, order): (ClockReload, Option<FrameRing>, RingOrder),
        (status, reloaded, rest, now): (
            &mut ConductorStatus,
            &mut Vec<SettingsEntry>,
            &mut Rest,
            Nanos,
        ),
    ) {
        // The rings an earlier reload retired, all their slots home: dropped before this one
        // retires others, so the list never holds more than its room.
        entry.old_rings.clear();
        if !reload.done {
            status.events.clock_reloads_refused += 1;
            return;
        }
        entry.clock_reload = None;
        status.events.clock_reloads += 1;
        let limits = reload.limits;
        let running = sim.clock.limits().max_pending_ticks;
        let wanted = limits.max_pending_ticks;
        let replaced = match ring {
            // A ring for the steps pending wanted: it waits to take the place of the ring.
            Some(mut ring) => {
                // Reserved with the slots and the order asked: grown and ordered as the ring
                // that runs when a stage was added since. A move otherwise.
                ring.grow_to(entry.ring.slots());
                if ring.order() != order {
                    ring.reorder(order, &[]);
                }
                entry.pending_raise.replace((limits, ring))
            }
            // The steps pending the ring runs: a ring that waited is no longer wanted.
            None if wanted == running => entry.pending_raise.take(),
            // Those of the ring that waits already.
            None => None,
        };
        if let Some((_, replaced)) = replaced {
            entry.old_rings.push(replaced);
        }
        match entry.pending_raise.as_mut() {
            // The steps of a lot and the steps pending stay those of the ring before until it is
            // replaced: the ones wanted wait with the ring reserved. The lag kept is in
            // force at once, with the rate it was worked out for: the ring that runs still bounds
            // the steps pending.
            Some((waiting, _)) => {
                *waiting = CatchupLimits {
                    max_pending_ticks: waiting.max_pending_ticks,
                    ..limits
                };
                let running = sim.clock.limits();
                sim.clock.reload_limits(CatchupLimits {
                    max_backlog_ticks: limits.max_backlog_ticks,
                    ..running
                });
            }
            None => sim.clock.reload_limits(limits),
        }
        if reload.rate != sim.clock.rate() {
            // The rate changes: the first step not played is the first at the new rate, from a
            // new anchor; an asleep track leaves its sleep first.
            rest.wake(sim, now);
            sim.clock.reload_rate(reload.rate, now);
        }
        if reload.substeps != sim.clock.lockstep_substeps() {
            // The steps per image change: an asleep track leaves its sleep first, on the steps
            // per image it slept with.
            rest.wake(sim, now);
        }
        sim.clock.set_lockstep_substeps(reload.substeps);
        take_raised_ring(sim, entry);
        say_reloaded(track, entry, reloaded);
    }

    /// The waits of the settings of the clocks a lot of service of the main track told, track
    /// by track: each track keeps the values that wait in place of those it kept, forgets those
    /// whose wait ended, and, when that changed what it keeps, follows them at its next cycle
    /// at home (`follow_clock_waits`). The end of a wait already said reloaded changes nothing:
    /// the copies of its world, which may not hold the value yet, are not read for it. A new
    /// value told for a target said reloaded and not yet pushed takes back what was said: the
    /// registry would put that value in force, which the clock did not reload; the clock,
    /// read again, reloads it and says it again. A value told again unchanged keeps what was
    /// said, beside a wait of the same target that ended: the clock runs it. The list is
    /// emptied, its room kept.
    fn follow_told_waits(&mut self, told: &mut Vec<(TrackId, ClockWaits)>) {
        for (waiting, waits) in told.drain(..) {
            let Some(entry) = entry_in(&mut self.entries, waiting) else {
                continue;
            };
            let kept = entry.clock_waits;
            entry.clock_waits.follow(&waits);
            if entry.clock_waits == kept {
                continue;
            }
            mark_clock_fresh(entry, &mut self.clock_fresh);
            for target in CLOCK_RELOADS {
                if kept.told_anew(&waits, target) {
                    self.reloaded.retain(|said| !is_said(said, waiting, target));
                }
            }
        }
    }

    /// The values of the settings of a clock that wait for its reload, back with the last lot of
    /// service of the main track, for each track at home: a reload of its clock asked for its
    /// next lot of service, or, when they change nothing the clock runs, said reloaded at once.
    /// A track in flight is looked at again at the next cycle. A track whose clock mode changed
    /// takes it first (`take_clock_mode`); one that enters lockstep takes its steps per image
    /// under the phase master, and its ring, as when a stage is added, and its other values at
    /// the next cycle. Off the steady state.
    fn follow_clock_waits(&mut self, now: Nanos) {
        let how = (self.master_rate(), self.ring_order);
        let mode = self.settings.clock_mode;
        let source_lost = self.source.as_ref().map(|feed| feed.state().standing.lost);
        let in_force = (self.lockstep_in_force, self.mode_before_lockstep);
        let mut fresh = 0_u32;
        let (mut switched, mut entered) = (false, false);
        let mut place = 0;
        while let Some(track) = next_track(&mut place, self.entries.len()) {
            #[cfg(feature = "paired-tracks")]
            if self.rate_waits_for_pause(track) {
                fresh += 1;
                continue;
            }
            let (Some(sim), Some(entry)) = (
                self.tracks.get_mut(track),
                entry_in(&mut self.entries, track),
            ) else {
                continue;
            };
            if !entry.clock_fresh {
                continue;
            }
            let Some(clock) =
                track_lot(&mut entry.carrier).map(|lot| lot.boundary.clock_settings())
            else {
                fresh += 1;
                continue;
            };
            // Its speed, its bounds, its mode and its sleep may change.
            self.touched.track(track);
            if core::mem::take(&mut entry.mode_moved)
                && take_clock_mode(
                    (sim, entry, &mut self.rest),
                    mode,
                    (source_lost, in_force),
                    now,
                )
            {
                switched = true;
                if sim.clock.mode() == ClockMode::Lockstep {
                    // Its steps per image and its ring first, with the others in lockstep; its
                    // clock read again at the next cycle, over them.
                    entered = true;
                    fresh += 1;
                    continue;
                }
            }
            entry.clock_fresh = false;
            let waits = entry.clock_waits;
            if follow_clock((sim, entry, &mut self.rest), waits.over(clock), how, now) {
                if let Some(lot) = track_lot(&mut entry.carrier) {
                    lot.wants_service = true;
                }
            } else {
                say_reloaded(track, entry, &mut self.reloaded);
            }
        }
        self.clock_fresh = fresh;
        if switched {
            // The tracks in lockstep counted again, as after a loan of the table: a track in
            // lockstep with no stage ever kept fails the cycle, at its end. The tracks awake are
            // kept counted: a track is woken before its mode changes.
            self.lockstep_recount = true;
        }
        if entered && self.held_stages == 0 && !self.lockstep_wait_said {
            // Lockstep in force, its stage gone before the tracks took it: they wait, said once.
            self.lockstep_wait_said = true;
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "tracks entered lockstep with no output stage: they wait, as paused, for the next one ({})",
                super::codes::LOCKSTEP_NEEDS_OUTPUT.as_str()
            );
        }
        if entered && let Err(error) = self.follow_master_in_lockstep() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the steps per image of the tracks passed to lockstep could not follow the phase master ({}): their ring stays as it was",
                error.code.as_str()
            );
        }
        reloaded_due(&self.reloaded, &mut self.service_due, self.last_now);
    }

    /// A track node S2 made, added at its place, paused, with its graphs installed; a refusal
    /// is written in its birth in `bundle`, given back to the facade. Off the steady state.
    fn add_born(
        &mut self,
        scheduler: &Scheduler,
        born: BornTrack,
        bundle: Option<&mut ServiceBundle>,
        costs: Option<PropagationCosts>,
    ) {
        let BornTrack {
            place,
            mut spec,
            world,
            graphs,
            boundary,
            #[cfg(feature = "paired-tracks")]
            pair,
        } = born;
        spec.paused = true;
        match self.insert_track(scheduler, Some(place), spec, world, graphs, boundary) {
            Ok(_) => {
                self.status.events.births += 1;
                // Born but not paired: its birth says why and keeps its place, for the facade to
                // remove it.
                #[cfg(feature = "paired-tracks")]
                if let Some(pair) = pair
                    && let Err(error) = self.pair_born(place, pair, self.last_now)
                    && let Some(birth) = birth_at(bundle, place)
                {
                    birth.refused = Some(error);
                }
                // Born with the last measure: no lot of service only to give it again.
                if self.costs_measure != 0 && costs == self.costs {
                    let measure = self.costs_measure;
                    if let Some(entry) = entry_in(&mut self.entries, place) {
                        entry.costs_seen = measure;
                        self.costs_owed = self.costs_owed.saturating_sub(1);
                    }
                }
            }
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "a track born at node S2 could not be added ({}): its place is free again",
                    error.code.as_str()
                );
                // A place filled then refused is free again; one still reserved is released.
                self.tracks.release(place);
                self.status.events.births_refused += 1;
                if let Some(birth) = birth_at(bundle, place) {
                    birth.refused = Some(error);
                    birth.place = None;
                }
            }
        }
    }

    /// An image came back: its slots go on, its load is published, its stage is told.
    fn image_back(&mut self, output: OutputId, mut back: Returned, now: Nanos) {
        let failed = matches!(back.outcome, RunOutcome::Failed { .. });
        let slots_target = self.slots_target;
        let in_ring = self.ring_rank(output);
        if held_at(&self.stages, usize::from(output.0)).is_none() {
            return;
        }
        let Some(input) = back.input.as_any_mut().downcast_mut::<ImageInput>() else {
            return;
        };
        self.touched.stage(usize::from(output.0));
        let took = !input.taken.is_empty();
        // On through the rings in their order now: a stage added since it left reads them too.
        for slot in input.taken.drain(..) {
            if let Some(entry) = entry_in(&mut self.entries, slot.track()) {
                entry.ring.read_by(slot, in_ring, &self.news_only);
                entry.read_back = true;
            }
        }
        // The slots of nothing held behind them pass on, one walk per ring the image read,
        // only while a stage draws on news. What joined what a late view waits for is counted.
        let news = self.any_news_only;
        for entry in self.entries.iter_mut().flatten() {
            if !core::mem::take(&mut entry.read_back) {
                continue;
            }
            if news {
                entry.ring.pass_unchanged(&self.news_only);
            }
            count_folded(
                entry,
                &self.ring_stages,
                &mut self.stages,
                &mut self.touched,
            );
        }
        let Some(stage) = held_at_mut(&mut self.stages, usize::from(output.0)) else {
            return;
        };
        if input.taken.capacity() < slots_target
            && stage.spare_taken.capacity() > input.taken.capacity()
        {
            // A stage was added while it was out: the list reserved then, no allocation here;
            // the one it had waits in `spare_taken`, dropped at the next track or stage added,
            // off the frame.
            core::mem::swap(&mut input.taken, &mut stage.spare_taken);
            if !input.consumers.is_empty() {
                // What its consumers are handed follows the slots it may take: off the image,
                // once per track or stage added.
                input
                    .feed
                    .reserve(input.taken.capacity(), steps_room(&self.tracks));
                for consumer in &mut input.consumers {
                    consumer.reserve_tracks(input.taken.capacity());
                }
            }
        }
        let image = input.image;
        if let Some(group) = stage
            .group
            .and_then(|group| self.groups.get_mut(usize::from(group)))
        {
            // Its group free: the stage after it is asked first.
            group.out = false;
        }
        if stage.leaving {
            // Its lease dropped while its image was out: it leaves now that the image is home.
            self.stage_news = true;
        }
        // A consumer panicked in its call: the packages it was handed are thrown and counted here,
        // on the conductor's thread, even when the stage is removed next. The journal says the
        // first panic of a series of the consumer, the others are counted.
        input.feed.throw_left();
        let thrown = input.feed.take_thrown();
        let panicked = input.feed.take_panicked();
        let consumer_fault = panicked.is_some();
        // The steps it took never come back, and a consumer the image left before its call cannot
        // know it missed them.
        let steps_lost = took && (failed || consumer_fault) && input.left_unfed();
        let fed = !input.left_unfed();
        if !input.consumers.is_empty() {
            if steps_lost {
                // What a lot already gone says of what moved is not given to them, as at an
                // inscription.
                for (id, _) in self.tracks.iter() {
                    if entry_in(&mut self.entries, id).is_none_or(|entry| entry.through.is_none()) {
                        continue;
                    }
                    for consumer in &mut input.consumers {
                        consumer.await_complete_again(id);
                    }
                }
            }
            for consumer in &mut input.consumers {
                consumer.tell_asked_again(fed);
            }
        }
        if let Some(panicked) = panicked {
            let desk = self.board.consumers();
            desk.count_thrown(thrown);
            desk.count_panic();
            if let Some(entry) = input
                .consumers
                .iter_mut()
                .find(|entry| entry.place == panicked)
                && !core::mem::replace(&mut entry.panic_said, true)
            {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the consumer {} of the stage {} panicked in its call: {} packages it was handed are thrown; its next panics are counted only (frame.consumer.list)",
                    panicked,
                    output.0,
                    thrown
                );
            }
        }
        if !input.consumers.is_empty() {
            // What its consumers were given, for the commands; a reserve short or a channel
            // presented late that overflowed, said once and grown between two cycles.
            let place = u64::from(output.0);
            let desk = self.board.consumers();
            for entry in &mut input.consumers {
                desk.write_counts(entry);
                if core::mem::take(&mut entry.short_image) {
                    self.board.emit(
                        crate::commands::CONSUMER_RESERVE_SHORT.name,
                        [place, u64::from(entry.place), input.image.0, 0, 0, 0],
                    );
                }
                self.consumer_news |= entry.short_now() || entry.reshape_now();
            }
            // The window of its delays moved: its ring is reserved anew between two cycles.
            self.consumer_news |= input.window_moved();
            let over = input.late.over();
            if over > 0 {
                self.board.emit(
                    crate::commands::LATE_OVERFLOW.name,
                    [place, input.image.0, u64::from(over), 0, 0, 0],
                );
                // Grown between two cycles, below the highest bound of the reserve only: at it,
                // the records refused are counted and said, and nothing more is asked.
                self.consumer_news |= input.late.can_grow();
            }
        }
        // Requests of consumers, or leases dropped, waited for this image.
        self.consumer_news |= stage.consumers_leaving
            || stage.tracks_gone
            || self
                .consumer_hall
                .waiting
                .iter()
                .any(|(_, request)| request.stage == output);
        count_change(
            &mut self.out_over_half,
            stage.launched.is_some() && stage.left_over_half,
            false,
        );
        let launched = stage.launched.take().unwrap_or(now);
        let load = FrameLoad {
            cpu_ns: now.saturating_since(launched).0,
            gpu_ns: input.gpu_ns,
            period_ns: stage
                .last_start
                .map_or(0, |last| input.request.at.saturating_since(last).0),
        };
        stage.last_start = Some(input.request.at);
        stage.load.publish(load);
        let shown = input.shown();
        if let Some(shown) = shown {
            stage.case_changes = shown.case_changes;
            stage.case = Some(case_rank(shown.case));
        }
        let report = ImageReport {
            image: input.image.0,
            launched,
            returned: now,
            gpu_ns: input.gpu_ns,
            settings_applied: input.applied(),
            failed,
            consumer_fault,
        };
        let rate = stage.stage.rate();
        stage.stage.image_done(&report, &input.copies);
        // Its record in the history of the images of the stage: what it took, noted as it
        // left, what its head node said of its instant, and its load, the part the processor
        // worked said by the stage. Eleven words.
        if let Some(history) = stage.history.as_mut() {
            history.push(ImageRecord {
                delay_ns: shown.map(|shown| shown.delay_ns),
                fraction: shown.map(|shown| shown.fraction),
                case: shown.map(|shown| case_rank(shown.case)),
                cpu_ns: load.cpu_ns,
                cpu_work_ns: stage.stage.processor_work().map(|work| work.0),
                gpu_ns: load.gpu_ns,
                period_ns: load.period_ns,
                ..stage.noted
            });
        }
        // Another cadence taken from its settings: the period is computed again.
        self.period_stale |= stage.stage.rate() != rate;
        stage.shown_delay = stage.stage.shown_delay();
        let redraw = stage.stage.redraw();
        let redraw_changed = redraw != stage.redraw;
        stage.redraw = redraw;
        if redraw_changed && redraw != OutputRedraw::OnDemand {
            stage.wake_from_rest(&mut self.resting, self.last_now);
        }
        if failed {
            self.status.stage_failed[LotKind::Image.rank()] += 1;
            stage.failed += 1;
        }
        let master = self.master.map(|(master, _)| master);
        // The master is seldom home when the lot of service leaves: its
        // list of returns is gathered now, for the next lot of service.
        if master == Some(output)
            && !input.returns.is_empty()
            && self.gathered_returns.len() < self.gathered_returns.capacity()
            && let Some(mut spare) = self.spare_returns.pop()
        {
            core::mem::swap(&mut input.returns, &mut spare);
            self.gathered_returns.push(spare);
        }
        count_change(
            &mut self.returns_over_half,
            false,
            input.returns.over_half(),
        );
        stage.carrier = Some(back.input);
        if master == Some(output) {
            // The profiler's frame is an image of the phase master (§3.13).
            t3dd_profiling::mark_frame();
            if self.lockstep == LockstepPhase::Image {
                self.lockstep = LockstepPhase::Steps;
                for entry in self.entries.iter_mut().flatten() {
                    entry.lockstep_done = false;
                }
            }
            if self.settings.pacing_markers {
                self.mark(PacingMarker::RenderPrepEnd, image);
            }
        }
        if self.blocked != 0 {
            for entry in self.entries.iter_mut().flatten() {
                entry.blocked = Blocked::No;
            }
            self.blocked = 0;
        }
        if redraw_changed {
            // Another rule of drawing from its settings: the rings told, no allocation.
            self.tell_news_only();
        }
        if steps_lost {
            // On the path of an image lost only: a complete publication, as at an inscription.
            self.resume_for_a_consumer(ConsumerTracks::All);
        }
    }

    /// Sets a pacing marker for `image`.
    fn mark(&mut self, marker: PacingMarker, image: FrameIndex) {
        let Some(markers) = self.markers.as_deref() else {
            return;
        };
        markers.mark(marker, image);
        self.status.markers += 1;
    }

    /// The image the phase master shows next: what the simulation of now is shown in.
    fn next_shown(&self) -> FrameIndex {
        FrameIndex(self.master_next_image().unwrap_or(0))
    }

    /// Reads the beats of the external source and gives them to the tracks it drives; a
    /// lost source sends them back to real time, visibly, and its return takes them again.
    fn follow_source(&mut self, now: Nanos) {
        let Some(feed) = self.source.as_mut() else {
            return;
        };
        let mut beat = None;
        while let Some((tick, change)) = feed.next_beat() {
            if change == SourceChange::Restored {
                for (id, track) in self.tracks.iter_mut() {
                    let Some(entry) = entry_in(&mut self.entries, id) else {
                        continue;
                    };
                    if core::mem::take(&mut entry.fell_back) {
                        // Woken first, in the mode it slept in.
                        self.rest.wake(track, now);
                        track.clock.set_mode(ClockMode::External, now);
                        self.touched.track(id);
                    }
                }
            }
            for (id, track) in self.tracks.iter_mut() {
                if track.clock.mode() == ClockMode::External {
                    track.clock.external_beat(tick.image);
                    self.touched.track(id);
                }
            }
            beat = Some(tick);
        }
        if let Some(tick) = beat {
            // What the beats reached is computed once, after the last.
            for (_, track) in self.tracks.iter_mut() {
                track.clock.settle_beats();
            }
            // Beats that came while an image was in flight make one image, at the last.
            self.beat_image = Some(ImageRequest {
                at: tick.at,
                display_at: tick.display_at,
                redraw: false,
            });
        }
        if feed.check_loss(now) == SourceChange::Lost {
            for (id, track) in self.tracks.iter_mut() {
                if track.clock.mode() != ClockMode::External {
                    continue;
                }
                self.rest.wake(track, now);
                track.clock.set_mode(ClockMode::Realtime, now);
                self.touched.track(id);
                if let Some(entry) = entry_in(&mut self.entries, id) {
                    entry.fell_back = true;
                }
            }
        }
    }

    /// Moves the buffers of the route into the mailboxes of their targets at home; a target in
    /// flight takes its buffer when it comes back. A sleeping track that receives one wakes.
    fn deliver_route(&mut self, now: Nanos) {
        // A pair whose buffers still wait for a place: dated anew, past the steps played since.
        #[cfg(feature = "paired-tracks")]
        if !self.pairs.is_empty()
            && let Some(load) = self.main_load.as_deref_mut()
            && !load.route.is_empty()
        {
            let mut route = core::mem::take(&mut load.route);
            self.date_settings_of_pairs(&mut route, true);
            if let Some(load) = self.main_load.as_deref_mut() {
                load.route = route;
            }
        }
        let Some(load) = self.main_load.as_deref_mut() else {
            return;
        };
        if load.route.is_empty() {
            return;
        }
        let tracks = &mut self.tracks;
        let entries = &mut self.entries;
        let stages = &mut self.stages;
        let status = &mut self.status;
        let rest = &mut self.rest;
        let touched = &mut self.touched;
        #[cfg(feature = "paired-tracks")]
        let pairs = &self.pairs;
        load.route.deliver(|entry: RouteEntry| match entry.target {
            PublishTarget::Track(track) => {
                let Some(lot) =
                    entry_in(entries, track).and_then(|entry| track_lot(&mut entry.carrier))
                else {
                    return Some(entry);
                };
                match lot.mailbox.push(entry.delta, entry.at) {
                    Ok(()) => {
                        #[cfg(feature = "paired-tracks")]
                        if let Some(sim) = tracks.get(track)
                            && entry.at < sim.clock.next_tick()
                        {
                            crate::pairing::settings_came_late(pairs, track, entry.at);
                        }
                        if let Some(sim) = tracks.get_mut(track)
                            && matches!(sim.state, TrackState::Asleep { .. })
                        {
                            // A value changed may change what its systems do: it wakes, past
                            // the steps it slept through.
                            rest.wake(sim, now);
                            touched.track(track);
                            status.holds.woken_by_settings += 1;
                        }
                        None
                    }
                    Err((delta, at)) => Some(RouteEntry {
                        target: entry.target,
                        delta,
                        at,
                    }),
                }
            }
            PublishTarget::Output(name) => {
                let Some(input) = stages
                    .iter_mut()
                    .flatten()
                    .find(|stage| stage.name == name)
                    .and_then(|stage| image_input(&mut stage.carrier))
                else {
                    return Some(entry);
                };
                match input.mailbox.push(entry.delta, entry.at) {
                    Ok(()) => None,
                    Err((delta, at)) => Some(RouteEntry {
                        target: entry.target,
                        delta,
                        at,
                    }),
                }
            }
            PublishTarget::User(_) => Some(entry),
        });
    }

    /// Whether a buffer of the route waits for a target that lives: the back-pressure of the
    /// main service lot. A buffer for a profile, or for a target gone, goes back to the
    /// service with the next lot and holds nothing back.
    fn route_waits(&self) -> bool {
        let Some(load) = self.main_load.as_deref() else {
            return false;
        };
        load.route.targets().any(|target| match target {
            PublishTarget::Track(track) => self.tracks.get(track).is_some(),
            PublishTarget::Output(name) => {
                self.stages.iter().flatten().any(|stage| stage.name == name)
            }
            PublishTarget::User(_) => false,
        })
    }

    /// Whether a buffer of the route waits for a place in the mailbox of a target at home, full:
    /// read once the route was delivered, which leaves there no other buffer of a target at home.
    fn mailbox_full_at_home(&self) -> bool {
        let Some(load) = self.main_load.as_deref() else {
            return false;
        };
        load.route.targets().any(|target| match target {
            PublishTarget::Track(track) => self
                .entry(track)
                .is_some_and(|entry| entry.carrier.is_some()),
            PublishTarget::Output(name) => self
                .stages
                .iter()
                .flatten()
                .any(|stage| stage.name == name && stage.carrier.is_some()),
            PublishTarget::User(_) => false,
        })
    }

    /// For each track at home, its lot of service if one waits, or its lot of steps if steps
    /// are due.
    fn launch_tracks(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        // Whether the main service lot is held back, as the cycle finds it before any lot of this
        // loop leaves (`main_held_back`): the lots out over half full read now, since lots of
        // the loop add to them; the rest read once, and only when the main track asks for its
        // service.
        let out_before = self.out_over_half != 0;
        let mut held_back = None;
        self.service_held = false;
        self.main_steps_held = false;
        if let Some(main) = self.main_track
            && self.lot_home(main).is_some_and(|lot| lot.asks_service())
            && self.main_held_back(out_before, &mut held_back)
        {
            // The main track plays no step until its service leaves:
            // a track that waits on its steps is asked again, or both would wait forever.
            self.main_steps_held = true;
            release_waiting_on(&mut self.entries, &mut self.waiting, main);
        }
        // The calls that wait for worlds, every track they need home: the lot of the main track
        // leaves with them (`lend`).
        let lends = self.lend_due();
        let held_play = self.held_play(now);
        // Read once for the loop: no port is replaced, and no image leaves, while it runs.
        let port_room = self.port.capacity();
        let master_image = self.master_next_image();
        let mut place = 0;
        while let Some(track) = next_track(&mut place, self.entries.len()) {
            if self.port_flight >= port_room {
                continue;
            }
            let is_main = self.main_track == Some(track);
            // The global work of node S2 asks for the lot of service of the main track: the
            // mark of the global work read once at each cycle the main track is home, never for
            // another track, and only while its service carries node S2's own (the settings
            // service and the state of the global commands placed): without them no pass
            // serves the work, and each cycle would launch a lot for nothing.
            let reads_global = is_main
                && self
                    .main_load
                    .as_deref()
                    .is_some_and(|load| load.global.is_some() && load.settings.is_some());
            // At home: no lot in flight, its input here; what the loop and its lot of steps read
            // of its entry and of its input, read in one search and one look at the input.
            // A track whose removal was accepted launches nothing more.
            let Some((
                costs_seen,
                (history_seen, resteps),
                (retry_at, fail_wait),
                home,
                global,
                (checks, after_peak),
            )) = entry_in(&mut self.entries, track)
                .filter(|entry| {
                    entry.flight.is_none()
                        && entry.carrier.is_some()
                        && !entry.removing
                        && (held_play || entry.held_for_lending.is_none())
                })
                .map(|entry| {
                    let mut lot = track_lot(&mut entry.carrier);
                    let slots = entry.ring.slots();
                    let after_peak = lot.as_deref_mut().is_some_and(|lot| {
                        let watched = (&lot.world, slots);
                        entry.peak.asks(&mut lot.reserves, watched, now)
                    });
                    let global = reads_global
                        && lot
                            .as_deref()
                            .is_some_and(|lot| lot.boundary.global_wake_taken());
                    let home = HomeRead {
                        served_last: entry.served_last,
                        lot: lot.map(|lot| LotRead {
                            wants_service: lot.wants_service,
                            wait_retry: lot.wait_retry,
                            mail: !lot.mailbox.is_empty(),
                        }),
                    };
                    (
                        entry.costs_seen,
                        (entry.history_seen, entry.history_resteps),
                        (entry.retry_at, entry.fail_wait),
                        home,
                        global,
                        (entry.group.checks, after_peak),
                    )
                })
            else {
                continue;
            };
            // The steps it plays again leave before any other lot of it: one test otherwise.
            #[cfg(feature = "rollback")]
            if self.launch_burst(track, now, report) {
                continue;
            }
            let mut demand = services.pending(track);
            if global {
                demand = demand.with(ServiceDemand::COMMANDS);
            }
            // The check of its group, once every other track of the group is home (`hold`).
            if checks && self.group_check_ready(track) {
                demand = demand.with(ServiceDemand::GROUP_CHECK);
            }
            // A measure of the costs of the propagation its world has not taken yet asks for
            // its lot of service too: one comparison, while a track has not taken it.
            let costs_stale = self.costs_owed != 0 && costs_seen != self.costs_measure;
            // Rings of its history not of the reserve in force, or not of the steps of its rate,
            // or, for the main track, rings of images of the stages: one comparison, while a
            // reload of the rings is under way, and a flag.
            let history_stale = (self.history_owed.0 != 0
                && history_seen != self.history_generation)
                || resteps
                || (is_main && self.history_owed.1 != 0);
            // A port of end ordered for a new `frame.tracks.limit`, which node S6 of the main
            // track reserves, or a port replaced and unregistered, which it drops: a flag and a
            // count.
            let port_stale = is_main && (self.limit_reload.owed() || self.retired_released != 0);
            // A lot of service asked again for a mode of authority, or for a graph of steps kept
            // after a refused installation, goes once its retry is due, as a lot refused does:
            // never in a loop. Asked for any other reason, or by the facade, it goes all the same.
            // The retry is looked at only for a lot asked again that way.
            let (asks, retries) = home
                .lot
                .map_or((false, false), |lot| (lot.wants_service, lot.wait_retry));
            let retry = retries && !retry_at.is_some_and(|retry| retry.holds(now));
            let wants = costs_stale || history_stale || port_stale || asks || retry || after_peak;
            // After a lot of service that failed, none leaves before its wait, whatever asks
            // for it, but the values of tracks removed, which the registry must let go: nothing
            // is held back nor counted for a lot that does not leave.
            let backed_off = fail_wait.is_some_and(|at| at > now);
            let mut reasons = ServiceReasons::default();
            let wanted = if is_main {
                let due = self.service_due.is_some_and(|due| due <= now);
                // Entries the full queue of the settings service refused at the last lot wait
                // for the next one: nothing else would bring it while the track sleeps.
                let refused = self
                    .main_load
                    .as_deref()
                    .is_some_and(|load| !load.entries.is_empty());
                // Tracks removed whose values the registry still holds: node S2 takes them out.
                let removed = !self.removed.is_empty();
                // Those a lot that failed left there: taken out after its wait, as nothing else
                // may ask for a lot while their places are held.
                let left = self
                    .main_load
                    .as_deref()
                    .is_some_and(|load| !load.removed.is_empty());
                let asked_for = !demand.is_empty() || wants || due || refused || left || lends;
                let other = (!backed_off && asked_for) || removed;
                // Looked at only when no other reason launches the lot, and said in the journal
                // only when it is the one reason.
                let returns_half = !other && !backed_off && self.returns_over_half_at_home();
                let asked = other || returns_half;
                let held = asked && self.main_held_back(out_before, &mut held_back);
                if held {
                    self.status.holds.settings_held_back += 1;
                    self.service_held = true;
                }
                if asked && !held {
                    reasons = ServiceReasons {
                        asked: asks,
                        retry,
                        costs_stale,
                        after_peak,
                        history_stale,
                        refused,
                        returns_half,
                        tracks: removed || left || demand.contains(ServiceDemand::TRACKS),
                        lends,
                        ..self.main_reasons_of(demand, due, now)
                    };
                }
                asked && !held
            } else {
                !backed_off && (!demand.is_empty() || wants)
            };
            // A point of service is between two lots of steps (§3.8): after a lot of service,
            // the steps due go first, and what remains is served after them. The steps wait
            // at most the budget of one lot of service, whatever asks for the next. A loan goes
            // before them: the tracks it holds play nothing meanwhile. Between two loans in a row,
            // every track has its turn
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
            // A40.2 (e)).
            if wanted && home.served_last && !(is_main && lends) {
                match self.launch_steps(scheduler, track, now, master_image, home, report) {
                    // Left, or refused for a full queue (a lot of service would be too): the
                    // track is done for this cycle.
                    StepsLaunch::Left | StepsLaunch::QueueFull => continue,
                    // Refused for its graph, or nothing to play: the service leaves.
                    StepsLaunch::Refused | StepsLaunch::Nothing => {}
                }
            }
            if wanted {
                self.launch_service(scheduler, services, track, demand, reasons, report);
            } else {
                self.launch_steps(scheduler, track, now, master_image, home, report);
            }
        }
        self.end_turn();
    }

    /// Whether the main service lot is held back: a track or stage in flight left with its list
    /// of returns over half full (`out_before`, read before the lots of the cycle leave), or a
    /// buffer of the route waits for a place (nothing in the loop of `launch_tracks` changes it
    /// before the main track's turn). `read` keeps what was read, so that the route is looked at
    /// once at most per cycle.
    #[inline]
    fn main_held_back(&self, out_before: bool, read: &mut Option<bool>) -> bool {
        *read.get_or_insert_with(|| out_before || self.route_waits())
    }

    /// Whether a track or stage at home, or a list gathered from the master, has its list of
    /// returns over half full.
    fn returns_over_half_at_home(&self) -> bool {
        self.returns_over_half != 0 || self.gathered_returns.iter().any(SettingsReturns::over_half)
    }

    /// The tracks and stages at home whose list of returns is over half full, by a pass over
    /// them.
    fn returns_over_half_counted(&mut self) -> usize {
        let tracks = self.entries.iter_mut().flatten().map(|entry| {
            usize::from(track_lot(&mut entry.carrier).is_some_and(|lot| lot.returns.over_half()))
        });
        let stages = self.stages.iter_mut().flatten().map(|stage| {
            usize::from(
                image_input(&mut stage.carrier).is_some_and(|input| input.returns.over_half()),
            )
        });
        tracks.sum::<usize>() + stages.sum::<usize>()
    }

    /// The reasons of the lot of service of the main track that a deadline and the demand
    /// `demand` give at `now`, `due` saying whether the deadline of the service passed: whose
    /// deadline it was, the modules' or the settings service's, and the rings or clocks said
    /// reloaded apart. Reads of an `Option` and of a list, no allocation.
    fn main_reasons_of(&self, demand: ServiceDemand, due: bool, now: Nanos) -> ServiceReasons {
        let reloaded = due && !self.reloaded.is_empty();
        let load = self.main_load.as_deref();
        let modules = load
            .and_then(|load| load.modules_due)
            .is_some_and(|due| due <= now);
        let settings = load
            .and_then(|load| load.due.0)
            .is_some_and(|due| due <= now);
        let due = if !due {
            None
        } else if modules {
            Some("modules")
        } else if settings {
            Some("settings")
        } else {
            None
        };
        ServiceReasons {
            demand,
            due,
            reloaded,
            ..ServiceReasons::default()
        }
    }

    /// Launches the service lot of `track`, for `demand`; `reasons`, why it leaves, kept for the
    /// main track's.
    fn launch_service(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        track: TrackId,
        demand: ServiceDemand,
        reasons: ServiceReasons,
        report: &mut CycleReport,
    ) {
        let is_main = self.main_track == Some(track);
        if !self.at_home(track) {
            return;
        }
        let period = self.target_period;
        let step = self
            .tracks
            .get(track)
            .and_then(|sim| some_duration(sim.clock.step().duration_ns));
        let now = self.last_now;
        // Counted when it leaves: a lot of service for the deadline of the service of the main
        // track, the nearer of the deadline of the settings service and of the due of service of
        // the modules (`MainServiceLoad::modules_due`).
        let for_due = is_main && self.service_due.is_some_and(|due| due <= now);
        let mut bundle = services.take(track, demand);
        let mut main = if is_main {
            self.prepare_main_load(track)
        } else {
            None
        };
        if let Some(load) = main.as_deref_mut() {
            services.settings_entries(track, &mut load.entries);
            // The rings and clocks reloaded with values that waited: node S1 says it, before any
            // other entry, which may change what waits. The values said leave the waits.
            for said in &self.reloaded {
                if let SettingsEntry::Reloaded(Reloaded {
                    target,
                    track: Some(reloaded),
                    ..
                }) = *said
                    && let Some(entry) = entry_in(&mut self.entries, reloaded)
                {
                    entry.clock_waits.clear(target);
                }
            }
            // The two lists change places, each with the room reserved when a track was added:
            // the one that comes back was emptied by node S1.
            core::mem::swap(&mut self.reloaded, &mut load.reloaded);
        }
        // The places of the tracks to be born, reserved now: S2 knows the identity it makes.
        if is_main {
            for birth in bundle
                .births
                .iter_mut()
                .filter(|birth| birth.refused.is_none())
            {
                #[cfg(feature = "paired-tracks")]
                if let Err(error) = self.prepare_pair(birth) {
                    birth.refused = Some(error);
                    self.status.events.births_refused += 1;
                    continue;
                }
                match self.tracks.reserve() {
                    Ok(place) => {
                        birth.place = Some(place);
                        birth.clock = Some(self.settings.track_clock);
                    }
                    Err(error) => {
                        birth.refused = Some(error);
                        self.status.events.births_refused += 1;
                    }
                }
            }
        }
        let accepted = if is_main {
            self.accept_removals(&mut bundle, main.as_deref_mut())
        } else {
            0
        };
        let costs = self.costs;
        let measure = self.costs_measure;
        // A lot that checks the group of the track: what node S0 reads, lent before the entry is
        // taken; given back on every way out.
        let group_lent = if demand.contains(ServiceDemand::GROUP_CHECK) {
            self.lend_group(track)
        } else {
            None
        };
        // The worlds the calls of node S2 wait for, given back as the main state is.
        if let Some(load) = main.as_deref_mut() {
            self.lend_held(load);
        }
        // `at_home` found its entry and its input above; were either gone, what the facade lent
        // goes back to it, and the main state to the conductor: never dropped.
        let Some(entry) = entry_in(&mut self.entries, track) else {
            self.hand_back_lent(services, Some(bundle), main);
            self.lent_back(track, group_lent);
            return;
        };
        // The measure in force, costs or none, not taken yet by the world.
        let costs_due = entry.costs_seen != measure;
        // Graphs compiled for a mode of authority the world waits for: the slot of the graph of
        // steps is emptied first, its place kept, and the graph before let go, so that node S6
        // may set the mode. No lot of steps
        // leaves until the new one is installed in that same slot.
        let emptied = entry.step_retired;
        let retires = !emptied
            && bundle
                .graphs
                .as_ref()
                .is_some_and(|graphs| graphs.authority.is_some() && graphs.step.is_some());
        if retires && scheduler.clear_graph(entry.slots.step).is_ok() {
            entry.step_retired = true;
        }
        let slot = entry.slots.service;
        let Some(mut carrier) = entry.carrier.take() else {
            self.hand_back_lent(services, Some(bundle), main);
            self.lent_back(track, group_lent);
            return;
        };
        // An input that is no lot of a track takes nothing lent: it all goes back.
        let Some(lot) = carrier.as_any_mut().downcast_mut::<TrackLot>() else {
            entry.carrier = Some(carrier);
            self.hand_back_lent(services, Some(bundle), main);
            self.lent_back(track, group_lent);
            return;
        };
        if entry.step_retired && !emptied {
            #[cfg(feature = "rollback")]
            burst::let_replay_go(scheduler, &entry.slots.replay, &mut lot.world);
            StepSystems::emptied(&mut lot.world);
        }
        let over_half = lot.returns.over_half();
        lot.prepare(LotKind::Service, true);
        // The ends it has to give back: while its slot of steps is empty, no lot of no
        // step leaves with them.
        if entry.finish_due {
            entry.group.hand_ends(&mut lot.control);
        }
        // After a lot of service that failed, at the head of this one, which may fail too.
        lot.service.answers_first = entry.service_failures != 0;
        // A graph of steps that comes takes the place of the one the scheduler refused, let go on
        // the worker before node S6 sets the mode: bound to the world, it would hold it.
        let brings_steps = bundle
            .graphs
            .as_ref()
            .is_some_and(|graphs| graphs.step.is_some());
        if brings_steps {
            lot.service.superseded_graph = entry.step_kept.take();
        }
        // Its slot of steps already empty, no lot of steps plays the calls that wait for the track:
        // this one does, the track out of its sleep first, as before a lot of no step. One test of
        // a flag for any other lot.
        lot.service.plays_calls = false;
        if emptied
            && (lot.boundary.calls_waiting(track) || lot.world.sent_commands_pending())
            && let Some(sim) = self.tracks.get_mut(track)
        {
            if matches!(sim.state, TrackState::Asleep { .. }) {
                self.rest.wake(sim, now);
            }
            // Judged on the return: the graph it brings, or its failure as the lot before.
            let served = brings_steps || lot.service.answers_first;
            tell_view(sim, entry, &mut lot.control, served);
            lot.service.plays_calls = true;
        }
        // A removal accepted as the lot leaves is something done (`note_progress`).
        lot.service.progress = accepted;
        lot.wants_service = false;
        lot.wait_retry = false;
        lot.service.costs = (costs_due || !bundle.births.is_empty())
            .then_some(costs)
            .flatten();
        lot.service.costs_due = costs_due;
        lot.service.clock_reload = entry.clock_reload;
        // The rings of its history, not of the reserve in force, or not of the steps its span
        // covers at its rate, the one a reload of its clock in this lot gives it included: node
        // S6 reserves them anew, for this track alone when only its rate asks it. A few tests of
        // its entry, and no search of its track, when nothing does.
        let (span_ms, ceiling) = self.history_target.unwrap_or(self.history_spans);
        let owed = self.history_owed.0 != 0 && entry.history_seen != self.history_generation;
        let rate_asks = entry.history_steps.is_some()
            && (entry.history_resteps || entry.clock_reload.is_some());
        lot.service.history_reserve = (owed || rate_asks)
            .then(|| self.tracks.get(track))
            .flatten()
            .and_then(|sim| {
                let rate = sim.clock.rate();
                let reloaded = entry
                    .clock_reload
                    .map(|reload| reload.rate)
                    .filter(|reloaded| *reloaded != rate);
                let resteps =
                    entry.history_steps.is_some() && (entry.history_resteps || reloaded.is_some());
                (owed || resteps).then(|| HistoryReserve {
                    generation: self.history_generation,
                    owed,
                    steps: steps_for(span_ms, rate),
                    steps_reloaded: reloaded.map(|reloaded| steps_for(span_ms, reloaded)),
                    held: entry.history_steps,
                    done: false,
                })
            });
        // A lot that trims, where memory given back returns to the system, carries the free
        // slots of the track: node S5 gives back their room on the worker
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A21.5); and its nodes of the trim of the stores are present, the request
        // of the world raised. In any other lot, nothing: the nodes of the stores stay absent, the
        // scheduler ends them on the spot. Asked by a peak of publication gone alone, the lot trims
        // what the publication keeps and nothing of the world.
        let whole = demand.contains(ServiceDemand::TRIM);
        if (whole || entry.peak.due()) && lot.world.rules().facts.returns_to_system {
            entry.begin_trim(lot, whole);
        }
        lot.service.bundle = Some(bundle);
        lot.service.main = main;
        // The rings of images of the stages not of the reserve in force: node S6 of the main
        // track reserves them anew.
        if self.history_owed.1 != 0
            && let Some(load) = lot.service.main.as_deref_mut()
        {
            load.image_rings.wanted = Some((
                images_for(span_ms, ceiling),
                usize::try_from(self.history_owed.1).unwrap_or(usize::MAX),
            ));
            load.image_rings.generation = self.history_generation;
        }
        // The port of end ordered for a new `frame.tracks.limit`: node S6 of the main track
        // reserves it; and a port replaced and unregistered, which it drops: something done as
        // the lot leaves, whatever its graph (`note_progress`).
        if let Some(load) = lot.service.main.as_deref_mut() {
            self.limit_reload
                .ask_port(&mut load.port_order, &*self.waiter, self.retired.len());
            if Self::give_released_port(
                &mut self.retired,
                &mut self.retired_released,
                &mut load.port_order,
            ) {
                lot.service.progress = lot.service.progress.saturating_add(1);
            }
        }
        // The lots of the other tracks of its group and the check, lent to node S0 (`hold`).
        if let Some(lent) = group_lent {
            lot.service.group_lots = lent.lots;
            lot.service.group_check = lent.check;
        }
        if let Some(sim) = self.tracks.get(track) {
            lot.plan = LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step());
            // No step of it says what this lot changes in its structure: the lot says it.
            lot.service.tells_structure = sim.state != TrackState::Awake;
        }
        let plan = lot.plan;
        // Left or refused, its counts change.
        self.touched.track(track);
        match self.attached.run_graph_owned(
            slot,
            Band::Frame,
            entry.version_base,
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                entry.flight = Some(Flight {
                    kind: LotKind::Service,
                    plan,
                });
                entry.left_over_half = false;
                count_change(&mut self.returns_over_half, over_half, false);
                entry.retry_at = None;
                entry.lots[LotKind::Service.rank()] += 1;
                entry.served_last = true;
                if costs_due {
                    entry.costs_seen = measure;
                    self.costs_owed = self.costs_owed.saturating_sub(1);
                }
                if for_due {
                    self.status.service_due_lots += 1;
                }
                if is_main {
                    self.main_reasons = reasons;
                }
                self.in_flight += 1;
                self.port_flight += 1;
                report.launched += 1;
            }
            Err(refused) => {
                entry.refused[LotKind::Service.rank()] += 1;
                self.status.run_refused[LotKind::Service.rank()] += 1;
                let mut input = refused.input;
                let mut lent = (None, None);
                let mut group_lent = None;
                if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() {
                    // Retried at the next cycle: the lot still waits.
                    lot.wants_service = true;
                    entry.end_trim(lot, None);
                    entry.keep_superseded(lot);
                    lent = (lot.service.bundle.take(), lot.service.main.take());
                    group_lent = take_group_lent(lot);
                }
                entry.carrier = Some(input);
                entry.retry_at = Some(retry_at(now, step, period));
                self.hand_back_lent(services, lent.0, lent.1);
                self.lent_back(track, group_lent);
            }
        }
    }

    /// A lot of service that does not leave gives back what it was lent: the places reserved
    /// for its births are free again, the facade takes back its bundle, and the main state
    /// `main` comes home — what was said reloaded goes back to the conductor, which leaves it
    /// with the next launch, first: the two lists take back their places.
    fn hand_back_lent(
        &mut self,
        services: &mut dyn ServiceSource,
        bundle: Option<ServiceBundle>,
        main: Option<Box<MainServiceLoad>>,
    ) {
        if let Some(mut bundle) = bundle {
            for birth in &mut bundle.births {
                if let Some(place) = birth.place.take() {
                    self.tracks.release(place);
                }
            }
            services.give_back(bundle);
        }
        if let Some(mut load) = main {
            // Still held: they leave with the next launch.
            self.lent_home(&mut load, self.last_now);
            core::mem::swap(&mut self.reloaded, &mut load.reloaded);
            home_main_load(
                &mut self.main_load,
                &mut self.kept_service_hook,
                &mut self.kept_settings,
                load,
            );
        }
    }

    /// The main service state, ready for a lot: the lists of returns of the tracks and stages
    /// at home exchanged for spare ones, those gathered from the master, the first step not
    /// planned of each track.
    fn prepare_main_load(&mut self, main: TrackId) -> Option<Box<MainServiceLoad>> {
        let mut load = self.main_load.take()?;
        // One case per place of the table, step 0 for a place without a track; within the
        // room reserved, never grown.
        #[cfg(feature = "paired-tracks")]
        self.pairs_into(&mut load.pairs.0);
        load.first_unplanned.clear();
        let places = load.first_unplanned.capacity();
        load.first_unplanned.resize(places, TickIndex(0));
        let registry = entry_in(&mut self.entries, main)
            .and_then(|entry| track_lot(&mut entry.carrier))
            .and_then(|lot| lot.boundary.registry());
        for (id, sim) in self.tracks.iter() {
            let Some(entry) = entry_in(&mut self.entries, id) else {
                continue;
            };
            let first = match entry.flight {
                Some(flight) if flight.kind == LotKind::Step => flight.plan.end(),
                _ => sim.clock.next_tick(),
            };
            // Another track a replay holds: node S2 may date the version of this lot there
            // (`Registry::version_hold`), a step it did not plan.
            entry.version_hold = registry
                .as_ref()
                .filter(|_| id != main)
                .and_then(|registry| registry.replay_hold(id));
            if let Some(case) = load.first_unplanned.get_mut(usize::from(id.to_raw())) {
                *case = first;
            }
            if id == main {
                // The main track's own list travels in its own lot: S1 reads it there.
                continue;
            }
            if let Some(lot) = track_lot(&mut entry.carrier)
                && !lot.returns.is_empty()
                && let Some(mut spare) = self.spare_returns.pop()
            {
                core::mem::swap(&mut lot.returns, &mut spare);
                count_change(
                    &mut self.returns_over_half,
                    spare.over_half(),
                    lot.returns.over_half(),
                );
                load.returned.push(spare);
            }
        }
        for stage in self.stages.iter_mut().flatten() {
            if let Some(input) = image_input(&mut stage.carrier)
                && !input.returns.is_empty()
                && let Some(mut spare) = self.spare_returns.pop()
            {
                core::mem::swap(&mut input.returns, &mut spare);
                count_change(
                    &mut self.returns_over_half,
                    spare.over_half(),
                    input.returns.over_half(),
                );
                load.returned.push(spare);
            }
        }
        // The lists gathered from the master when its images came back.
        while load.returned.len() < load.returned.capacity()
            && let Some(gathered) = self.gathered_returns.pop()
        {
            load.returned.push(gathered);
        }
        Some(load)
    }

    /// Launches the lot of steps of `track`, if steps are due and it may (`steps_rule`, the one
    /// rule of the fixed and of the variable steps); when the rule says so, a lot of no step
    /// that empties its mailbox, if it is not empty. `master_image`: the number of the next image
    /// of the phase master, if there is a stage; `home`: what `launch_tracks` read of the track
    /// at home in this cycle, nothing having moved it since.
    fn launch_steps(
        &mut self,
        scheduler: &Scheduler,
        track: TrackId,
        now: Nanos,
        master_image: Option<u64>,
        home: HomeRead,
        report: &mut CycleReport,
    ) -> StepsLaunch {
        let is_main = self.main_track == Some(track);
        let mail_only = match steps_rule(self.main_steps_held && is_main, home) {
            StepsRule::Play => false,
            StepsRule::MailOnly => true,
            StepsRule::Hold => return StepsLaunch::Nothing,
        };
        let lockstep_phase = self.lockstep;
        let stages_held = self.held_stages != 0;
        let period = self.target_period;
        let markers = self.settings.pacing_markers;
        let cycle = self.status.tally.cycles;
        // Whether the track it waits for stands still, paused or held by a replay: what it waits for
        // may not come. Read for a track that waits alone.
        let waits_still = entry_in(&mut self.entries, track)
            .and_then(|entry| entry.waits_on)
            .is_some_and(|other| {
                let paused = self
                    .tracks
                    .get(other)
                    .is_some_and(|other| matches!(other.state, TrackState::Paused { .. }));
                paused
                    || entry_in(&mut self.entries, other)
                        .and_then(|other| other.replay_wait)
                        .is_some_and(|wait| wait.held)
            });
        let Some(sim) = self.tracks.get_mut(track) else {
            return StepsLaunch::Nothing;
        };
        let Some(entry) = entry_in(&mut self.entries, track) else {
            return StepsLaunch::Nothing;
        };
        if entry.step_retired {
            return StepsLaunch::Nothing;
        }
        // Ends of calls of control to give back: a lot of no step first, whatever the state of
        // the track; read only while some track has some.
        let finishing = self.finishes_due > 0 && entry.finish_due;
        // Whether its mailbox holds buffers, as `launch_tracks` read it: nothing here moves the
        // buffers of the mailbox. A track without its input never reaches here (`steps_rule`).
        // Full of values dated later, its dated queue takes none: they wait for its next step.
        let mail = home.lot.is_some_and(|lot| lot.mail)
            && (sim.queue.free() > 0
                || sim
                    .queue
                    .next_at()
                    .is_some_and(|at| at <= sim.clock.next_tick()));
        // Its steps wait for the lot of another track, never the calls in its table: that other may
        // be paused by a fault, and the call the one that resumes both. Its mailbox waits with its
        // steps while that other plays; that other still, a mailbox left full would hold back the
        // service of the main track for as long, and the answer the replay that holds it waits for.
        let waits = entry.waits_on.is_some();
        if waits && !finishing && !(mail && waits_still) && !calls_at_home(entry, track) {
            return StepsLaunch::Nothing;
        }
        // A ring reserved when a stage was added in lockstep: a move,
        // no allocation.
        if take_raised_ring(sim, entry) {
            self.touched.track(track);
            say_reloaded(track, entry, &mut self.reloaded);
            reloaded_due(&self.reloaded, &mut self.service_due, now);
        }
        let mut calls = false;
        // In lockstep, a track plays in its turn only, never after the image of the turn left;
        // without a stage it waits, as a paused track, its game time still, until a stage is
        // added (`007-temps-du-film-et-horloges.md`, A42.8).
        let in_turn = lockstep_phase == LockstepPhase::Steps && !entry.lockstep_done && stages_held;
        // What the track would play: steps due, or a lot of no step to apply its settings.
        let mut due = match sim.state {
            // Its mailbox holds buffers: `steps_rule` says `MailOnly` for no other.
            _ if mail_only => false,
            _ if finishing || waits => {
                calls = true;
                false
            }
            TrackState::Paused { .. } if mail => false,
            TrackState::Paused { .. } => {
                // Calls that wait for a track in pause: a lot of no step plays them at once.
                // Read for a track in pause only.
                calls = calls_at_home(entry, track);
                if !calls {
                    return StepsLaunch::Nothing;
                }
                false
            }
            TrackState::Asleep { until, .. } => {
                let wake = until
                    .and_then(|until| due_to_wake(&sim.clock, until, now).map(|at| (until, at)));
                // Kept for the deadline of this cycle, which reads it again.
                entry.wake_seen = wake.map(|(until, at)| (cycle, until, at));
                // Its instant come, or, under a source or at a variable step, its beat or the
                // image of the master; in lockstep, the turns wake it (`skip_turn`).
                let image_left = master_image.is_none_or(|image| image > entry.variable_image);
                let reached = wake.is_some_and(|(_, at)| at <= now)
                    || source_wakes(&sim.clock, until, image_left);
                // Buffers left in its mailbox wake it too: they apply at its next step; so do
                // calls in its table, played at its next boundary, and a system resumed after
                // its last step, which runs again from the next. Read for a track asleep only.
                let steps_wait = wakes_with_images(&sim.clock) && !image_left;
                if !mail && (!reached || steps_wait) {
                    calls = track_lot(&mut entry.carrier).is_some_and(|lot| {
                        lot.boundary.calls_waiting(track)
                            || lot
                                .suspensions
                                .is_some_and(|seen| scheduler.suspensions_moved(seen))
                    });
                }
                if !reached && !mail && !calls {
                    return StepsLaunch::Nothing;
                }
                // Out of its sleep: past the steps it slept through, its real anchor kept,
                // without a burst; in lockstep, in its turn only.
                self.rest.wake(sim, now);
                self.touched.track(track);
                if sim.clock.mode() == ClockMode::Lockstep && !in_turn {
                    return StepsLaunch::Nothing;
                }
                // At a variable step, woken before the master's next image: a lot of no step
                // applies its mailbox or its calls, its next step waits for that image, as an
                // awake track's would, of the same duration. Awake now, it asks the master for
                // that image under any rule of its drawing: the step played there decides its
                // sleep again.
                if steps_wait {
                    entry.images_wanted = ImagesWanted::Each;
                }
                !steps_wait
            }
            TrackState::Awake => {
                let due = match sim.clock.next_due() {
                    Due::At(at) => at <= now,
                    Due::Now => true,
                    Due::NextBeat => false,
                    Due::NextImage => match sim.clock.mode() {
                        ClockMode::Lockstep => in_turn,
                        // A variable step: one step per image of the phase master, once its
                        // image left; without a stage, one per cycle.
                        _ => master_image.is_none_or(|image| image > entry.variable_image),
                    },
                };
                if !due {
                    return StepsLaunch::Nothing;
                }
                true
            }
        };
        // A slot for the steps first: without one, nothing is planned, the hook is not asked,
        // and the clock keeps its step. A lot that will write no step needs none.
        let first = sim.clock.next_tick();
        if due && (entry.blocked == Blocked::Slot || !entry.ring.can_take_for_steps(first)) {
            if entry.blocked != Blocked::Slot {
                block(entry, &mut self.blocked, Blocked::Slot);
                self.status.holds.slot_blocked += 1;
            }
            sim.clock.hold_by_output();
            return StepsLaunch::Nothing;
        }
        let mut graph = entry.slots.step;
        let mut cap = u32::MAX;
        if due && let Some(hook) = entry.hook.as_deref_mut() {
            self.status.hook_calls += 1;
            match hook.next_lot(track) {
                LotChoice::Run {
                    graph: chosen,
                    max_ticks,
                } => {
                    graph = chosen;
                    cap = max_ticks.max(1);
                }
                LotChoice::NotYet { wake_on } => {
                    wait_on(entry, &mut self.waiting, Some(wake_on));
                    calls = calls_at_home(entry, track);
                    if !calls {
                        return StepsLaunch::Nothing;
                    }
                    due = false;
                }
            }
        }
        // The steps of a `frame.step`: the lot stops at its last one.
        if let Some(stepping) = entry.hold {
            cap = cap.min(stepping.left(first));
        }
        // The step a hold of its group stops it at (`hold`).
        if let Some(stop) = entry.group.stop {
            cap = cap.min(t3dd_base::saturated_u32_of(stop.0.saturating_sub(first.0)));
        }
        // The slot to be continued still counts its steps as pending, so that it never holds
        // more than its segment index.
        let pending = entry.ring.pending_ticks();
        // The clock as it was: put back if the scheduler refuses the lot, so that the time a
        // refused lot planned is not lost. From here the track changes: its clock, its lots.
        let clock_before = sim.clock;
        self.touched.track(track);
        // No step allowed, none planned: the real time a variable step takes as it is planned stays
        // for the next one.
        let mut plan = if due && cap > 0 {
            sim.plan_lot(now, pending)
        } else {
            LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step())
        };
        plan.ticks = plan.ticks.min(cap);
        let (mut lot_rejoin, mut lot_waits) = (None, false);
        // A replay holds the track at the step of its next line (`Registry::plan_steps`): the lot
        // plans the steps before it alone, and none once the track reached it, until the replay
        // gives that line or `script.hold_max_ms` passed. One store and one load per lot.
        // The version a replay dated at a step of this track is still on its way.
        let version_comes = entry.version_hold.is_some()
            && self.main_load.as_deref().is_none_or(|load| {
                load.route
                    .targets()
                    .any(|target| target == PublishTarget::Track(track))
            });
        if !version_comes {
            entry.version_hold = None;
        }
        let cut = if plan.ticks > 0 {
            let end = TickIndex(first.0.saturating_add(u64::from(plan.ticks)));
            let version_hold = entry
                .version_hold
                .filter(|hold| *hold >= first && *hold < end);
            track_lot(&mut entry.carrier).and_then(|lot| {
                lot.boundary
                    .replay_cut(track, first, plan.ticks)
                    .into_iter()
                    .chain(version_hold)
                    .min()
                    .map(|hold| (hold, lot.boundary.replay_hold_max_ns()))
            })
        } else {
            None
        };
        let mut held = false;
        // A lot planned past no hold, or cut at another step, ends the wait noted: the next hold
        // the track reaches, even at the same step for another replay, waits its own
        // `script.hold_max_ms`.
        if plan.ticks > 0
            && entry
                .replay_wait
                .is_some_and(|wait| cut.is_none_or(|(hold, _)| hold != wait.at))
        {
            entry.replay_wait = None;
        }
        if let Some((hold, max_ns)) = cut {
            let until = match entry.replay_wait {
                Some(wait) if wait.at == hold => wait.until,
                _ => Nanos(now.0.saturating_add(max_ns)),
            };
            if now < until {
                let allowed = t3dd_base::saturated_u32_of(hold.0.saturating_sub(first.0));
                if let Some(lot) = track_lot(&mut entry.carrier) {
                    lot.boundary
                        .planned_up_to(track, TickIndex(hold.0.max(first.0)));
                }
                if allowed == 0 {
                    if entry.replay_wait.is_none_or(|wait| wait.at != hold) {
                        self.status.holds.replay_waits += 1;
                    }
                    entry.replay_wait = Some(ReplayWait {
                        at: hold,
                        until,
                        held: true,
                    });
                    held = true;
                    // Nothing planned: the clock as it was, its time kept for the lot that
                    // plays the steps once the line is given. The calls in its table still go,
                    // in a lot of no step, as for a track paused: a person never waits for the
                    // line of a replay.
                    calls = calls || calls_at_home(entry, track);
                    sim.clock = clock_before;
                    plan =
                        LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step());
                } else {
                    plan.ticks = allowed;
                }
            }
        }
        if !held && let Some(wait) = entry.replay_wait.as_mut() {
            wait.held = false;
        }
        let slot = if plan.ticks > 0 {
            // Free, continued, or left by joining two slots a view has not read.
            let mut rejoin = None;
            if entry.ring.views_wait() {
                // The hidden views closed and passed first: nothing is kept for them
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
                // A38.2 (i)).
                let stages = SkippingStages {
                    stages: &self.stages,
                    ring_stages: &self.ring_stages,
                    order: self.ring_order,
                    rule: hidden_rule(&self.settings, now),
                };
                close_hidden(entry, stages, &self.news_only);
                rejoin = rejoin_views(entry, &self.ring_stages);
            }
            let wait = entry.ring.views_wait();
            let taken = entry.ring.take_for_steps(first);
            count_folded(
                entry,
                &self.ring_stages,
                &mut self.stages,
                &mut self.touched,
            );
            // `can_take_for_steps` said so above, and closing the hidden views only frees slots. The
            // branch below stays to open the option without a panic: were it reached, the lot
            // would wait, its time kept.
            debug_assert!(taken.is_some(), "a slot found is taken");
            let Some(slot) = taken else {
                sim.clock = clock_before;
                sim.clock.hold_by_output();
                block(entry, &mut self.blocked, Blocked::Slot);
                self.status.holds.slot_blocked += 1;
                return StepsLaunch::Nothing;
            };
            (lot_rejoin, lot_waits) = (rejoin, wait);
            Some(slot.anchored(sim.clock.real_pace()))
        } else {
            if due && pending >= sim.clock.limits().max_pending_ticks {
                if entry.blocked != Blocked::Room {
                    self.status.holds.pending_blocked += 1;
                }
                block(entry, &mut self.blocked, Blocked::Room);
            }
            if !calls && !mail {
                return StepsLaunch::Nothing;
            }
            None
        };
        let notify = sim.clock.mode() != ClockMode::Realtime
            || sim.clock.step_mode() == StepMode::Variable
            || sim.clock.due_at(plan.end()) <= now;
        // Never without its carrier at home (`at_home`): were it so, the slot goes back to
        // the ring and the clock as it was, nothing lost.
        let Some(mut carrier) = entry.carrier.take() else {
            if let Some(slot) = slot {
                entry.ring.publish(slot, &self.news_only);
            }
            sim.clock = clock_before;
            return StepsLaunch::Nothing;
        };
        let Some(lot) = carrier.as_any_mut().downcast_mut::<TrackLot>() else {
            if let Some(slot) = slot {
                entry.ring.publish(slot, &self.news_only);
            }
            entry.carrier = Some(carrier);
            sim.clock = clock_before;
            return StepsLaunch::Nothing;
        };
        lot.prepare(LotKind::Step, notify);
        lot.reserves.follow_ring(&mut entry.ring);
        tell_view(sim, entry, &mut lot.control, false);
        // The ends a hold of its group posted, in their order, for node 1 to give back.
        if finishing {
            entry.group.hand_ends(&mut lot.control);
        }
        lot.plan = plan;
        lot.slot = slot;
        let samples = markers && plan.ticks > 0 && lot.boundary.samples();
        // What a view has not read yet keeps its lanes: those of this lot are made here, off the
        // steps, and the room of their index.
        lot.set_rejoin(lot_rejoin);
        if let Some(slot) = lot.slot.as_mut() {
            lot.reserves.make_missing(slot);
            if lot_waits || slot.ticks() > 0 {
                let steps = usize::try_from(plan.ticks).unwrap_or(usize::MAX);
                slot.reserve_steps(steps);
                lot.reserves.make_ready(slot, steps);
                if lot_rejoin.is_some() {
                    let feed = lot.publication.as_deref();
                    entry
                        .ring
                        .ready_pieces(slot, steps, &mut lot.reserves, feed);
                }
            }
        }
        // The slot each view that may skip joins the steps of this lot to gets the room of that
        // join, and of the joins of the slots that wait behind it: a stage that shows every step
        // may hand it many at once. In an ordinary lot, whose joins fit in their slots, two tests
        // of the ring and no walk (`FrameRing::joins_ahead`).
        if lot.slot.is_some() && (lot_rejoin.is_some() || entry.ring.joins_ahead(plan.end())) {
            entry.ring.ready_joins(plan.end(), &mut lot.reserves);
        }
        if let Some(history) = lot.history.as_mut() {
            let due = sim.clock.real_pace().map(|real| (real, sim.clock.anchor()));
            history.begin_lot(plan.ticks, sim.steps_slept(), due);
        }
        // A resume from a pause goes with the first lot that plays a step, where node 10 ends
        // the steps the sleep would have skipped; a lot refused keeps it for the next.
        if plan.ticks > 0 && sim.take_resumed() {
            lot.resumed = true;
        }
        lot.images_wanted = None;
        lot.turn_steps = if sim.clock.mode() == ClockMode::Lockstep {
            sim.clock.lockstep_substeps()
        } else {
            0
        };
        // A run of publications to open or to go on from a new graph: the lot carries it, which
        // node 1 gives the publication; an ordinary lot reads one empty field
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        // A38.2 (e), S10).
        if let Some(resume) = entry.resume.take() {
            lot.add_resume(resume);
        }
        core::mem::swap(&mut lot.queue, &mut sim.queue);
        let over_half = lot.returns.over_half();
        match self.attached.run_graph_owned(
            graph,
            Band::Frame,
            entry.version_base,
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                entry.flight = Some(Flight {
                    kind: LotKind::Step,
                    plan,
                });
                entry.left_over_half = over_half;
                // Its list leaves home: counted out instead, by what it left with.
                count_change(&mut self.returns_over_half, over_half, false);
                count_change(&mut self.out_over_half, false, over_half);
                block(entry, &mut self.blocked, Blocked::No);
                entry.retry_at = None;
                // A lot of no step does not spend the step of the image.
                if plan.ticks > 0 && sim.clock.step_mode() == StepMode::Variable {
                    entry.variable_image = master_image.unwrap_or(0);
                }
                entry.lots[LotKind::Step.rank()] += 1;
                entry.served_last = false;
                // The ends left with this lot of no step, which node 1 gives back.
                if finishing {
                    entry.finish_due = false;
                    self.finishes_due -= 1;
                }
                self.in_flight += 1;
                self.port_flight += 1;
                report.launched += 1;
                report.steps = report.steps.saturating_add(plan.ticks);
                if plan.ticks == 0 {
                    self.status.holds.settings_only_lots += 1;
                }
                if markers && is_main && plan.ticks > 0 {
                    self.sim_started = true;
                }
                self.inputs_sampled |= samples;
                StepsLaunch::Left
            }
            Err(refused) => {
                // The input comes back: the lot is late, retried at the next cycle, counted.
                let full = matches!(refused.error, GraphError::Task(TaskError::QueueFull));
                entry.refused[LotKind::Step.rank()] += 1;
                self.status.run_refused[LotKind::Step.rank()] += 1;
                let mut input = refused.input;
                if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() {
                    core::mem::swap(&mut lot.queue, &mut sim.queue);
                    if let Some(slot) = lot.slot.take() {
                        entry.ring.publish(slot, &self.news_only);
                    }
                }
                entry.carrier = Some(input);
                sim.clock = clock_before;
                // Tried again within a step or a period at the latest, or sooner when a lot
                // comes back: never a spin on a full queue.
                let step = some_duration(sim.clock.step().duration_ns);
                entry.retry_at = Some(retry_at(now, step, period));
                if full {
                    StepsLaunch::QueueFull
                } else {
                    StepsLaunch::Refused
                }
            }
        }
    }

    /// For each stage at home, its image if one is due with something new to show or asked by
    /// the system; while a track in lockstep plays, the phase master's image once the steps of
    /// the image are all back. `pass` says which stages: those that show every step and the
    /// master, before the lots of the cycle, or every stage still at home, after them.
    fn launch_images(
        &mut self,
        now: Nanos,
        forced: Option<ImageRequest>,
        paced: Paced,
        pass: ImagePass,
        report: &mut CycleReport,
    ) {
        let lockstep = paced.lockstep;
        let master = self.phase_master().map(|(master, _)| master);
        // The switch to the image: in the master's pass, before any lot,
        // once every track in lockstep has done its turn and is home, so that a service asked at
        // every cycle never holds the image back; in the second pass too, where the hold of the
        // main track counts, read from the lots of this cycle, never from the cycle before.
        if lockstep && self.lockstep == LockstepPhase::Steps {
            // The main track held back for its service, its mailbox empty, has done its steps
            // of the image: what holds its service may be the master's own mailbox, which only
            // this image empties.
            let held = self.main_track.filter(|&main| {
                pass == ImagePass::All
                    && self.main_steps_held
                    && self
                        .lot_home(main)
                        .is_some_and(|lot| lot.mailbox.is_empty())
            });
            // Between the two passes, only the lots launched may change, which never makes a
            // track done: the second pass looks again only for the hold of the main track.
            // A track that does not play (paused, asleep) holds no image back.
            let all_done = (pass == ImagePass::Master || held.is_some())
                && self.tracks.iter().all(|(id, track)| {
                    track.clock.mode() != ClockMode::Lockstep
                        || track.state != TrackState::Awake
                        || self.entry(id).is_some_and(|entry| {
                            entry.flight.is_none() && (entry.lockstep_done || held == Some(id))
                        })
                });
            // An image the master launched at its own cadence while no track in lockstep played
            // shows what it took then: a turn played since waits for it to come back. Read once
            // per turn; while a track in lockstep plays, the master is always home here.
            if all_done
                && master
                    .and_then(|master| held_at(&self.stages, usize::from(master.0)))
                    .is_none_or(|stage| stage.launched.is_none())
            {
                self.lockstep = LockstepPhase::Image;
                // The tracks in lockstep asleep now play none of the turn: its image skips it
                // for them when it leaves, whatever wakes them, pauses or resumes them while it
                // waits. Marked here only, one pass per turn: a track paused or not yet added
                // now is never marked; one asleep now keeps its mark, paused then resumed.
                for (id, track) in self.tracks.iter() {
                    if let Some(entry) = entry_in(&mut self.entries, id) {
                        entry.asleep_at_image = track.clock.mode() == ClockMode::Lockstep
                            && matches!(track.state, TrackState::Asleep { .. });
                    }
                }
            }
        }
        // No port is replaced while the pass runs.
        let port_room = self.port.capacity();
        // The first pass asks the stages that read a slot before the master, then the master: a lot
        // that left first would go on in the slot the first of them is to read, at each cycle.
        let places = match pass {
            ImagePass::Master => master
                .and_then(|master| self.ring_stages.iter().position(|&stage| stage == master.0))
                .map_or(0..0, |place| 0..place.saturating_add(1)),
            ImagePass::All => 0..self.stages.len(),
        };
        self.image_pass = self.image_pass.wrapping_add(1);
        let lead = ImageLead {
            now,
            forced,
            paced,
            master,
        };
        for place in places {
            if self.port_flight >= port_room {
                return;
            }
            let rank = match pass {
                ImagePass::Master => self.ring_stages.get(place).copied().map_or(0, usize::from),
                ImagePass::All => place,
            };
            match held_at(&self.stages, rank).and_then(|stage| stage.group) {
                None => {
                    let _ = self.offer_image(rank, lead, report);
                }
                Some(group) => self.offer_group(group, lead, (port_room, pass), report),
            }
        }
    }

    /// Asks the stages of the group of rank `group` for an image in turn, once per pass of the
    /// images (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md`
    /// A39.7): none while an image of the group is out, the image led or not;
    /// otherwise from the stage after the last that left, in the circular order of the group, until
    /// one leaves. A stage due that waits for the group out is counted once per cycle, in the pass
    /// of every stage.
    fn offer_group(
        &mut self,
        group: u16,
        lead: ImageLead,
        (port_room, pass): (usize, ImagePass),
        report: &mut CycleReport,
    ) {
        let image_pass = self.image_pass;
        let Some(entry) = self.groups.get_mut(usize::from(group)) else {
            return;
        };
        if entry.asked == image_pass {
            return;
        }
        entry.asked = image_pass;
        let (out, members, last) = (entry.out, entry.members.len(), entry.last);
        if out {
            if pass == ImagePass::All && self.group_has_due(group, Some(lead.now)) {
                self.status.group_waits += 1;
            }
            return;
        }
        let start = last.map_or(0, |last| last.saturating_add(1));
        for turn in 0..members {
            if self.port_flight >= port_room {
                return;
            }
            let at = (start + turn) % members;
            let Some(place) = self
                .groups
                .get(usize::from(group))
                .and_then(|entry| entry.members.get(at))
                .copied()
            else {
                return;
            };
            if self.offer_image(usize::from(place), lead, report) {
                if let Some(entry) = self.groups.get_mut(usize::from(group)) {
                    entry.out = true;
                    entry.last = Some(at);
                }
                return;
            }
        }
    }

    /// Whether a stage of the group of rank `group` that is home waits for an image: asked by the
    /// system, or due by `by` by its own schedule (`None`: any time). Read without asking it
    /// (`image_due` is not called while the group is out).
    fn group_has_due(&self, group: u16, by: Option<Nanos>) -> bool {
        self.groups.get(usize::from(group)).is_some_and(|entry| {
            entry.members.iter().any(|&place| {
                held_at(&self.stages, usize::from(place)).is_some_and(|stage| {
                    stage.launched.is_none()
                        && !stage.leaving
                        && (stage.system_asked
                            || stage
                                .stage
                                .next_due()
                                .is_some_and(|due| by.is_none_or(|by| due <= by)))
                })
            })
        })
    }

    /// Whether the return of the image of `stage` is awaited by another stage of its group, due by
    /// `deadline`: what wakes the conductor at the return.
    fn group_awaits(&self, stage: &StageEntry, deadline: Option<Nanos>) -> bool {
        stage
            .group
            .is_some_and(|group| self.group_has_due(group, deadline))
    }

    /// The image of the stage at `rank`, if one is due with something new to show or asked by the
    /// system, or led (lockstep, beats, host): launched. Whether it left.
    fn offer_image(&mut self, rank: usize, lead: ImageLead, report: &mut CycleReport) -> bool {
        let ImageLead {
            now,
            forced,
            paced,
            master,
        } = lead;
        let lockstep = paced.lockstep;
        let Ok(raw) = u16::try_from(rank) else {
            return false;
        };
        let output = OutputId(raw);
        let in_ring = self.ring_rank(output);
        let is_master = master == Some(output);
        let Some(stage) = held_at_mut(&mut self.stages, rank) else {
            return false;
        };
        // A stage that leaves is asked no image
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A39.4).
        if stage.launched.is_some() || stage.carrier.is_none() || stage.leaving {
            return false;
        }
        if stage.retry_at.is_some_and(|retry| retry.holds(now)) {
            // Refused a moment ago: tried again then, or when a lot comes back.
            return false;
        }
        let from_beat = is_master && !lockstep && forced.is_none() && paced.beats;
        let request = if lockstep && is_master {
            if self.lockstep != LockstepPhase::Image {
                return false;
            }
            Some(forced.unwrap_or(ImageRequest {
                at: now,
                display_at: None,
                redraw: true,
            }))
        } else if is_master && forced.is_some() {
            forced
        } else if from_beat {
            // In `external`, the master's image leaves at the beat, not at its schedule.
            self.beat_image
        } else {
            stage.stage.image_due(now)
        };
        let Some(mut request) = request else {
            return false;
        };
        // Asked by the system: drawn even without news, and said so to its image.
        request.redraw |= stage.system_asked;
        let input = image_input(&mut stage.carrier).is_some_and(|input| !input.mailbox.is_empty());
        let reason = match stage.redraw {
            // Each due image leaves, at rest too (§9).
            OutputRedraw::Continuous => Some(ImageReason::Continuous),
            // The rule of transition, the one before the drawing on demand: a track awake or
            // a slot waiting is news.
            OutputRedraw::WhileAwake => (request.redraw
                || input
                || self.rest.any_awake()
                || (is_master && paced.wants_image(now))
                || self
                    .entries
                    .iter()
                    .flatten()
                    .any(|entry| entry.ring.has_for(in_ring)))
            .then_some(ImageReason::Awake),
            // On demand
            // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
            // A22.2): each term read only while the ones before it are false.
            OutputRedraw::OnDemand => {
                if request.redraw {
                    Some(
                        if stage
                            .dated
                            .is_some_and(|dated| serves(&request, stage.stage.rate(), dated))
                        {
                            ImageReason::DatedRequest
                        } else {
                            ImageReason::Request
                        },
                    )
                } else if input {
                    Some(ImageReason::Input)
                } else if self
                    .entries
                    .iter()
                    .flatten()
                    .any(|entry| entry.ring.has_changed_for(in_ring))
                {
                    Some(ImageReason::ChangedStep)
                } else if self.entries.iter().flatten().any(|entry| {
                    // Never an image left on a state that is not the last: the stage draws
                    // until an image that left shows the end of the last step that changed
                    // something, one image more than the instant alone would ask
                    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md`
                    // A36.7).
                    entry.changed_until.is_some_and(|until| {
                        stage
                            .last_image
                            .is_none_or(|last| last < until.saturating_add(stage.shown_delay))
                    })
                }) {
                    Some(ImageReason::Interpolating)
                } else if self.board.activity_total(rank) > 0 {
                    Some(ImageReason::Activity)
                } else if is_master && paced.wants_image(now) {
                    // A deadline of a track at a variable step: the master's image plays its
                    // next step, which a master on demand would not draw without news.
                    Some(ImageReason::Awake)
                } else {
                    None
                }
            }
        };
        let Some(reason) = reason else {
            if from_beat {
                // Nothing to show at this beat: it is spent, the next one replaces it.
                self.beat_image = None;
            }
            if stage
                .dated
                .is_some_and(|dated| serves(&request, stage.stage.rate(), dated))
            {
                // A due image that served the time held passed without leaving: the stage
                // did not draw it, and no later image will; the time is let go, so that its
                // next due image leaves the sleep again
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A36.7).
                stage.dated = None;
            }
            if stage.redraw == OutputRedraw::OnDemand && stage.rested_at.is_none() {
                // A due image refused for want of news: the stage rests, told once.
                stage.rested_at = Some(now);
                stage.stage.rest(true);
                self.resting = self.resting.saturating_add(1);
                self.touched.stage(rank);
            }
            return false;
        };
        self.launch_image(output, request, reason, now, report);
        let left = held_at(&self.stages, rank).is_some_and(|stage| stage.launched.is_some());
        if from_beat && left {
            // Spent once it left; refused, the beat waits for the next cycle.
            self.beat_image = None;
        }
        left
    }

    /// Launches an image of `output`, for `reason`: it takes every slot published for it.
    fn launch_image(
        &mut self,
        output: OutputId,
        request: ImageRequest,
        reason: ImageReason,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        let in_ring = self.ring_rank(output);
        let rank = usize::from(output.0);
        let skips = self.ring_order.skips(in_ring);
        let lockstep = self.lockstep == LockstepPhase::Image;
        let blocked = self.any_blocked();
        let period = self.target_period;
        let Some((mut carrier, next_image)) =
            held_at_mut(&mut self.stages, rank).and_then(|stage| {
                let carrier = stage.carrier.take()?;
                Some((carrier, stage.next_image))
            })
        else {
            return;
        };
        let mut over_half = false;
        // Whether it takes the slots of a track in lockstep.
        let mut turns_taken = false;
        // What the image takes, for the record of its history.
        let mut took = ImageRecord::default();
        if let Some(input) = carrier.as_any_mut().downcast_mut::<ImageInput>() {
            input.prepare(lockstep || blocked);
            over_half = input.returns.over_half();
            input.image = FrameIndex(next_image);
            input.request = request;
            for (id, track) in self.tracks.iter() {
                let Some(entry) = entry_in(&mut self.entries, id) else {
                    continue;
                };
                // A stage passed draws again: its slots wait for it again
                // (`004-point-de-service-et-publication.md` A38.2 (i)).
                if skips {
                    entry.ring.unpass_stage(in_ring);
                }
                let before = input.taken.len();
                let mut take = |slot| {
                    if input.taken.len() < input.taken.capacity() {
                        input.taken.push(slot);
                        Ok(())
                    } else {
                        Err(slot)
                    }
                };
                // A track in lockstep waits for the image: the master leaves it nothing.
                let lockstep_track = track.clock.mode() == ClockMode::Lockstep;
                turns_taken = turns_taken || lockstep_track;
                entry
                    .ring
                    .take_for_image(in_ring, lockstep_track, &mut take);
                count_folded(
                    entry,
                    &self.ring_stages,
                    &mut self.stages,
                    &mut self.touched,
                );
                // What it reads moves its run once it leaves
                // (`004-point-de-service-et-publication.md` A38.2 (c)).
                let taken = input.taken.get(before..).unwrap_or_default();
                let closed = matches!(entry.runs.get(rank), Some(ViewRun::Closed));
                entry.run_read = read_run(entry, rank, taken);
                if closed
                    && matches!(
                        entry.run_read,
                        Some(RunRead {
                            run: ViewRun::Closed,
                            ..
                        })
                    )
                {
                    // Shown again: a lot of steps already gone says only what moved, and its
                    // consumers missed steps. They are given nothing of the track before the
                    // complete publication this image asks as it leaves.
                    for consumer in &mut input.consumers {
                        consumer.await_complete_again(id);
                    }
                }
            }
            took.slots = t3dd_base::saturated_u16(input.taken.len());
            took.starved = input.taken.is_empty();
            for slot in &input.taken {
                if slot.ticks() == 0 {
                    continue;
                }
                let first = slot.first().0;
                let last = slot.end().0.saturating_sub(1);
                took.first = Some(took.first.map_or(first, |held| held.min(first)));
                took.last = Some(took.last.map_or(last, |held| held.max(last)));
            }
            if !input.consumers.is_empty() {
                input.main = self.main_steps();
                input.ready_feed();
            }
        }
        let Some(stage) = held_at_mut(&mut self.stages, rank) else {
            return;
        };
        // Left or refused, its counts change.
        self.touched.stage(rank);
        let left = match self.attached.run_graph_owned(
            stage.graph,
            Band::Urgent,
            VersionBase::default(),
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                let image = FrameIndex(stage.next_image);
                stage.noted = ImageRecord {
                    image: image.0,
                    at: request.at,
                    after_rest: stage.stage.after_rest(),
                    aside: stage.stage.aside(),
                    skipped: t3dd_base::saturated_u32_of(
                        stage.skipped.saturating_sub(stage.skipped_noted),
                    ),
                    ..took
                };
                stage.skipped_noted = stage.skipped;
                stage.launched = Some(now);
                stage.stage.image_launched();
                stage.retry_at = None;
                // One image answers every request of the system that came before it left.
                stage.system_asked = false;
                stage.reason = Some(reason);
                stage.last_image = Some(now);
                // Every image launched shows the stage: a hidden window launches none
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
                // A38.2 (i)).
                stage.shown_at = now;
                // A time of display held is served only by the image aimed at it: one that
                // left before it, for news, keeps it
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
                // A22.10 (a) (3)).
                if stage
                    .dated
                    .is_some_and(|dated| serves(&request, stage.stage.rate(), dated))
                {
                    stage.dated = None;
                }
                stage.left_over_half = over_half;
                count_change(&mut self.returns_over_half, over_half, false);
                count_change(&mut self.out_over_half, false, over_half);
                stage.next_image += 1;
                stage.images += 1;
                self.in_flight += 1;
                self.port_flight += 1;
                report.launched += 1;
                report.images += 1;
                let master = self.phase_master().map(|(master, _)| master);
                if turns_taken && master == Some(output) {
                    // The image of a turn: a track asleep in lockstep that did not play it skips
                    // its steps, so that its step stays a function of the image number; it wakes
                    // for the turn that holds the step it sleeps until. So does a track asleep as
                    // the image began to wait and woken since, whatever woke it (its settings,
                    // its calls, a source lost), which played none of the turn: at home, its
                    // turn not done; and one paused since, whose pause then starts at the next
                    // turn. Never one paused or not yet added as the image began to wait, which
                    // plays its next turn, nor the main track held back for its service, whose
                    // turn is done. The mark is only read: the switch to the next image writes it
                    // again for every track.
                    let held = self.main_track.filter(|_| self.main_steps_held);
                    for (id, track) in self.tracks.iter_mut() {
                        if track.clock.mode() != ClockMode::Lockstep || held == Some(id) {
                            continue;
                        }
                        let Some(entry) = entry_in(&mut self.entries, id) else {
                            continue;
                        };
                        let slept = entry.asleep_at_image;
                        let awake = track.state == TrackState::Awake;
                        if matches!(track.state, TrackState::Paused { .. }) && !slept {
                            continue;
                        }
                        if entry.lockstep_done
                            || (awake && (!slept || !lockstep || entry.flight.is_some()))
                        {
                            continue;
                        }
                        entry.lockstep_done = true;
                        let before = track.state;
                        if skip_turn(track) {
                            self.rest.moved(before, track.state);
                        }
                        self.touched.track(id);
                    }
                }
                if turns_taken && !lockstep && master == Some(output) {
                    // The master's image at its own cadence, no track in lockstep playing: it
                    // shows the turns they played before, which are over; a track woken plays
                    // its next turn, never the same image twice.
                    for entry in self.entries.iter_mut().flatten() {
                        entry.lockstep_done = false;
                    }
                }
                if self.settings.pacing_markers && master == Some(output) {
                    self.mark(PacingMarker::RenderPrepStart, image);
                }
                true
            }
            Err(refused) => {
                stage.refused += 1;
                if stage.system_asked || (request.redraw && !lockstep) {
                    // The stage took the request, of the system or its own, as answered: it is
                    // asked again at the next cycle, which the deadline of the retry below brings;
                    // without a cadence of its own nor a period of the images (no track, no stage
                    // at a cadence), the retry has none, and the next wake, whatever brings it,
                    // does.
                    self.board.requests().ask_again(rank);
                }
                let own = stage.stage.rate().map(period_of);
                stage.retry_at = Some(retry_at(now, own, period));
                self.status.run_refused[LotKind::Image.rank()] += 1;
                let mut input = refused.input;
                if let Some(image) = input.as_any_mut().downcast_mut::<ImageInput>() {
                    // The slots wait again for this stage, in their tracks' rings, each at its
                    // place in the order of the steps.
                    for slot in image.taken.drain(..) {
                        if let Some(entry) = entry_in(&mut self.entries, slot.track()) {
                            entry.ring.give_back_unread(slot, in_ring);
                        }
                    }
                }
                stage.carrier = Some(input);
                false
            }
        };
        // What the image read of the runs moves them once it left; refused, nothing of them
        // moves.
        settle_runs(
            (&mut self.tracks, &mut self.entries),
            (&mut self.rest, &mut self.touched),
            now,
            left,
        );
    }

    /// The next deadline: the earliest step due of a track at home that may play, image of a
    /// stage at home, deadline of the service of the main track (the nearer of the deadline of
    /// the settings service and of the due of service of the modules,
    /// `MainServiceLoad::modules_due`), loss of the external source; now when something is due
    /// at once.
    fn deadline(&self, now: Nanos, paced: Paced) -> Option<Nanos> {
        // The turn between two loans left the next one due: launched at once.
        let mut deadline = self.lending.due_again.then_some(now);
        let held_play = self.held_play(now);
        let master_image = self.master_next_image();
        for (id, track) in self.tracks.iter() {
            let Some(entry) = self.entry(id) else {
                continue;
            };
            // Held for a loan: nothing of it leaves before the loan, which waits for a return,
            // unless it plays all the same (`held_play`), its lot home: lent, its lot is out.
            if entry.flight.is_some()
                || entry.waits_on.is_some()
                || entry.blocked == Blocked::Slot
                || (entry.held_for_lending.is_some() && (!held_play || entry.carrier.is_none()))
            {
                continue;
            }
            // A lot of service after one that failed: tried again once its wait is over.
            if let Some(at) = entry.fail_wait
                && at > now
            {
                deadline = earlier(deadline, at);
            }
            // The memory of a peak, given back though nothing moves any more.
            if let Some(at) = entry.peak.wakes_at()
                && at > now
            {
                deadline = earlier(deadline, at);
            }
            // Read before the main track held back is passed over: its lot of no step, refused,
            // is tried again too.
            match entry.retry_at {
                Some(Retry::At(retry)) if retry > now => {
                    // A lot refused: tried again then, or when a lot comes back.
                    deadline = earlier(deadline, retry);
                    continue;
                }
                // Refused without a step nor a period: tried again at the next wake.
                Some(Retry::OnWake) => continue,
                Some(Retry::At(_)) | None => {}
            }
            if entry.step_retired {
                // Its slot of steps emptied for a mode of authority: it plays no step until a
                // lot of service installs the graph of that mode.
                continue;
            }
            if self.main_steps_held && self.main_track == Some(id) {
                continue;
            }
            if entry.blocked == Blocked::Room {
                // It plans again when its lag would pass `max_backlog_ticks`, to drop it.
                let limit = u64::from(track.clock.limits().max_backlog_ticks);
                let drop_at = TickIndex(track.clock.next_tick().0.saturating_add(limit));
                deadline = earlier(deadline, track.clock.due_at(drop_at).max(now));
                continue;
            }
            // Held at the step a replay owes a line to: woken by the replay that gives it, or
            // when it stops waiting.
            if track.state == TrackState::Awake
                && let Some(wait) = entry.replay_wait
                && wait.held
            {
                deadline = earlier(deadline, wait.until.max(now));
                continue;
            }
            match track.state {
                TrackState::Awake => match track.clock.next_due() {
                    Due::At(at) => deadline = earlier(deadline, at.max(now)),
                    Due::Now => deadline = earlier(deadline, now),
                    // A variable step due since the master's image left.
                    Due::NextImage
                        if track.clock.mode() != ClockMode::Lockstep
                            && master_image.is_some_and(|image| image > entry.variable_image) =>
                    {
                        deadline = earlier(deadline, now);
                    }
                    Due::NextImage | Due::NextBeat => {}
                },
                TrackState::Asleep { until, .. } => {
                    // Found by its lot of steps in this cycle, for this step: nothing between
                    // moved its clock. None where a beat or an image wakes it: at a variable
                    // step, the image of the master that left, as for an awake track.
                    let at = match (entry.wake_seen, until) {
                        (Some((cycle, seen, at)), Some(until))
                            if cycle == self.status.tally.cycles && seen == until =>
                        {
                            Some(at)
                        }
                        (_, Some(until)) => due_to_wake(&track.clock, until, now),
                        (_, None) => None,
                    };
                    if let Some(at) = at {
                        deadline = earlier(deadline, at);
                    } else if wakes_with_images(&track.clock)
                        && master_image.is_some_and(|image| image > entry.variable_image)
                    {
                        deadline = earlier(deadline, now);
                    }
                }
                TrackState::Paused { .. } => {}
            }
        }
        // While a track in lockstep plays, the phase master's images follow its steps, not its
        // schedule; in `external`, the beats, which wake the conductor themselves. Refused, it is
        // still tried again by its deadline, or nothing would wake the conductor.
        let master = self.phase_master().map(|(master, _)| usize::from(master.0));
        for (rank, stage) in self.stages.iter().enumerate() {
            let Some(stage) = stage else {
                continue;
            };
            // A graph that waits though its image is home was put off at this cycle: tried again
            // then at the latest. Its image out, its return wakes the conductor.
            if stage.next_graph.is_some() && stage.launched.is_none() && !stage.leaving {
                let retry = now.saturating_add(self.settings.output_graph_retry());
                deadline = earlier(deadline, retry);
            }
            // Gone at its image's return; or waiting for its group, whose image wakes the
            // conductor as it comes back.
            if stage.launched.is_some() || stage.leaving || self.group_out(stage) {
                continue;
            }
            let paced_master = (paced.lockstep || paced.beats) && master == Some(rank);
            match stage.retry_at {
                Some(Retry::At(retry)) if retry > now => deadline = earlier(deadline, retry),
                // Refused without a cadence nor a period: tried again at the next wake.
                Some(Retry::OnWake) => {}
                Some(Retry::At(_)) | None => {
                    // At rest, its next due image waits for news, unless it holds a time of
                    // display
                    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
                    // A22.10 (a) (3)). A deadline of a track at a variable step
                    // keeps the master's images, which play its steps: each due image for a
                    // deadline in steps, the first due once the time of a deadline in simulated
                    // time is reached; never sooner, never a wait at once that the stage would
                    // refuse.
                    let rested = stage.rested_at.is_some() && stage.dated.is_none();
                    let wanted = if master != Some(rank) {
                        None
                    } else if paced.images {
                        Some(now)
                    } else {
                        paced.images_at
                    };
                    if !paced_master
                        && (!rested || wanted.is_some())
                        && let Some(next) = stage.stage.next_due()
                    {
                        let next = match wanted {
                            Some(at) if rested => next.max(at),
                            _ => next,
                        };
                        deadline = earlier(deadline, next.max(now));
                    }
                }
            }
        }
        // A service held back is not due: the lots that hold it wake the conductor.
        if let Some(due) = self.service_due
            && !self.service_held
            && let Some(main) = self.main_track.and_then(|main| self.entry(main))
            && main.flight.is_none()
        {
            // A lot of the main track refused: its service waits for the same retry, never
            // sooner (the queue may be full, a deadline past would spin the loop), never dropped
            // (nothing else may wake it, a track waiting for a slot among them).
            let at = match main.retry_at {
                Some(Retry::At(retry)) => due.max(retry),
                Some(Retry::OnWake) | None => due,
            };
            // Nor before the wait after a lot of service that failed.
            let at = main.fail_wait.map_or(at, |wait| at.max(wait));
            deadline = earlier(deadline, at.max(now));
        }
        if let Some(loss) = self
            .source
            .as_ref()
            .and_then(ExternalClockFeed::loss_deadline)
        {
            deadline = earlier(deadline, loss.max(now));
        }
        deadline
    }
}

/// What the handlers of control of a track judge on, written in its cell `control` as a lot that
/// plays its calls leaves, `served` (`ControlView::served`) when a resume is judged on its return, only
/// when it changed.
#[inline]
fn tell_view(sim: &SimTrack, entry: &TrackEntry, control: &mut TrackControl, served: bool) {
    let mut view = view_of(sim, entry.hold);
    if entry.group.idle_check {
        // The steps of a `frame.idle.check` of its group: its notes start empty.
        if !control.view().idle_check {
            control.idle.clear();
        }
        view.idle_check = true;
    }
    view.refused = entry.step_refusal();
    view.served = served;
    control.set_view(view);
}

/// The order of control a lot of a track alone brought home, the fault that ended it, and the end
/// of the steps of a `frame.step` (`apply_order`), with what the conductor keeps of them: the ends
/// due counted in `finishes_due`, the steps played in `alone_holds`, where they end and who paused
/// the track.
fn control_alone(
    (sim, entry): (&mut SimTrack, &mut TrackEntry),
    control: &mut TrackControl,
    (order, failed, fault): (Option<ControlOrder>, bool, Option<Fault>),
    (track, now): (TrackId, Nanos),
    (finishes_due, alone_holds): (&mut u32, &mut u32),
) {
    let stepping = entry.hold.is_some();
    // Who pauses the track if this order or the end of its steps does
    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A17.161 (b)):
    // the call of the order, or of the steps that end.
    let was_paused = matches!(sim.state, TrackState::Paused { .. });
    let by = order
        .map(|order| order.by)
        .or_else(|| entry.hold.map(|hold| hold.by()));
    let posted = apply_order(
        sim,
        &mut entry.hold,
        control,
        (order, failed, fault),
        (track, now),
    );
    if posted && !entry.finish_due {
        entry.finish_due = true;
        *finishes_due += 1;
    }
    count_change(alone_holds, stepping, entry.hold.is_some());
    // Where the steps of a control end, kept for the board: the next step now, before the
    // track plays on; forgotten when other steps begin.
    match (stepping, entry.hold.is_some()) {
        (true, false) => entry.steps_ended_at = Some(sim.clock.next_tick()),
        (false, true) => entry.steps_ended_at = None,
        _ => {}
    }
    if !was_paused && matches!(sim.state, TrackState::Paused { .. }) {
        entry.paused_by = by.unwrap_or(InvocationId::NONE);
    }
}

/// Fixed (structure): the slots each stage may keep from the steps of a track: one in its image,
/// one that waits for it.
const SLOTS_PER_STAGE: usize = 2;

/// Fixed (math): the parts of a period whose one is the tolerance of a time of display, half a
/// period (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
/// A22.10 (c)).
const HALVES: u64 = 2;

/// Whether the image of `request` serves the time of display `dated`: its time of display
/// aimed at (its start when it says none) is not earlier than `dated` by more than half the
/// period of its stage at `rate`, none for a stage without a cadence of its own
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` A22.10 (c)).
#[inline]
fn serves(request: &ImageRequest, rate: Option<Rate>, dated: Nanos) -> bool {
    let half = rate.map_or(0, |rate| period_of(rate).0 / HALVES);
    request
        .display_at
        .unwrap_or(request.at)
        .saturating_add(NanoDuration(half))
        >= dated
}

/// The run of publications of a stage on a track
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (a)). Said for a view, a stage that may skip; one that shows every step
/// reads its own the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ViewRun {
    /// The view holds every change the slots it read published, and the slots that wait for it
    /// hold all that came after. `owes`: it is late, and the lots of steps publish again what
    /// changed since the last slot it read, until it reads one of them.
    Open { owes: bool },
    /// A complete publication is asked for it, or on its way to it.
    Awaiting,
    /// It holds nothing sure, owes nothing, waits for nothing, costs nothing: it asks the scene
    /// again at its next image.
    Closed,
}

/// What an image of a view read of its run on one track, decided when the image takes its
/// slots and applied only once it leaves (`apply_run`): a refused image reads nothing.
#[derive(Clone, Copy, Debug)]
struct RunRead {
    /// The stage, by its index.
    stage: usize,
    /// Its run after the slots taken.
    run: ViewRun,
}

/// What the image of `stage` reads of its run on `entry` in `taken`, the slots of the track it
/// took in their order
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (c)). Open: no slot is ever lost to it, a slot that published continues the
/// run, and it is no longer late. Awaiting or closed: the first complete slot opens it; nothing
/// before it counts. Pure. Nothing for a track that never published.
#[inline]
fn read_run(entry: &TrackEntry, stage: usize, taken: &[FrameSlot]) -> Option<RunRead> {
    entry.through?;
    let mut run = *entry.runs.get(stage)?;
    for publication in taken.iter().map(FrameSlot::publication) {
        if publication.through().is_none() {
            continue;
        }
        if matches!(run, ViewRun::Open { .. }) || publication.after() == Some(PublishCursor::NEVER)
        {
            run = ViewRun::Open { owes: false };
        }
    }
    Some(RunRead { stage, run })
}

/// The image of the stage of `read` left: its run takes what it read. A closed view that read no
/// complete slot waits for one, asked once (« never » in the resume of the track,
/// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (c)); a run opened on a complete slot counts it. Whether its run moved, and
/// whether the track must now publish for a view.
#[inline]
fn apply_run(entry: &mut TrackEntry, read: RunRead) -> (bool, bool) {
    let Some(run) = entry.runs.get_mut(read.stage) else {
        return (false, false);
    };
    let before = *run;
    *run = match read.run {
        ViewRun::Closed => {
            entry.resume = Some(PublishCursor::NEVER);
            ViewRun::Awaiting
        }
        read => read,
    };
    if matches!(before, ViewRun::Awaiting | ViewRun::Closed)
        && matches!(*run, ViewRun::Open { .. })
        && let Some(completes) = entry.completes.get_mut(read.stage)
    {
        *completes = completes.saturating_add(1);
    }
    (before != *run, entry.resume.is_some())
}

/// What the image of a view read of the run of each track, applied when it `left`
/// (`apply_run`), dropped when it was refused; a track asleep that must now publish for a view
/// is woken, its game time unchanged
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (j)).
fn settle_runs(
    (tracks, entries): (&mut TrackTable, &mut [Option<TrackEntry>]),
    (rest, touched): (&mut Rest, &mut TouchedMarks),
    now: Nanos,
    left: bool,
) {
    for (id, sim) in tracks.iter_mut() {
        let Some(entry) = entry_in(entries, id) else {
            continue;
        };
        let Some(read) = entry.run_read.take() else {
            continue;
        };
        if !left {
            continue;
        }
        let (moved, publishes) = apply_run(entry, read);
        if moved {
            // What `frame.status` says of its views changed.
            touched.track(id);
        }
        if publishes {
            if matches!(sim.state, TrackState::Asleep { .. }) {
                touched.track(id);
            }
            // Asleep, it wakes; awake, a step the sleep would have skipped ends there.
            rest.wake(sim, now);
        }
    }
}

/// Where the next lot of steps of `entry` publishes from for its late views
/// (`FrameRing::late_since`), each marked owed; none while no view is late.
fn rejoin_views(entry: &mut TrackEntry, ring_stages: &[u16]) -> Option<PublishCursor> {
    let runs = &mut entry.runs;
    entry.ring.late_since(|rank| {
        let stage = ring_stages.get(usize::from(rank)).copied();
        if let Some(run) = stage.and_then(|stage| runs.get_mut(usize::from(stage)))
            && matches!(run, ViewRun::Open { .. })
        {
            *run = ViewRun::Open { owes: true };
        }
    })
}

/// Counts the steps whose placements left the ring of `entry` before their stage read them
/// (`FrameRing::take_folded`): skipped by that stage and by every one after it.
#[inline]
fn count_folded(
    entry: &mut TrackEntry,
    ring_stages: &[u16],
    stages: &mut [Option<StageEntry>],
    touched: &mut TouchedMarks,
) {
    entry.ring.take_folded(|rank, steps| {
        count_skipped(ring_stages, stages, touched, rank, u64::from(steps));
    });
}

/// The views of `entry` that are hidden close
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (i)), and its ring passes them (`news_only`, the stages that draw only on
/// news): as a lot of steps leaves while slots wait for a view. From the last one, so that a view
/// whose image is out is passed too once none behind it reads. A view back is never hidden: its
/// image showed it (R1).
fn close_hidden(entry: &mut TrackEntry, stages: SkippingStages<'_>, news_only: &[bool]) {
    let views = usize::from(stages.order.kept());
    for (rank, &stage) in stages.ring_stages.iter().enumerate().skip(views).rev() {
        let index = usize::from(stage);
        if !held_at(stages.stages, index).is_some_and(|stage| stage_hidden(stage, stages.rule)) {
            continue;
        }
        let Some(run) = entry.runs.get_mut(index) else {
            continue;
        };
        *run = ViewRun::Closed;
        if let Ok(rank) = u16::try_from(rank) {
            entry.ring.pass_stage(rank, news_only);
        }
    }
}

/// The stages, their order in the rings, and the rule that says one hidden: what the runs of
/// the views are read against.
#[derive(Clone, Copy)]
struct SkippingStages<'a> {
    stages: &'a [Option<StageEntry>],
    ring_stages: &'a [u16],
    order: RingOrder,
    rule: HiddenRule,
}

/// What says a stage that may skip hidden at an instant
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
/// A38.2 (i)): not shown for more than `frame.output.hidden_after_ms`, nor for more
/// than `frame.output.hidden_after_periods` of its own periods.
#[derive(Clone, Copy, Debug)]
struct HiddenRule {
    now: Nanos,
    after_ms: u32,
    after_periods: u32,
}

/// What says a stage that may skip hidden at `now` under `settings`.
#[inline]
fn hidden_rule(settings: &FrameSettings, now: Nanos) -> HiddenRule {
    HiddenRule {
        now,
        after_ms: settings.hidden_after_ms,
        after_periods: settings.hidden_after_periods,
    }
}

/// Whether `stage` is hidden by `rule`: not at rest (a stage that draws on news and has none
/// loses nothing), and not shown for longer than both durations of the rule. A stage that draws
/// slowly is never hidden while it draws.
#[inline]
fn stage_hidden(stage: &StageEntry, rule: HiddenRule) -> bool {
    if stage.rested_at.is_some() {
        return false;
    }
    rule.now.0.saturating_sub(stage.shown_at.0)
        > hidden_window(stage, rule.after_ms, rule.after_periods)
}

/// The longer of the two durations of the rule for `stage`: `after_ms`, and `after_periods` of
/// its own periods.
#[inline]
fn hidden_window(stage: &StageEntry, after_ms: u32, after_periods: u32) -> u64 {
    let periods = stage.stage.rate().map_or(0, |rate| {
        period_of(rate).0.saturating_mul(u64::from(after_periods))
    });
    u64::from(after_ms)
        .saturating_mul(t3dd_base::NS_PER_MS)
        .max(periods)
}

/// The instant after which `stage` counts as hidden under `settings` if no image shows it
/// before (`stage_hidden`); none while it rests. What `frame.status` reads.
fn hidden_after(stage: &StageEntry, settings: &FrameSettings) -> Option<Nanos> {
    if stage.rested_at.is_some() {
        return None;
    }
    let window = hidden_window(
        stage,
        settings.hidden_after_ms,
        settings.hidden_after_periods,
    );
    Some(Nanos(stage.shown_at.0.saturating_add(window)))
}

/// Counts `ticks` steps skipped by the stage of rank `from` in the rings and by every stage
/// after it: none of them will show them. Each is marked.
fn count_skipped(
    ring_stages: &[u16],
    stages: &mut [Option<StageEntry>],
    touched: &mut TouchedMarks,
    from: u16,
    ticks: u64,
) {
    for &stage in ring_stages.iter().skip(usize::from(from)) {
        if let Some(later) = held_at_mut(stages, usize::from(stage)) {
            later.skipped = later.skipped.saturating_add(ticks);
            touched.stage(usize::from(stage));
        }
    }
}

/// Says in the journal that lockstep raised `max_pending_ticks` from `asked` to `raised`, at
/// once or once the slots of the track are home (`now`): off the frame, when a track or a
/// stage is added.
fn journal_raise(asked: u32, raised: u32, now: bool) {
    if now {
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "lockstep: ",
                crate::settings::FramePipelineSettings::MAX_PENDING_TICKS_NAME,
                " raised from {} to {}, the steps of one image"
            ),
            asked,
            raised
        );
    } else {
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "lockstep: ",
                crate::settings::FramePipelineSettings::MAX_PENDING_TICKS_NAME,
                " will be raised from {} to {}, the steps of one image, once the slots of the track are home"
            ),
            asked,
            raised
        );
    }
}

/// Gives `entry` the ring reserved for its new `max_pending_ticks` — raised by lockstep, or
/// read from the settings of the track — and the clock the bounds that waited with it, once every
/// slot of its ring is home; before, nothing. Whether it was put in place.
fn take_raised_ring(sim: &mut SimTrack, entry: &mut TrackEntry) -> bool {
    if entry.pending_raise.is_none() || entry.ring.free_slots() != entry.ring.slots() {
        return false;
    }
    let Some((limits, mut ring)) = entry.pending_raise.take() else {
        return false;
    };
    // The boxes of the copies of the settings, and the stages passed with the copies they hold.
    ring.take_settings_from(&mut entry.ring);
    let replaced = core::mem::replace(&mut entry.ring, ring);
    entry.old_rings.push(replaced);
    sim.clock.reload_limits(limits);
    true
}

/// Fixed (structure): the rings one reload retires at most, so the room each track keeps for
/// them: the ring it ran, and the one reserved that waited to take its place.
const RINGS_A_RELOAD_RETIRES: usize = 2;

/// The slots and the order of the ring a reload of the clock of `entry` that waits asks, if
/// it asks one.
fn asked_ring(entry: &mut TrackEntry) -> Option<&mut (usize, RingOrder)> {
    entry.clock_reload.as_mut()?.ring.as_mut()
}

/// Marks the clock of `entry` to be read again at its next cycle at home (`follow_clock_waits`);
/// `fresh` counts the tracks marked.
fn mark_clock_fresh(entry: &mut TrackEntry, fresh: &mut u32) {
    if !entry.clock_fresh {
        entry.clock_fresh = true;
        *fresh = fresh.saturating_add(1);
    }
}

/// In lockstep, the steps per image of `sim` under a phase master at `master`, read from `clock`
/// (what node 1 read in its copies) with the values that wait over them: set at once when they
/// change, an asleep track woken first. A reload of its clock that waits, or that its lot
/// carried, with other steps per image was made under the master before: it is dropped, never
/// applied over them, and its ring with it. The steps per image, and whether a reload was
/// dropped: its clock is then to be read again.
fn follow_master(
    (sim, entry, rest): (&mut SimTrack, &mut TrackEntry, &mut Rest),
    clock: TrackClockSettings,
    master: Option<Rate>,
    now: Nanos,
) -> (u32, bool) {
    let substeps = entry
        .clock_waits
        .over(clock)
        .substeps(sim.clock.rate(), master);
    if substeps != sim.clock.lockstep_substeps() {
        rest.wake(sim, now);
        sim.clock.set_lockstep_substeps(substeps);
    }
    let dropped = entry
        .clock_reload
        .is_some_and(|reload| reload.substeps != substeps);
    if dropped {
        entry.clock_reload = None;
    }
    (substeps, dropped)
}

/// `frame.clock_mode` at `mode`, taken by `sim` at its next cycle at home, before its next lot
/// of steps: woken first, in the mode it slept in; under an external source lost
/// (`source_lost`), in real time until the source comes back, as a track added then. A track
/// that enters or leaves lockstep starts no turn half played. Lockstep asks an output stage: not
/// in force (`in_force`, the switch read with no stage held), the switch is refused: the track
/// keeps its mode, or, still in lockstep from before, takes the mode asked before the switch
/// (`before`); the journal says the refusal with its code, and the mode is asked again when a
/// stage is added. Whether its mode changed; no allocation.
fn take_clock_mode(
    (sim, entry, rest): (&mut SimTrack, &mut TrackEntry, &mut Rest),
    mode: ClockMode,
    (source_lost, (in_force, before)): (Option<bool>, (bool, Option<ClockMode>)),
    now: Nanos,
) -> bool {
    let driven = entry
        .hook
        .as_deref()
        .is_some_and(|hook| hook.drives_clock());
    let mode = if driven {
        ClockMode::AsFastAsPossible
    } else {
        mode
    };
    let refused = mode == ClockMode::Lockstep && !in_force;
    // Still in lockstep from before: the mode asked before the switch.
    let before = before.filter(|_| refused && sim.clock.mode() == ClockMode::Lockstep);
    let mode = before.unwrap_or(mode);
    entry.fell_back = mode == ClockMode::External && source_lost == Some(true);
    let mode = if entry.fell_back {
        ClockMode::Realtime
    } else {
        mode
    };
    if refused && !entry.lockstep_refused {
        if before.is_some() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the track {} asks lockstep without an output stage ({}): it takes the mode asked before until a stage is added",
                sim.name,
                super::codes::LOCKSTEP_NEEDS_OUTPUT.as_str()
            );
        } else {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the track {} asks lockstep without an output stage ({}): it keeps its mode until a stage is added",
                sim.name,
                super::codes::LOCKSTEP_NEEDS_OUTPUT.as_str()
            );
        }
    }
    entry.lockstep_refused = refused;
    if (refused && mode == ClockMode::Lockstep) || mode == sim.clock.mode() {
        return false;
    }
    rest.wake(sim, now);
    sim.clock.set_mode(mode, now);
    entry.lockstep_done = false;
    say_step_mode_refused(sim);
    true
}

/// The journal says, by its code, why the conductor keeps its wait, its slice and its slack.
fn say_wait_kept(refused: &FrameError) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the wait of the conductor stays as it was: {}",
        refused.to_string()
    );
}

/// The journal says, with its code, that the clock of `sim` refuses its variable step in
/// `lockstep`: it plays fixed steps there. Nothing for a combination the clock takes.
fn say_step_mode_refused(sim: &SimTrack) -> bool {
    let refused = sim.clock.step_mode_refused();
    if refused {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the track {} asks a variable step in lockstep, which runs at a fixed step ({}): it plays fixed steps until it leaves lockstep",
            sim.name,
            super::codes::VARIABLE_STEP_IN_LOCKSTEP.as_str()
        );
    }
    refused
}

/// `frame.sim.step_mode` at `asked`, as the copies of `sim` say it: taken only when it differs
/// from the step mode the track asks, so that a reread of the clock that leaves it as it was
/// neither wakes the track, nor moves its anchor, nor says the refusal again. Whether the journal
/// said a refusal; no allocation.
fn take_step_mode(sim: &mut SimTrack, rest: &mut Rest, asked: StepMode, now: Nanos) -> bool {
    if asked == sim.clock.step_mode_asked() {
        return false;
    }
    rest.wake(sim, now);
    sim.clock.set_step_mode(asked, now);
    say_step_mode_refused(sim)
}

/// A ring or a clock said reloaded (`reloaded` not empty) waits for node S1 of the main track:
/// its next lot of service (`due`) is due at `now`.
fn reloaded_due(reloaded: &[SettingsEntry], due: &mut Option<Nanos>, now: Nanos) {
    if !reloaded.is_empty() {
        *due = Some(due.map_or(now, |due| due.min(now)));
    }
}

/// The values of the settings of the clock of `track` that waited, now running: the clock's
/// said reloaded (`TRACK_CLOCK`), and the ring's (`FRAME_SLOTS`) once no ring reserved waits to
/// take the place of the one before; into `reloaded`, for node S1 of the main track to push.
/// Said once until pushed; they stay in the waits until then, and leave them when pushed.
/// Nothing while newer values wait for a reload of their own: the value said running would be
/// theirs. No allocation when nothing waited.
fn say_reloaded(track: TrackId, entry: &TrackEntry, reloaded: &mut Vec<SettingsEntry>) {
    if entry.clock_fresh {
        return;
    }
    let mut say = |target| {
        if !reloaded.iter().any(|said| is_said(said, track, target)) {
            reloaded.push(SettingsEntry::Reloaded(Reloaded {
                target,
                module: None,
                track: Some(track),
            }));
        }
    };
    if entry.clock_waits.clock() {
        say(TRACK_CLOCK);
    }
    if entry.clock_waits.slots() && entry.pending_raise.is_none() {
        say(FRAME_SLOTS);
    }
}

/// Whether `said` says `target` of `track` reloaded.
fn is_said(said: &SettingsEntry, track: TrackId, target: ReloadTarget) -> bool {
    matches!(said, SettingsEntry::Reloaded(reloaded)
        if reloaded.track == Some(track) && reloaded.target == target)
}

/// The settings of the clock of a track, as node 1 read them in its copies, on the return of
/// its lot of steps, in the mode the track runs, for the rate of the phase master and the order
/// of the rings of `how`: what takes effect at the next boundary is set now (the speed,
/// a new real anchor at `now`; the bounds of a variable step); the bounds of catching up and
/// the steps per image wait in a reload (`ClockReload`) for the next lot of service of the
/// track. A change of the speed wakes an asleep track first, at `now` and at the speed it
/// slept with, so that its game time stays right (`rest`). Whether a reload waits; no
/// allocation.
fn follow_clock(
    (sim, entry, rest): (&mut SimTrack, &mut TrackEntry, &mut Rest),
    clock: TrackClockSettings,
    how: (Option<Rate>, RingOrder),
    now: Nanos,
) -> bool {
    let (master, order) = how;
    // The mode the track runs: it takes a new one at its next cycle at home, before this.
    let mode = sim.clock.mode();
    // The values asked, said beside those in effect
    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    // (b)).
    entry.asked = TrackAsked::of(&clock);
    // The step mode at the boundary; the rate with a reload of the clock, at the service point
    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    // A14.134).
    let fixed = entry.hook.as_deref().is_some_and(|hook| hook.fixed_steps());
    if let Some(step_mode) = fixed.then_some(StepMode::Fixed).or(clock.step_mode) {
        take_step_mode(sim, rest, step_mode, now);
    }
    let rate = clock.rate_hz.unwrap_or_else(|| sim.clock.rate());
    let wanted = clock.clock_settings(mode, rate, master);
    if wanted.speed != sim.clock.real_anchor().speed {
        rest.wake(sim, now);
        sim.clock.set_speed(wanted.speed, now);
    }
    sim.clock.set_variable_bounds(wanted.variable);
    let running = sim.clock.limits();
    let limits = entry.limits_to_run(running);
    let rate_moved = rate != sim.clock.rate();
    if wanted.limits == limits
        && wanted.lockstep_substeps == sim.clock.lockstep_substeps()
        && !rate_moved
    {
        entry.clock_reload = None;
        return false;
    }
    let pending = wanted.limits.max_pending_ticks;
    entry.clock_reload = Some(ClockReload {
        limits: wanted.limits,
        substeps: wanted.lockstep_substeps,
        rate,
        facts: rate_moved || wanted.limits.max_backlog_ticks != limits.max_backlog_ticks,
        // A ring of another size than the one it runs and the one that waits: the same size is
        // never asked again.
        ring: (pending != running.max_pending_ticks && pending != limits.max_pending_ticks)
            .then_some((entry.ring.slots(), order)),
        done: false,
    });
    true
}

/// Runs `call` until the scheduler no longer says the graph or the port is busy: a worker that
/// ended a lot through the port may still hold it an instant after the lot came back. Off the
/// frame: `close` only.
fn once_free(mut call: impl FnMut() -> Result<(), GraphError>) -> Result<(), FrameError> {
    loop {
        match call() {
            Ok(()) => return Ok(()),
            Err(GraphError::Busy) => std::thread::yield_now(),
            Err(error) => return Err(errors::graph(&error)),
        }
    }
}

impl Drop for FrameConductor {
    fn drop(&mut self) {
        // The thread gets back the slack of its process: a slack posed for the loop does not
        // outlive it. Nothing when none was posed.
        if self.timer_slack_posed != 0 && self.attached.set_timer_slack(None).is_ok() {
            self.timer_slack_posed = 0;
        }
        if !self.closed {
            // No request of a stage waits for a conductor gone: each is refused, and each one
            // deposited from now on comes back at once.
            self.board.close_requests();
            self.refuse_waiting(None);
            // The conductor keeps no scheduler: it cannot give back its port and its slots of
            // graph alone.
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "a frame conductor was dropped without close: its port of end and the slots of the graphs of its {} tracks stay taken in the scheduler",
                self.tracks.len()
            );
        }
    }
}

/// The code of the fault a lot ended on; none for a lot that did not fail by a fault.
fn fault_code(outcome: &RunOutcome) -> Option<t3dd_base::ErrorCode> {
    match outcome {
        RunOutcome::Failed { code, .. } => Some(*code),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Lift, Outcome, TEST_PAUSE, TEST_WAIT_LIMIT, until_within};

    use super::*;
    use crate::conductor::activity::LeaseHold;
    use crate::conductor::activity::tests::{Point, play_at, played};
    use crate::conductor::{NoServices, ParkWaiter, StageState};
    use crate::test_support::NeverDueStage;
    use crate::track::TrackRole;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use t3dd_tasks::CoreOccupancy;
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    /// The step mode asked follows its setting in lockstep too: a variable step asked again is
    /// taken once and said once; a fixed step asked there holds when the track leaves lockstep.
    #[test]
    fn the_step_mode_asked_in_lockstep_is_taken_once_and_kept() -> Outcome {
        let rate = Rate::whole(120);
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.step_mode")?,
            rate,
            step_mode: StepMode::Variable,
            paused: false,
            role: TrackRole::Authority,
        };
        let clock = FrameSettings::default().track_clock;
        let settings = clock.clock_settings(ClockMode::Realtime, rate, None);
        let mut sim = SimTrack::new(spec, settings, Nanos(0));
        let mut rest = Rest::new();
        sim.clock.set_mode(ClockMode::Lockstep, Nanos(1));
        // Each reread of the clock asks the same variable step: nothing taken, nothing said.
        for at in 2..5 {
            assert!(!take_step_mode(
                &mut sim,
                &mut rest,
                StepMode::Variable,
                Nanos(at)
            ));
        }
        assert_eq!(sim.clock.step_mode_asked(), StepMode::Variable);
        // A fixed step asked in lockstep is taken, and holds once out of it.
        let _ = take_step_mode(&mut sim, &mut rest, StepMode::Fixed, Nanos(5));
        sim.clock.set_mode(ClockMode::Realtime, Nanos(6));
        assert_eq!(sim.clock.step_mode(), StepMode::Fixed);
        // A variable step asked again in lockstep is said once.
        sim.clock.set_mode(ClockMode::Lockstep, Nanos(7));
        assert!(take_step_mode(
            &mut sim,
            &mut rest,
            StepMode::Variable,
            Nanos(8)
        ));
        assert!(!take_step_mode(
            &mut sim,
            &mut rest,
            StepMode::Variable,
            Nanos(9)
        ));
        Ok(())
    }

    /// A loop that ends on a failed cycle while it rests gives the rest back, as one that
    /// stops does.
    #[test]
    fn a_failed_cycle_gives_the_rest_back() -> Outcome {
        let (scheduler, attached, _, _) = crate::step::tests::scheduler()?;
        let waiter = Box::new(ParkWaiter::new(
            scheduler.clock(),
            NanoDuration(0),
            NonZeroUsize::MIN,
        ));
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            ..FrameSettings::default()
        };
        let mut conductor = FrameConductor::new(
            &settings,
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )?;
        // A track in lockstep without an output, paused, so that the rest set below holds: the
        // next cycle fails at its end.
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.lockstep")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused: true,
            role: TrackRole::Authority,
        };
        let graphs = idle_graphs(&scheduler);
        let _ = conductor.add_track(&scheduler, spec, crate::step::tests::world(0)?, graphs)?;
        // At rest first, its rest set by hand: this conductor enters the rest of the process
        // (`PROCESS_REST`) here and leaves it at its exit, so that the other tests of the program
        // find the process as they left it.
        conductor.rest = Rest::resting();
        assert!(conductor.rest.rests());
        let mut services = NoServices;
        // Bounded: a cycle that does not fail is stopped past the bound, and the test fails then
        // rather than wait for ever.
        let stop = conductor.stop_handle();
        let (ended, end) = std::sync::mpsc::channel::<()>();
        let stopper = std::thread::spawn(move || {
            let bound = core::time::Duration::from_secs(STOP_BOUND_SECS);
            if end.recv_timeout(bound) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                stop.request();
            }
        });
        let ran = conductor.run(&scheduler, &mut services);
        drop(ended);
        assert!(stopper.join().is_ok());
        assert!(
            ran.is_err_and(|error| error.code == super::super::codes::LOCKSTEP_NEEDS_OUTPUT),
            "the cycle failed before the bound"
        );
        assert!(!conductor.rest.rests(), "the rest outlived the loop");
        conductor.close(&scheduler, &mut services)?;
        Ok(())
    }

    /// The bound of the loop of `a_failed_cycle_gives_the_rest_back`, in seconds: its first cycle
    /// fails at once; past it, the loop is stopped and the test fails.
    const STOP_BOUND_SECS: u64 = 60;

    /// The graphs of a main track whose step and service do nothing.
    fn idle_graphs(scheduler: &Scheduler) -> TrackGraphs {
        TrackGraphs {
            step: idle_graph(scheduler, "frame_test.steps"),
            service: ServiceGraph {
                graph: idle_graph(scheduler, "frame_test.service"),
                main: true,
                trim: None,
            },
            more: Vec::new(),
        }
    }

    /// A graph `name` of one node that does nothing, compiled and bound.
    fn idle_graph(scheduler: &Scheduler, name: &'static str) -> BoundGraph {
        t3dd_tasks::test_support::one_node_graph(
            scheduler,
            name,
            t3dd_base::ModuleName("frame_test"),
            Box::new(t3dd_tasks::test_support::FinishingNode),
        )
    }

    /// The host opening the boundary of a track at home touches no list of returns: the next
    /// cycle does not count them again.
    #[test]
    fn opening_a_boundary_asks_no_recount() -> Outcome {
        let (scheduler, attached, _, _) = crate::step::tests::scheduler()?;
        let waiter = Box::new(ParkWaiter::new(
            scheduler.clock(),
            NanoDuration(0),
            NonZeroUsize::MIN,
        ));
        let settings = FrameSettings::default();
        let mut conductor = FrameConductor::new(
            &settings,
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )?;
        let graphs = idle_graphs(&scheduler);
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.boundary")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let track = conductor.add_track(&scheduler, spec, crate::step::tests::world(0)?, graphs)?;
        conductor.returns_recount = false;
        // Its graph of steps plays no command: the boundary is refused, after its lot is read.
        let refused = conductor.open_boundary(track);
        assert!(
            matches!(&refused, Err(error)
                if error.code == crate::step::codes::TRACK_WITHOUT_COMMANDS),
            "{refused:?}"
        );
        assert!(
            !conductor.returns_recount,
            "opening a boundary asked a recount of the lists of returns"
        );
        let mut services = NoServices;
        conductor.close(&scheduler, &mut services)?;
        Ok(())
    }

    /// The interval of the fingerprints and the records of their ring once the host, which
    /// gives a track born its copies only after its birth, installs `copies` in its world and
    /// opens its boundary; then whether the history, reading those copies again as a version
    /// applied does, would ask a lot of service. The registry of `copies` comes with them.
    fn prints_after_the_opening(
        copies: impl FnOnce(TrackId) -> (PublishedCopies, t3dd_settings::DeclIndex),
    ) -> Outcome<(Option<(u32, NonZeroUsize)>, bool)> {
        use crate::step::tests::{facts, tally};
        let (scheduler, mut conductor) = conductor_alone()?;
        // A world without copies, as the host's is at the birth of its track; its graph of
        // steps plays the commands of the tally.
        let types = tally::tally_registry().freeze()?;
        let mut world = World::new(&types, &facts::test_rules())?;
        world.insert_resource(crate::step::BoundaryCommands {
            registry: Arc::new(tally::tally_commands()),
            reader: tally::TALLY_READER,
        })?;
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.prints")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let track = conductor.add_track(&scheduler, spec, world, idle_graphs(&scheduler))?;
        let (copies, index) = copies(track);
        let lot = conductor.lot_home(track).ok_or("the lot of the track")?;
        lot.world.install_settings(copies, &index)?;
        conductor.open_boundary(track)?;
        let lot = conductor.lot_home(track).ok_or("the lot of the track")?;
        let history = lot.history.as_mut().ok_or("the history of the track")?;
        let shape = history.print_shape();
        let asks = history.follow(&lot.world);
        let mut services = NoServices;
        conductor.close(&scheduler, &mut services)?;
        Ok((shape, asks))
    }

    /// Copies installed after the birth of the main track, whose interval of the fingerprints
    /// asks a longer ring than the one its birth reserved: the opening of its boundary reserves
    /// it, off the frame, and the first version applied asks no lot of service for it.
    #[test]
    fn opening_a_boundary_reserves_the_ring_its_copies_ask() -> Outcome {
        let (shape, asks) = prints_after_the_opening(|track| {
            let mut registry = crate::step::tests::settings::TrialSettings::of(&[(
                "frame",
                crate::settings::FrameFingerprintSettings::DECL,
            )]);
            let _ = registry.written("frame.fingerprint.every_ticks", 1);
            let copies = registry.track_born(track, "prints");
            (copies, registry.decl_index().clone())
        })?;
        let (every, room) = shape.ok_or("the ring of the fingerprints")?;
        assert_eq!(every, 1, "the interval of the copies");
        assert!(
            room > NonZeroUsize::MIN,
            "a ring of one record, as at birth"
        );
        assert!(!asks, "the first version applied asks a lot of service");
        Ok(())
    }

    /// Copies without the interval of the fingerprints: the ring keeps the interval 0, the value
    /// of a game shipped, and its one record; no lot of service is asked.
    #[test]
    fn opening_a_boundary_without_the_interval_keeps_zero() -> Outcome {
        let (shape, asks) = prints_after_the_opening(|track| {
            let mut registry = crate::step::tests::settings::TrialSettings::new();
            let copies = registry.track_born(track, "prints");
            (copies, registry.decl_index().clone())
        })?;
        assert_eq!(
            shape,
            Some((0, NonZeroUsize::MIN)),
            "the interval 0, one record"
        );
        assert!(!asks, "copies without the interval ask a lot of service");
        Ok(())
    }

    /// A wait that calls `first` in its first sleep, with the deadline that sleep is given, and
    /// comes back at once, as woken: the time never passes in it. It then waits as the wait it
    /// wraps.
    struct WokenInItsFirstSleep<F> {
        inner: Box<dyn ConductorWaiter>,
        first: Option<F>,
    }

    impl<F: FnOnce(Option<Nanos>) + Send> ConductorWaiter for WokenInItsFirstSleep<F> {
        fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
            if let Some(first) = self.first.take() {
                first(deadline);
                return WakeCause::Woken;
            }
            self.inner.wait_until(deadline)
        }

        fn wake_handle(&self) -> WakeHandle {
            self.inner.wake_handle()
        }

        fn precision(&self) -> WaitPrecision {
            self.inner.precision()
        }

        fn lateness(&self) -> super::super::waiter::LatenessReader {
            self.inner.lateness()
        }
    }

    /// A stop asked while the loop sleeps ends it before another cycle: every cycle played was
    /// followed by its sleep, the last one the sleep the stop came in.
    #[test]
    fn a_stop_asked_in_a_sleep_plays_no_cycle_more() -> Outcome {
        let (scheduler, mut conductor) = conductor_alone()?;
        let stop = conductor.stop_handle();
        let placeholder = Box::new(ParkWaiter::new(
            scheduler.clock(),
            NanoDuration(0),
            NonZeroUsize::MIN,
        ));
        let wrapped = core::mem::replace(&mut conductor.waiter, placeholder);
        // Asked in the sleep, as another thread does while the conductor sleeps.
        conductor.waiter = Box::new(WokenInItsFirstSleep {
            inner: wrapped,
            first: Some(move |_: Option<Nanos>| stop.request()),
        });
        let mut services = NoServices;
        let _ = conductor.run(&scheduler, &mut services)?;
        let status = conductor.status();
        assert_eq!(
            status.waits, 1,
            "the loop slept once, and the stop came then"
        );
        assert_eq!(
            status.tally.cycles,
            status.waits + status.tally.sleeps_skipped,
            "no cycle after the sleep the stop came in: {status:?}"
        );
        conductor.close(&scheduler, &mut services)?;
        Ok(())
    }

    /// A facade that wants its next cycle by an instant.
    struct WantsACycleAt(Nanos);

    impl ServiceSource for WantsACycleAt {
        fn pending(&self, _track: TrackId) -> ServiceDemand {
            ServiceDemand::NONE
        }

        fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
            ServiceBundle::new(track, demand)
        }

        fn give_back(&mut self, _bundle: ServiceBundle) {}

        fn at_cycle_end(&mut self, _now: Nanos) -> Option<Nanos> {
            Some(self.0)
        }
    }

    /// The loop gives its wait the very instant asked of it: a loop that adds to it between its
    /// cycle and its wait, late by its own fault at each due, is seen here, without a bound on the
    /// time of the machine. How late the wait itself comes back is not looked at.
    #[test]
    fn the_wait_is_given_the_very_deadline_of_the_cycle() -> Outcome {
        let (scheduler, mut conductor) = conductor_alone()?;
        let stop = conductor.stop_handle();
        // The deadline given, 0 for none.
        let given = Arc::new(AtomicU64::new(0));
        let kept = Arc::clone(&given);
        conductor.waiter = Box::new(WokenInItsFirstSleep {
            inner: Box::new(ParkWaiter::new(
                scheduler.clock(),
                NanoDuration(0),
                NonZeroUsize::MIN,
            )),
            first: Some(move |deadline: Option<Nanos>| {
                kept.store(deadline.map_or(0, |due| due.0), Ordering::Relaxed);
                stop.request();
            }),
        });
        let due = scheduler
            .clock()
            .now()
            .saturating_add(NanoDuration::from_duration(FAR));
        let mut services = WantsACycleAt(due);
        let _ = conductor.run(&scheduler, &mut services)?;
        assert_eq!(conductor.status().waits, 1, "the loop waited once");
        assert_eq!(given.load(Ordering::Relaxed), due.0, "the deadline given");
        conductor.close(&scheduler, &mut services)?;
        Ok(())
    }

    /// A wait that tells each of its sleeps: the deadline it is given as it begins, what ended it
    /// as it returns. It sleeps `FAR` at most, so that a sleep nothing ends, late by its own fault,
    /// is told as ended by its deadline.
    struct TellsItsSleeps {
        inner: Box<dyn ConductorWaiter>,
        clock: MonotonicClock,
        begun: std::sync::mpsc::Sender<Option<Nanos>>,
        ended: std::sync::mpsc::Sender<WakeCause>,
    }

    impl ConductorWaiter for TellsItsSleeps {
        fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
            let _told = self.begun.send(deadline);
            let far = NanoDuration::from_duration(FAR);
            let bound = self.clock.now().saturating_add(far);
            let cause = self.inner.wait_until(earlier(deadline, bound));
            let _told = self.ended.send(cause);
            cause
        }

        fn wake_handle(&self) -> WakeHandle {
            self.inner.wake_handle()
        }

        fn precision(&self) -> WaitPrecision {
            self.inner.precision()
        }

        fn lateness(&self) -> super::super::waiter::LatenessReader {
            self.inner.lateness()
        }
    }

    /// What a loop told of its first sleep, `acted` played by another thread once it began: the
    /// deadline it was given, and what ended it. The loop is that of a conductor without a track,
    /// on a scheduler of `workers` of the frame and of service; it is stopped once it sleeps again.
    fn first_sleep_while(
        workers: (u32, u32),
        before: impl FnOnce(&Scheduler),
        acted: impl FnOnce(&Scheduler) + Send,
    ) -> Outcome<(Option<Nanos>, WakeCause)> {
        let mut config = t3dd_tasks::SchedulerConfig::for_tests(workers.0, workers.1);
        config.attached_participants_max = 0;
        // The loop alone may play a task of a frame: a worker of service would take it first.
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let (scheduler, attached, inner) = scheduler_of(&config)?;
        let (begun, sleeps) = std::sync::mpsc::channel();
        let (ended, ends) = std::sync::mpsc::channel();
        let waiter = Box::new(TellsItsSleeps {
            inner,
            clock: scheduler.clock(),
            begun,
            ended,
        });
        let mut conductor = FrameConductor::new(
            &FrameSettings::default(),
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )?;
        before(&scheduler);
        let stop = conductor.stop_handle();
        let told = std::thread::scope(|scope| {
            let elsewhere = &scheduler;
            let driver = scope.spawn(move || {
                let told = sleeps.recv_timeout(TEST_WAIT_LIMIT).ok().and_then(|given| {
                    acted(elsewhere);
                    let cause = ends.recv_timeout(TEST_WAIT_LIMIT).ok()?;
                    // Asleep again: what woke it is played.
                    let _again = sleeps.recv_timeout(TEST_WAIT_LIMIT).ok()?;
                    Some((given, cause))
                });
                stop.request();
                told
            });
            let ran = conductor.run(&scheduler, &mut NoServices);
            let told = driver.join().ok().flatten();
            ran.map(|_| told)
        })?;
        conductor.close(&scheduler, &mut NoServices)?;
        told.ok_or_else(|| "the loop never slept".into())
    }

    /// What wakes the loop of a conductor on `workers` of the frame and of service, no lot in
    /// flight, when another thread posts a task of `band` while it sleeps; the task is played
    /// before the loop sleeps again.
    fn wakes_for_a_task(workers: (u32, u32), band: Band) -> Outcome {
        let played = Arc::new(AtomicBool::new(false));
        let plays = Arc::clone(&played);
        let (_, cause) = first_sleep_while(
            workers,
            |_| {},
            move |scheduler| {
                let task = Box::new(move |_: &t3dd_tasks::TaskContext<'_>| {
                    plays.store(true, Ordering::Release);
                });
                let posted = scheduler.spawn_boxed(band, t3dd_tasks::TaskTraits::default(), task);
                assert!(posted.is_ok(), "the task was refused");
            },
        )?;
        assert_eq!(cause, WakeCause::Woken, "the task waited for the next wake");
        assert!(played.load(Ordering::Acquire), "the task was never played");
        Ok(())
    }

    /// A task of the service posted by another thread while the loop sleeps, without a worker of
    /// service, wakes the loop, which plays it (`task.service_workers = 0`). Fault caught: the
    /// loop asleep out of the sleepers of the service, which no post sees.
    #[test]
    fn a_task_of_service_posted_in_a_sleep_wakes_the_loop() -> Outcome {
        wakes_for_a_task((0, 0), Band::Service)
    }

    /// The same for a task of a frame posted out of a lot, without a worker of the frame
    /// (`task.frame_workers = 0`), whether the service has one or not: no lot in flight, the loop
    /// plays it. Faults caught: the loop asleep out of the sleepers of the frame; the loop that
    /// plays the work of the frame only beside a lot in flight.
    #[test]
    fn a_task_of_a_frame_posted_in_a_sleep_wakes_the_loop() -> Outcome {
        for workers in [(0, 0), (0, 1)] {
            for band in [Band::Urgent, Band::Frame] {
                wakes_for_a_task(workers, band)?;
            }
        }
        Ok(())
    }

    static NOTHING: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
        name: "frame_test.nothing",
        run: |_, _| {},
    };

    /// Arms on `scheduler` a timer due once at `due`, without tolerance.
    fn arm_at(scheduler: &Scheduler, due: Nanos) {
        let armed = scheduler.arm_timer(t3dd_tasks::TimerSpec {
            name: "frame_test.timer",
            module: t3dd_base::ModuleName("frame_test"),
            kind: &NOTHING,
            payload: t3dd_tasks::TaskPayload::default(),
            first_due: due,
            period: None,
            tolerance_ns: Some(0),
        });
        assert!(armed.is_ok(), "the timer was refused");
    }

    /// Without a worker of service, nobody else keeps time: the loop sleeps until the due of the
    /// next timer at most.
    #[test]
    fn the_loop_without_a_worker_of_service_sleeps_until_the_next_timer() -> Outcome {
        let due = AtomicU64::new(0);
        let (given, _) = first_sleep_while(
            (0, 0),
            |scheduler| {
                let far = NanoDuration::from_duration(FAR);
                let at = scheduler.clock().now().saturating_add(far);
                due.store(at.0, Ordering::Release);
                arm_at(scheduler, at);
            },
            // The loop let go: what ends its sleep is not looked at.
            |scheduler| arm_at(scheduler, scheduler.clock().now()),
        )?;
        assert_eq!(given, Some(Nanos(due.load(Ordering::Acquire))));
        Ok(())
    }

    /// A timer armed by another thread while the loop sleeps, due before the end of its sleep,
    /// wakes the loop, which counts its sleep again.
    #[test]
    fn a_timer_armed_in_a_sleep_wakes_the_loop() -> Outcome {
        let (_, cause) = first_sleep_while(
            (0, 0),
            |_| {},
            |scheduler| arm_at(scheduler, scheduler.clock().now()),
        )?;
        assert_eq!(
            cause,
            WakeCause::Woken,
            "the timer waited for the next wake"
        );
        Ok(())
    }

    /// The last workers of service taken away while the loop sleeps (`task.service_workers`
    /// written at 0): the loop is woken, and sleeps from then on among the sleepers of the
    /// service. Fault caught: the loop asleep on the count read before.
    #[test]
    fn the_workers_of_service_taken_away_in_a_sleep_wake_the_loop() -> Outcome {
        let (_, cause) = first_sleep_while(
            (0, 1),
            |_| {},
            |scheduler| {
                let mut config = t3dd_tasks::SchedulerConfig::for_tests(0, 0);
                config.attached_participants_max = 0;
                let applied = scheduler.apply(&config, &one_level_machine(TEST_CORES));
                assert!(applied.is_ok(), "the configuration was refused");
            },
        )?;
        assert_eq!(cause, WakeCause::Woken, "the loop sleeps on the old count");
        Ok(())
    }

    /// Fixed (test): the sleeps of a conductor counted for their allocations.
    const COUNTED_SLEEPS: u64 = 100;

    /// Its first sleeps made, a conductor allocates nothing to sleep: among the sleepers of
    /// each family without a worker, a deadline of the timers read, and with workers of both
    /// families.
    #[test]
    fn the_sleep_of_a_conductor_allocates_nothing() -> Outcome {
        for workers in [(0, 0), (0, 1), (1, 1)] {
            let mut config = t3dd_tasks::SchedulerConfig::for_tests(workers.0, workers.1);
            config.attached_participants_max = 0;
            let (scheduler, attached, waiter) = scheduler_of(&config)?;
            let mut conductor = FrameConductor::new(
                &FrameSettings::default(),
                waiter,
                attached,
                &scheduler,
                ConductorDrive::Owned,
            )?;
            let far = NanoDuration::from_duration(FAR);
            arm_at(&scheduler, scheduler.clock().now().saturating_add(far));
            let mut sleeps = |count: u64| {
                for _ in 0..count {
                    let now = conductor.clock.now();
                    let slept = conductor.sleep(&scheduler, &mut NoServices, Some(now));
                    assert!(slept.is_ok(), "the sleep was refused");
                }
                conductor.status.waits
            };
            // Warmed first: a turn that plays a task left from the start makes no sleep.
            let before = sleeps(COUNTED_SLEEPS);
            let mut after = 0;
            let counted =
                t3dd_base::test_support::allocations_of!(|| after = sleeps(COUNTED_SLEEPS));
            assert_eq!(after - before, COUNTED_SLEEPS, "with {workers:?} workers");
            assert_eq!(counted, 0, "with {workers:?} workers");
            conductor.close(&scheduler, &mut NoServices)?;
        }
        Ok(())
    }

    /// Fixed (test): the bound of the graphs retired of the scheduler of the test that replaces
    /// more graphs than it: few enough to fill at once.
    const RETIRED_MOST: u32 = 8;

    /// Replaces a graph more times than the list of the graphs retired holds, on a scheduler with
    /// workers of both families, a turn of the loop between two tries, after the conductor helped
    /// the service once, as at the start of a program: whether every replacement was accepted.
    /// `turn` plays the turn, at the instant given.
    fn replaces_past_the_list(
        drive: ConductorDrive,
        mut turn: impl FnMut(&mut FrameConductor, &Scheduler, Nanos) -> Outcome,
    ) -> Outcome<bool> {
        let mut config = t3dd_tasks::SchedulerConfig::for_tests(1, 1);
        config.graph.graphs_limit = RETIRED_MOST;
        let (scheduler, attached, waiter) = scheduler_of(&config)?;
        let mut conductor = FrameConductor::new(
            &FrameSettings::default(),
            waiter,
            attached,
            &scheduler,
            drive,
        )?;
        conductor.help_service(&scheduler)?;
        let slot = scheduler.reserve_graph_slot()?;
        let graph = || idle_graph(&scheduler, "frame_test.replaced_often");
        let mut accepted = 0;
        let all = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            while scheduler.install_graph(slot, graph()).is_ok() {
                accepted += 1;
                if accepted > 2 * RETIRED_MOST {
                    return true;
                }
            }
            let now = conductor.clock.now();
            assert!(turn(&mut conductor, &scheduler, now).is_ok(), "the turn");
            false
        });
        // The slot goes with the scheduler: released here, its graph may find the list full.
        conductor.close(&scheduler, &mut NoServices)?;
        Ok(all)
    }

    /// The conductor that helped the service once, at the start, holds no graph replaced back while
    /// both families have workers: more graphs are replaced than the list of the graphs retired
    /// holds (`task.graph_retired_full`). Fault caught: its player, which never plays again, keeps
    /// its place and says no more that its cache is clean.
    #[test]
    fn a_conductor_that_helped_once_holds_no_graph_back() -> Outcome {
        let all = replaces_past_the_list(ConductorDrive::Owned, |conductor, scheduler, now| {
            conductor.sleep(scheduler, &mut NoServices, Some(now))?;
            Ok(())
        })?;
        assert!(all, "the list of the graphs retired stays full");
        Ok(())
    }

    /// The same under a host that drives the conductor, which never sleeps of its own.
    #[test]
    fn a_conductor_driven_by_a_host_holds_no_graph_back() -> Outcome {
        let all = replaces_past_the_list(ConductorDrive::Host, |conductor, scheduler, now| {
            conductor.run_one_image(scheduler, &mut NoServices, now, None)?;
            Ok(())
        })?;
        assert!(all, "the list of the graphs retired stays full");
        Ok(())
    }

    /// Fixed (test): how long a task of the endless flow of service works before it posts the
    /// next.
    const FLOW_TASK: core::time::Duration = core::time::Duration::from_micros(20);
    /// Fixed (test): the deadline of a play the lot that came back must end long before.
    const FAR: core::time::Duration = core::time::Duration::from_secs(20);
    /// Fixed (test): how long a play of one slice may last on a machine other checks load, far
    /// above the slice of `frame.wait.play_slice_us` and far below `FAR`.
    const ONE_SLICE_AT_MOST: core::time::Duration = core::time::Duration::from_millis(500);

    /// Raised to end the endless flow of service of `a_flow_of_service_tasks_delays_no_return`.
    static FLOW_ENDS: AtomicBool = AtomicBool::new(false);

    /// A task of service that works a little, then posts the next, until `FLOW_ENDS`.
    fn flow(ctx: &t3dd_tasks::TaskContext<'_>, payload: t3dd_tasks::TaskPayload) {
        if FLOW_ENDS.load(Ordering::Acquire) {
            return;
        }
        std::thread::sleep(FLOW_TASK);
        let _ = ctx.spawn_fixed(&FLOW, payload, Band::Service);
    }

    static FLOW: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
        name: "frame_test.flow",
        run: flow,
    };

    /// The input of the lot of the test, which carries nothing.
    struct Back;

    impl RunInput for Back {
        fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
            self
        }
    }

    /// What the play of the test measured: one play without a deadline, one play to a far
    /// deadline while a lot comes back, and whether the lot came back.
    type Plays = (core::time::Duration, core::time::Duration, bool);

    /// A conductor without a worker of the frame nor of the service, and no place of attached
    /// thread (`task.attached_participants_max = 0`), attached on the calling thread, with its
    /// scheduler: what plays everything itself.
    fn conductor_alone() -> Outcome<(Scheduler, FrameConductor)> {
        let (scheduler, attached, waiter) = scheduler_alone()?;
        let conductor = FrameConductor::new(
            &FrameSettings::default(),
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )?;
        Ok((scheduler, conductor))
    }

    /// A scheduler without a worker nor a place of attached thread, the calling thread attached
    /// to it as the conductor's, and a wait on its clock: what `conductor_alone` and
    /// `board_conductor` make their conductor of.
    fn scheduler_alone() -> Outcome<(Scheduler, AttachedThread, Box<ParkWaiter>)> {
        let mut config = t3dd_tasks::SchedulerConfig::for_tests(0, 0);
        config.attached_participants_max = 0;
        scheduler_of(&config)
    }

    /// `scheduler_alone`, on a scheduler of `config`.
    fn scheduler_of(
        config: &t3dd_tasks::SchedulerConfig,
    ) -> Outcome<(Scheduler, AttachedThread, Box<ParkWaiter>)> {
        let topology = one_level_machine(TEST_CORES);
        let scheduler = Scheduler::start(config, &topology)?;
        let attached =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        let waiter = Box::new(ParkWaiter::new(
            scheduler.clock(),
            NanoDuration(0),
            NonZeroUsize::MIN,
        ));
        Ok((scheduler, attached, waiter))
    }

    /// A stage of the tests never due, drawn by the rule of transition by default.
    const UNSEEN: NeverDueStage = NeverDueStage(OutputRedraw::WhileAwake);

    /// The request of a stage named `name` never due, on an idle graph.
    fn unseen_request(scheduler: &Scheduler, name: &str) -> Outcome<StageRequest> {
        Ok(StageRequest {
            name: NameKey::new(name)?,
            stage: Box::new(UNSEEN),
            graph: idle_graph(scheduler, "frame_test.unseen"),
        })
    }

    /// A conductor of `settings` on a board of one place of activity per stage, a scheduler
    /// without worker: the conductor, its board and the scheduler.
    fn board_conductor(
        settings: &FrameSettings,
    ) -> Outcome<(Scheduler, FrameConductor, OutputBoard)> {
        let (scheduler, attached, waiter) = scheduler_alone()?;
        let board = OutputBoard::new(
            waiter.wake_handle(),
            scheduler.clock(),
            1,
            &OutputBoardSettings {
                activity_holders_max: 1,
                ..OutputBoardSettings::default()
            },
        );
        let conductor = FrameConductor::with_output_board(
            settings,
            waiter,
            attached,
            &scheduler,
            ConductorDrive::Owned,
            board.clone(),
        )?;
        Ok((scheduler, conductor, board))
    }

    /// A graph put in the desk of `board` for the stage at the place 0, of `generation`, without a
    /// lease: its case.
    fn graph_deposited(
        scheduler: &Scheduler,
        board: &OutputBoard,
        generation: u32,
    ) -> Outcome<u16> {
        let request = GraphRequest {
            output: OutputId(0),
            generation,
            graph: idle_graph(scheduler, "frame_test.replaced"),
        };
        let Ok(case) = board.graphs().deposit(request, board.requests()) else {
            return Err("the graph came back".into());
        };
        Ok(case)
    }

    /// The answer in the case `case` of the desk of the graphs of `board`, the case given back
    /// once final.
    fn graph_answer(board: &OutputBoard, case: u16) -> LeaseHold {
        board.graphs().read(&mut LeaseHold::Case(case))
    }

    /// A graph deposited for a stage gone never reaches the stage that took its place: refused by
    /// `frame.unknown_output`, the graph of the new stage kept. The request is put in the desk
    /// here: a lease alive keeps its stage, and one dropped cancels its request, so no module ends
    /// up with a generation past (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.9).
    #[test]
    fn a_graph_never_reaches_the_stage_that_took_the_place() -> Outcome {
        let (scheduler, mut conductor, board) = board_conductor(&FrameSettings::default())?;
        let mut now = conductor.time();
        let mut leases = Vec::new();
        for name in ["gone", "again"] {
            // The stage before leaves as its lease drops, and its place is taken again.
            leases.clear();
            let Ok(mut lease) = board.add_stage(unseen_request(&scheduler, name)?) else {
                return Err("the request came back".into());
            };
            now = now.saturating_add(NanoDuration(1));
            conductor.cycle(&scheduler, &mut NoServices, now)?;
            let StageState::Added { output, generation } = lease.state() else {
                return Err("the stage was not added".into());
            };
            leases.push(lease);
            assert_eq!(output, OutputId(0));
            assert_eq!(generation, u32::from(name == "again"));
        }
        let old = graph_deposited(&scheduler, &board, 0)?;
        now = now.saturating_add(NanoDuration(1));
        conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(
            graph_answer(&board, old),
            LeaseHold::Refused(super::super::codes::UNKNOWN_OUTPUT)
        );
        assert_eq!(
            conductor.output_graph_swaps(OutputId(0)),
            Some((0, false)),
            "the graph of the stage that took the place kept"
        );
        let new = graph_deposited(&scheduler, &board, 1)?;
        now = now.saturating_add(NanoDuration(1));
        conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert!(matches!(graph_answer(&board, new), LeaseHold::Added { .. }));
        assert_eq!(conductor.output_graph_swaps(OutputId(0)), Some((1, false)));
        Ok(())
    }

    /// Two graphs of one stage met by the conductor before the lease let the first go: the first
    /// answered `frame.output_graph_superseded`, the last exchanged, no case kept. The requests
    /// are put in the desk here: a lease lets its first graph go at once, and the conductor meets
    /// both only in between (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1.9).
    #[test]
    fn a_graph_met_with_the_one_after_it_is_superseded() -> Outcome {
        let (scheduler, mut conductor, board) = board_conductor(&FrameSettings::default())?;
        let now = conductor.time();
        let Ok(_lease) = board.add_stage(unseen_request(&scheduler, "window")?) else {
            return Err("the request came back".into());
        };
        conductor.cycle(&scheduler, &mut NoServices, now)?;
        let first = graph_deposited(&scheduler, &board, 0)?;
        let last = graph_deposited(&scheduler, &board, 0)?;
        let now = now.saturating_add(NanoDuration(1));
        conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(
            graph_answer(&board, first),
            LeaseHold::Refused(super::super::codes::OUTPUT_GRAPH_SUPERSEDED)
        );
        assert!(matches!(
            graph_answer(&board, last),
            LeaseHold::Added { .. }
        ));
        assert_eq!(conductor.output_graph_swaps(OutputId(0)), Some((1, false)));
        assert_eq!(conductor.graph_request_counts().in_flight, 0);
        Ok(())
    }

    /// A stage the lockstep cannot follow is refused, on both paths: taken out again, never
    /// counted nor said (`frame.output_added`, `frame.output_removed`), its place free; and, no
    /// stage ever kept, the start in lockstep is still refused.
    #[test]
    fn a_stage_the_lockstep_refuses_is_neither_counted_nor_said() -> Outcome {
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            ..FrameSettings::default()
        };
        let (scheduler, mut conductor, board) = board_conductor(&settings)?;
        let events = Arc::new(t3dd_command::test_support::test_registry(
            &[&crate::commands::FRAME_SET],
            Vec::new(),
        )?);
        assert!(board.send_events_to(Arc::clone(&events)));
        let (topics, mut sorter) = t3dd_command::test_support::listen(
            &events,
            &["frame.output_added", "frame.output_removed"],
            t3dd_command::SourceId::live(7),
        )?;
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.lockstep_refused")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let graphs = idle_graphs(&scheduler);
        let world = crate::step::tests::world(0)?;
        let _ = conductor.add_track(&scheduler, spec, world, graphs)?;
        // Through the board.
        conductor.refuse_next_ring = true;
        let Ok(mut lease) = board.add_stage(unseen_request(&scheduler, "by_board")?) else {
            return Err("the request came back".into());
        };
        let now = conductor.time();
        let cycled = conductor.cycle(&scheduler, &mut NoServices, now);
        assert_eq!(
            lease.state(),
            StageState::Refused(t3dd_settings::codes::OUT_OF_RANGE)
        );
        assert!(
            cycled.is_err_and(|error| error.code == super::super::codes::LOCKSTEP_NEEDS_OUTPUT),
            "no stage ever kept: the start in lockstep refused"
        );
        // Through the conductor.
        conductor.refuse_next_ring = true;
        let refused = conductor.add_output_stage(
            &scheduler,
            NameKey::new("by_conductor")?,
            Box::new(UNSEEN),
            idle_graph(&scheduler, "frame_test.unseen"),
        );
        assert!(refused.is_err_and(|error| error.code == t3dd_settings::codes::OUT_OF_RANGE));
        let status = conductor.status();
        assert_eq!(
            (
                conductor.stage_count(),
                status.events.stages_added,
                status.events.stages_removed
            ),
            (0, 0, 0),
            "nothing kept, nothing counted"
        );
        events.sort_events(&mut sorter);
        assert!(
            events.read_events(&topics, 0, usize::MAX).events.is_empty(),
            "nothing said"
        );
        // The place given back: the next stage takes it, and the start is no longer refused.
        let (output, _) = conductor.add_output_stage(
            &scheduler,
            NameKey::new("kept")?,
            Box::new(UNSEEN),
            idle_graph(&scheduler, "frame_test.unseen"),
        )?;
        assert_eq!(output, OutputId(0));
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        drop(lease);
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// The background refuses the task that frees the buffers given up: they are freed at once, on
    /// the thread of the conductor, and the journal says it.
    #[test]
    fn buffers_the_background_refuses_are_freed_and_said() -> Outcome {
        let mut config = t3dd_tasks::SchedulerConfig::for_tests(0, 0);
        config.attached_participants_max = 0;
        // The fewest the setting takes.
        config.boxed_task_slots = t3dd_tasks::Count::Set(64);
        let scheduler = Scheduler::start(&config, &one_level_machine(TEST_CORES))?;
        // No worker takes a task: the reserve of the tasks fills.
        let mut posts = 0;
        while drop_apart(&scheduler, ()).is_ok() {
            posts += 1;
            assert!(posts < 1_000_000, "the background refuses at last");
        }
        let account = t3dd_alloc::declare_account("test.frame.free_refused")?;
        let mut gone = GoneLanes::default();
        gone.add(&mut vec![t3dd_alloc::FrameBuffer::<u64>::new(account, 64)]);
        assert!(account.stats().reserved_bytes > 0);
        free_lanes_apart(&scheduler, gone.into_task());
        assert_eq!(account.stats().reserved_bytes, 0, "freed");
        assert_eq!(frame_lines("was freed on the conductor"), 1);
        Ok(())
    }

    /// The lines of the channel of the frame the journal holds with `text`, once drained.
    fn frame_lines(text: &str) -> usize {
        assert!(
            t3dd_journal::test_support::settle_within(t3dd_base::test_support::TEST_WAIT_LIMIT),
            "the journal was never drained"
        );
        t3dd_journal::test_support::count_after(0, Some(crate::CHANNEL), text).0
    }

    /// In lockstep, the last stage gone: the wait is said once. A stage the lockstep then
    /// refuses is taken out again without a word: the wait goes on, and no stage left.
    #[test]
    fn a_stage_refused_during_a_wait_says_nothing_more() -> Outcome {
        let settings = FrameSettings {
            clock_mode: ClockMode::Lockstep,
            ..FrameSettings::default()
        };
        let (scheduler, mut conductor, board) = board_conductor(&settings)?;
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.lockstep_wait")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused: false,
            role: TrackRole::Authority,
        };
        let graphs = idle_graphs(&scheduler);
        let world = crate::step::tests::world(0)?;
        let _ = conductor.add_track(&scheduler, spec, world, graphs)?;
        let Ok(lease) = board.add_stage(unseen_request(&scheduler, "waited")?) else {
            return Err("the request came back".into());
        };
        let now = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(conductor.stage_count(), 1, "the stage kept");
        let said = frame_lines(LAST_STAGE_LEFT);
        drop(lease);
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(conductor.stage_count(), 0, "the stage left");
        assert_eq!(frame_lines(LAST_STAGE_LEFT), said + 1, "the wait said");
        conductor.refuse_next_ring = true;
        let refused = conductor.add_output_stage(
            &scheduler,
            NameKey::new("refused")?,
            Box::new(UNSEEN),
            idle_graph(&scheduler, "frame_test.unseen"),
        );
        assert!(refused.is_err_and(|error| error.code == t3dd_settings::codes::OUT_OF_RANGE));
        assert_eq!(
            frame_lines(LAST_STAGE_LEFT),
            said + 1,
            "the refused stage says nothing"
        );
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// A variable step not allowed by the step a hold stops its track at is not planned: the real
    /// time it was to take stays for the next one. Fault caught: the time taken by a step planned,
    /// then cut to none, lost.
    #[test]
    fn a_variable_step_not_allowed_takes_no_time() -> Outcome {
        let (scheduler, mut conductor, _board) = board_conductor(&FrameSettings::default())?;
        let spec = TrackSpec {
            name: t3dd_collections::intern("frame_test.not_allowed")?,
            rate: Rate::whole(120),
            step_mode: StepMode::Variable,
            paused: false,
            role: TrackRole::Authority,
        };
        let graphs = idle_graphs(&scheduler);
        let world = crate::step::tests::world(0)?;
        let track = conductor.add_track(&scheduler, spec, world, graphs)?;
        let planned_to = |conductor: &FrameConductor| {
            let sim = conductor.tracks.get(track)?;
            Some((sim.clock.real_anchor().real, sim.clock.next_tick()))
        };
        let before = planned_to(&conductor).ok_or("the track")?;
        entry_in(&mut conductor.entries, track)
            .ok_or("its entry")?
            .group
            .stop = Some(before.1);
        let later = conductor
            .time()
            .saturating_add(NanoDuration(t3dd_base::NS_PER_SECOND));
        let _ = conductor.cycle(&scheduler, &mut NoServices, later)?;
        assert!(
            entry_in(&mut conductor.entries, track).is_some_and(|entry| entry.flight.is_none())
        );
        assert_eq!(planned_to(&conductor), Some(before));
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// What the journal says when the last stage leaves a lockstep.
    const LAST_STAGE_LEFT: &str = "the last output stage left";

    /// A read of the images of a stage takes the limits of the reads kept once for the whole
    /// history, as the copies said them last, even without a main track.
    #[test]
    fn a_read_of_images_takes_the_limits_kept_once() -> Outcome {
        /// Fixed (test): the most a read takes, as a copy would say it.
        const MOST: u32 = 5;
        let (scheduler, mut conductor, _board) = board_conductor(&FrameSettings::default())?;
        let (status, reader) = crate::commands::StatusBoard::new();
        conductor.set_status_board(Some(Box::new(status)));
        let registry = t3dd_command::test_support::test_registry(
            &[&crate::commands::FRAME_SET],
            vec![Box::new(reader)],
        )?;
        let _ = conductor.add_output_stage(
            &scheduler,
            NameKey::new("limited")?,
            Box::new(UNSEEN),
            idle_graph(&scheduler, "frame_test.unseen"),
        )?;
        let now = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(conductor.main_track(), None, "no main track");
        conductor
            .history_limits
            .follow(TrackId::from_raw(0), Some(MOST), Some(MOST));
        let refused = t3dd_command::test_support::result_now::<crate::commands::HistoryPage>(
            &registry,
            crate::commands::FrameHistoryReadCommand::NAME,
            r#"{"kind":"image","output":"limited","limit":6}"#,
        );
        assert!(
            // The bound said in the arguments of the message: `MOST`, never the declared one.
            refused
                .as_ref()
                .is_err_and(|said| said.contains("limit must be from 1")
                    && said.contains(&format!("slots: [{MOST},"))),
            "{refused:?}"
        );
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// The places given back keep within the room their making reserved: a removal never
    /// allocates for them, whatever the count of stages.
    #[test]
    fn free_places_keep_within_their_room() {
        let mut free = FreePlaces::default();
        let places: u16 = 64;
        for _ in 0..places {
            free.made(4);
        }
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            for place in 0..places {
                free.keep(4, place);
            }
        });
        assert_eq!(allocations, 0);
        assert_eq!(free.take(4), Some(places - 1), "the last given back first");
    }

    /// A stage removed while every spare list of returns is out in a lot owes them: the lists
    /// that come back pay, dropped rather than spare again, so that the spares never grow past
    /// the lists the owners need.
    #[test]
    fn the_lists_of_a_stage_removed_with_its_spares_out_are_owed() -> Outcome {
        let (scheduler, mut conductor, board) = board_conductor(&FrameSettings::default())?;
        let Ok(mut lease) = board.add_stage(unseen_request(&scheduler, "window")?) else {
            return Err("the request came back".into());
        };
        let now = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert!(matches!(lease.state(), StageState::Added { .. }));
        // Every spare out, as in a lot of service.
        let out: Vec<SettingsReturns> = core::mem::take(&mut conductor.spare_returns);
        let spares = out.len();
        assert!(spares >= 1);
        drop(lease);
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(conductor.stage_count(), 0);
        assert_eq!(conductor.returns_owed, 1, "its spare owed");
        // The lists back: the one owed dropped, the others spare again.
        for list in out {
            conductor.spare_back(list);
        }
        assert_eq!(conductor.returns_owed, 0, "paid");
        assert_eq!(conductor.spare_returns.len(), spares - 1);
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// A conductor that ends, closed or dropped, while a module deposits the request of a stage: the
    /// request is refused, never left waiting, whether the end falls before it enters the queue or
    /// after. Fault seen failing: the desk not read again once the request is in the queue.
    #[test]
    fn a_deposit_an_end_crosses_never_waits() -> Outcome {
        for dropped in [false, true] {
            for point in [Point::DeskOpen, Point::Deposited] {
                let (scheduler, conductor, board) = board_conductor(&FrameSettings::default())?;
                let request = unseen_request(&scheduler, "crossed")?;
                let late = unseen_request(&scheduler, "late")?;
                play_at(point, move || {
                    if dropped {
                        drop(conductor);
                    } else {
                        let closed = conductor.close(&scheduler, &mut NoServices);
                        assert!(closed.is_ok(), "the conductor closed");
                    }
                });
                let Ok(mut lease) = board.add_stage(request) else {
                    return Err("the request came back".into());
                };
                assert!(played());
                assert_eq!(
                    lease.state(),
                    StageState::Refused(super::super::codes::CONDUCTOR_CLOSED),
                    "{point:?}, dropped: {dropped}"
                );
                assert!(board.add_stage(late).is_err(), "given back after the end");
            }
        }
        Ok(())
    }

    /// Every place of a stage held, the conductor refuses the stage a module asks
    /// (`frame.output_places_full`), nothing of it kept; a place given back, the next one is
    /// added there
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5).
    #[test]
    fn a_full_table_of_places_refuses_the_add() -> Outcome {
        let (scheduler, mut conductor, board) = board_conductor(&FrameSettings::default())?;
        // The first place held by a stage of the conductor, every other one made held.
        let Ok(mut first) = board.add_stage(unseen_request(&scheduler, "first")?) else {
            return Err("the request came back".into());
        };
        let now = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert!(matches!(first.state(), StageState::Added { .. }));
        for _ in 1..=u16::MAX {
            assert!(board.take_place(None, None).is_some());
        }
        let Ok(mut refused) = board.add_stage(unseen_request(&scheduler, "refused")?) else {
            return Err("the request came back".into());
        };
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(
            refused.state(),
            StageState::Refused(super::super::codes::OUTPUT_PLACES_FULL)
        );
        assert_eq!(
            conductor.stage_count(),
            1,
            "the refused stage left nothing; the first stays"
        );
        assert_eq!(conductor.status().events.stages_added, 1);
        // Its place given back by the stage that leaves: the next stage takes it, one generation
        // higher.
        drop(first);
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(conductor.stage_count(), 0);
        let Ok(mut added) = board.add_stage(unseen_request(&scheduler, "added")?) else {
            return Err("the request came back".into());
        };
        let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
        assert_eq!(
            added.state(),
            StageState::Added {
                output: OutputId(0),
                generation: 1
            }
        );
        drop(added);
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// Stages of new names added and removed without end put no name past the conductor's bound in
    /// the table of names, which lets none go: past it (`frame.output.names_limit`) a stage is
    /// added all the same, its name not said; a name known keeps its number. Each name not kept is
    /// counted, the first alone said in the journal.
    #[test]
    fn stages_of_new_names_never_fill_the_table_of_names() -> Outcome {
        let settings = FrameSettings {
            output_names_limit: 1,
            ..FrameSettings::default()
        };
        let (scheduler, mut conductor, board) = board_conductor(&settings)?;
        let now = conductor.time();
        for (name, kept) in [
            ("names_bound_a", true),
            ("names_bound_b", false),
            ("names_bound_a", true),
            ("names_bound_c", false),
        ] {
            let Ok(mut lease) = board.add_stage(unseen_request(&scheduler, name)?) else {
                return Err("the request came back".into());
            };
            let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
            let StageState::Added { output, .. } = lease.state() else {
                return Err("the stage is added, its name kept or not".into());
            };
            let known = t3dd_collections::find_name(name).map(t3dd_collections::NameId::raw);
            assert_eq!(known.is_some(), kept, "{name}");
            assert_eq!(conductor.output_name(output), known, "{name}");
            drop(lease);
            let _ = conductor.cycle(&scheduler, &mut NoServices, now)?;
            assert_eq!(conductor.stage_count(), 0);
        }
        assert_eq!(conductor.status().events.stage_names_not_kept, 2);
        assert_eq!(frame_lines("names_bound_b"), 1, "the first said");
        assert_eq!(frame_lines("names_bound_c"), 0, "said once");
        let _ = conductor.close(&scheduler, &mut NoServices)?;
        Ok(())
    }

    /// The play of the test, on its own thread: a conductor alone (`conductor_alone`).
    fn plays_under_a_flow() -> Outcome<Plays> {
        let (scheduler, mut conductor) = conductor_alone()?;
        // Raised as it falls, a play that fails included: the flow ends.
        let flow_ends = Lift::releasing(&FLOW_ENDS);
        scheduler.spawn_fixed(&FLOW, t3dd_tasks::TaskPayload::default(), Band::Service)?;
        // Without a deadline: one slice, the flow left for the next cycle.
        let began = std::time::Instant::now();
        let left = conductor.play_alone(&scheduler, None)?;
        let alone = began.elapsed();
        assert!(left, "the flow is left for the next cycle");
        // A lot of the image launched on the conductor's port: its return ends the play long
        // before its deadline, the flow going on.
        let slot = scheduler.reserve_graph_slot()?;
        if scheduler
            .install_graph(slot, idle_graph(&scheduler, "frame_test.back"))
            .is_err()
        {
            return Err("the graph of the lot is not installed".into());
        }
        if conductor
            .attached
            .run_graph_owned(
                slot,
                Band::Frame,
                VersionBase::default(),
                Box::new(Back),
                conductor.port_id,
            )
            .is_err()
        {
            return Err("the lot was refused".into());
        }
        let far = NanoDuration::from_duration(FAR);
        let until = conductor.clock.now().saturating_add(far);
        let began = std::time::Instant::now();
        let _left = conductor.play_alone(&scheduler, Some(until))?;
        let to_the_return = began.elapsed();
        let back = conductor.port.take().is_some();
        drop(flow_ends);
        let _none_left = conductor.play_service_left(&scheduler)?;
        scheduler.release_graph_slot(slot)?;
        let mut services = NoServices;
        conductor.close(&scheduler, &mut services)?;
        Ok((alone, to_the_return, back))
    }

    /// Without a worker of the service, an endless flow of its tasks never holds the conductor:
    /// a play without a deadline lasts one slice of `frame.wait.play_slice_us`, and a lot that
    /// came back ends a play to a far deadline within a slice
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A34.11). The conductor's player takes the place the scheduler keeps for it,
    /// at `task.attached_participants_max = 0`. Bounded: a play held fails the test.
    #[test]
    fn a_flow_of_service_tasks_delays_no_return() {
        // Whatever happens, the flow ends, so that a play held lets its thread go.
        let flow_ends = Lift::releasing(&FLOW_ENDS);
        let (sent, got) = std::sync::mpsc::channel();
        let _player = std::thread::spawn(move || {
            let played = plays_under_a_flow().map_err(|error| error.to_string());
            let _sent = sent.send(played);
        });
        let played = got.recv_timeout(TEST_WAIT_LIMIT);
        drop(flow_ends);
        let (alone, to_the_return, back) = match played {
            Ok(Ok(plays)) => plays,
            Ok(Err(error)) => panic!("the play: {error}"),
            Err(_) => panic!("the play under a flow did not end within {TEST_WAIT_LIMIT:?}"),
        };
        assert!(back, "the lot came back");
        assert!(
            alone < ONE_SLICE_AT_MOST,
            "a play without a deadline lasted {alone:?}"
        );
        assert!(
            to_the_return < ONE_SLICE_AT_MOST,
            "the return waited {to_the_return:?} for the flow"
        );
    }

    /// Fixed (test): how long each task of `a_task_past_the_deadline_lets_no_slice_go` works,
    /// far past the deadline and the slice.
    const LONG_TASK: core::time::Duration = core::time::Duration::from_millis(2);
    /// Fixed (test): the deadline of the play, past one slice of `frame.wait.play_slice_us`
    /// (500 us by default) and before the end of one `LONG_TASK`.
    const PAST_ONE_SLICE: core::time::Duration = core::time::Duration::from_micros(600);
    /// Fixed (test): how many long tasks are posted, more than the play may take.
    const LONG_TASKS: usize = 4;

    /// How many long tasks ran.
    static LONG_PLAYED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A task of service that works `LONG_TASK`, then counts itself.
    fn long_task(_ctx: &t3dd_tasks::TaskContext<'_>, _payload: t3dd_tasks::TaskPayload) {
        std::thread::sleep(LONG_TASK);
        LONG_PLAYED.fetch_add(1, Ordering::AcqRel);
    }

    static LONG: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
        name: "frame_test.long",
        run: long_task,
    };

    /// The play of the test, on its own thread: how many long tasks the play to a deadline
    /// past one slice ran, then every task left played.
    fn plays_past_the_deadline() -> Outcome<usize> {
        let (scheduler, mut conductor) = conductor_alone()?;
        for _ in 0..LONG_TASKS {
            scheduler.spawn_fixed(&LONG, t3dd_tasks::TaskPayload::default(), Band::Service)?;
        }
        let past = NanoDuration::from_duration(PAST_ONE_SLICE);
        let until = conductor.clock.now().saturating_add(past);
        let left = conductor.play_alone(&scheduler, Some(until))?;
        let played = LONG_PLAYED.load(Ordering::Acquire);
        if !left {
            return Err("the play ended with nothing left".into());
        }
        let _none_left = conductor.play_service_left(&scheduler)?;
        let mut services = NoServices;
        conductor.close(&scheduler, &mut services)?;
        Ok(played)
    }

    /// A task that runs past the deadline lets no other slice go: the conductor reads its clock
    /// after each slice and gives back as soon as the deadline is past, before it plays another
    /// task
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A34.13). Deadline in 600 us, slice of 500 us, tasks of 2 ms: one task played.
    /// Bounded: a play held fails the test.
    #[test]
    fn a_task_past_the_deadline_lets_no_slice_go() {
        let (sent, got) = std::sync::mpsc::channel();
        let _player = std::thread::spawn(move || {
            let played = plays_past_the_deadline().map_err(|error| error.to_string());
            let _sent = sent.send(played);
        });
        let played = match got.recv_timeout(TEST_WAIT_LIMIT) {
            Ok(Ok(played)) => played,
            Ok(Err(error)) => panic!("the play: {error}"),
            Err(_) => panic!("the play past the deadline did not end within {TEST_WAIT_LIMIT:?}"),
        };
        assert_eq!(played, 1, "tasks played before the play gave back");
    }

    /// Raised to end the endless flow of `a_stop_ends_the_play_of_the_service_left`, apart from
    /// `FLOW_ENDS`, which another test raises.
    static ENDLESS_ENDS: AtomicBool = AtomicBool::new(false);

    /// A task of service that works a little, then posts the next, until `ENDLESS_ENDS`.
    fn endless(ctx: &t3dd_tasks::TaskContext<'_>, payload: t3dd_tasks::TaskPayload) {
        if ENDLESS_ENDS.load(Ordering::Acquire) {
            return;
        }
        std::thread::sleep(FLOW_TASK);
        let _ = ctx.spawn_fixed(&ENDLESS, payload, Band::Service);
    }

    static ENDLESS: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
        name: "frame_test.endless",
        run: endless,
    };

    /// The play of the test, on its own thread: the stop asked, then the play of the service
    /// left under an endless flow; whether it said that none was left.
    fn plays_the_service_left_on_a_stop() -> Outcome<bool> {
        let (scheduler, mut conductor) = conductor_alone()?;
        // Raised as it falls, a play that fails included: the flow ends.
        let endless_ends = Lift::releasing(&ENDLESS_ENDS);
        scheduler.spawn_fixed(&ENDLESS, t3dd_tasks::TaskPayload::default(), Band::Service)?;
        conductor.stop_handle().request();
        let none_left = conductor.play_service_left(&scheduler)?;
        drop(endless_ends);
        let _rest = conductor.play_service_left(&scheduler)?;
        let mut services = NoServices;
        conductor.close(&scheduler, &mut services)?;
        Ok(none_left)
    }

    /// The play of the service left looks at the stop between two slices: a stop asked ends it
    /// under an endless flow of service tasks, and it says that tasks are left
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A34.15).
    /// Bounded: a play held fails the test, and the flow then ends.
    #[test]
    fn a_stop_ends_the_play_of_the_service_left() {
        // Whatever happens, the flow ends, so that a play held lets its thread go.
        let endless_ends = Lift::releasing(&ENDLESS_ENDS);
        let (sent, got) = std::sync::mpsc::channel();
        let _player = std::thread::spawn(move || {
            let played = plays_the_service_left_on_a_stop().map_err(|error| error.to_string());
            let _sent = sent.send(played);
        });
        let played = got.recv_timeout(TEST_WAIT_LIMIT);
        drop(endless_ends);
        match played {
            Ok(Ok(none_left)) => assert!(!none_left, "a play the stop ended said none was left"),
            Ok(Err(error)) => panic!("the play: {error}"),
            Err(_) => panic!("the play of the service left did not end within {TEST_WAIT_LIMIT:?}"),
        }
    }

    /// Without a step nor a period, a refused lot waits for the next wake, by no deadline;
    /// with them, the shortest.
    #[test]
    fn a_refused_lot_without_a_step_nor_a_period_waits_for_a_wake() {
        let now = Nanos(1_000);
        assert_eq!(retry_at(now, None, None), Retry::OnWake);
        assert_eq!(some_duration(0), None);
        let step = some_duration(8);
        let period = some_duration(5);
        assert_eq!(retry_at(now, step, period), Retry::At(Nanos(1_005)));
        assert_eq!(retry_at(now, step, None), Retry::At(Nanos(1_008)));
        assert!(Retry::At(Nanos(1_005)).holds(now));
        assert!(!Retry::OnWake.holds(now));
    }

    /// The steps of an image come from the exact cadences, not from periods rounded to the
    /// nanosecond.
    #[test]
    fn steps_per_image_are_exact() {
        // 7 Hz under 1 Hz: the periods rounded give 1 000 000 000 / 142 857 142 > 7.
        assert_eq!(steps_per_image(Rate::whole(7), Rate::whole(1)), 7);
        assert_eq!(steps_per_image(Rate::whole(120), Rate::whole(60)), 2);
        assert_eq!(steps_per_image(Rate::whole(120), Rate::whole(144)), 1);
        assert_eq!(steps_per_image(Rate::whole(240), Rate::whole(144)), 2);
        let ntsc = |num| Rate::new(num, 1_001).unwrap_or(Rate::whole(1));
        assert_eq!(steps_per_image(ntsc(120_000), ntsc(60_000)), 2);
    }
}
