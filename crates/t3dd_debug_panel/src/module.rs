//! The module `debug_panel`: the windows that have a panel, and the thread that draws it. Its point
//! of service runs when the outputs change, when a setting changes and when a command shows or hides
//! the panel; never by a period, and never for a figure.

use core::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, Weak};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HasErrorCode as _, ModuleName, MonotonicClock, NanoDuration};
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_gpu::{GpuDevice, TextureFormat};
use t3dd_journal::JournalLevel;
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext,
    PreparedModule, RunningModule, ServiceContext, ServiceRequester, StartOutput, StopContext,
};
use t3dd_platform::WindowId;
use t3dd_present::{OutputFollow, OutputShared, PresentShared};
use t3dd_reflect::{Reflect, value_as};
use t3dd_render_graph::{ContributionSink, RenderGraphState, RenderOutputId};
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{DedicatedSpec, DedicatedThread};

use crate::CHANNEL;
use crate::contribution::{CONTRIBUTION, contribution};
use crate::drawer::{Desk, Drawer, Pace, PanelCanvas, Place, Reading, Target};
use crate::meter::MeterRules;
use crate::picture::{Colours, draws_in, extent_of};
use crate::settings::DebugPanelSettings;
use crate::sheet::{ACCOUNT, Layout, Sheet, Slot};

/// Fixed (format): the name a project takes the module under, its domain of commands.
pub const MODULE_NAME: ModuleName = ModuleName("debug_panel");

/// Setting default (journal.level.debug_panel): what keeps the panel from being drawn.
pub const CHANNEL_LEVEL: JournalLevel = JournalLevel::Warning;

/// Fixed (format): the name of the thread that draws the panel.
const DRAWER_THREAD: &str = "t3dd-debug-panel";

/// Fixed (format): the word of a panel the command `debug_panel.visibility.set` left to its setting.
const AS_SET: u8 = 0;
/// Fixed (format): the word of a panel shown.
const SHOWN: u8 = 1;
/// Fixed (format): the word of a panel hidden.
const HIDDEN: u8 = 2;

/// What the module, its thread and its commands share.
#[derive(Debug)]
pub(crate) struct PanelShared {
    visibility: Visibility,
    /// The desk of the thread that draws, while one does.
    desk: Mutex<Option<Arc<Desk>>>,
    service: ServiceRequester,
}

/// Whether the panel is shown: `debug_panel.visible`, then what the command asked since it last
/// changed.
#[derive(Debug)]
struct Visibility {
    setting: AtomicU8,
    asked: AtomicU8,
}

impl Visibility {
    fn new(setting: bool) -> Self {
        Self {
            setting: AtomicU8::new(word(setting)),
            asked: AtomicU8::new(AS_SET),
        }
    }

    fn visible(&self) -> bool {
        let said = match self.asked.load(Ordering::Relaxed) {
            AS_SET => self.setting.load(Ordering::Relaxed),
            asked => asked,
        };
        said == SHOWN
    }

    /// Takes what the command asks: it holds until the setting changes.
    fn ask(&self, visible: bool) {
        self.asked.store(word(visible), Ordering::Relaxed);
    }

    /// Takes `debug_panel.visible`: changed, it decides again.
    fn set(&self, visible: bool) {
        if self.setting.swap(word(visible), Ordering::Relaxed) != word(visible) {
            self.asked.store(AS_SET, Ordering::Relaxed);
        }
    }
}

impl PanelShared {
    /// Whether the panel is shown.
    pub(crate) fn visible(&self) -> bool {
        self.visibility.visible()
    }

    /// Shows or hides the panel, until its setting changes: at the next point of service.
    pub(crate) fn show(&self, visible: bool) {
        self.visibility.ask(visible);
        self.service.request();
    }

    /// Reads the figures last drawn: none while no thread draws.
    pub(crate) fn with_readings<R>(&self, read: impl FnOnce(&[Reading]) -> R) -> R {
        match self.desk.locked().as_ref() {
            Some(desk) => desk.with_readings(read),
            None => read(&[]),
        }
    }
}

/// The word of a panel shown or not.
const fn word(visible: bool) -> u8 {
    if visible { SHOWN } else { HIDDEN }
}

/// The state of the module in the world: what its commands reach.
#[derive(Reflect, Resource)]
#[reflect(name = "debug_panel.state")]
pub(crate) struct DebugPanelState {
    #[reflect(skip)]
    pub(crate) shared: Arc<PanelShared>,
}

impl core::fmt::Debug for DebugPanelState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DebugPanelState").finish_non_exhaustive()
    }
}

/// The name of the state, as the installation registers it.
const STATE_RESOURCE: &str = <DebugPanelState as Resource>::DECL.desc.stable_name;

/// The resources of the module, for the registry of the types of its world.
static RESOURCES: ResourceSet = ResourceSet {
    module: MODULE_NAME.0,
    resources: &[DebugPanelState::DECL],
    events: &[],
};

/// The module `debug_panel`, which the generated list of a game names.
pub static MODULE: DebugPanelModule = DebugPanelModule { draws: true };

/// The module `debug_panel` that measures the windows and draws nothing over them: for a program
/// that shows the figures of `debug_panel.status` in its own interface.
pub static MEASURING: DebugPanelModule = DebugPanelModule { draws: false };

/// The module `debug_panel`: [`MODULE`], or [`MEASURING`].
#[derive(Debug)]
pub struct DebugPanelModule {
    /// Whether the figures are drawn over the windows.
    draws: bool,
}

impl ModuleDefinition for DebugPanelModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(DebugPanelSettings::DECL);
        declared.resources(&RESOURCES);
        declared.commands(&crate::commands::SET);
        declared.journal_channel(CHANNEL, t3dd_module::channel_level!(CHANNEL_LEVEL));
        let _ = declared.memory_account(ACCOUNT)?;
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let settings: DebugPanelSettings = context.settings_or_default(DebugPanelSettings::DECL);
        let opener = context.opener().clone();
        Ok(Box::new(Running {
            draws: self.draws,
            shared: Arc::new(PanelShared {
                visibility: Visibility::new(settings.visible),
                desk: Mutex::default(),
                service: opener.service_requester(),
            }),
            settings,
            clock: context.clock(),
            opener,
            following: None,
            panels: Vec::new(),
            withdrawing: Vec::new(),
            undrawn: Undrawn::default(),
            drawing: None,
        }))
    }
}

/// A window that wants a panel: its output in the graph and in `present`, the place of the panel, its
/// format.
type Wanted = (RenderOutputId, Arc<OutputShared>, Place, TextureFormat);

/// The panel of one window.
struct Panel {
    /// Its window in the graph of rendering.
    output: RenderOutputId,
    target: Arc<Target>,
}

/// The thread that draws the panels, its desk and its device.
struct Drawing {
    desk: Arc<Desk>,
    thread: DedicatedThread,
    device: Weak<GpuDevice>,
}

impl Drawing {
    /// Asks the thread to end: nothing waits for it.
    fn end(self) {
        self.thread.request_stop();
        self.desk.wake();
    }
}

/// The module, prepared then running.
struct Running {
    /// Whether the figures are drawn over the windows, or measured only.
    draws: bool,
    shared: Arc<PanelShared>,
    settings: DebugPanelSettings,
    clock: MonotonicClock,
    opener: ModuleOpener,
    /// The outputs followed while the panel is shown, in the life of `present` they belong to.
    following: Option<(Arc<PresentShared>, OutputFollow)>,
    panels: Vec<Panel>,
    /// The windows whose pass is still to be withdrawn, the queue of the graph having been full.
    withdrawing: Vec<RenderOutputId>,
    /// The windows without a panel, their output in a format it is not drawn in.
    undrawn: Undrawn,
    drawing: Option<Drawing>,
}

impl PreparedModule for Running {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        ctx.world
            .insert_resource(DebugPanelState {
                shared: Arc::clone(&self.shared),
            })
            .map_err(|error| {
                EngineError::new(
                    error.code(),
                    t3dd_base::message!("the module debug_panel could not place its state"),
                )
            })?;
        output.resource(HeldResource::of::<DebugPanelState>(STATE_RESOURCE));
        self.opener.request_service();
        Ok(self)
    }
}

/// The windows said to have no panel, each with the format of its output: said once each, a window
/// whose output is away for a moment included.
#[derive(Debug, Default)]
struct Undrawn(Vec<(WindowId, TextureFormat)>);

impl Undrawn {
    /// Lets go what was said of the windows closed, those `open` does not know.
    fn keep(&mut self, open: impl Fn(WindowId) -> bool) {
        self.0.retain(|(window, _)| open(*window));
    }

    /// Notes the window `window` without a panel, its output in `format`: whether it is to be said.
    fn note(&mut self, window: WindowId, format: TextureFormat) -> bool {
        let new = !self.0.contains(&(window, format));
        if new {
            self.0.push((window, format));
        }
        new
    }

    /// Says, once, that the window `window` has no panel, its output being in `format`.
    fn say(&mut self, window: WindowId, format: TextureFormat) {
        if self.note(window, format) {
            t3dd_journal::journal!(
                warn,
                CHANNEL,
                "no panel of measures on the window {}: its output is in {}, a format the panel is not drawn in",
                window.raw(),
                format!("{format:?}")
            );
        }
    }
}

/// Where contributions are deposited in `world`.
fn sink_of(world: &World) -> Option<ContributionSink> {
    let graphs = world.resource::<RenderGraphState>().ok()?;
    Some(graphs.graphs.sink())
}

/// The side of a dot of `dot_px` on a window of scale `scale`, in whole pixels: one at least.
fn dot_of(dot_px: u32, scale: f64) -> u32 {
    ((f64::from(dot_px) * scale).round() as u32).max(1)
}

impl Running {
    /// The pace its settings give.
    fn pace(&self) -> Pace {
        let ms = |ms: u32| NanoDuration::from_millis(u64::from(ms));
        Pace {
            refresh: ms(self.settings.refresh_ms),
            meter: MeterRules {
                window: ms(self.settings.window_ms),
                rest_gap: ms(self.settings.rest_gap_ms),
                untold_most: self.settings.untold_most,
            },
            colours: Colours::of(&self.settings),
            screen_share_least: self.settings.screen_share_least,
        }
    }

    /// Hides every panel: their passes withdrawn, their thread ended.
    fn hide(&mut self) {
        self.withdrawing.extend(
            self.panels
                .drain(..)
                .filter(|panel| panel.target.canvas.is_some())
                .map(|panel| panel.output),
        );
        *self.shared.desk.locked() = None;
        if let Some(drawing) = self.drawing.take() {
            drawing.end();
        }
    }

    /// Lets go the thread that draws on another device than `device`, and the panels it drew: their
    /// buffers are of that device.
    fn leave_other_device(&mut self, device: &Weak<GpuDevice>) {
        if self.drawing.as_ref().is_some_and(|drawing| {
            drawing.thread.is_finished() || !Weak::ptr_eq(&drawing.device, device)
        }) {
            self.hide();
        }
    }

    /// Withdraws the passes left to withdraw; those the full queue gave back wait for the next point
    /// of service.
    fn withdraw(&mut self, sink: Option<&ContributionSink>) {
        // Without a graph of rendering, nothing of theirs is left.
        self.withdrawing.retain(|output| {
            sink.is_some_and(|sink| sink.withdraw(*output, CONTRIBUTION).is_err())
        });
        if !self.withdrawing.is_empty() {
            self.opener.request_service();
        }
    }

    /// Follows the outputs of `present`, in its life of now, and gives each its panel.
    fn follow(&mut self, world: &World, sink: &ContributionSink, device: &Weak<GpuDevice>) {
        let Some(present) = t3dd_present::present_outputs(world) else {
            self.following = None;
            self.hide();
            return;
        };
        if self
            .following
            .as_ref()
            .is_none_or(|(held, _)| !Arc::ptr_eq(held, &present))
        {
            let follow = present.follow_outputs(self.opener.service_requester());
            self.following = Some((Arc::clone(&present), follow));
        }
        let windows = t3dd_platform::window_client(world);
        let scale = |shared: &OutputShared| {
            windows
                .as_ref()
                .and_then(|client| client.window(shared.window()).ok())
                .map_or(1.0, |view| view.scale)
        };
        let mut wanted: Vec<Wanted> = Vec::new();
        {
            let records = present.outputs();
            self.undrawn
                .keep(|window| records.iter().any(|record| record.window == window));
            // Those that have an output: before it, neither their format nor their scale is known.
            for record in records
                .iter()
                .filter(|record| record.shared.output().is_some())
            {
                let shared = &record.shared;
                let (Some(output), Some(format)) = (record.graph, shared.output_format()) else {
                    continue;
                };
                if self.draws && !draws_in(format) {
                    self.undrawn.say(record.window, format);
                    continue;
                }
                let dot = dot_of(self.settings.dot_px, scale(shared));
                let place = Place {
                    dot,
                    margin: dot.saturating_mul(self.settings.margin_dots),
                    columns: self.settings.columns,
                };
                wanted.push((output, Arc::clone(shared), place, format));
            }
        }
        let withdrawing = &mut self.withdrawing;
        self.panels.retain(|panel| {
            let same = |(output, shared, place, format): &Wanted| {
                *output == panel.output
                    && Arc::ptr_eq(shared, &panel.target.shared)
                    && panel.target.canvas.as_ref().is_none_or(|canvas| {
                        *place == canvas.place && *format == canvas.layout.format
                    })
            };
            // Withdrawn even when a panel of another size comes: its deposit takes the output off
            // this list, and one refused leaves no pass behind.
            let kept = wanted.iter().any(same);
            if !kept && panel.target.canvas.is_some() {
                withdrawing.push(panel.output);
            }
            kept
        });
        let Some(device) = device.upgrade() else {
            return;
        };
        for wanted in wanted {
            if self.panels.iter().all(|panel| panel.output != wanted.0) {
                if self.draws {
                    self.place(sink, &device, wanted);
                } else {
                    self.measure(wanted);
                }
            }
        }
    }

    /// Measures the window `shared`, nothing drawn over it.
    fn measure(&mut self, (output, shared, ..): Wanted) {
        let turn = shared.events.next_turn();
        self.panels.push(Panel {
            output,
            target: Arc::new(Target {
                shared,
                canvas: None,
                turn,
            }),
        });
    }

    /// Places the panel of the window `shared` at `place`: its passes deposited.
    fn place(
        &mut self,
        sink: &ContributionSink,
        device: &Arc<GpuDevice>,
        (output, shared, place, format): Wanted,
    ) {
        // Past what a copy counts: a panel no window has room for.
        let Some(layout) = Layout::on(device, extent_of(place), format) else {
            return;
        };
        let sheet = match Sheet::new(device, &layout) {
            Ok(sheet) => Arc::new(sheet),
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    CHANNEL,
                    "the card refused the buffer of the panel of measures: {}",
                    error.to_string()
                );
                return;
            }
        };
        let slot = Arc::new(Slot::new());
        let turn = shared.events.next_turn();
        match contribution(&slot, &sheet, layout, &shared, place.margin) {
            Ok(set) => {
                if sink.deposit(output, set).is_err() {
                    // A cause that passes: the queue of the graph is full.
                    self.opener.request_service();
                    return;
                }
                self.withdrawing.retain(|waiting| *waiting != output);
                self.panels.push(Panel {
                    output,
                    target: Arc::new(Target {
                        shared,
                        canvas: Some(PanelCanvas {
                            slot,
                            buffer: sheet.buffer,
                            layout,
                            place,
                        }),
                        turn,
                    }),
                });
            }
            Err(error) => t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the graph refused the panel of measures: {}",
                error.to_string()
            ),
        }
    }

    /// Gives the panels to the thread that draws them on `device`, started now when none does.
    fn draw_on(&mut self, device: Weak<GpuDevice>) {
        let targets: Vec<Arc<Target>> = self
            .panels
            .iter()
            .map(|panel| Arc::clone(&panel.target))
            .collect();
        let pace = self.pace();
        if let Some(drawing) = &self.drawing {
            drawing.desk.give(targets, pace);
            return;
        }
        if targets.is_empty() {
            return;
        }
        let desk = Arc::new(Desk::new(pace));
        desk.give(targets, pace);
        let (on, clock, given) = (device.clone(), self.clock, Arc::clone(&desk));
        match self.opener.spawn_dedicated(
            DedicatedSpec::sleeping_service(DRAWER_THREAD),
            Box::new(move |context| {
                Drawer {
                    context,
                    desk: &given,
                    device: &on,
                    clock,
                }
                .run();
            }),
        ) {
            Ok(thread) => {
                *self.shared.desk.locked() = Some(Arc::clone(&desk));
                self.drawing = Some(Drawing {
                    desk,
                    thread,
                    device,
                });
            }
            Err(error) => t3dd_journal::journal!(
                warn,
                CHANNEL,
                "the thread of the panel of measures did not start: {}",
                error.to_string()
            ),
        }
    }
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(settings) = value_as::<DebugPanelSettings>(values) {
            self.settings = settings.clone();
            self.shared.visibility.set(settings.visible);
            self.opener.request_service();
        }
    }

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("debug_panel.serve");
        let sink = sink_of(ctx.world);
        let device = t3dd_gpu::module_device(ctx.world);
        let visible = self.shared.visible();
        if let (true, Some(sink), Some(device)) = (visible, &sink, device) {
            self.leave_other_device(&device);
            self.follow(ctx.world, sink, &device);
            self.draw_on(device);
        } else {
            if !visible {
                self.following = None;
            }
            self.hide();
        }
        self.withdraw(sink.as_ref());
    }

    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        self.hide();
        let sink = sink_of(context.world());
        self.withdraw(sink.as_ref());
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the command asks holds until the setting changes, one written again with the same value
    /// changing nothing. Fault seen failing: the setting never decides again.
    #[test]
    fn the_command_holds_until_the_setting_changes() {
        let visibility = Visibility::new(true);
        assert!(visibility.visible());
        visibility.ask(false);
        assert!(!visibility.visible(), "the command decides");
        visibility.set(true);
        assert!(!visibility.visible(), "the setting did not change");
        visibility.set(false);
        visibility.set(true);
        assert!(visibility.visible(), "the setting decides again");
        visibility.set(false);
        visibility.ask(true);
        assert!(visibility.visible(), "the command decides again");
    }

    /// A window without a panel is said once by format, though its output went away for a moment or
    /// came back to a format said before. Fault seen failing: the windows said forgotten at each look.
    #[test]
    fn a_window_without_a_panel_is_said_once() {
        use t3dd_base::test_support::handle_at;
        let [one, other] = [1, 2].map(|at| WindowId::from_raw(handle_at(at)));
        let (float, wide) = (TextureFormat::R32Float, TextureFormat::Rgba32Float);
        let mut undrawn = Undrawn::default();
        assert!(undrawn.note(one, float));
        assert!(!undrawn.note(one, float));
        assert!(undrawn.note(other, float), "another window");
        // Its output away: open, and not noted at this look.
        undrawn.keep(|_| true);
        assert!(!undrawn.note(one, float), "back");
        assert!(undrawn.note(one, wide), "another format");
        assert!(!undrawn.note(one, float), "said before");
        undrawn.keep(|window| window == other);
        assert_eq!(undrawn.0, [(other, float)], "nothing kept of one closed");
        assert!(!draws_in(float) && !draws_in(wide));
    }
}
