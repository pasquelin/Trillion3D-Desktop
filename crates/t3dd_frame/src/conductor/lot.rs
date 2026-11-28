//! What a lot carries (`docs/design/frame.md` §3.6, §3.8, amendment 7): the owned input of
//! the lots of a track — steps and service — and of the images of an output stage. Each input
//! is boxed once, when its owner is born, and the box moves between the conductor and the
//! workers at each lot, without allocation; the nodes reach it in `&mut` through
//! `RunInput::as_any_mut`.

use core::any::Any;

use t3dd_base::{FrameIndex, Nanos, TickIndex, TrackId};
use t3dd_collections::SequencedRing;
use t3dd_command::{CallRecordEntry, CallSource, GlobalCommands};
use t3dd_ecs::World;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{PublishedCopies, SettingsPublisher};
use t3dd_tasks::RunInput;

use super::mail::{
    RETURNS_PER_MAILBOX_SLOT, RouteEntry, ServiceDue, SettingsMailbox, SettingsReturns,
    SettingsRoute, exchange_room, reserve_total,
};
use super::output::{ImageRequest, OutputId};
use super::port::LotKind;
use super::service::ServiceBundle;
use crate::clock::{LotPlan, RateAnchor, SimStep};
use crate::ring::FrameSlot;
use crate::service::{ServiceHook, SettingsFanout};
use crate::step::TrackBoundary;
use crate::track::DatedQueue;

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
    /// What a service lot carries; empty in a lot of steps.
    pub service: ServiceLoad,
    /// The state of the boundary of the track: the table of its commands, the history of its
    /// documents, the hook of its boundary, and what node 1 read of its settings.
    pub boundary: TrackBoundary,
}

impl TrackLot {
    /// The input of the lots of `track`, with its `world`, a mailbox of `mailbox_slots`
    /// places and a list of returns of twice as many, reserved now.
    pub(crate) fn new(
        track: TrackId,
        world: World,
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
            queue: DatedQueue::new(),
            slot: None,
            mailbox: SettingsMailbox::new(mailbox_slots),
            returns: SettingsReturns::new(mailbox_slots.saturating_mul(RETURNS_PER_MAILBOX_SLOT)),
            sleep: SleepRequest::Awake,
            wants_service: false,
            service: ServiceLoad::default(),
            boundary: TrackBoundary::new(),
        }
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
    /// The graph of service the lot bound (node S6): installed by the conductor on return,
    /// before the next lot of the track.
    pub next_service_graph: Option<crate::service::ServiceGraph>,
    /// The state of the main track's settings service; only in the main track's service lot.
    pub main: Option<Box<MainServiceLoad>>,
}

/// The state of the service of the main track, kept by the conductor between two of its
/// service lots and moved into each (amendment 7): the settings service, the global ring of
/// the record of calls, the route of the next version, the lists of returns of the tracks and
/// stages at home, the first step not planned of each track, and the deadline the lot gives
/// back. Filled and used by frame-L3; the conductor only moves it.
pub struct MainServiceLoad {
    /// The settings service, boxed: a lot moves its pointer, never the structure.
    pub settings: Option<Box<SettingsService>>,
    /// The ring of the global commands of the record of calls (frame-L3).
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
    /// flight, step 0 for a track born in the lot (amendment 13 point 83).
    pub first_unplanned: Vec<TickIndex>,
    /// The deadline of the settings service, written at node S6.
    pub due: ServiceDue,
    /// The hook of the service lot (frame-L3): the swap of the game code, between two steps.
    pub hook: Option<ServiceHook>,
    /// The swaps of the game code the hook made (read by `frame.status`, frame-L6).
    pub swaps: u64,
    /// The swaps of the game code that failed (read by `frame.status`, frame-L6).
    pub swaps_failed: u64,
    /// The swaps whose pause or photo passed its cap (read by `frame.status`, frame-L6).
    pub swaps_overran: u64,
}

impl MainServiceLoad {
    /// An empty state, its containers reserved for `owners` tracks and stages.
    pub(crate) fn new(owners: usize) -> Self {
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
            hook: None,
            swaps: 0,
            swaps_failed: 0,
            swaps_overran: 0,
        }
    }

    /// Room for `owners` tracks and stages, when the table grows: off the steady state.
    pub(crate) fn reserve_for(&mut self, owners: usize) {
        self.route.reserve_for(owners);
        reserve_total(&mut self.returned, owners);
        reserve_total(&mut self.first_unplanned, owners);
    }

    /// Back from a lot of service: takes the room reserved in `spare` while it was out, when
    /// a track or a stage was added meanwhile (amendment 9, point 30). No allocation.
    pub(crate) fn exchange_room(&mut self, spare: &mut SpareOwnerLists) {
        self.route.exchange_room(&mut spare.route);
        exchange_room(&mut self.returned, &mut spare.returned);
        exchange_room(&mut self.first_unplanned, &mut spare.first_unplanned);
    }
}

/// The lists of the main service state, reserved off the frame while it is out in a lot of
/// service, when a track or a stage is added (amendment 9, point 30): the state that comes back
/// takes them in exchange for its own (`MainServiceLoad::exchange_room`).
#[derive(Default)]
pub(crate) struct SpareOwnerLists {
    route: Vec<RouteEntry>,
    returned: Vec<SettingsReturns>,
    first_unplanned: Vec<TickIndex>,
}

impl SpareOwnerLists {
    /// Room for `owners` tracks and stages: off the steady state. A list left smaller from an
    /// exchange (always empty) is replaced here.
    pub(crate) fn reserve_for(&mut self, owners: usize) {
        reserve_total(&mut self.route, owners);
        reserve_total(&mut self.returned, owners);
        reserve_total(&mut self.first_unplanned, owners);
    }
}

/// The owned input of the lots of an output stage: the slots the image took, the instant it
/// shows, the stage's mailbox, list of returns and copies of the settings of its scope, and
/// what the image reports on its return.
pub struct ImageInput {
    notify: bool,
    output: OutputId,
    applied: u32,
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
}

impl ImageInput {
    /// The input of the images of `output`, with its copies, a mailbox of `mailbox_slots`
    /// places, a list of returns of twice as many, and room for `slots` slots taken.
    pub(crate) fn new(
        output: OutputId,
        copies: PublishedCopies,
        mailbox_slots: usize,
        slots: usize,
    ) -> Self {
        Self {
            notify: true,
            output,
            applied: 0,
            image: FrameIndex(0),
            request: ImageRequest::at(Nanos(0)),
            taken: Vec::with_capacity(slots),
            mailbox: SettingsMailbox::new(mailbox_slots),
            returns: SettingsReturns::new(mailbox_slots.saturating_mul(RETURNS_PER_MAILBOX_SLOT)),
            copies,
            gpu_ns: None,
        }
    }

    /// The stage of the image.
    #[inline]
    pub fn output(&self) -> OutputId {
        self.output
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
        self.gpu_ns = None;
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
