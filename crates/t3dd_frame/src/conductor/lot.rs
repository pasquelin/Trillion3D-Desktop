//! What a lot carries (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.6, §3.8): the owned input of
//! the lots of a track — steps and service — and of the images of an output stage. Each input
//! is boxed once, when its owner is born, and the box moves between the conductor and the
//! workers at each lot, without allocation; the nodes reach it in `&mut` through
//! `RunInput::as_any_mut`.

use core::any::Any;
use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ErrorCode, FrameIndex, NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::{InlineVec, SequencedRing};
use t3dd_command::{CallRecordEntry, CallSource, GlobalCommands};
use t3dd_ecs::change::{NodeSet, UnnamedWrites};
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_ecs::{AuthorityCheck, RoomToFree, World};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{PublishedCopies, SettingsEntry, SettingsPublisher};
use t3dd_tasks::{BoundGraph, RunInput, SuspensionMark};

use super::activity::OutputBoard;
use super::consumers::{ConsumerEntry, FeedScratch, LateChannel, LateFiller};
use super::mail::{
    RETURNS_PER_MAILBOX_SLOT, RouteEntry, ServiceDue, SettingsMailbox, SettingsReturns,
    SettingsRoute, exchange_room, reserve_total,
};
use super::output::{ImageRequest, OutputId};
use super::port::{FrameCompletionPort, LotKind, RetiredPort};
use super::service::ServiceBundle;
use super::waiter::WakeHandle;
use crate::cadence::{ImagePlacing, UNPLACED};
use crate::clock::{CatchupLimits, LotPlan, RateAnchor, SimClock, SimStep};
use crate::commands::{MainServiceCounts, TrackControl};
use crate::history::{HistoryWaits, ImageRecord, ImageShown};
use crate::idle::ImagesWanted;
use crate::interp::DisplayInstant;
use crate::publish::{FeedReport, FreeTask, PublishCursor};
use crate::ring::{FrameRing, FrameSlot, JoinRoom, RingOrder};
use crate::service::{BornTrack, RekeyLoad, ServiceHook, SettingsFanout};
use crate::step::{CLOCK_RELOADS, ClockWaits, TrackBoundary, Waiting};
use crate::track::{DatedQueue, FrameError, GROUP_TRACKS, GroupCheck};

/// Where the publication of a lot starts from, when it does not go on from its cursor. Both may
/// wait at once; the lot holds them in one field, so an ordinary lot reads one empty field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct PublishFrom {
    /// The resume of a run of publications the conductor repaired
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A21.4 (d)): node 1 gives it to the publication at the first step of the lot.
    /// Kept by a lot without a step for the next one.
    resume: Option<PublishCursor>,
    /// Where the last two steps of the lot publish from while a view is late, set by the
    /// conductor at each lot of steps (`FrameRing::late_since`): node 1 gives it to the
    /// publication at the last step but one, or at the only one.
    rejoin: Option<PublishCursor>,
}

impl PublishFrom {
    /// Whether it holds neither a resume nor a rejoin.
    #[inline]
    fn is_empty(&self) -> bool {
        self.resume.is_none() && self.rejoin.is_none()
    }
}

/// What the last step of a lot says of the track's sleep (§3.10), read by the conductor when
/// the lot comes back: decided by the closing node, node 10.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SleepRequest {
    /// The track stays awake.
    #[default]
    Awake,
    /// The track sleeps until something wakes it.
    Indefinitely,
    /// The track sleeps until the step given, at the latest.
    Until(TickIndex),
}

/// The owned input of the lots of a track, steps and service: its world, its clock's plan,
/// its dated queue, its slot, its mailbox and list of returns, and, for a service lot, what
/// the facade lends and what the main track's service carries.
pub struct TrackLot {
    kind: LotKind,
    notify: bool,
    track: TrackId,
    /// The world of the track: it moves with the lot, never shared.
    pub world: World,
    /// The steps of a lot of steps, decided by the track's clock; none in a service lot.
    pub plan: LotPlan,
    /// The clock of the step node 1 opened, as it wrote it: written at each step it opens,
    /// before any other node of that step runs, and what node 10 closes that step under.
    pub(crate) step_clock: SimClock,
    /// The dated queue of the track, moved in for the lot and back after it.
    pub queue: DatedQueue,
    /// The slot the steps of the lot are published in; none in a service lot.
    pub slot: Option<FrameSlot>,
    /// The buffers of versions waiting for the track: node 1 empties it at the first step of
    /// the lot, into the dated queue.
    pub mailbox: SettingsMailbox,
    /// The buffers the track applied, on their way back to the service.
    pub returns: SettingsReturns,
    /// What the last step of the lot says of the track's sleep.
    pub sleep: SleepRequest,
    /// Set by a node of a lot of steps when the track needs its service lot before its next
    /// steps (global commands accepted at its boundary, a graph to install).
    pub wants_service: bool,
    /// Set by the conductor when a lot of service came back with a mode of authority its world
    /// still waits for, or with a graph of steps kept: its service is asked again, but leaves
    /// only once the retry of the track is due.
    pub(crate) wait_retry: bool,
    /// Whether the facade was told the reload of the types its world waits for: node 1 asks a lot of
    /// service for a reload the facade does not know yet, once.
    pub(crate) types_told: bool,
    /// What a service lot carries; empty in a lot of steps.
    pub service: ServiceLoad,
    /// The state of the boundary of the track: the table of its commands, the history of its
    /// documents, the hook of its boundary, and what node 1 read of its settings.
    pub boundary: TrackBoundary,
    /// Where the publication of the lot starts from, when it does not go on from its cursor: a
    /// resume or a rejoin (`PublishFrom`). One field, empty in an ordinary lot, the only one
    /// node 1 reads there
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A38.2 (e), (k), S10).
    publish_from: Option<PublishFrom>,
    /// Set by the conductor on the first lot of steps after the track was resumed from a pause
    /// (`SimTrack::resume`) or woken by the loop (`Rest::wake`): the steps the sleep would have
    /// skipped end there, since either wakes an asleep track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A13.99 (b), A63).
    pub(crate) resumed: bool,
    /// The steps of a turn of its clock in lockstep, set by the conductor at each lot of steps;
    /// 0 in the other modes. Under `frame.idle.verify`, an asleep track in lockstep plays whole
    /// the turn that holds its deadline: the steps the sleep would have skipped end at its first.
    pub(crate) turn_steps: u32,
    /// At a variable step, what its deadlines need of the images of the master, set by node 10
    /// at the end of the last step of the lot (`SleepRule::images_wanted`); `ImagesWanted::None`
    /// at a fixed step. Nothing for a lot whose variant does not decide the sleep, or that never
    /// closed its last step: the conductor keeps what the lot before said; it is emptied at the
    /// launch of each lot of steps.
    pub(crate) images_wanted: Option<ImagesWanted>,
    /// Under `frame.idle.verify`, the systems that wrote in a step the sleep would have
    /// skipped, filled by node 10 before it closes the step (`World::writers_in`): its room
    /// reserved for the nodes of each graph of steps installed for the track
    /// (`reserve_writers`), never taken during a step.
    pub(crate) writers: NodeSet,
    /// The nodes `writers` has room for.
    writers_room: u32,
    /// Under `frame.idle.verify`, what wrote in that step without naming a system, by cause
    /// (`World::unnamed_writes_in`), read by node 10 with `writers`.
    pub(crate) unnamed: UnnamedWrites,
    /// The cell of control of the track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A14.121):
    /// what the conductor tells the handlers of `frame.pause`, `frame.step` and
    /// `frame.resume`, the order they leave, and the ends node 1 gives back. Node 1 lends it to the
    /// handlers of its boundary.
    pub control: TrackControl,
    /// The writer of the history of the steps of the track, set when the track is born
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A17.157
    /// (b)).
    pub(crate) history: Option<crate::history::StepHistory>,
    /// The systems present that kept the track awake at the last decision of node 10, filled
    /// again only when they change
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    /// (a)).
    pub(crate) awake_by: crate::idle::AwakeBy,
    /// The systems suspended after a panic, as node 10 of its last step read them: changed since,
    /// they wake the track asleep (`SleepRule::follow_suspensions`).
    pub(crate) suspensions: Option<SuspensionMark>,
    /// The lanes the publication of its steps keeps ready
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// `010-reglages.md` A71): marked by node 10 of each step, brought down by the trim of its lot of
    /// service, off the steps.
    pub(crate) reserves: crate::publish::PublishReserves,
    /// The publication of the graph of steps the track last published by, held by node 10:
    /// what the trim of its lot of service brings the cases of (`PublishFeed::bring_cases`).
    pub(crate) publication: Option<std::sync::Arc<crate::publish::PublishFeed>>,
    /// The rows the steps of the track published sheared, since its birth: node 10 adds what
    /// its round counted, only when a part counted one
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`, A21.17).
    pub(crate) sheared_rows: u64,
}

impl TrackLot {
    /// The input of the lots of `track`, with its `world` and the state of its boundary
    /// `boundary`, a mailbox of `mailbox_slots` places and a list of returns of twice as many,
    /// reserved now.
    pub(crate) fn new(
        track: TrackId,
        world: World,
        boundary: TrackBoundary,
        anchor: RateAnchor,
        step: SimStep,
        mailbox_slots: usize,
    ) -> Self {
        Self {
            kind: LotKind::Step,
            notify: true,
            track,
            world,
            plan: LotPlan::none(TickIndex(0), anchor, step),
            step_clock: SimClock::default(),
            queue: DatedQueue::new(),
            slot: None,
            mailbox: SettingsMailbox::new(mailbox_slots),
            returns: SettingsReturns::new(mailbox_slots.saturating_mul(RETURNS_PER_MAILBOX_SLOT)),
            sleep: SleepRequest::Awake,
            wants_service: false,
            wait_retry: false,
            types_told: false,
            service: ServiceLoad::default(),
            boundary,
            publish_from: None,
            resumed: false,
            turn_steps: 0,
            images_wanted: None,
            writers: NodeSet::default(),
            writers_room: 0,
            unnamed: UnnamedWrites::default(),
            control: TrackControl::default(),
            history: None,
            awake_by: crate::idle::AwakeBy::default(),
            suspensions: None,
            reserves: crate::publish::PublishReserves::default(),
            publication: None,
            sheared_rows: 0,
        }
    }

    /// Room in `writers` for the ranks of a graph of steps of `nodes` nodes, installed for the
    /// track: taken off the steps, when the graph is installed, only if the room is short.
    pub(crate) fn reserve_writers(&mut self, nodes: u32) {
        if nodes > self.writers_room {
            self.writers = NodeSet::for_graph(crate::step::STEP_GRAPH, nodes);
            self.writers_room = nodes;
            self.control.idle.reserve(nodes);
        }
    }

    /// Whether the track asks for its lot of service, for any reason.
    #[inline]
    pub(crate) fn asks_service(&self) -> bool {
        asks_service(self.wants_service, self.wait_retry)
    }

    /// The track of the lot.
    #[inline]
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// Whether it is a lot of steps or of service.
    #[inline]
    pub fn kind(&self) -> LotKind {
        self.kind
    }

    /// Whether its end wakes the conductor.
    #[inline]
    pub(crate) fn notify(&self) -> bool {
        self.notify
    }

    /// Whether the lot carries the resume of a run of publications: what the tests read.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn carries_resume(&self) -> bool {
        self.resume_waits()
    }

    /// Whether the lot carries the resume of a run of publications not given yet.
    #[inline]
    pub(crate) fn resume_waits(&self) -> bool {
        self.publish_from.is_some_and(|from| from.resume.is_some())
    }

    /// Adds `resume` to the resume the lot carries (`PublishCursor::merge`): a lot without a
    /// step keeps it for the next one.
    pub(crate) fn add_resume(&mut self, resume: PublishCursor) {
        let from = self.publish_from.get_or_insert_default();
        from.resume = Some(PublishCursor::merge(from.resume, resume));
    }

    /// Sets the resume the lot carries to `resume`, in place of any: what the tests write.
    #[cfg(test)]
    pub(crate) fn set_resume(&mut self, resume: PublishCursor) {
        self.publish_from.get_or_insert_default().resume = Some(resume);
    }

    /// Sets where the last two steps of the lot publish from while a view is late
    /// (`FrameRing::late_since`), at each lot of steps; `None` when no view is late. A resume
    /// the lot carries stays.
    #[inline]
    pub(crate) fn set_rejoin(&mut self, rejoin: Option<PublishCursor>) {
        match (self.publish_from.as_mut(), rejoin) {
            (Some(from), _) => {
                from.rejoin = rejoin;
                if from.is_empty() {
                    self.publish_from = None;
                }
            }
            (None, Some(_)) => {
                self.publish_from = Some(PublishFrom {
                    resume: None,
                    rejoin,
                });
            }
            (None, None) => {}
        }
    }

    /// Node 1, at a step of a lot that carries a `PublishFrom`: takes its resume, and its rejoin
    /// when `rejoin_due`, the step being the last but one or the only one. The field is emptied
    /// once both are taken.
    #[cold]
    #[inline(never)]
    pub(crate) fn take_publish_from(
        &mut self,
        rejoin_due: bool,
    ) -> (Option<PublishCursor>, Option<PublishCursor>) {
        let Some(from) = self.publish_from.as_mut() else {
            return (None, None);
        };
        let resume = from.resume.take();
        let rejoin = if rejoin_due { from.rejoin.take() } else { None };
        if from.is_empty() {
            self.publish_from = None;
        }
        (resume, rejoin)
    }

    /// Whether the lot carries a resume or a rejoin: one test, what an ordinary lot reads.
    #[inline]
    pub(crate) fn publishes_from(&self) -> bool {
        self.publish_from.is_some()
    }

    /// Sets what the next lot is, and whether its end wakes the conductor.
    #[inline]
    pub(crate) fn prepare(&mut self, kind: LotKind, notify: bool) {
        self.kind = kind;
        self.notify = notify;
    }
}

impl core::fmt::Debug for TrackLot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TrackLot")
            .field("kind", &self.kind)
            .field("track", &self.track)
            .field("plan", &self.plan)
            .field("mailbox", &self.mailbox.len())
            .field("returns", &self.returns.len())
            .finish_non_exhaustive()
    }
}

impl RunInput for TrackLot {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn step_mark(&self) -> u64 {
        self.plan.first.0
    }
}

/// What a service lot carries besides the world: lent by the facade, given back on return.
#[derive(Default)]
pub struct ServiceLoad {
    /// What the facade lends the lot for its track (`ServiceSource::take`).
    pub bundle: Option<ServiceBundle>,
    /// The graph of steps the lot bound (node S6): installed by the conductor on return,
    /// before the next lot of the track.
    pub next_step_graph: Option<BoundGraph>,
    /// The graph of service the lot bound (node S6): installed by the conductor on return,
    /// before the next lot of the track.
    pub next_service_graph: Option<crate::service::ServiceGraph>,
    /// The tracks node S2 made, which the conductor adds at their place, paused.
    pub born: Vec<BornTrack>,
    /// The reload of the clock of the track the conductor keeps waiting: node S6 gives its world
    /// the facts of its step and reserves its ring.
    pub clock_reload: Option<ClockReload>,
    /// The ring node S6 reserved for the reload: put in place once the slots of the ring
    /// before are home.
    pub new_ring: Option<FrameRing>,
    /// The free slots of the track, lent by its ring to a lot of service whose demand carries the
    /// trim where memory given back returns to the system (`FrameRing::lend_free`): node S5 gives
    /// back the room of their lanes above their need, on the worker; the conductor takes them
    /// back on the return. Empty in every other lot; without room, but after a lot that trimmed
    /// while the ring grew (`FrameRing::take_back_lent`): the list keeps its room then, never
    /// given back on the thread of the conductor, until the next lot that trims takes it.
    pub trim_slots: Vec<FrameSlot>,
    /// The room of the joins of the track (`JoinRoom`), lent with the free slots to a lot of
    /// service that trims (`FrameRing::lend_room`): node S5 gives it all back below the whole
    /// share, on the worker. Empty in every other lot.
    pub(crate) join_room: JoinRoom,
    /// Whether the lot gives back the memory a peak of publication took (`PeakWatch`): node S5
    /// trims the lanes of the publication alone, unless its demand carries the whole trim, and
    /// lets it down.
    pub(crate) after_peak: bool,
    /// The task that frees the buffers node S5 gave up in that lot, made by that node: the
    /// conductor posts it to the background on the return and allocates nothing, so that the steps
    /// that wait for the lot never wait for the system to take a large room back.
    pub(crate) gone: Option<FreeTask>,
    /// The mode of authority the world waits for, as node S6 read it.
    pub authority_waiting: Option<AuthorityCheck>,
    /// The costs of the propagation measured on this machine: given to each track born in the
    /// lot, and to the world of the track when `costs_due` says so; `None` with `costs_due`, they
    /// are taken back from the world, which goes back to its propagation in series.
    pub costs: Option<PropagationCosts>,
    /// Whether node S6 gives `costs` to the world of the track, or takes them back when `costs`
    /// is `None`: the measure changed since its world last took one.
    pub costs_due: bool,
    /// The state of the main track's settings service; only in the main track's service lot.
    pub main: Option<Box<MainServiceLoad>>,
    /// What the nodes of the lot did, each adding its own count: set to zero at the launch,
    /// read by the conductor on the return. Zero: the lot ran for nothing
    /// (`ConductorStatus::service_lots_idle`).
    pub progress: u32,
    /// In a lot launched for the check of a group (`ServiceDemand::GROUP_CHECK`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A17.153): the lots of the other tracks of the group, lent by the conductor
    /// and given back to their tracks on the return; empty in any other lot.
    pub(crate) group_lots: InlineVec<Box<dyn RunInput>, { GROUP_TRACKS - 1 }>,
    /// In that lot, the check of the group, taken from the table of the groups and given back
    /// on the return: used by one thread at a time.
    pub(crate) group_check: Option<Box<dyn GroupCheck>>,
    /// Set by the conductor on a lot that leaves while the slot of the graph of steps of the track
    /// is empty and calls wait for it: the lot plays them (`play_calls`), since no lot of steps
    /// can; taken on the return, with the order of control they left.
    pub(crate) plays_calls: bool,
    /// Whether the track plays no step, paused or asleep, as its lot of service leaves: node S6
    /// says the events of its structure, which node 1 of its next step says otherwise
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.3).
    pub(crate) tells_structure: bool,
    /// Set by the conductor when the lot of service before failed: the head node gives the answers
    /// node S6 gives otherwise, so that a lot that fails at each try answers all the same.
    pub(crate) answers_first: bool,
    /// The graph of steps of a mode of authority the scheduler refused, with the code of the
    /// refusal, replaced by the one the lot carries: node S6 lets it go before it sets the mode of
    /// the new one. A lot that does not reach node S6, or does not leave, gives it back to the
    /// conductor, which keeps it still.
    pub(crate) superseded_graph: Option<(BoundGraph, ErrorCode)>,
    /// What node S0 found; none where no node S0 ran.
    pub(crate) group_verdict: Option<Result<(), FrameError>>,
    /// The reserve anew of the rings of the history of the track the conductor asks: node S6
    /// reserves them (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8).
    pub(crate) history_reserve: Option<HistoryReserve>,
    /// The graphs of the track beside its graph of steps and its graph of service, as the lot
    /// leaves: a reload of the types brings each of them again.
    pub(crate) more_graphs: usize,
    /// The new keys node S6 prepared for the reload its world waits for, and what the lot of rekey
    /// exchanges and binds; none in any other lot.
    pub(crate) rekey: Option<Box<RekeyLoad>>,
}

impl ServiceLoad {
    /// Hands `room`, what a node of the lot gave up (the trim of the modules), to the worker of
    /// the background that frees what node S5 gave up, after it: the lot frees nothing of it, nor
    /// of the task node S5 made, which the new task holds and runs first. One box made, off the
    /// steady state; nothing for an empty `room`.
    pub fn free_apart(&mut self, room: RoomToFree) {
        if room.is_empty() {
            return;
        }
        let before = self.gone.take();
        self.gone = Some(Box::new(move |context| {
            if let Some(before) = before {
                before(context);
            }
            drop(room);
        }));
    }
}

/// A reserve anew of the rings of the history of a track, made by node S6 of its lot of
/// service, off the steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HistoryReserve {
    /// The reserve of the conductor it is made for.
    pub(crate) generation: u64,
    /// Whether the track owes that reserve (a new span): its rings are reserved anew even at
    /// the size they hold. Otherwise it is asked for the rate of the track alone.
    pub(crate) owed: bool,
    /// The steps its ring of steps holds for `frame.history.span_ms` at the rate the track runs.
    pub(crate) steps: core::num::NonZeroUsize,
    /// The steps at the rate of the reload of the clock the lot carries, when that rate is
    /// another: taken when node S6 takes the reload, in the same lot.
    pub(crate) steps_reloaded: Option<core::num::NonZeroUsize>,
    /// The steps the ring holds: before node S6, those it held; after, those it holds.
    pub(crate) held: Option<core::num::NonZeroUsize>,
    /// Whether node S6 made it.
    pub(crate) done: bool,
}

/// The rings of images the lot of service of the main track reserves anew for the stages (node
/// S6), and those the stages gave back, dropped there at the next lot: no ring is reserved nor
/// dropped on the thread of the conductor.
#[derive(Default)]
pub(crate) struct ImageRings {
    /// The reserve of the conductor they are made for.
    pub(crate) generation: u64,
    /// The records of each ring and how many to reserve, as the conductor asks at the launch.
    pub(crate) wanted: Option<(core::num::NonZeroUsize, usize)>,
    /// The rings reserved, which the conductor hands to the stages on the return.
    pub(crate) fresh: Vec<SequencedRing<ImageRecord>>,
    /// The rings the stages gave back: node S6 drops them, and keeps room for as many as it
    /// reserves.
    pub(crate) retired: Vec<SequencedRing<ImageRecord>>,
}

impl ImageRings {
    /// Node S6: the rings given back dropped, those asked reserved. Off the steps; a test of an
    /// `Option` when none is asked.
    pub(crate) fn reserve(&mut self) -> bool {
        self.retired.clear();
        let Some((records, count)) = self.wanted.take() else {
            return false;
        };
        self.fresh.clear();
        self.fresh
            .extend((0..count).map(|_| SequencedRing::new(records)));
        self.retired.reserve(count);
        true
    }
}

/// The port of end the lot of service of the main track reserves for a new `frame.tracks.limit`
/// (node S6), and what the conductor gives back to be dropped there: no port, nor the list of
/// the ports replaced, is reserved or dropped on the thread of the conductor.
#[derive(Default)]
pub(crate) struct PortOrder {
    /// The order of the conductor it is made for.
    pub(crate) generation: u64,
    /// The lots the port holds and the wake of the conductor, as the conductor asks at the
    /// launch.
    pub(crate) wanted: Option<(NonZeroUsize, WakeHandle)>,
    /// The places the list of the ports replaced needs, as the conductor asks with the port.
    pub(crate) retired_places: usize,
    /// The port reserved, which the conductor takes on the return.
    pub(crate) fresh: Option<Arc<FrameCompletionPort>>,
    /// An empty list of the ports replaced, of `retired_places` places at least: the conductor
    /// takes it in exchange for its own, full, and gives its own back here.
    pub(crate) retired_room: Vec<RetiredPort>,
    /// A port the conductor let go, or one made for an order it no longer holds: dropped by
    /// node S6.
    pub(crate) dropped: Option<Arc<FrameCompletionPort>>,
    /// A port replaced, unregistered once its lots all came back, given at the launch: dropped by
    /// node S6, the lot asked for it.
    pub(crate) released: Option<Arc<FrameCompletionPort>>,
}

impl PortOrder {
    /// Node S6: what the conductor gave back dropped, the port asked reserved, with room for the
    /// list of the ports replaced. Off the steps; a test of three `Option`s when none is asked.
    /// Whether a port was reserved; a port replaced dropped is counted as the lot leaves.
    pub(crate) fn reserve(&mut self) -> bool {
        drop(self.dropped.take());
        drop(self.released.take());
        let Some((capacity, wake)) = self.wanted.take() else {
            return false;
        };
        self.fresh = Some(Arc::new(FrameCompletionPort::new(capacity, wake)));
        if self.retired_room.capacity() < self.retired_places {
            self.retired_room = Vec::with_capacity(self.retired_places);
        }
        true
    }
}

/// What the clock of a track changes at its service point: the bounds
/// of catching up and the steps per image read from its settings, the nominal step its world
/// counts in, whether the steps the track tolerates late changed (the facts of the world are
/// given again) and, when the steps pending changed, the shape of the ring that holds them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ClockReload {
    /// The new bounds of catching up.
    pub limits: CatchupLimits,
    /// The new steps per image in lockstep.
    pub substeps: u32,
    /// The rate the clock takes (`frame.sim.rate_hz`), its own when it does not change.
    pub rate: t3dd_base::Rate,
    /// Whether `max_backlog_ticks` or the rate changed: node S6 gives the world the facts of its
    /// step.
    pub facts: bool,
    /// The slots of the ring to reserve for the new `max_pending_ticks`, and their order;
    /// none when it did not change.
    pub ring: Option<(usize, RingOrder)>,
    /// Whether node S6 took it: the world gave its facts and the ring was reserved. A reload
    /// refused stays waiting, and goes again with the next lot of service of the track.
    pub done: bool,
}

impl ClockReload {
    /// The nominal step of the track, at `rate`.
    #[inline]
    pub fn step(&self) -> NanoDuration {
        NanoDuration(SimStep::of_rate(self.rate).duration_ns)
    }
}

/// The state of the service of the main track, kept by the conductor between two of its
/// service lots and moved into each: the settings service, the global ring of
/// the record of calls, the route of the next version, the lists of returns of the tracks and
/// stages at home, the first step not planned of each track, and the deadline the lot gives
/// back. Filled and used by the nodes of service; the conductor only moves it.
pub struct MainServiceLoad {
    /// The settings service, boxed: a lot moves its pointer, never the structure.
    pub settings: Option<Box<SettingsService>>,
    /// The ring of the global commands of the record of calls.
    pub global_record: Option<SequencedRing<CallRecordEntry>>,
    /// What node S2 holds of its own from one pass to the next (`Registry::open_global`).
    pub global: Option<GlobalCommands>,
    /// The source the settings service calls `setting.user.save` by, at node S1.
    pub saves: Option<CallSource>,
    /// The hook told of each buffer node S2 deposits for a track; none for a host alone.
    pub fanout: Option<Box<dyn SettingsFanout>>,
    /// The route of the buffers of the version the lot publishes.
    pub route: SettingsRoute,
    /// The lists of returns of the tracks and stages at home, exchanged for empty ones at
    /// launch: node S1 gives their buffers back to the service.
    pub returned: Vec<SettingsReturns>,
    /// For each place of the table of the tracks (a track's identity is its place), the first
    /// step not planned when the lot left: its next step at home, the step after its lot in
    /// flight, step 0 for a track born in the lot.
    pub first_unplanned: Vec<TickIndex>,
    /// The deadline of the service of the main track, written at node S6: the nearer of the
    /// deadline of the settings service and of the due of service of the modules
    /// (`modules_due`).
    pub due: ServiceDue,
    /// The nearest due of service of the modules (`ModuleHost::service_due`): written by node S3
    /// at each lot of the main track, `None` in a lot that came without the host of the
    /// modules; read by node S6, which writes `due` at the nearer of the deadline of the
    /// settings service and it. `None` at creation, and while no node S3 writes it.
    pub modules_due: Option<Nanos>,
    /// The hook of the service lot: the swap of the game code, between two steps.
    pub hook: Option<ServiceHook>,
    /// The board of the outputs of the conductor, lent to the modules installed in the lot
    /// (`ServiceContext::output`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` A24.4).
    pub output: Option<OutputBoard>,
    /// The counts of the main service, read by `frame.status`: the swaps of the game code the
    /// hook made, failed or let pass their cap, written by the hook; the lots whose node S2
    /// ended past the budget, what the last one took up to node S2 and the readings of the
    /// budget, written by nodes S1 and S2.
    pub counts: MainServiceCounts,
    /// The entries of the settings service that come from no command, as the facade gives
    /// them (`ServiceSource::settings_entries`): node S1 pushes them; one the full queue
    /// refuses waits for the next lot.
    pub entries: Vec<SettingsEntry>,
    /// The list node S1 keeps the entries the full queue refuses in, then changes places with
    /// `entries`, each keeping its room: empty and untouched while nothing is refused.
    pub(crate) entries_spare: Vec<SettingsEntry>,
    /// The rings and clocks the conductor said reloaded (`Reloaded`), in exchange for its own
    /// list when the lot leaves: node S1 pushes them before `entries` and leaves it empty.
    pub(crate) reloaded: Vec<SettingsEntry>,
    /// When the lot began, as node S1 read it, and its budget: the nominal step of the main
    /// track divided by `frame.service.budget_fraction`.
    pub budget: LotBudget,
    /// The nominal step the budget was last read for, in nanoseconds: another step reads it
    /// again.
    pub(crate) budget_step_ns: u64,
    /// The waits of the settings of the clock of each track for the reload of its ring or of its
    /// clock that began, changed or ended in the series, as node S2 read them: the conductor
    /// follows them for the next lot of service of the track. Empty in general.
    pub(crate) clock_waits: Vec<(TrackId, ClockWaits)>,
    /// The waits of `frame.history.span_ms` and `frame.history.image_rate_ceiling_hz` for the
    /// reload of the rings of the history that began, changed or ended in the series, as node S2
    /// read them: the conductor follows them.
    pub(crate) history_waits: HistoryWaits,
    /// The wait of `frame.tracks.limit` for the reload of the port of end that began, changed or
    /// ended in the series, as node S2 read it: the conductor follows it.
    pub(crate) limit_wait: Waiting<u16>,
    /// The rings of images node S6 reserves anew for the stages.
    pub(crate) image_rings: ImageRings,
    /// The port of end node S6 reserves for a new `frame.tracks.limit`.
    pub(crate) port_order: PortOrder,
    /// The tracks the conductor removed since the last lot of the main track, in exchange for its
    /// own list when the lot leaves: node S2 takes their values out of the registry of the
    /// settings (`track_removed`) before any birth, and leaves it empty
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A46.4).
    pub(crate) removed: Vec<TrackId>,
    /// The tracks the calls of the pass that wait asked the worlds of (`LentWorlds::want`), each
    /// once, the main one never: the conductor holds them on the return, then empties the list
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A40.2). Its room is made with the state of the global commands
    /// (`GlobalCommands::lent_tracks_most`).
    pub(crate) wanted: Vec<TrackId>,
    /// The lots of the tracks held, lent to node S2 and given back on the return; empty in any
    /// other lot.
    pub(crate) lent: Vec<(TrackId, Box<dyn RunInput>)>,
    /// The tracks asked for that will never be lent, as the conductor found them: the calls that
    /// need them end at the next pass. As much room as `wanted`.
    pub(crate) never_lent: Vec<TrackId>,
    /// Whether a call took a lent world to write.
    pub(crate) lent_written: bool,
    /// The calls served on lent worlds since the conductor counted them last.
    pub(crate) lends_served: u32,
    /// Whether node S2 looked at the calls that wait for worlds in this lot: one that failed
    /// before it says nothing of what they still need.
    pub(crate) lends_looked: bool,
    /// The room of the list node S2 finds the worlds of `lent` by, empty out of a pass: a list of
    /// borrows, which cannot outlive the pass, in a room that does.
    pub(crate) lent_room: Vec<(TrackId, &'static mut World)>,
}

/// The budget of a lot of service: when it began and how long it may last.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LotBudget {
    /// The instant the lot began.
    pub started: Nanos,
    /// How long it may last.
    pub duration: NanoDuration,
}

impl LotBudget {
    /// The instant its budget ends.
    pub fn end(&self) -> Nanos {
        self.started.saturating_add(self.duration)
    }
}

impl MainServiceLoad {
    /// An empty state, its containers reserved for `owners` tracks and stages, of which `tracks`
    /// tracks.
    pub(crate) fn new(owners: usize, tracks: usize) -> Self {
        Self {
            settings: None,
            global_record: None,
            global: None,
            saves: None,
            fanout: None,
            route: SettingsRoute::new(owners),
            returned: Vec::with_capacity(owners),
            first_unplanned: Vec::with_capacity(owners),
            due: ServiceDue(None),
            modules_due: None,
            hook: None,
            output: None,
            counts: MainServiceCounts::default(),
            entries: Vec::new(),
            entries_spare: Vec::new(),
            reloaded: Vec::with_capacity(reloads_for(tracks)),
            budget: LotBudget::default(),
            budget_step_ns: 0,
            clock_waits: Vec::with_capacity(tracks),
            history_waits: HistoryWaits::default(),
            limit_wait: Waiting::Nothing,
            image_rings: ImageRings::default(),
            port_order: PortOrder::default(),
            removed: Vec::with_capacity(tracks),
            wanted: Vec::new(),
            lent: Vec::with_capacity(tracks),
            never_lent: Vec::new(),
            lent_written: false,
            lends_served: 0,
            lends_looked: false,
            lent_room: Vec::new(),
        }
    }

    /// Room for the tracks the calls of node S2 may ask for, `most` of them, off the steady state.
    pub(crate) fn reserve_wanted(&mut self, most: usize) {
        reserve_total(&mut self.wanted, most);
        reserve_total(&mut self.never_lent, most);
        reserve_total(&mut self.lent_room, most);
    }

    /// Room for `owners` tracks and stages, of which `tracks` tracks, when the table grows: off
    /// the steady state.
    pub(crate) fn reserve_for(&mut self, owners: usize, tracks: usize) {
        self.route.reserve_for(owners);
        self.beside_route().reserve_for(owners, tracks);
    }

    /// Back from a lot of service: takes the room reserved in `spare` while it was out, when
    /// a track or a stage was added meanwhile. No allocation.
    pub(crate) fn exchange_room(&mut self, spare: &mut SpareOwnerLists) {
        self.route.exchange_room(&mut spare.route);
        self.beside_route().exchange_room(spare.beside_route());
    }

    /// Its lists beside its route.
    fn beside_route(&mut self) -> BesideRoute<'_> {
        BesideRoute {
            returned: &mut self.returned,
            first_unplanned: &mut self.first_unplanned,
            reloaded: &mut self.reloaded,
            clock_waits: &mut self.clock_waits,
            removed: &mut self.removed,
            lent: &mut self.lent,
        }
    }
}

/// The lists the main service state keeps beside its route, borrowed (its own, or the spare
/// ones): the lists of returns, the first steps not planned, the rings and clocks said
/// reloaded, the waits of the clocks.
struct BesideRoute<'a> {
    returned: &'a mut Vec<SettingsReturns>,
    first_unplanned: &'a mut Vec<TickIndex>,
    reloaded: &'a mut Vec<SettingsEntry>,
    clock_waits: &'a mut Vec<(TrackId, ClockWaits)>,
    removed: &'a mut Vec<TrackId>,
    lent: &'a mut Vec<(TrackId, Box<dyn RunInput>)>,
}

impl BesideRoute<'_> {
    /// Room for `owners` tracks and stages, of which `tracks` tracks.
    fn reserve_for(self, owners: usize, tracks: usize) {
        reserve_total(self.returned, owners);
        reserve_total(self.first_unplanned, owners);
        reserve_total(self.reloaded, reloads_for(tracks));
        reserve_total(self.clock_waits, tracks);
        reserve_total(self.removed, tracks);
        reserve_total(self.lent, tracks);
    }

    /// Takes the room of `other`'s lists in exchange for its own, list by list. No allocation.
    fn exchange_room(self, other: BesideRoute<'_>) {
        exchange_room(self.returned, other.returned);
        exchange_room(self.first_unplanned, other.first_unplanned);
        exchange_room(self.reloaded, other.reloaded);
        exchange_room(self.clock_waits, other.clock_waits);
        exchange_room(self.removed, other.removed);
        exchange_room(self.lent, other.lent);
    }
}

/// Whether a track asks for its lot of service, for any reason: it wants it
/// (`TrackLot::wants_service`), or it is asked again once its retry is due
/// (`TrackLot::wait_retry`). The one rule of the lot and of what the conductor reads of it.
#[inline]
pub(crate) const fn asks_service(wants_service: bool, wait_retry: bool) -> bool {
    wants_service || wait_retry
}

/// The room of a list of the rings, clocks and ports said reloaded, for `tracks` tracks: each of
/// the reloads of the clock of each; a stage is never reloaded.
pub(crate) fn reloads_for(tracks: usize) -> usize {
    // And the rings of the history, the port of end and the window of the delays, each said
    // reloaded once for every track.
    tracks
        .saturating_mul(CLOCK_RELOADS.len())
        .saturating_add(COMMON_RELOADS)
}

/// Fixed (structure): the reloads said once for every track, not per track: the rings of the
/// history, the port of end and the window of the delays.
const COMMON_RELOADS: usize = 3;

/// The lists of the main service state, reserved off the frame while it is out in a lot of
/// service, when a track or a stage is added: the state that comes back
/// takes them in exchange for its own (`MainServiceLoad::exchange_room`).
#[derive(Default)]
pub(crate) struct SpareOwnerLists {
    route: Vec<RouteEntry>,
    returned: Vec<SettingsReturns>,
    first_unplanned: Vec<TickIndex>,
    reloaded: Vec<SettingsEntry>,
    clock_waits: Vec<(TrackId, ClockWaits)>,
    removed: Vec<TrackId>,
    lent: Vec<(TrackId, Box<dyn RunInput>)>,
}

impl SpareOwnerLists {
    /// Room for `owners` tracks and stages, of which `tracks` tracks: off the steady state. A
    /// list left smaller from an exchange (always empty) is replaced here.
    pub(crate) fn reserve_for(&mut self, owners: usize, tracks: usize) {
        reserve_total(&mut self.route, owners);
        self.beside_route().reserve_for(owners, tracks);
    }

    /// Its lists beside the route.
    fn beside_route(&mut self) -> BesideRoute<'_> {
        BesideRoute {
            returned: &mut self.returned,
            first_unplanned: &mut self.first_unplanned,
            reloaded: &mut self.reloaded,
            clock_waits: &mut self.clock_waits,
            removed: &mut self.removed,
            lent: &mut self.lent,
        }
    }
}

/// The owned input of the lots of an output stage: the slots the image took, the instant it
/// shows, the stage's mailbox, list of returns and copies of the settings of its scope, the
/// consumers of its slots and the channel it presents late, and what the image reports on its
/// return.
pub struct ImageInput {
    notify: bool,
    output: OutputId,
    /// The generation of the place of the stage
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A39.5): with `output`, the identity of the stage for its whole life, which a
    /// stage taking the place again does not share.
    pub(crate) generation: u32,
    applied: u32,
    /// Whether every consumer returned from its call at this image.
    fed: bool,
    /// The number of the image.
    pub image: FrameIndex,
    /// What the stage asked for this image.
    pub request: ImageRequest,
    /// The slots published since the stage's last image, taken by this one; each says the
    /// track that wrote it.
    pub taken: Vec<FrameSlot>,
    /// The buffers of versions waiting for the stage.
    pub mailbox: SettingsMailbox,
    /// The buffers the stage applied, on their way back to the service.
    pub returns: SettingsReturns,
    /// The copies of the settings of the stage's scope (`output_born`).
    pub copies: PublishedCopies,
    /// The time the graphics card spent on the image, when the stage knows it (P2).
    pub gpu_ns: Option<u64>,
    /// What the head node of the image said of the instant it shows (`note_shown`), for the
    /// history of the images of the stage; none when it said nothing.
    shown: Option<ImageShown>,
    /// The main track and its rate, written by the conductor as an image that has consumers
    /// leaves: what `place_image` follows.
    pub(crate) main: Option<(TrackId, Rate)>,
    /// Where the images of the stage fall between the steps, made by the conductor at the first
    /// inscription of a consumer (`ready_placing`); none on a stage that never had one.
    pub(crate) placing: Option<Box<ImagePlacing>>,
    /// The consumers of the slots of the stage, in the order of their inscription, the list
    /// reserved when the stage is added
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.2 (b)).
    pub(crate) consumers: Vec<ConsumerEntry>,
    /// The most consumers the stage holds (`frame.consumers.max_per_stage` when it was added).
    pub(crate) consumers_most: usize,
    /// What the head node of the image hands the consumers, reserved off the image.
    pub(crate) feed: FeedScratch,
    /// The channel presented late of this image, and the one of the image before: what its
    /// version is moved by
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A55.4).
    pub(crate) late: LateChannel,
}

impl ImageInput {
    /// The input of the images of `output`, with its copies, a mailbox of `mailbox_slots`
    /// places, a list of returns of twice as many, room for `slots` slots taken, for
    /// `consumers` consumers of its slots and for `late` records presented late.
    pub(crate) fn new(
        output: OutputId,
        copies: PublishedCopies,
        mailbox_slots: usize,
        (slots, consumers, late): (usize, usize, (MemoryAccount, usize)),
    ) -> Self {
        Self {
            notify: true,
            output,
            generation: 0,
            applied: 0,
            fed: false,
            image: FrameIndex(0),
            request: ImageRequest::at(Nanos(0)),
            taken: Vec::with_capacity(slots),
            mailbox: SettingsMailbox::new(mailbox_slots),
            returns: SettingsReturns::new(mailbox_slots.saturating_mul(RETURNS_PER_MAILBOX_SLOT)),
            copies,
            gpu_ns: None,
            shown: None,
            main: None,
            placing: None,
            consumers: Vec::with_capacity(consumers),
            consumers_most: consumers,
            feed: FeedScratch::new(slots),
            late: LateChannel::new(late),
        }
    }

    /// The channel presented late of this image, emptied at its start: the stage fills it with a
    /// record per entity presented late before it feeds its consumers (`feed_consumers`). It holds
    /// its reserve (`frame.consumers.late_reserve`) and no more: a record past it is refused,
    /// lost for this image and counted, said (`frame.late_overflow`) when the image is home, and
    /// the reserve grows before the next image. Nothing grows in the image.
    #[inline]
    pub fn late_mut(&mut self) -> LateFiller<'_> {
        self.late.filler()
    }

    /// Makes what places the images of the stage, for steps at `steps`, at its first consumer;
    /// already made, reads its rules again: they moved unread while the stage had no consumer.
    /// Off the image: it allocates.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`: a rule of the delay of display out of the range of its setting.
    pub(crate) fn ready_placing(&mut self, steps: Rate) -> Result<(), FrameError> {
        match self.placing.as_deref_mut() {
            Some(placing) => placing.read_again(&self.copies, self.request.at),
            None => {
                let made = ImagePlacing::new(self.output, &self.copies, steps)?;
                self.placing = Some(Box::new(made));
            }
        }
        Ok(())
    }

    /// Whether the ring of the delays of the stage waits to be reserved anew off the image: its
    /// window moved. Two reads.
    #[inline]
    pub(crate) fn window_moved(&self) -> bool {
        self.placing
            .as_deref()
            .is_some_and(ImagePlacing::window_moved)
    }

    /// The steps the ring of the delays of the stage holds, none without a consumer yet: what the
    /// tests read.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn delay_window_ticks(&self) -> Option<u32> {
        self.placing.as_deref().map(ImagePlacing::window_ticks)
    }

    /// Places the image: the instant it shows, its start less the delay measured on the steps of
    /// the main track it took, said in the history of the images (`note_shown`). What the head
    /// node of the image calls once, after `apply_settings` and before `feed_consumers`, which is
    /// given the instant. No allocation, no lock, no wait; without a consumer, one read of a
    /// length, and nothing is placed: the instant 0, at the end of its step, as before the first
    /// step.
    pub fn place_image(&mut self) -> DisplayInstant {
        if self.consumers.is_empty() {
            return UNPLACED;
        }
        let (Some(placing), Some(main)) = (self.placing.as_deref_mut(), self.main) else {
            return UNPLACED;
        };
        let Some((instant, shown)) =
            placing.place(main, self.request.at, &self.taken, &self.copies)
        else {
            return UNPLACED;
        };
        self.note_shown(shown);
        instant
    }

    /// Makes the room `feed_consumers` needs for the slots taken, before the image leaves, so that it
    /// allocates nothing: the steps an image lends, for slots of more steps than before
    /// (`frame.pipeline.max_pending_ticks` raised), and in each slot the marks of the keys that take
    /// channels alone (`FrameSlot::ready_marks`). A comparison or two per slot once the room is
    /// there; without a consumer, one read of a length.
    #[inline]
    pub(crate) fn ready_feed(&mut self) {
        if self.consumers.is_empty() {
            return;
        }
        let steps = self.taken.iter().map(FrameSlot::room).max().unwrap_or(0);
        self.feed.reserve(self.taken.capacity(), steps);
        let alone = self
            .consumers
            .iter()
            .filter(|entry| entry.takes_channels_alone())
            .count();
        if alone > 0 {
            for slot in &mut self.taken {
                slot.ready_marks(alone);
            }
        }
    }

    /// Feeds each consumer of the slots of the stage, in the order of their inscription, once
    /// per image, slots or not
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A55.3): what the head node of the image calls after `apply_settings`, once
    /// `instant`, the instant the image shows, is computed (`place_image`), and before any node
    /// that plans the image. For each slot taken, of a track a consumer follows and that its key
    /// did not take yet, the families it wants are exchanged against empty ones of its reserve,
    /// without a copy; a reserve short lends the slot for the call. Never waits, never allocates;
    /// without a consumer, one read of a length.
    pub fn feed_consumers(&mut self, instant: DisplayInstant) -> FeedReport {
        self.feed.throw_left();
        if self.consumers.is_empty() {
            return FeedReport::default();
        }
        self.late.follow();
        let image = self.image;
        let late = &self.late;
        let mut report = FeedReport::default();
        for entry in &mut self.consumers {
            entry.feed(
                &mut self.taken,
                &mut self.feed,
                (image, instant, late),
                &mut report,
            );
        }
        self.fed = true;
        report
    }

    /// Whether it has a consumer that was not called, or did not return, at the image just home:
    /// the slots it took are gone for that one.
    #[inline]
    pub(crate) fn left_unfed(&self) -> bool {
        !self.fed && !self.consumers.is_empty()
    }

    /// The stage of the image.
    #[inline]
    pub fn output(&self) -> OutputId {
        self.output
    }

    /// The generation of the place of the stage of the image: `output()` and it name the stage
    /// for its whole life, a stage added later on the same place having a generation higher.
    #[inline]
    pub fn output_generation(&self) -> u32 {
        self.generation
    }

    /// Whether its end wakes the conductor.
    #[inline]
    pub(crate) fn notify(&self) -> bool {
        self.notify
    }

    /// Sets whether the end of the next image wakes the conductor, and clears what the last
    /// one reported.
    #[inline]
    pub(crate) fn prepare(&mut self, notify: bool) {
        self.notify = notify;
        self.applied = 0;
        self.fed = false;
        self.gpu_ns = None;
        self.shown = None;
        self.late.restart();
    }

    /// What the head node of the image says of the instant it shows, once it placed it: the
    /// delay of display, where the instant falls in its step, and the case of the cadences of
    /// the stage. Written in the record of the image in the history of its stage when the image
    /// comes back; a node that says nothing leaves them absent there. A copy of four words.
    #[inline]
    pub fn note_shown(&mut self, shown: ImageShown) {
        self.shown = Some(shown);
    }

    /// What the head node said of the instant the image shows, if it said it.
    #[inline]
    pub(crate) fn shown(&self) -> Option<ImageShown> {
        self.shown
    }

    /// The buffers the image applied.
    #[inline]
    pub fn applied(&self) -> u32 {
        self.applied
    }

    /// Applies the buffers of the mailbox to the stage's copies, oldest first, and moves
    /// each to the list of returns: what the root node of every image graph calls first, so
    /// that the boundary of a stage is the start of its image. A buffer the list of returns
    /// has no room for stays in the mailbox, for the next image. No allocation. Gives the
    /// count applied.
    pub fn apply_settings(&mut self) -> u32 {
        let mut applied = 0;
        self.copies.clear_changed();
        while self.returns.free() > 0 {
            let Some((mut delta, _)) = self.mailbox.pop() else {
                break;
            };
            self.copies.apply_delta(&mut delta);
            // The list had a free place: the push holds.
            if self.returns.push(delta).is_ok() {
                applied += 1;
            }
        }
        self.applied = self.applied.saturating_add(applied);
        applied
    }
}

impl core::fmt::Debug for ImageInput {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageInput")
            .field("output", &self.output)
            .field("image", &self.image)
            .field("taken", &self.taken.len())
            .field("mailbox", &self.mailbox.len())
            .finish_non_exhaustive()
    }
}

impl RunInput for ImageInput {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn step_mark(&self) -> u64 {
        self.image.0
    }
}
