//! The views open: who asks them, and what each shows
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/007-api-publique.md`,
//! §3.20). The table is changed off the image, under a lock no image takes; the image of a view is
//! read by a few atomic words.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos, RawHandle};
use t3dd_collections::RingReader;
use t3dd_frame::conductor::{ImageRequestHandle, OutputId};
use t3dd_gpu::{BindIndex, EXTENT_AXES, TextureId};
use t3dd_module::ServiceRequester;
use t3dd_render_graph::{OutputExtent, RenderOutputId};

use crate::error::RenderError;
use crate::helpers::batch::{GridLines, HelperBatch};
use crate::helpers::feed::HelperFeed;
use crate::helpers::given::{HelperChange, HelperRules, ShownBatch, ViewHelpers};
use crate::scene::at;
use crate::settings::RenderHelperSettings;
use crate::view::camera::CameraPlace;
use crate::view::desc::{CameraSource, ViewChange, ViewDesc, ViewExtent, ViewOutputId};
use crate::view::passes::ViewRanks;

/// Fixed (structure): the places of views, the highest bound of `render.views.max_per_image`: the
/// words of each are made once, so that they are read without a lock.
pub const VIEW_PLACES: u32 = 256;
/// Fixed (structure): the word of no texture: no handle has the generation zero.
const NO_TEXTURE: u64 = 0;

/// The image of a view, for what draws it into its interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewImage {
    /// Where a shader reads it.
    pub bind: BindIndex,
    /// The number of the image that wrote it: it grows with each new one.
    pub timeline: u64,
}

/// What a view shows: written by the pass that ends it and by the point of service.
#[derive(Debug, Default)]
pub struct ShownView {
    /// The generation of the view of this place; zero when it is free.
    generation: AtomicU32,
    /// The texture the last image wrote, as the word of its handle.
    texture: AtomicU64,
    /// The number of that image.
    image: AtomicU64,
    /// The texture `bind` names.
    bound: AtomicU64,
    /// Where a shader reads `bound`.
    bind: AtomicU32,
    /// The last image `bound` was known to hold.
    bound_image: AtomicU64,
    /// The form of the graph that drew it last, never used again; zero before, and while the words
    /// below move to another.
    form: AtomicU64,
    /// Its rank in that form.
    rank: AtomicU32,
    /// The rank of its world in that form.
    world_rank: AtomicU32,
    /// The first image of that form that drew it, as the conductor numbers it.
    first: AtomicU64,
    /// The last one.
    last: AtomicU64,
}

/// The images of an output that drew a view under the same names of passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DrawnImages {
    /// The ranks that name its passes.
    pub(crate) ranks: ViewRanks,
    /// The first of these images, as the conductor numbers them.
    pub(crate) first: u64,
    /// The last one.
    pub(crate) last: u64,
}

impl ShownView {
    /// The image `image` writes `texture` for the view of `generation`; nothing when the place is
    /// that of another one, the passes of a view closed drawing until the graph drops them. In an
    /// image: three words.
    pub fn note(&self, generation: NonZeroU32, texture: TextureId, image: u64) {
        if self.generation.load(Ordering::Acquire) != generation.get() {
            return;
        }
        self.texture
            .store(texture.raw().to_word(), Ordering::Relaxed);
        self.image.store(image, Ordering::Release);
    }

    /// The image `image` of the conductor draws the view of `generation` with the form `form` of the
    /// graph, where its passes are those of `ranks`; nothing when the place is that of another view.
    /// In an image: one word, more at the first one of a form.
    pub(crate) fn note_drawn(
        &self,
        generation: NonZeroU32,
        ranks: ViewRanks,
        (form, image): (u64, u64),
    ) {
        if self.generation.load(Ordering::Acquire) != generation.get() {
            return;
        }
        if self.form.load(Ordering::Relaxed) == form {
            self.last.store(image, Ordering::Release);
            return;
        }
        self.form.store(0, Ordering::Relaxed);
        fence(Ordering::Release);
        self.rank.store(ranks.view, Ordering::Relaxed);
        self.world_rank.store(ranks.world, Ordering::Relaxed);
        self.first.store(image, Ordering::Relaxed);
        self.last.store(image, Ordering::Relaxed);
        self.form.store(form, Ordering::Release);
    }

    /// The images that drew it with the last form of the graph; `None` before one, and at the instant
    /// another form takes over. Off the image.
    fn drawn(&self) -> Option<DrawnImages> {
        let form = self.form.load(Ordering::Acquire);
        let ranks = ViewRanks {
            view: self.rank.load(Ordering::Relaxed),
            world: self.world_rank.load(Ordering::Relaxed),
        };
        let first = self.first.load(Ordering::Relaxed);
        let last = self.last.load(Ordering::Relaxed);
        fence(Ordering::Acquire);
        let is_whole = form != 0 && self.form.load(Ordering::Relaxed) == form;
        is_whole.then_some(DrawnImages { ranks, first, last })
    }

    /// The texture written last that has no place among the bindings yet. Off the image.
    pub fn unbound(&self) -> Option<TextureId> {
        let bound = self.bound.load(Ordering::Relaxed);
        self.texture()
            .filter(|texture| texture.raw().to_word() != bound)
    }

    /// The texture written last.
    fn texture(&self) -> Option<TextureId> {
        RawHandle::from_word(self.texture.load(Ordering::Relaxed)).map(TextureId::from_raw)
    }

    /// A shader reads `texture` at `bind`. Off the image.
    pub fn bind(&self, texture: TextureId, bind: BindIndex) {
        self.bind.store(bind.0, Ordering::Relaxed);
        self.bound_image
            .store(self.image.load(Ordering::Acquire), Ordering::Relaxed);
        self.bound.store(texture.raw().to_word(), Ordering::Release);
    }

    /// Its image, once it has one.
    fn image(&self) -> Option<ViewImage> {
        let bound = self.bound.load(Ordering::Acquire);
        if bound == NO_TEXTURE {
            return None;
        }
        // A texture made again is shown once bound: the one before, still alive, until then.
        let timeline = if self.texture.load(Ordering::Relaxed) == bound {
            self.image.load(Ordering::Acquire)
        } else {
            self.bound_image.load(Ordering::Relaxed)
        };
        Some(ViewImage {
            bind: BindIndex(self.bind.load(Ordering::Relaxed)),
            timeline,
        })
    }

    /// What `read` finds here for `view`: nothing once it is closed, even meanwhile, so that what
    /// another view shows is never given.
    fn of_view<R>(&self, view: ViewOutputId, read: impl FnOnce(&Self) -> Option<R>) -> Option<R> {
        let generation = view.raw().generation().get();
        let same = || self.generation.load(Ordering::Acquire) == generation;
        let found = same().then(|| read(self)).flatten();
        found.filter(|_| same())
    }

    /// The place holds the view of `generation`, or none with zero: nothing shown yet.
    fn begin(&self, generation: u32) {
        self.generation.store(0, Ordering::Release);
        self.texture.store(NO_TEXTURE, Ordering::Relaxed);
        self.bound.store(NO_TEXTURE, Ordering::Relaxed);
        self.image.store(0, Ordering::Relaxed);
        self.form.store(0, Ordering::Relaxed);
        self.generation.store(generation, Ordering::Release);
    }
}

/// A place of the table.
#[derive(Debug)]
struct Place {
    generation: NonZeroU32,
    desc: Option<ViewDesc>,
    /// The hand its camera is in.
    held: Option<RingReader<CameraPlace>>,
    /// Its aids.
    helpers: ViewHelpers,
}

/// The size a view is drawn at, and that of its output, width then height, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ViewSizes {
    pub(crate) drawn: [u32; EXTENT_AXES],
    pub(crate) output: [u32; EXTENT_AXES],
}

/// An output of the graph that no window shows: the module that opened it adds its stage and draws
/// its images, for a capture, a bench or a machine without a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffscreenOutput {
    /// The output, as `RenderGraphs::open_output` named it.
    pub graph: RenderOutputId,
    /// Its stage and the generation of its place, as `StageState::Added` gave them; `None` while
    /// the conductor has not added it: its first graph, which goes with the stage, is made of the
    /// passes of its views.
    pub stage: Option<(OutputId, u32)>,
}

/// The views open, by place.
#[derive(Debug)]
pub(crate) struct ViewTable {
    places: Vec<Place>,
    /// The most views open at once.
    most: u32,
    /// Raised by every change.
    version: u64,
    /// The outputs open at the last point of service, and their sizes.
    outputs: Vec<(RenderOutputId, OutputExtent)>,
    /// The outputs no window shows.
    offscreen: Vec<OffscreenOutput>,
    /// The settings `render.helpers.*`, and whether they changed since the last point of service.
    helper_rules: HelperRules,
    helper_rules_changed: bool,
}

impl ViewTable {
    fn new() -> Self {
        Self {
            places: Vec::new(),
            // Without a card, no budget bounds them.
            most: VIEW_PLACES,
            version: 0,
            outputs: Vec::new(),
            offscreen: Vec::new(),
            helper_rules: RenderHelperSettings::default().rules(),
            helper_rules_changed: false,
        }
    }

    /// The aids of every view follow `rules` from now on.
    pub(crate) fn set_helper_rules(&mut self, rules: HelperRules) {
        self.helper_rules_changed |= self.helper_rules != rules;
        self.helper_rules = rules;
    }

    /// `render.helpers.capacity`.
    pub(crate) fn helper_capacity(&self) -> u32 {
        self.helper_rules.capacity
    }

    /// The measures of a grid a command shows.
    pub(crate) fn helper_grid(&self) -> GridLines {
        self.helper_rules.grid
    }

    /// The aids of `view`, and the rules they follow.
    fn helpers(
        &mut self,
        view: ViewOutputId,
    ) -> Result<(&mut ViewHelpers, HelperRules), RenderError> {
        self.get(view)?;
        let rules = self.helper_rules;
        Ok((&mut self.places[at(view.raw().index())].helpers, rules))
    }

    /// What the passes of `view` read of its aids; `None` while there is none to draw.
    pub(crate) fn helper_feed(&self, view: ViewOutputId) -> Option<&Arc<HelperFeed>> {
        self.get(view).ok()?;
        self.places[at(view.raw().index())].helpers.feed()
    }

    /// The batches of aids the commands show in `view`, the oldest first.
    pub(crate) fn shown_helpers(&self, view: ViewOutputId) -> Result<&[ShownBatch], RenderError> {
        self.get(view)?;
        Ok(self.places[at(view.raw().index())].helpers.shown())
    }

    /// Notes what `change` asks: other passes, once the aids of a view come or go.
    fn note_helpers(&mut self, change: HelperChange) {
        if change == HelperChange::Service {
            self.version += 1;
        }
    }

    /// A point of service at `now` for the aids of every view: whether an image is wanted, and when
    /// the next batch leaves.
    pub(crate) fn serve_helpers(&mut self, now: Nanos) -> (bool, Option<Nanos>) {
        let again = core::mem::take(&mut self.helper_rules_changed);
        let rules = self.helper_rules;
        let (mut wants_image, mut next) = (false, None);
        for rank in 0..self.places.len() {
            let (change, leaves) = self.places[rank].helpers.serve(now, &rules, again);
            self.note_helpers(change);
            wants_image |= change != HelperChange::Same;
            next = next.into_iter().chain(leaves).min();
        }
        (wants_image, next)
    }

    /// The outputs no window shows.
    pub(crate) fn offscreen(&self) -> &[OffscreenOutput] {
        &self.offscreen
    }

    /// `output` is as it says from now on, known before or not.
    fn set_offscreen(&mut self, output: OffscreenOutput) {
        self.remove_offscreen(output.graph);
        self.offscreen.push(output);
    }

    fn remove_offscreen(&mut self, graph: RenderOutputId) {
        self.offscreen.retain(|held| held.graph != graph);
    }

    /// The outputs open now.
    pub(crate) fn set_outputs(&mut self, outputs: Vec<(RenderOutputId, OutputExtent)>) {
        self.outputs = outputs;
    }

    /// Whether `desc` may be drawn: a view larger than its output is refused, one of an output not
    /// open yet waits for it.
    fn check(&self, desc: &ViewDesc) -> Result<(), RenderError> {
        desc.check()?;
        self.check_extent(desc)
    }

    /// The size of `output`; `None` while it is not open.
    fn output_size(&self, output: RenderOutputId) -> Option<[u32; EXTENT_AXES]> {
        let (_, extent) = self.outputs.iter().find(|(held, _)| *held == output)?;
        Some(extent.read())
    }

    /// Whether the size asked by `desc` is within its output.
    fn check_extent(&self, desc: &ViewDesc) -> Result<(), RenderError> {
        let ViewExtent::Pixels(asked) = desc.extent else {
            return Ok(());
        };
        let over = self
            .output_size(desc.output)
            .is_some_and(|room| asked.iter().zip(room).any(|(asked, room)| *asked > room));
        if over {
            return Err(RenderError::ViewOverCapacity);
        }
        Ok(())
    }

    /// The size `desc` is drawn at, and that of its output, which holds its textures; `None` while
    /// its output is not open.
    pub(crate) fn sizes(&self, desc: &ViewDesc) -> Option<ViewSizes> {
        let output = self.output_size(desc.output)?;
        Some(ViewSizes {
            drawn: desc.extent.within(output),
            output,
        })
    }

    /// The views open.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (ViewOutputId, &ViewDesc)> {
        (0_u32..).zip(&self.places).filter_map(|(index, place)| {
            let id = ViewOutputId::from_raw(RawHandle::new(index, place.generation));
            Some((id, place.desc.as_ref()?))
        })
    }

    /// The output `from` was made again under the identifier `to`: its views follow it.
    pub(crate) fn move_output(&mut self, from: RenderOutputId, to: RenderOutputId) {
        let descs = self
            .places
            .iter_mut()
            .filter_map(|place| place.desc.as_mut());
        for desc in descs.filter(|desc| desc.output == from) {
            desc.output = to;
            self.version += 1;
        }
    }

    /// Raised by every change of the table.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The description of `view`.
    pub(crate) fn get(&self, view: ViewOutputId) -> Result<&ViewDesc, RenderError> {
        self.places
            .get(at(view.raw().index()))
            .filter(|place| place.generation == view.raw().generation())
            .and_then(|place| place.desc.as_ref())
            .ok_or(RenderError::UnknownView)
    }

    fn open(&mut self, desc: ViewDesc) -> Result<ViewOutputId, RenderError> {
        self.check(&desc)?;
        let most = self.most;
        if t3dd_base::saturated_u32(self.iter().count()) >= most {
            return Err(RenderError::ViewsFull { most });
        }
        let free = self.places.iter().position(|place| place.desc.is_none());
        let index = free.unwrap_or_else(|| {
            self.places.push(Place {
                generation: NonZeroU32::MIN,
                desc: None,
                held: None,
                helpers: ViewHelpers::default(),
            });
            self.places.len() - 1
        });
        let place = &mut self.places[index];
        place.desc = Some(desc);
        self.version += 1;
        Ok(ViewOutputId::from_raw(RawHandle::new(
            t3dd_base::saturated_u32(index),
            place.generation,
        )))
    }

    fn close(&mut self, view: ViewOutputId) -> Result<(), RenderError> {
        self.get(view)?;
        let place = &mut self.places[at(view.raw().index())];
        place.desc = None;
        place.held = None;
        place.helpers = ViewHelpers::default();
        place.generation = place.generation.checked_add(1).unwrap_or(NonZeroU32::MIN);
        self.version += 1;
        Ok(())
    }

    fn set(&mut self, view: ViewOutputId, change: &ViewChange) -> Result<ViewDesc, RenderError> {
        let desc = self.get(view)?.with(change);
        desc.check()?;
        // An output made smaller since draws the view within it: the size kept is not at fault.
        if change.extent.is_some() {
            self.check_extent(&desc)?;
        }
        self.places[at(view.raw().index())].desc = Some(desc);
        self.version += 1;
        Ok(desc)
    }

    /// The camera of `view` is in the hand `held` from now on.
    pub(crate) fn hold(
        &mut self,
        view: ViewOutputId,
        held: RingReader<CameraPlace>,
    ) -> Result<(), RenderError> {
        self.set(
            view,
            &ViewChange {
                camera: Some(CameraSource::Held),
                ..ViewChange::default()
            },
        )?;
        self.places[at(view.raw().index())].held = Some(held);
        Ok(())
    }

    /// The hand the camera of `view` is in; `None` for a view seen from elsewhere.
    pub(crate) fn held(&self, view: ViewOutputId) -> Option<RingReader<CameraPlace>> {
        let desc = self.get(view).ok()?;
        if desc.camera != CameraSource::Held {
            return None;
        }
        self.places[at(view.raw().index())].held.clone()
    }
}

/// The views as the module and those who ask them share them.
#[derive(Debug)]
pub(crate) struct ViewBoard {
    table: Mutex<ViewTable>,
    shown: Box<[Arc<ShownView>]>,
    /// What asks the images; none until the module met the conductor.
    images: OnceLock<ImageRequestHandle>,
    /// Who shows the views in an interface: asked once a view has an image to read.
    shower: Mutex<Option<ServiceRequester>>,
}

impl ViewBoard {
    pub(crate) fn new() -> Self {
        Self {
            table: Mutex::new(ViewTable::new()),
            shown: (0..VIEW_PLACES).map(|_| Arc::default()).collect(),
            images: OnceLock::new(),
            shower: Mutex::new(None),
        }
    }

    /// Reads or changes the table. Off the image.
    pub(crate) fn with<R>(&self, work: impl FnOnce(&mut ViewTable) -> R) -> R {
        work(&mut self.table.locked())
    }

    /// Asks images by what `requests` gives, from now on. Off the image.
    pub(crate) fn ask_images_by(&self, requests: impl FnOnce() -> ImageRequestHandle) {
        let _ = self.images.get_or_init(requests);
    }

    /// Asks an image of every stage. Nothing before the module met the conductor: the first image of
    /// a view is asked then.
    pub(crate) fn ask_image(&self) {
        if let Some(images) = self.images.get() {
            images.request_all();
        }
    }

    /// Asks who shows the views to look at them again: one has its first image, the scene has a mesh
    /// more on the card, or the render can draw more or less than before. Off the image.
    pub(crate) fn ask_shower(&self) {
        if let Some(shower) = &*self.shower.locked() {
            shower.request();
        }
    }

    /// The most views there may be from now on: those open past it stay.
    pub(crate) fn set_most(&self, most: u32) {
        self.with(|table| table.most = most.clamp(1, VIEW_PLACES));
    }

    /// What `view` shows.
    pub(crate) fn shown(&self, view: ViewOutputId) -> Option<&Arc<ShownView>> {
        self.shown.get(at(view.raw().index()))
    }

    pub(crate) fn open(&self, desc: ViewDesc) -> Result<ViewOutputId, RenderError> {
        self.with(|table| {
            let view = table.open(desc)?;
            if let Some(shown) = self.shown(view) {
                shown.begin(view.raw().generation().get());
            }
            Ok(view)
        })
    }

    pub(crate) fn close(&self, view: ViewOutputId) -> Result<(), RenderError> {
        self.with(|table| {
            table.close(view)?;
            if let Some(shown) = self.shown(view) {
                shown.begin(0);
            }
            Ok(())
        })
    }

    /// The card left with the images of the views: none is shown until another one draws them.
    pub(crate) fn forget_images(&self) {
        self.with(|table| {
            for (view, _) in table.iter() {
                if let Some(shown) = self.shown(view) {
                    shown.begin(view.raw().generation().get());
                }
            }
        });
    }

    /// Closes the views of `output`, whose window is gone.
    pub(crate) fn close_all(&self, output: RenderOutputId) {
        let views: Vec<ViewOutputId> = self.with(|table| {
            let views = table.iter().filter(|(_, desc)| desc.output == output);
            views.map(|(view, _)| view).collect()
        });
        for view in views {
            // Closed by another meanwhile: nothing is left to close.
            let _ = self.close(view);
        }
    }

    pub(crate) fn set(
        &self,
        view: ViewOutputId,
        change: &ViewChange,
    ) -> Result<ViewDesc, RenderError> {
        self.with(|table| table.set(view, change))
    }

    /// Makes `batches` the aids of `view`, those of the commands apart. Whether the point of service
    /// is wanted.
    fn give_helpers(
        &self,
        view: ViewOutputId,
        batches: &[HelperBatch],
    ) -> Result<bool, RenderError> {
        let change = self.with(|table| {
            let (helpers, rules) = table.helpers(view)?;
            let most = rules.capacity;
            let change = helpers
                .give(batches, &rules)
                .ok_or(RenderError::HelpersFull { most })?;
            table.note_helpers(change);
            Ok::<_, RenderError>(change)
        })?;
        if change == HelperChange::Content {
            self.ask_image();
        }
        Ok(change == HelperChange::Service)
    }

    /// The image of `view`: no lock.
    pub(crate) fn image(&self, view: ViewOutputId) -> Option<ViewImage> {
        self.shown(view)?.of_view(view, ShownView::image)
    }
}

/// The views of the render, for the modules that ask some: clone it for each of them. A change is
/// applied at the next point of service, off the image.
#[derive(Clone, Debug)]
pub struct RenderViews {
    board: Arc<ViewBoard>,
    service: ServiceRequester,
}

impl RenderViews {
    /// The views of a render that has no card, whose service is `service`: for the tests of who
    /// opens some, without a host.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn without_a_render(service: ServiceRequester) -> Self {
        Self::new(Arc::new(ViewBoard::new()), service)
    }

    pub(crate) fn new(board: Arc<ViewBoard>, service: ServiceRequester) -> Self {
        Self { board, service }
    }

    pub(crate) fn board(&self) -> &Arc<ViewBoard> {
        &self.board
    }

    /// Asks the point of service of the render.
    pub(crate) fn ask(&self) {
        self.service.request();
    }

    /// Whether `other` are the views of the same render: one started again has others.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.board, &other.board)
    }

    /// Asks `service` each time a view has its first image, or another texture; and each time what
    /// `RenderModule::holds_scene` and `RenderModule::undrawn` say may have changed, the render
    /// stopped included. What shows a view in an interface then lays it, or takes it away. The last
    /// one given alone is asked. Off the image.
    pub fn follow_images(&self, service: ServiceRequester) {
        *self.board.shower.locked() = Some(service);
    }

    /// Opens a view: the contribution of its output is made again, compiled in the background.
    ///
    /// # Errors
    ///
    /// `render.views_full`, `render.view_invalid`, `render.view_over_capacity`,
    /// `render.capability_missing`.
    pub fn open_view(&self, desc: ViewDesc) -> Result<ViewOutputId, RenderError> {
        let opened = self.board.open(desc)?;
        self.ask();
        Ok(opened)
    }

    /// Closes a view: its passes leave its output.
    ///
    /// # Errors
    ///
    /// `render.unknown_view`.
    pub fn close_view(&self, view: ViewOutputId) -> Result<(), RenderError> {
        self.board.close(view)?;
        self.ask();
        Ok(())
    }

    /// Changes a view. Its camera, its projection, its layers and its size, within that of its
    /// output, compile nothing.
    ///
    /// # Errors
    ///
    /// `render.unknown_view`, and those of `open_view`: the view then stays as it was.
    pub fn set_view(&self, view: ViewOutputId, change: ViewChange) -> Result<(), RenderError> {
        self.board.set(view, &change)?;
        self.ask();
        Ok(())
    }

    /// Draws `batches` over the image of `view`, in this order, in the place of those given before; none
    /// takes them away. Call it at each image of an interface if you like: nothing is allocated, sent
    /// nor recorded while the batches are the same. They come before those of the commands, which wait
    /// when no room is left. Off the image.
    ///
    /// # Errors
    ///
    /// `render.unknown_view`; `render.helpers_full`, those before staying.
    pub fn set_helpers(
        &self,
        view: ViewOutputId,
        batches: &[HelperBatch],
    ) -> Result<(), RenderError> {
        if self.board.give_helpers(view, batches)? {
            self.ask();
        }
        Ok(())
    }

    /// Draws `batch` over the image of `view` too, for `lasts`, or until it is cleared: its number.
    pub(crate) fn show_helpers(
        &self,
        view: ViewOutputId,
        batch: HelperBatch,
        lasts: Option<NanoDuration>,
    ) -> Result<u64, RenderError> {
        let id = self.board.with(|table| {
            let (helpers, rules) = table.helpers(view)?;
            let most = rules.capacity;
            let shown = helpers.show(batch, lasts, &rules);
            let id = shown.ok_or(RenderError::HelpersFull { most })?;
            table.note_helpers(HelperChange::Service);
            Ok::<_, RenderError>(id)
        })?;
        self.ask();
        Ok(id)
    }

    /// Takes away the batch `id` `show_helpers` drew, or every one: what they were.
    pub(crate) fn clear_helpers(
        &self,
        view: ViewOutputId,
        id: Option<u64>,
    ) -> Result<Vec<ShownBatch>, RenderError> {
        let taken = self.board.with(|table| {
            let (helpers, rules) = table.helpers(view)?;
            let taken = helpers.clear(id, &rules);
            if !taken.is_empty() {
                table.note_helpers(HelperChange::Service);
            }
            Ok::<_, RenderError>(taken)
        })?;
        if id.is_some() && taken.is_empty() {
            return Err(RenderError::UnknownHelpers);
        }
        self.ask();
        Ok(taken)
    }

    /// Draws the views of `output`, which no window shows: said once it is open, and again once its
    /// stage is added. Applied at the next point of service.
    pub fn set_offscreen(&self, output: OffscreenOutput) {
        self.board.with(|table| table.set_offscreen(output));
        self.ask();
    }

    /// Draws no more in the output `graph`, which `set_offscreen` said: its views are closed at the
    /// next point of service. Nothing for one never said.
    pub fn remove_offscreen(&self, graph: RenderOutputId) {
        self.board.with(|table| table.remove_offscreen(graph));
        self.ask();
    }

    /// Whether `view` is open. From any thread, without a lock.
    pub fn is_open(&self, view: ViewOutputId) -> bool {
        self.board
            .shown(view)
            .is_some_and(|shown| shown.of_view(view, |_| Some(())).is_some())
    }

    /// The image of a view; `None` before its first one, and once it is closed. From any thread,
    /// without a lock.
    pub fn image(&self, view: ViewOutputId) -> Option<ViewImage> {
        self.board.image(view)
    }

    /// The images that drew a view, to look for their times of the card.
    pub(crate) fn drawn(&self, view: ViewOutputId) -> Option<DrawnImages> {
        self.board.shown(view)?.of_view(view, ShownView::drawn)
    }

    /// The size a view is drawn at, width then height, in pixels: from the corner of its textures,
    /// which may be larger. `None` while its output is not open, and once it is closed.
    pub fn drawn_extent(&self, view: ViewOutputId) -> Option<[u32; EXTENT_AXES]> {
        self.board.with(|table| {
            let desc = table.get(view).ok()?;
            Some(table.sizes(desc)?.drawn)
        })
    }

    /// The texture the last image of a view was written in, to write it to a file
    /// (`gpu.texture.export`): in the linear colours of the render. `None` before its first image,
    /// and once it is closed.
    pub fn texture(&self, view: ViewOutputId) -> Option<TextureId> {
        self.board.shown(view)?.of_view(view, ShownView::texture)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::TrackId;
    use t3dd_base::test_support::{Outcome, name_key};
    use t3dd_ecs::EntityHandle;

    use super::*;
    use crate::view::camera::Projection;
    use crate::view::desc::{ALL_LAYERS, ViewKind, ViewRules};

    /// A view of the main world on an output that need not be open.
    fn desc() -> ViewDesc {
        ViewDesc {
            name: name_key("main"),
            output: t3dd_render_graph::test_support::output_id(0),
            world: TrackId::MAIN,
            kind: ViewKind::Main,
            projection: Projection::default(),
            camera: CameraSource::Entity(EntityHandle::DANGLING),
            extent: ViewExtent::Output,
            layers: ALL_LAYERS,
            rules: ViewRules::default(),
        }
    }

    /// The images that drew a view are those of one form of the graph: another one, where its passes may
    /// have other names, begins anew, and a view that takes the place of one closed begins with none.
    /// Faults to see failing: the first image kept from one form to the next; the images of a view
    /// closed given for those of the next.
    #[test]
    fn the_images_of_a_view_are_those_of_one_form() {
        let shown = ShownView::default();
        shown.begin(1);
        assert_eq!(shown.drawn(), None);
        let its = NonZeroU32::MIN;
        let ranks = ViewRanks { view: 1, world: 0 };
        for image in [7, 9] {
            shown.note_drawn(its, ranks, (3, image));
        }
        let images = |ranks, first, last| Some(DrawnImages { ranks, first, last });
        assert_eq!(shown.drawn(), images(ranks, 7, 9));
        let other = ViewRanks { view: 0, world: 0 };
        shown.note_drawn(its, other, (4, 12));
        assert_eq!(shown.drawn(), images(other, 12, 12));
        shown.begin(2);
        shown.note_drawn(its, ranks, (4, 13));
        assert_eq!(shown.drawn(), None);
    }

    fn texture(index: u32) -> TextureId {
        TextureId::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    /// A view closed is refused, though another took its place. Fault to see failing: the place
    /// alone compared.
    #[test]
    fn stale_view_id_is_refused() -> Outcome {
        let board = ViewBoard::new();
        board.set_most(1);
        let first = board.open(desc())?;
        assert_eq!(board.open(desc()), Err(RenderError::ViewsFull { most: 1 }));
        board.close(first)?;
        let second = board.open(desc())?;
        assert_eq!(first.raw().index(), second.raw().index());
        assert_eq!(board.close(first), Err(RenderError::UnknownView));
        assert_eq!(
            board.set(first, &ViewChange::default()),
            Err(RenderError::UnknownView)
        );
        assert_eq!(board.with(|table| table.get(second).copied()), Ok(desc()));
        Ok(())
    }

    /// A view has no image before the first one, keeps the one before while the texture made again
    /// has no place, and gives none once closed. Fault to see failing: the number of the new texture
    /// given with the place of the old one.
    #[test]
    fn a_view_shows_what_is_bound() -> Outcome {
        let board = ViewBoard::new();
        let view = board.open(desc())?;
        assert_eq!(board.image(view), None);
        let shown = Arc::clone(board.shown(view).ok_or("a place")?);
        let its = view.raw().generation();
        shown.note(its, texture(4), 1);
        assert_eq!(board.image(view), None);
        assert_eq!(shown.unbound(), Some(texture(4)));
        shown.bind(texture(4), BindIndex(9));
        shown.note(its, texture(4), 2);
        let image = |bind, timeline| {
            Some(ViewImage {
                bind: BindIndex(bind),
                timeline,
            })
        };
        assert_eq!(shown.unbound(), None);
        assert_eq!(board.image(view), image(9, 2));
        shown.note(its, texture(5), 3);
        assert_eq!(board.image(view), image(9, 1));
        shown.bind(texture(5), BindIndex(7));
        assert_eq!(board.image(view), image(7, 3));
        // The device left with its textures: the view waits for the next one.
        board.forget_images();
        assert_eq!((board.image(view), shown.unbound()), (None, None));
        shown.note(its, texture(6), 4);
        assert_eq!(shown.unbound(), Some(texture(6)));
        board.close(view)?;
        assert_eq!(board.image(view), None);
        Ok(())
    }

    /// The passes of a view closed draw until the graph drops them: what they write is never the
    /// image of the view that took its place. Fault to see failing: the generation not compared.
    #[test]
    fn passes_of_a_closed_view_say_nothing_of_the_next() -> Outcome {
        let board = ViewBoard::new();
        let first = board.open(desc())?;
        board.close(first)?;
        let second = board.open(desc())?;
        let shown = board.shown(second).ok_or("a place")?;
        shown.note(first.raw().generation(), texture(4), 1);
        assert_eq!(shown.unbound(), None);
        shown.note(second.raw().generation(), texture(5), 2);
        assert_eq!(shown.unbound(), Some(texture(5)));
        Ok(())
    }

    /// What this build cannot do is refused by its name, and the view stays as it was. Fault to see
    /// failing: the change written before it is checked.
    #[test]
    fn a_change_refused_leaves_the_view() -> Outcome {
        let board = ViewBoard::new();
        let view = board.open(desc())?;
        let refused = ViewChange {
            rules: Some(ViewRules {
                picking: true,
                ..ViewRules::default()
            }),
            layers: Some(2),
            ..ViewChange::default()
        };
        assert_eq!(
            board.set(view, &refused),
            Err(RenderError::CapabilityMissing { what: "picking" })
        );
        let empty = ViewChange {
            extent: Some(ViewExtent::Pixels([0, 4])),
            ..ViewChange::default()
        };
        assert_eq!(board.set(view, &empty), Err(RenderError::ViewInvalid));
        assert_eq!(board.with(|table| table.get(view).copied()), Ok(desc()));
        Ok(())
    }

    /// A view larger than its output is refused; as large, it is not. Fault to see failing: one side
    /// alone compared; the size kept compared at each change.
    #[test]
    fn a_view_larger_than_its_output_is_refused() -> Outcome {
        let board = ViewBoard::new();
        let output = (desc().output, OutputExtent::new([64, 32], Arc::default()));
        board.with(|table| table.set_outputs(vec![output]));
        let sized = |extent| ViewDesc {
            extent: ViewExtent::Pixels(extent),
            ..desc()
        };
        assert_eq!(
            board.open(sized([64, 33])),
            Err(RenderError::ViewOverCapacity)
        );
        let view = board.open(sized([64, 32]))?;
        // The output made smaller: a change that says nothing of the size is taken all the same.
        let smaller = (desc().output, OutputExtent::new([32, 32], Arc::default()));
        board.with(|table| table.set_outputs(vec![smaller]));
        let change = ViewChange {
            layers: Some(2),
            ..ViewChange::default()
        };
        assert_eq!(board.set(view, &change)?.layers, 2);
        let size = ViewChange {
            extent: Some(ViewExtent::Pixels([64, 32])),
            ..ViewChange::default()
        };
        assert_eq!(board.set(view, &size), Err(RenderError::ViewOverCapacity));
        Ok(())
    }

    /// An output no window shows is known once, its stage said after it. Fault to see failing: the
    /// second word pushed beside the first.
    #[test]
    fn an_offscreen_output_is_known_once() {
        let mut table = ViewTable::new();
        let graph = t3dd_render_graph::test_support::output_id(3);
        let opened = OffscreenOutput { graph, stage: None };
        table.set_offscreen(opened);
        assert_eq!(table.offscreen(), [opened]);
        let added = OffscreenOutput {
            stage: Some((OutputId::from_raw(1), 4)),
            ..opened
        };
        table.set_offscreen(added);
        assert_eq!(table.offscreen(), [added]);
        table.remove_offscreen(graph);
        assert_eq!(table.offscreen(), []);
    }

    /// The views of an output made again follow it, and those of a window gone are closed, no other.
    /// Fault to see failing: every view of the table moved.
    #[test]
    fn views_follow_their_output() -> Outcome {
        let board = ViewBoard::new();
        board.set_most(3);
        let output = t3dd_render_graph::test_support::output_id;
        let on = |rank| ViewDesc {
            output: output(rank),
            ..desc()
        };
        let first = board.open(on(0))?;
        let second = board.open(on(1))?;
        board.with(|table| table.move_output(output(0), output(2)));
        let of = |view| board.with(|table| table.get(view).map(|desc| desc.output));
        assert_eq!(of(first), Ok(output(2)));
        assert_eq!(of(second), Ok(output(1)));
        board.close_all(output(2));
        assert_eq!(of(first), Err(RenderError::UnknownView));
        assert_eq!(of(second), Ok(output(1)));
        Ok(())
    }
}
