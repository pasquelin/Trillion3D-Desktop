//! The main window of the editor presented by the engine, on the device its render draws on
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md).
//!
//! **Two sides.** The module [`MODULE`], in the host of the engine, off the image: it follows the
//! outputs of `present`, deposits the passes of the painted interface on the graph of the main
//! window, and gives that output to the window. [`MainPresenter`], on the main thread: it hands each
//! image composed to the output, the rectangles changed alone.
//!
//! **From one display to the other.** The editor shows its first image by its own presenter
//! ([`crate::presenter`]), before the engine opened its device. Once the output is there, its images
//! are handed to both; the surface of the engine lies under the other, filled before it is seen.
//! Shown once, it takes over and the own presenter ends. When the output goes (the engine stopped,
//! `present` switched off, no card), the own presenter comes back: the editor is never without a
//! display.
//!
//! The windows that float (lists, bubbles, palettes) keep their own presenter: the module `window`
//! holds the main window alone.

use std::sync::Arc;

use arc_swap::ArcSwapOption;
use objc2_quartz_core::CACurrentMediaTime;
use t3dd_base::{EngineError, ModuleName};
use t3dd_controls::canvas::Canvas;
use t3dd_ecs::World;
use t3dd_metal_bridge::{LayerExtent, MainThreadMarker};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StopContext,
};
use t3dd_present::{
    ChangedAreas, Handed, OutputCounters, OutputFollow, OutputRecord, OutputShared, OutputState,
    PaintedLayer, PresentShared, declare_painted,
};
use t3dd_render_graph::{ContributionId, PassSetBuilder, RenderGraphState, RenderOutputId};
use winit::event_loop::EventLoopProxy;
use winit::window::Window;

use crate::app::Wake;
use crate::handoff::PresentTimes;
use crate::presenter::{Changed, Gpu, KeptTimes, Presenter, Sent, layer};

/// The module that gives the main window its output.
pub(crate) const MODULE_NAME: ModuleName = ModuleName("editor_display");

/// Fixed (format): the contribution of the interface to the graph of the main window.
const CONTRIBUTION: ContributionId = ContributionId(1);

/// The module, as the host of the editor lists it.
pub(crate) static MODULE: DisplayModule = DisplayModule;

/// The output of the main window: given by the module, taken by the window. One window of the
/// process is lent to the engine, so one output is here.
static MAIN: MainOutput = MainOutput {
    output: ArcSwapOption::const_empty(),
    wake: ArcSwapOption::const_empty(),
};

/// What the module and the window share.
struct MainOutput {
    output: ArcSwapOption<OutputShared>,
    /// What wakes the loop of the window.
    wake: ArcSwapOption<EventLoopProxy<Wake>>,
}

impl MainOutput {
    /// Gives `output` to the window, which is woken when it is another.
    fn give(&self, output: Option<Arc<OutputShared>>) {
        let before = self.output.swap(output.clone());
        if !same(before.as_ref(), output.as_ref())
            && let Some(wake) = self.wake.load().as_ref()
        {
            // A loop already ended wakes for nothing.
            let _ = wake.send_event(Wake::Presentation);
        }
    }
}

/// Whether `one` and `other` are the same output, or both none.
fn same(one: Option<&Arc<OutputShared>>, other: Option<&Arc<OutputShared>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (None, None) => true,
        _ => false,
    }
}

/// The definition of the module.
pub(crate) struct DisplayModule;

impl ModuleDefinition for DisplayModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Display {
            opener: context.opener().clone(),
            following: None,
            deposited: None,
        }))
    }
}

/// The module running.
struct Display {
    opener: ModuleOpener,
    /// The life of `present` it follows, and the lease of that follow.
    following: Option<(Arc<PresentShared>, OutputFollow)>,
    /// The output of the graph its passes were deposited on last.
    deposited: Option<RenderOutputId>,
}

impl PreparedModule for Display {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Display {
    t3dd_module::trims_nothing!();

    /// Asked by `present` each time an output is added, made anew or let go: nothing at each lot.
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let Some(present) = t3dd_present::present_outputs(ctx.world) else {
            self.following = None;
            self.deposited = None;
            MAIN.give(None);
            return;
        };
        if !self
            .following
            .as_ref()
            .is_some_and(|(held, _)| Arc::ptr_eq(held, &present))
        {
            let follow = present.follow_outputs(self.opener.service_requester());
            self.following = Some((Arc::clone(&present), follow));
        }
        // The editor lends its main window alone: the one output there is.
        let main = present.outputs().first().cloned();
        // The failure of a record is its last one, kept once the output started again: its state says
        // what it is now.
        let main = main.filter(|record| record.shared.state() != OutputState::Failed);
        let filled = main.filter(|record| self.fills(record, ctx.world));
        MAIN.give(filled.map(|record| record.shared));
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {
        MAIN.give(None);
    }
}

impl Display {
    /// Whether the graph of `record` carries the passes of the interface, deposited on it here when
    /// it is a new one; `false` until it is open, or when they are refused.
    fn fills(&mut self, record: &OutputRecord, world: &World) -> bool {
        let Some(graph) = record.graph else {
            return false;
        };
        if self.deposited == Some(graph) {
            return true;
        }
        let Ok(state) = world.resource::<RenderGraphState>() else {
            return false;
        };
        let mut set = PassSetBuilder::new(CONTRIBUTION, 1);
        declare_painted(&mut set, &record.shared, None);
        let set = match set.finish() {
            Ok(set) => set,
            Err(error) => {
                t3dd_base::say_error!("t3dd-editor: the passes of the main window: {error}");
                return false;
            }
        };
        if state.graphs.sink().deposit(graph, set).is_err() {
            // The queue is full, a cause that passes: given again at the next service.
            self.opener.request_service();
            return false;
        }
        self.deposited = Some(graph);
        true
    }
}

/// What presents the main window: the engine once it shows it, the editor itself otherwise.
/// Dropped, it lets the output go.
#[derive(Debug)]
pub(crate) struct MainPresenter {
    /// Its own presenter: until the engine shows the window, and again once it no longer does.
    own: Option<Presenter>,
    engine: Option<EngineScreen>,
    window: Arc<Window>,
    /// The pixels of the largest screen, for an own presenter made again.
    largest_pixels: usize,
    /// The size of the images asked last.
    extent: LayerExtent,
    /// The images presented by those that ended.
    presented_before: u64,
    /// The times kept by the own presenter that ended.
    kept: KeptTimes,
    /// What the engine was sent, added to what the own presenters that ended sent.
    sent: Sent,
}

/// The output of the engine a window hands its images to.
#[derive(Debug)]
struct EngineScreen {
    shared: Arc<OutputShared>,
    layer: PaintedLayer,
    /// The images it had presented when it took over.
    presented_at_first: u64,
    /// Whether the last image composed did not reach it: it is asked again, and the engine shows the
    /// window only once it took it.
    behind: bool,
}

impl EngineScreen {
    /// The painter of `shared`, waking the loop by `wake`; `None` while another holds it.
    fn open(shared: Arc<OutputShared>, wake: EventLoopProxy<Wake>) -> Option<Self> {
        let waker = Box::new(move || {
            // A loop already ended wakes for nothing.
            let _ = wake.send_event(Wake::Presentation);
        });
        let layer = PaintedLayer::open(&shared, waker)?;
        Some(Self {
            shared,
            layer,
            presented_at_first: 0,
            behind: false,
        })
    }

    /// The images it presented so far.
    fn presented_in_all(&self) -> u64 {
        OutputCounters::read(&self.shared.counters.presented)
    }

    /// Whether it takes an image of `extent` now; when not, the loop is woken once it may.
    fn ready(&self, extent: LayerExtent) -> bool {
        self.layer.target().is_some_and(|target| {
            target.format == t3dd_gpu::TextureFormat::Bgra8Unorm
                && target.extent == [extent.width, extent.height]
        }) && self.layer.ready()
    }

    /// Whether it asks an image though nothing changed: its output holds none yet, or it missed the
    /// last one.
    fn asks(&self, extent: LayerExtent) -> bool {
        (self.behind || self.layer.target().is_some_and(|target| target.fresh))
            && self.ready(extent)
    }

    /// Whether it may show the window alone: an image of its output is on the screen, and it took
    /// the last one composed, which its next refresh shows.
    fn takes_over(&self) -> bool {
        !self.behind && self.layer.shown()
    }

    /// Hands `image`, `changed` since the last one it took: what it sent, or `None` when it could
    /// not take it. No allocation, no wait.
    fn hand(&mut self, image: &Canvas, changed: &Changed) -> Option<(usize, Option<usize>)> {
        let mut areas = ChangedAreas::none();
        if changed.is_whole() {
            areas.set_whole();
        }
        for rect in changed.areas() {
            areas.add(area_of(*rect));
        }
        if areas.is_empty() {
            // An image that changed nothing is still paced by the screen: one pixel, sent again.
            areas.add(t3dd_present::Area::new(0, 0, 1, 1));
        }
        let (mut bytes, mut count) = (0, 0);
        let extent = [image.width(), image.height()];
        let handed = self
            .layer
            .hand(extent, &areas, None, &mut |area, row_bytes, rows| {
                count += 1;
                let numbers = (
                    i64::from(area.x),
                    i64::from(area.y),
                    i64::from(area.w),
                    i64::from(area.h),
                );
                bytes += copy_rows(image, numbers, row_bytes, rows);
            });
        (handed == Handed::Taken).then_some((bytes, (!changed.is_whole()).then_some(count)))
    }
}

/// Copies the rows of `area` of `image` into `rows`, one every `row_bytes`: the bytes copied.
fn copy_rows(
    image: &Canvas,
    (x, y, w, h): (i64, i64, i64, i64),
    row_bytes: usize,
    rows: &mut [u8],
) -> usize {
    let mut copied = 0;
    for (line, place) in (y..y + h).zip(rows.chunks_mut(row_bytes.max(1))) {
        image.rows_of((x, line, w, 1), &mut |row| {
            if let Some(place) = place.get_mut(..row.len()) {
                place.copy_from_slice(row);
                copied += row.len();
            }
        });
    }
    copied
}

/// `rect` in the pixels of an output, what lies before its first pixel cut.
fn area_of(rect: crate::ui::Rect) -> t3dd_present::Area {
    let side = |value: i64| u32::try_from(value.max(0)).unwrap_or(u32::MAX);
    let (left, top) = (rect.x.max(0), rect.y.max(0));
    t3dd_present::Area::new(
        side(left),
        side(top),
        side(rect.x.saturating_add(rect.w) - left),
        side(rect.y.saturating_add(rect.h) - top),
    )
}

impl MainPresenter {
    /// The presenter of `window`, shown by `own` until the engine shows it.
    pub(crate) fn new(
        own: Presenter,
        window: Arc<Window>,
        largest_pixels: usize,
        gpu: &Gpu,
    ) -> Self {
        MAIN.wake.store(Some(Arc::new(gpu.wake())));
        Self {
            extent: own.extent(),
            own: Some(own),
            engine: None,
            window,
            largest_pixels,
            presented_before: 0,
            kept: KeptTimes::default(),
            sent: Sent::default(),
        }
    }

    /// Follows the display of the window, never waiting but to end an own presenter: the output of
    /// the engine taken once it is there, the own presenter ended once that output is shown, made
    /// again once it is gone.
    pub(crate) fn follow(&mut self, gpu: &mut Gpu, main: MainThreadMarker) -> Result<(), String> {
        let output = MAIN.output.load();
        if !same(
            self.engine.as_ref().map(|engine| &engine.shared),
            output.as_ref(),
        ) {
            if let Some(engine) = self.engine.take()
                && self.own.is_none()
            {
                self.presented_before += engine.presented_in_all() - engine.presented_at_first;
                self.own = Some(self.own_again(gpu, main)?);
            }
            self.engine = output
                .as_ref()
                .and_then(|output| EngineScreen::open(Arc::clone(output), gpu.wake()));
        }
        if let Some(own) = self.own.as_mut() {
            own.follow(gpu, main)?;
            self.extent = own.extent();
        } else {
            gpu.give_back_retired();
        }
        if let Some(engine) = self.engine.as_mut()
            && engine.takes_over()
            && let Some(own) = self.own.take()
        {
            engine.presented_at_first = engine.presented_in_all();
            self.presented_before += own.times().presented;
            self.sent = self.sent.after(own.sent());
            self.kept.add(own.close_keeping_times(gpu)?);
        }
        Ok(())
    }

    /// An own presenter of the window, whose first image is whole.
    fn own_again(&self, gpu: &mut Gpu, main: MainThreadMarker) -> Result<Presenter, String> {
        let size = (self.extent, self.largest_pixels);
        Presenter::new(gpu, &self.window, size, &layer(true), main)
    }

    /// Whether an image is asked though nothing changed: the output of the engine holds none yet,
    /// or the own presenter was just made.
    pub(crate) fn asks_image(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.asks(self.extent))
            || self.own.as_ref().is_some_and(|own| own.sent().images == 0)
    }

    /// Asks the images at `extent` pixels: the surface of the engine follows the window by itself.
    pub(crate) fn resize(
        &mut self,
        gpu: &mut Gpu,
        (extent, screen): (LayerExtent, Option<usize>),
    ) -> Result<(), String> {
        self.extent = extent;
        match self.own.as_mut() {
            Some(own) => own.resize(gpu, (extent, screen)),
            None => Ok(()),
        }
    }

    /// The size of the images asked.
    pub(crate) fn extent(&self) -> LayerExtent {
        self.extent
    }

    /// The size its surface took last.
    #[cfg(feature = "self-test")]
    pub(crate) fn taken(&self) -> LayerExtent {
        if let Some(own) = &self.own {
            return own.taken();
        }
        self.engine
            .as_ref()
            .and_then(|engine| engine.layer.target())
            .map_or(self.extent, |target| LayerExtent {
                width: target.extent[0],
                height: target.extent[1],
            })
    }

    /// Follows the screen of its window, of period `period_ms`: the engine reads it by itself.
    pub(crate) fn follow_screen(
        &mut self,
        period_ms: f32,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        match self.own.as_mut() {
            Some(own) => own.follow_screen(period_ms, main),
            None => Ok(()),
        }
    }

    /// Takes `period_ms` as the period of a screen that gives none.
    pub(crate) fn set_assumed_period_ms(&mut self, period_ms: f32) {
        if let Some(own) = self.own.as_mut() {
            own.set_assumed_period_ms(period_ms);
        }
    }

    /// Whether an image can be handed over now; when not, the loop is woken when it can. The one
    /// that shows the window decides.
    pub(crate) fn ready(&mut self, gpu: &Gpu, paced: bool) -> bool {
        match (self.own.as_mut(), self.engine.as_ref()) {
            (Some(own), _) => own.ready(gpu, paced),
            (None, Some(engine)) => engine.ready(self.extent),
            (None, None) => false,
        }
    }

    /// Hands `image` over, `changed` since the one before: whether the one that shows the window
    /// took it.
    pub(crate) fn present_changed(
        &mut self,
        gpu: &mut Gpu,
        image: &Canvas,
        changed: &Changed,
    ) -> Result<bool, String> {
        if let Some(own) = self.own.as_mut() {
            // Not shown yet, the engine takes each image whole; one it could not take is asked again
            // (`EngineScreen::asks`), so that the window never stays on an older image.
            if let Some(engine) = self.engine.as_mut() {
                engine.behind =
                    !engine.ready(self.extent) || engine.hand(image, &Changed::whole()).is_none();
            }
            return own.present_changed(gpu, image, changed);
        }
        let Some((bytes, areas)) = self
            .engine
            .as_mut()
            .and_then(|engine| engine.hand(image, changed))
        else {
            return Ok(false);
        };
        self.sent = Sent {
            images: self.sent.images + 1,
            bytes: self.sent.bytes + bytes as u64,
            last_bytes: bytes,
            last_areas: areas,
            last_handed_at: CACurrentMediaTime(),
        };
        Ok(true)
    }

    /// What was sent so far.
    pub(crate) fn sent(&self) -> Sent {
        match &self.own {
            Some(own) => self.sent.after(own.sent()),
            None => self.sent,
        }
    }

    /// What was measured of its presentations: the waits, for the own presenter alone.
    pub(crate) fn times(&self) -> PresentTimes {
        let mut times = self.own.as_ref().map(Presenter::times).unwrap_or_default();
        times.presented += self.presented_before;
        if self.own.is_none()
            && let Some(engine) = &self.engine
        {
            times.presented += engine.presented_in_all() - engine.presented_at_first;
        }
        times
    }

    /// The window closes: the output let go, the own presenter ended, the times it kept.
    pub(crate) fn close_keeping_times(self, gpu: &mut Gpu) -> Result<KeptTimes, String> {
        let Self {
            own,
            engine,
            mut kept,
            ..
        } = self;
        drop(engine);
        if let Some(own) = own {
            kept.add(own.close_keeping_times(gpu)?);
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Rect;

    /// A rectangle of the interface that begins before the window keeps its part inside. Fault seen
    /// failing: its size kept, its corner moved.
    #[test]
    fn a_rectangle_is_cut_at_the_first_pixel() {
        let rect = Rect {
            x: -4,
            y: 3,
            w: 10,
            h: 5,
        };
        assert_eq!(area_of(rect), t3dd_present::Area::new(0, 3, 6, 5));
        let out = Rect {
            x: -9,
            y: 0,
            w: 5,
            h: 5,
        };
        assert!(area_of(out).is_empty());
    }

    /// The rows go one every step of the ring, the bytes between them untouched. Fault seen failing:
    /// the rows packed.
    #[test]
    fn the_rows_follow_the_step_of_the_ring() {
        let mut image = Canvas::with_capacity(12);
        image.resize_filled(4, 3, [7; 4]);
        let mut rows = vec![0xAA_u8; 32 + 8];
        let copied = copy_rows(&image, (1, 0, 2, 2), 32, &mut rows);
        assert_eq!(copied, 16);
        assert!(rows[8..32].iter().all(|byte| *byte == 0xAA));
        assert!(rows[32..].iter().all(|byte| *byte == 7));
    }
}
