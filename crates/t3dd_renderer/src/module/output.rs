//! One output, of a window or of none: its views, what the head of its images writes, the consumers
//! that feed the scenes it shows, and the contribution given to its graph.

use core::num::NonZeroU32;
use std::sync::{Arc, Weak};

use t3dd_base::{ErrorCode, HasErrorCode as _, NameKey, TrackId};
use t3dd_frame::conductor::{ConsumerLease, ConsumerState, OutputBoard, OutputId};
use t3dd_gpu::{
    DeviceObject, GpuDevice, GpuError, TextureFormat, ViewDesc as TextureViewDesc, ViewId,
    ViewResource,
};
use t3dd_module::ServiceRequester;
use t3dd_platform::WindowId;
use t3dd_present::{OutputShared, PAINTED_CONTRIBUTION, painted_alone};
use t3dd_render_graph::{ContributionSink, OutputExtent, OutputOutcome, RenderOutputId};
use t3dd_screen_pass::{ScreenPass, ScreenPassError};

use crate::cull::{CullTests, share_rooms};
use crate::helpers::card::{CardMaking, CardServed, CardSlot, HelperCard, give_back_unused};
use crate::helpers::feed::HelperFeed;
use crate::module::scene::WorldScene;
use crate::pipelines::Pipelines;
use crate::scene::card::{Generation, Left};
use crate::scene::intake::{
    Brought, ImagesMade, IntakeOutput, IntakeSetup, SceneChannels, SceneIntake,
};
use crate::scene::lent::Lent;
use crate::scene::passes::SceneShape;
use crate::shaders::generated::PlainLight;
use crate::state::{OutputDrawing, OutputReport, ViewRoom};
use crate::view::contribution::{
    CONTRIBUTION, Contribution, LeftOut, ShownPart, ShownWorld, shown_in_window,
};
use crate::view::counts::{CountsRead, CountsReader};
use crate::view::culling::CullShape;
use crate::view::desc::{ViewDesc, ViewKind, ViewOutputId};
use crate::view::head::{HeadView, HeadViews};
use crate::view::hooks::SectionHooks;
use crate::view::passes::{ViewValues, names, of_rank};
use crate::view::table::ViewBoard;

/// Fixed (structure): the slots an image takes with a package of its own: the steps published since
/// the image before, and one more. Past them a slot is lent, and copied as the others are.
pub(super) const SLOTS_PER_IMAGE: NonZeroU32 = NonZeroU32::MIN.saturating_add(1);

/// A view of an output, for its whole life there.
struct HeldView {
    view: ViewOutputId,
    kind: ViewKind,
    values: Arc<ViewValues>,
    extent: OutputExtent,
    helpers: CardSlot,
    /// The room its rules ask in the list of the visible meshlets.
    asked: Option<u32>,
    /// The one it has; none before its world has a scene.
    room: Option<ViewRoom>,
}

impl HeldView {
    /// Its room in the list of the visible meshlets.
    fn granted(&self) -> u32 {
        self.room.map_or(0, |room| room.granted)
    }
}

/// The passes of a world given to a graph until its last image is done.
pub(super) struct LeavingWorld {
    world: TrackId,
    images: Arc<ImagesMade>,
    readers: Vec<Arc<CountsReader>>,
    /// The records of the aids of its views.
    helpers: Vec<Arc<HelperCard>>,
}

impl LeavingWorld {
    /// The images of `world` they count; `None` for another world.
    pub(super) fn images_of(&self, world: TrackId) -> Option<&ImagesMade> {
        (self.world == world).then_some(&*self.images)
    }

    /// Gives the rings back at once: the module stops.
    pub(super) fn end(&mut self, device: &GpuDevice) {
        for reader in self.readers.drain(..) {
            reader.give_back(device);
        }
        for card in self.helpers.drain(..) {
            let _ = card.give_back(device);
        }
    }

    /// Reads what the images still under way counted, then gives the rings back. What is left: the card
    /// says to nobody that a reading is done, the next points of service look for it.
    pub(super) fn serve(
        &mut self,
        device: &GpuDevice,
        read: &mut dyn FnMut(&CountsRead<'_>),
    ) -> Left {
        let under_way = read_counts(&mut self.readers, None, &self.images, device, read);
        let readers = match (under_way, self.readers.is_empty()) {
            (true, _) => Left::Refused,
            (false, false) => Left::Held,
            (false, true) => Left::Nothing,
        };
        readers.max(give_back_unused(&mut self.helpers, device))
    }
}

/// Reads the counts of `readers`, and gives back those a contribution no longer holds, `current`
/// apart. Whether a reading is under way.
fn read_counts(
    readers: &mut Vec<Arc<CountsReader>>,
    current: Option<&Arc<CountsReader>>,
    images: &ImagesMade,
    device: &GpuDevice,
    read: &mut dyn FnMut(&CountsRead<'_>),
) -> bool {
    let mut under_way = false;
    readers.retain(|reader| {
        let waits = reader.serve(device, &mut |counts| {
            images.note_done(counts.image);
            read(counts);
        });
        under_way |= waits;
        let held = current.is_some_and(|current| Arc::ptr_eq(current, reader));
        if held || waits || Arc::strong_count(reader) > 1 {
            return true;
        }
        reader.give_back(device);
        false
    });
    under_way
}

/// What an output does with one world.
struct OutputWorld {
    world: TrackId,
    views: Vec<HeldView>,
    head: Arc<Lent<HeadViews>>,
    images: Arc<ImagesMade>,
    /// The consumer of its images; none until the conductor has a place for it.
    lease: Option<ConsumerLease>,
    /// Whether the answer to `lease` is still to be read, and said to the scene.
    unanswered: bool,
    /// Why its consumer was refused: asked again with another stage only.
    refused: Option<ErrorCode>,
    /// The reader of the contribution to come, and those before it.
    reader: Option<Arc<CountsReader>>,
    readers: Vec<Arc<CountsReader>>,
    /// The records of the aids of its views, and those a pass may still read.
    helpers: Vec<Arc<HelperCard>>,
}

impl OutputWorld {
    /// What the head of the images of the output at `place` writes and reads for this world.
    fn intake(&self, place: &OutputPlace, service: &ServiceRequester) -> IntakeOutput {
        IntakeOutput {
            outcome: place.outcome.clone(),
            extent: place.extent.clone(),
            images: Arc::clone(&self.images),
            views: Arc::clone(&self.head),
            service: service.clone(),
        }
    }

    /// Takes out the images and the readers of the passes given: they end on their own. The images to
    /// come count in `brought`.
    fn leave(&mut self, brought: &Arc<Brought>) -> LeavingWorld {
        for held in &mut self.views {
            held.helpers = CardSlot::default();
        }
        LeavingWorld {
            world: self.world,
            images: core::mem::replace(&mut self.images, Arc::new(ImagesMade::counted_in(brought))),
            readers: core::mem::take(&mut self.readers),
            helpers: core::mem::take(&mut self.helpers),
        }
    }
}

/// What a contribution names, compared by what it is: two scenes number their arrays alike. Held
/// weakly: it leaves with the contribution.
struct Same<T>(Weak<T>);

impl<T> Same<T> {
    fn of(held: &Arc<T>) -> Self {
        Self(Arc::downgrade(held))
    }
}

impl<T> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

/// What the contribution given was made of: another one is given when this changes.
#[derive(PartialEq)]
struct Given {
    worlds: Vec<(Same<Generation>, SceneShape, CullShape)>,
    /// The views, and the room of each in the list of the visible meshlets.
    views: Vec<(ViewOutputId, ViewKind, u32, Option<Same<HelperCard>>)>,
    hooks: u64,
    pipelines: Pipelines,
    format: Option<TextureFormat>,
    screen: bool,
    painted: bool,
}

/// What shows an output: how it is told from the others while it is made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShownBy {
    /// A window: its output is made again elsewhere with the device.
    Window(WindowId),
    /// Nothing: the output is its own name.
    Nothing(RenderOutputId),
}

/// Where an output is reached.
#[derive(Clone)]
pub(super) struct OutputPlace {
    /// What `present` shares of it; none without a window: no final pass is due.
    pub(super) shared: Option<Arc<OutputShared>>,
    pub(super) graph: RenderOutputId,
    /// Its stage; none while the conductor has not added it.
    pub(super) stage: Option<(OutputId, u32)>,
    pub(super) extent: OutputExtent,
    pub(super) outcome: OutputOutcome,
}

impl OutputPlace {
    /// Its window, when the interface there is painted by the processor.
    fn painted(&self) -> Option<&Arc<OutputShared>> {
        self.shared.as_ref().filter(|shared| shared.is_painted())
    }
}

/// What a contribution is made with, whatever the output.
pub(super) struct Making<'m> {
    pub(super) device: &'m GpuDevice,
    pub(super) sink: &'m ContributionSink,
    /// Asked once the graph holds a contribution no more: what it named is given back then.
    pub(super) service: &'m ServiceRequester,
    pub(super) pipelines: Option<Pipelines>,
    pub(super) hooks: &'m SectionHooks,
    pub(super) screen: Option<&'m Arc<ScreenPass>>,
    pub(super) board: &'m ViewBoard,
    pub(super) unified: bool,
    pub(super) max_triangles: u32,
    pub(super) tests: CullTests,
    /// The visible meshlets the views of a world of an output share.
    pub(super) visible_total: u32,
}

/// What a point of service did of the contribution of an output.
#[derive(Default)]
pub(super) struct Made {
    /// The hooks left out.
    pub(super) left_out: Vec<LeftOut>,
    /// The views that have less room than they ask, and had all of it until now.
    pub(super) reduced: Vec<ViewRoom>,
    /// Whether a contribution was given.
    pub(super) given: bool,
    /// Whether to come back: the queue of the graph is full.
    pub(super) again: bool,
}

/// An output the views are drawn in.
pub(super) struct DrawnOutput {
    pub(super) shown_by: ShownBy,
    pub(super) place: OutputPlace,
    worlds: Vec<OutputWorld>,
    /// What its images brought the card, whatever the world.
    brought: Arc<Brought>,
    given: Option<Given>,
    /// Whether the graph holds a contribution.
    deposited: bool,
    drawing: OutputDrawing,
}

impl DrawnOutput {
    pub(super) fn new(shown_by: ShownBy, place: OutputPlace) -> Self {
        Self {
            shown_by,
            place,
            worlds: Vec::new(),
            brought: Arc::default(),
            given: None,
            deposited: false,
            drawing: OutputDrawing::WithoutView,
        }
    }

    /// Follows the output where it is now, `place`: another graph, or another stage, is an output
    /// made again. Whether it is.
    pub(super) fn follow(&mut self, place: OutputPlace, leaving: &mut Vec<LeavingWorld>) -> bool {
        let same_graph = self.place.graph == place.graph;
        if same_graph && self.place.stage == place.stage {
            return false;
        }
        if same_graph && self.place.stage.is_none() {
            // Its stage added: the passes given stay, its consumers are inscribed.
            self.place.stage = place.stage;
            return false;
        }
        self.moved(place, leaving);
        true
    }

    /// The output was made again elsewhere: its passes and its consumers left with the one before.
    fn moved(&mut self, place: OutputPlace, leaving: &mut Vec<LeavingWorld>) {
        self.brought = Arc::default();
        for world in &mut self.worlds {
            world.lease = None;
            world.refused = None;
            world.reader = None;
            leaving.push(world.leave(&self.brought));
        }
        self.place = place;
        self.given = None;
        self.deposited = false;
        self.drawing = OutputDrawing::Waiting;
    }

    /// Takes the views `views` of the table that name this output, those there already kept with
    /// their values.
    pub(super) fn set_views(
        &mut self,
        views: &[(ViewOutputId, ViewDesc)],
        leaving: &mut Vec<LeavingWorld>,
    ) {
        let mine = || {
            views
                .iter()
                .filter(|(_, desc)| desc.output == self.place.graph)
        };
        let mut worlds: Vec<TrackId> = mine().map(|(_, desc)| desc.world).collect();
        worlds.sort_unstable();
        worlds.dedup();
        let mut before = core::mem::take(&mut self.worlds);
        let mut next = Vec::with_capacity(worlds.len());
        for track in worlds {
            let mut world = match before.iter().position(|held| held.world == track) {
                Some(rank) => before.swap_remove(rank),
                None => OutputWorld {
                    world: track,
                    views: Vec::new(),
                    head: Arc::new(Lent::new(HeadViews::default())),
                    images: Arc::new(ImagesMade::counted_in(&self.brought)),
                    lease: None,
                    unanswered: false,
                    refused: None,
                    reader: None,
                    readers: Vec::new(),
                    helpers: Vec::new(),
                },
            };
            let mut held = core::mem::take(&mut world.views);
            let same = held.len();
            let mut kept = 0;
            for (view, desc) in mine().filter(|(_, desc)| desc.world == track) {
                let rank = held.iter().position(|held| held.view == *view);
                let mut followed = match rank {
                    Some(rank) => {
                        kept += 1;
                        held.swap_remove(rank)
                    }
                    None => HeldView {
                        view: *view,
                        kind: desc.kind,
                        values: Arc::default(),
                        extent: OutputExtent::new(self.place.extent.read(), Arc::default()),
                        helpers: CardSlot::default(),
                        asked: None,
                        room: None,
                    },
                };
                followed.asked = desc.rules.visible_capacity;
                world.views.push(followed);
            }
            if kept != same || kept != world.views.len() {
                // The counts are read by view: another reader for other views.
                world.reader = None;
            }
            next.push(world);
        }
        for mut gone in before {
            leaving.push(gone.leave(&self.brought));
        }
        self.worlds = next;
    }

    /// Lets everything go: the window is gone, or the module stops.
    pub(super) fn end(mut self, sink: Option<&ContributionSink>, leaving: &mut Vec<LeavingWorld>) {
        self.set_views(&[], leaving);
        if let Some(sink) = sink.filter(|_| self.deposited) {
            // A full queue at a stop: the graph drops the contribution with its output.
            let _ = self.leave(sink);
        }
    }

    /// Takes back what was given, if anything: whether it is to be asked again.
    fn withdraw(&mut self, sink: &ContributionSink) -> bool {
        self.given = None;
        self.deposited = self.deposited && !self.leave(sink);
        self.deposited
    }

    /// Takes its passes back, a painted interface left alone in their place. Whether it is done: the
    /// queue of the graph may be full.
    fn leave(&self, sink: &ContributionSink) -> bool {
        let graph = self.place.graph;
        if sink.withdraw(graph, CONTRIBUTION).is_err() {
            return false;
        }
        // Two passes the graph took before: never refused.
        self.place
            .painted()
            .and_then(|shared| painted_alone(shared).ok())
            .is_none_or(|set| sink.deposit(graph, set).is_ok())
    }

    /// Writes what the head of the next images reads: `head_of` gives each view. Whether
    /// a head held one at this instant, asked again then.
    pub(super) fn write_heads(
        &self,
        head_of: &mut dyn FnMut(ViewOutputId, HeadParts) -> Option<HeadView>,
        light: &PlainLight,
    ) -> bool {
        let mut missed = false;
        let every = self.worlds.iter().flat_map(|world| &world.views);
        let in_window = shown_in_window(
            every.map(|held| (held.view, held.kind)),
            self.place.painted().is_some(),
        );
        for world in &self.worlds {
            let views = world
                .views
                .iter()
                .filter_map(|held| {
                    let parts = HeadParts {
                        values: Arc::clone(&held.values),
                        extent: held.extent.clone(),
                        helpers: held.helpers.card().cloned(),
                        window: self
                            .place
                            .shared
                            .clone()
                            .filter(|_| in_window == Some(held.view)),
                    };
                    head_of(held.view, parts)
                })
                .collect();
            let taken = world.head.with(|head| {
                head.views = views;
                head.light = *light;
            });
            missed |= taken.is_none();
        }
        missed
    }

    /// Whether its graph has its passes.
    pub(super) fn is_given(&self) -> bool {
        self.drawing == OutputDrawing::Given
    }

    /// The worlds it shows.
    pub(super) fn worlds(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.worlds.iter().map(|world| world.world)
    }

    /// The changes of the scenes its images recorded, and the bytes they sent.
    pub(super) fn brought(&self) -> (u64, u64) {
        self.brought.counts()
    }

    /// How far it is with the images of `world`; `None` when it does not show it.
    pub(super) fn images_of(&self, world: TrackId) -> Option<&ImagesMade> {
        self.worlds
            .iter()
            .find(|held| held.world == world)
            .map(|held| &*held.images)
    }

    /// The heads of its images, for each world it shows: a test calls them without a conductor.
    #[cfg(test)]
    pub(super) fn intakes(&self, service: &ServiceRequester) -> Vec<(TrackId, IntakeOutput)> {
        self.worlds
            .iter()
            .map(|held| (held.world, held.intake(&self.place, service)))
            .collect()
    }

    /// Asks a complete publication of `world`: a consumer inscribed again receives one.
    pub(super) fn publish_again(&mut self, world: TrackId) {
        for held in self.worlds.iter_mut().filter(|held| held.world == world) {
            held.lease = None;
        }
    }

    /// Inscribes the consumers that miss, one per world, and says to its scene each one the conductor
    /// took since, or for which it asked a complete publication again, once it has slots: the
    /// complete publication asked then comes with a step. Whether to come back: the queue of the
    /// conductor is full, or it has not answered, which wakes nobody.
    pub(super) fn inscribe(
        &mut self,
        board: &OutputBoard,
        channels: SceneChannels,
        scenes: &mut [WorldScene],
        service: &ServiceRequester,
    ) -> bool {
        let Some((stage, generation)) = self.place.stage else {
            // Asked again as its owner says the stage added.
            return false;
        };
        let mut again = false;
        for held in &mut self.worlds {
            let scene = scenes.iter_mut().find(|scene| scene.world == held.world);
            if let Some(lease) = &mut held.lease {
                if held.unanswered {
                    match lease.state() {
                        ConsumerState::Waiting => {
                            again = true;
                            continue;
                        }
                        ConsumerState::Added => {
                            if let Some(scene) = scene
                                && !scene.note_publication_asked()
                            {
                                // Said at the point of service that gives it its first slots.
                                continue;
                            }
                        }
                        ConsumerState::Refused(code) => {
                            held.lease = None;
                            held.refused = Some(code);
                        }
                    }
                    held.unanswered = false;
                    // What was asked again before is said with it.
                    let _ = held.images.take_asked_again();
                } else if held.images.take_asked_again()
                    && !scene.is_some_and(WorldScene::note_publication_asked)
                {
                    held.images.note_asked_again();
                }
                continue;
            }
            let Some(scene) = scene.filter(|_| held.refused.is_none()) else {
                continue;
            };
            let setup = IntakeSetup {
                key: scene.key,
                module: super::MODULE_NAME,
                track: held.world,
                slots_per_image: SLOTS_PER_IMAGE,
            };
            let output = held.intake(&self.place, service);
            match SceneIntake::new(&setup, channels, Arc::clone(&scene.shared), output) {
                Ok(intake) => match board.add_consumer(stage, generation, Box::new(intake)) {
                    Ok(lease) => {
                        held.lease = Some(lease);
                        held.unanswered = true;
                        again = true;
                    }
                    Err(_) => again = true,
                },
                Err(error) => held.refused = Some(error.code),
            }
        }
        again
    }

    /// Gives each view its room in the list of the visible meshlets its world shares, `total` of them:
    /// what it asks while they hold together. Those that have less now, and had all of it until then.
    fn share_list(&mut self, total: u32, scenes: &[WorldScene]) -> Vec<ViewRoom> {
        let mut reduced = Vec::new();
        for world in &mut self.worlds {
            let scene = scenes.iter().find(|scene| scene.world == world.world);
            let common = scene.map_or(0, WorldScene::visible_capacity);
            let views = world.views.iter();
            let asked: Vec<u32> = views.map(|held| held.asked.unwrap_or(common)).collect();
            let granted = share_rooms(&asked, total);
            for (held, (asked, granted)) in
                world.views.iter_mut().zip(asked.into_iter().zip(granted))
            {
                let room = ViewRoom {
                    view: held.view,
                    asked,
                    granted,
                };
                let before = held.room.replace(room);
                if room.is_reduced() && !before.is_some_and(|before| before.is_reduced()) {
                    reduced.push(room);
                }
            }
        }
        reduced
    }

    /// The room each of its views has in the list of the visible meshlets.
    pub(super) fn rooms(&self) -> impl Iterator<Item = ViewRoom> + '_ {
        let views = self.worlds.iter().flat_map(|world| &world.views);
        views.filter_map(|held| held.room)
    }

    /// Gives its graph the contribution it needs, when what it is made of changed. Off the image.
    pub(super) fn give(&mut self, making: &Making<'_>, scenes: &[WorldScene]) -> Made {
        let mut made = Made::default();
        if self.worlds.is_empty() {
            made.again = self.withdraw(making.sink);
            self.drawing = OutputDrawing::WithoutView;
            return made;
        }
        let shapes: Option<Vec<(Arc<Generation>, SceneShape, CullShape)>> = (0_u32..)
            .zip(&self.worlds)
            .map(|(rank, world)| {
                let scene = scenes.iter().find(|scene| scene.world == world.world)?;
                scene.shapes(rank, making.unified, (making.max_triangles, making.tests))
            })
            .collect();
        let (Some(shapes), Some(pipelines)) = (shapes, making.pipelines) else {
            // The image before stays, whatever was given.
            if self.given.is_none() {
                self.drawing = OutputDrawing::Waiting;
            }
            return made;
        };
        made.reduced = self.share_list(making.visible_total, scenes);
        let shared = self.place.shared.as_ref();
        let painted = self.place.painted();
        let mut plan = || making.screen?.plan(shared?).ok();
        let given = Given {
            worlds: shapes
                .iter()
                .map(|(generation, scene, cull)| (Same::of(generation), *scene, *cull))
                .collect(),
            views: self
                .worlds
                .iter()
                .flat_map(|world| &world.views)
                .map(|held| {
                    let card = held.helpers.card().map(Same::of);
                    (held.view, held.kind, held.granted(), card)
                })
                .collect(),
            hooks: making.hooks.version(),
            pipelines,
            format: shared.and_then(|shared| shared.output_format()),
            screen: plan().is_some(),
            painted: painted.is_some(),
        };
        // Its place left to a view no pass lays there would show nothing: the painter keeps it.
        let planned = making.screen.zip(shared);
        if painted.is_some()
            && let Some(Err(error)) = planned.map(|(screen, shared)| screen.plan(shared))
        {
            made.again = self.withdraw(making.sink);
            self.drawing = kept_by_the_painter(error);
            return made;
        }
        if self.given.as_ref() == Some(&given) {
            return made;
        }
        let worlds = match shown_worlds(
            (&mut self.worlds, &self.place.outcome),
            shapes,
            scenes,
            making,
        ) {
            Ok(worlds) => worlds,
            Err(error) => {
                // The memory of a moment: asked again, nothing given being noted.
                self.drawing = OutputDrawing::Refused(error.code());
                made.again = true;
                return made;
            }
        };
        let contribution = Contribution {
            worlds: &worlds,
            hooks: making.hooks,
            pipelines: &pipelines,
            painted,
        };
        let (mut set, left_out) = match contribution.build(&mut plan) {
            Ok(built) => built,
            Err(error) => {
                self.drawing = OutputDrawing::Refused(super::refusal_code(error));
                // Not made again until something it is made of changes.
                self.given = Some(given);
                return made;
            }
        };
        set.ask_at_end(making.service.clone());
        for world in &self.worlds {
            world.images.begin_reading();
        }
        // The interface alone leaves as its view comes: applied at the same point of service.
        let graph = self.place.graph;
        let alone = painted.map_or(Ok(()), |_| {
            making.sink.withdraw(graph, PAINTED_CONTRIBUTION)
        });
        if alone.is_err() || making.sink.deposit(graph, set).is_err() {
            made.again = true;
            return made;
        }
        for world in &self.worlds {
            world.images.note_given();
        }
        self.deposited = true;
        self.given = Some(given);
        self.drawing = OutputDrawing::Given;
        made.given = true;
        made.left_out = left_out;
        made
    }

    /// Makes the records of the aids its views have, by `feed_of`, and lets go those of the others.
    pub(super) fn serve_helpers(
        &mut self,
        feed_of: &dyn Fn(ViewOutputId) -> Option<Arc<HelperFeed>>,
        making: &CardMaking<'_>,
    ) -> CardServed {
        let mut served = CardServed::default();
        for world in &mut self.worlds {
            for held in &mut world.views {
                let feed = feed_of(held.view);
                served.add(
                    held.helpers
                        .serve(feed.as_ref(), &mut world.helpers, making),
                );
            }
            // Nobody waits for one given back late: the end of the contribution that holds it asks a
            // point of service.
            let _ = give_back_unused(&mut world.helpers, making.device);
        }
        served
    }

    /// Reads what its images counted. Whether a reading is under way.
    pub(super) fn read_counts(
        &mut self,
        device: &GpuDevice,
        read: &mut dyn FnMut(&CountsRead<'_>),
    ) -> bool {
        let mut under_way = false;
        for world in &mut self.worlds {
            let current = world.reader.as_ref();
            under_way |= read_counts(&mut world.readers, current, &world.images, device, read);
        }
        under_way
    }

    /// What `render.status` says of it.
    pub(super) fn report(&self) -> OutputReport {
        let views = self.worlds.iter().map(|world| world.views.len()).sum();
        let refused = self.worlds.iter().find_map(|world| world.refused);
        let helpers = self
            .given
            .as_ref()
            .filter(|_| self.deposited)
            .is_some_and(|given| {
                let mut cards = given.views.iter().map(|(.., card)| card);
                given.pipelines.helpers.is_some() && cards.any(Option::is_some)
            });
        OutputReport {
            helpers,
            output: self.place.graph,
            stage: self.place.stage,
            views: t3dd_base::saturated_u32(views),
            drawing: refused.map_or(self.drawing, OutputDrawing::Refused),
        }
    }
}

/// Where a view stands in a painted window whose final pass is not planned, by `error`: a matter of
/// time, or refused for the reason said to the one who paints.
fn kept_by_the_painter(error: ScreenPassError) -> OutputDrawing {
    match error {
        ScreenPassError::NotReady => OutputDrawing::Waiting,
        error => OutputDrawing::Refused(error.code()),
    }
}

/// The parts of a view its passes share with the head.
pub(super) struct HeadParts {
    pub(super) values: Arc<ViewValues>,
    pub(super) extent: OutputExtent,
    pub(super) helpers: Option<Arc<HelperCard>>,
    /// The window that shows it.
    pub(super) window: Option<Arc<OutputShared>>,
}

/// The worlds of an output as its contribution takes them, a reader of the counts made for those
/// without one.
fn shown_worlds(
    (worlds, outcome): (&mut [OutputWorld], &OutputOutcome),
    shapes: Vec<(Arc<Generation>, SceneShape, CullShape)>,
    scenes: &[WorldScene],
    making: &Making<'_>,
) -> Result<Vec<ShownWorld>, GpuError> {
    let mut shown = Vec::with_capacity(worlds.len());
    for (world, (generation, scene, cull)) in worlds.iter_mut().zip(shapes) {
        let reader = match &world.reader {
            Some(reader) => Arc::clone(reader),
            None => {
                let views = world.views.iter().map(|held| held.view).collect();
                let reader = Arc::new(CountsReader::new(making.device, views)?);
                world.readers.push(Arc::clone(&reader));
                world.reader = Some(Arc::clone(&reader));
                reader
            }
        };
        let views = world.views.iter().filter_map(|held| {
            Some(ShownPart {
                view: held.view,
                kind: held.kind,
                values: Arc::clone(&held.values),
                extent: held.extent.clone(),
                shown: Arc::clone(making.board.shown(held.view)?),
                room: held.granted(),
                helpers: held.helpers.card().cloned(),
            })
        });
        let link = scenes
            .iter()
            .find(|held| held.world == world.world)
            .map(|held| Arc::clone(&held.shared.link));
        let Some(link) = link else {
            continue;
        };
        shown.push(ShownWorld {
            scene,
            cull,
            generation,
            link,
            images: Arc::clone(&world.images),
            outcome: outcome.clone(),
            reader,
            views: views.collect(),
        });
    }
    Ok(shown)
}

/// The view a shader reads the image of a view by, made when its texture changes.
pub(super) struct BoundView {
    pub(super) view: ViewOutputId,
    bound: Option<ViewId>,
}

impl BoundView {
    pub(super) fn new(view: ViewOutputId) -> Self {
        Self { view, bound: None }
    }

    /// Names the texture its last image wrote, when it is another one. Whether the image of the view
    /// is to be drawn again by what shows it.
    pub(super) fn serve(&mut self, device: &GpuDevice, board: &ViewBoard) -> bool {
        let Some(shown) = board.shown(self.view) else {
            return false;
        };
        let Some(texture) = shown.unbound() else {
            return false;
        };
        let made = device.create_view(&TextureViewDesc {
            resource: ViewResource::Texture(texture),
            writable: false,
        });
        // Refused for a texture not resident yet, or gone since: the next image says it again.
        let Ok(view) = made else {
            return false;
        };
        shown.bind(texture, view.index());
        self.give_back(device);
        self.bound = Some(view);
        true
    }

    /// Gives its place back.
    pub(super) fn give_back(&mut self, device: &GpuDevice) {
        if let Some(view) = self.bound.take() {
            // Refused by a device that ends only: it ends with it.
            let _ = device.destroy(DeviceObject::View(view));
        }
    }
}

/// The key every consumer of the scene of `world` shares.
pub(super) fn scene_key(world: TrackId) -> NameKey {
    of_rank(names::SCENE_KEY, world.to_raw().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A final pass being made is waited for; one refused is said to the one who paints the window,
    /// by its code. Fault to be seen: the refusal taken for a matter of time, the view never drawn and
    /// nothing said.
    #[test]
    fn a_painted_window_says_why_its_view_is_not_laid() {
        assert_eq!(
            kept_by_the_painter(ScreenPassError::NotReady),
            OutputDrawing::Waiting
        );
        let absent = ScreenPassError::ShaderAbsent;
        assert_eq!(
            kept_by_the_painter(absent),
            OutputDrawing::Refused(absent.code())
        );
    }
}
