//! The module `input`: what makes the input a feature a project chooses (§3.3). It declares
//! its settings, its commands and its codes, and the ring of the window it offers to the
//! module `window`; its preparation, off the frame, reserves the board, the table of the
//! devices, the rings and the injection queue, opens the injected devices and the ring of the
//! window; its stop gives everything back.
//!
//! Not chosen, the crate is not in the game. Chosen and switched off, it has made nothing: no
//! ring, no device, no thread, nothing in the world. Running, nothing of it is on the path of
//! an image but the boundary that reads its rings.

use core::num::{NonZeroU16, NonZeroUsize};
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, HasErrorCode};
use t3dd_collections::{NameError, intern};
use t3dd_ecs::{EcsError, World};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, TaskError};

use crate::board::BoardShape;
use crate::codes;
use crate::commands::status::STATE_RESOURCE;
use crate::commands::{self, INPUT_RESOURCES, InputState};
use crate::inject::InputError;
use crate::producer::{InputProducerMaker, LentRing, PLATFORM_PRODUCERS_MOST, ProducerKind};
use crate::record::{AXIS_CODES, BUTTON_CODES};
use crate::ring::{FocusRules, InputRings, InputShared, RingSizes, StampRules};
use crate::settings::{
    InputBaseSettings, InputDevicesSettings, InputFocusLossSettings, InputInjectSettings,
    InputTimestampSettings, InputTouchSettings, OsTimestamp, ring_records,
};

/// Fixed (format): the name of the offer of the ring of the window, which the module `window`
/// takes (`takes("input", "window_ring")`).
pub const WINDOW_RING: &str = "window_ring";

/// Fixed (format): the name of an injected device, before its number.
const INJECTED_NAME: &str = "injected-";

/// The sets of settings of the module, in the order they are declared.
const SETTING_SETS: &[&SettingSetDecl] = &[
    InputBaseSettings::DECL,
    InputDevicesSettings::DECL,
    InputTouchSettings::DECL,
    InputTimestampSettings::DECL,
    InputFocusLossSettings::DECL,
    InputInjectSettings::DECL,
];

/// Fixed (format): the name of the thread of a producer of the kit of a console, before its
/// number.
const PLATFORM_THREAD: &str = "t3dd-input-platform";

/// The codes of the buttons of a slot of the board, `BUTTON_CODES`, never zero: checked when
/// the crate builds.
const SLOT_BUTTON_CODES: NonZeroU16 = match NonZeroU16::new(BUTTON_CODES) {
    Some(codes) => codes,
    None => panic!("a slot of the board holds one button code at least"),
};

/// The absolute axes of a slot of the board, `AXIS_CODES`, never zero: checked when the crate
/// builds.
const SLOT_AXES: NonZeroU16 = match NonZeroU16::new(AXIS_CODES) {
    Some(axes) => axes,
    None => panic!("a slot of the board holds one axis at least"),
};

/// The module `input`, over the makers of the producers of the kit of a console the host gives
/// (none off a console). The crate writes its one value (`MODULE`).
pub struct InputModule {
    platform: &'static [&'static dyn InputProducerMaker],
}

impl InputModule {
    /// The module over `platform`, the makers of the producers of the kit of a console, in
    /// their order: the producer `n` is `ProducerKind::Platform(n)`.
    pub const fn new(platform: &'static [&'static dyn InputProducerMaker]) -> Self {
        Self { platform }
    }
}

impl core::fmt::Debug for InputModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("InputModule")
            .field("platform", &self.platform.len())
            .finish()
    }
}

/// The module `input`, which the generated list of a game names: no kit of a console.
pub static MODULE: InputModule = InputModule::new(&[]);

/// The values of the settings of the module, as its preparation was given them: a set the host
/// did not give reads its declared default.
struct Values {
    base: InputBaseSettings,
    devices: InputDevicesSettings,
    touch: InputTouchSettings,
    timestamp: InputTimestampSettings,
    focus_loss: InputFocusLossSettings,
    inject: InputInjectSettings,
}

impl Values {
    /// The values `context` gives.
    fn read(context: &PrepareContext<'_>) -> Self {
        Self {
            base: copy_of(context, InputBaseSettings::DECL),
            devices: copy_of(context, InputDevicesSettings::DECL),
            touch: copy_of(context, InputTouchSettings::DECL),
            timestamp: copy_of(context, InputTimestampSettings::DECL),
            focus_loss: copy_of(context, InputFocusLossSettings::DECL),
            inject: copy_of(context, InputInjectSettings::DECL),
        }
    }

    /// The sizes of the rings: `input.ring_records` records, `input.touch.max_points` places of
    /// fingers.
    fn ring_sizes(&self) -> Result<RingSizes, EngineError> {
        let records = usize::try_from(ring_records(&self.base))
            .ok()
            .and_then(NonZeroUsize::new);
        let touch_points = NonZeroU16::new(self.touch.max_points);
        match (records, touch_points) {
            (Some(records), Some(touch_points)) => Ok(RingSizes {
                records,
                touch_points,
            }),
            _ => Err(out_of_bounds(Unsized::Rings)),
        }
    }

    /// The shape of the board: a slot per real device and per injected device, every code of
    /// the format.
    fn shape(&self) -> Result<BoardShape, EngineError> {
        let slots = self
            .devices
            .max
            .checked_add(self.inject.devices)
            .and_then(NonZeroU16::new)
            .ok_or_else(|| out_of_bounds(Unsized::Slots))?;
        Ok(BoardShape {
            slots,
            button_codes: SLOT_BUTTON_CODES,
            axes: SLOT_AXES,
        })
    }

    /// The rules of the time: `input.os_timestamp`, `input.timestamp.max_skew_ms`.
    fn stamps(&self) -> StampRules {
        StampRules::new(
            self.base.os_timestamp == OsTimestamp::Auto,
            self.timestamp.max_skew_ms,
        )
    }

    /// The rules of the focus: `input.focus_loss.release`, `input.background`.
    fn focus(&self) -> FocusRules {
        FocusRules {
            release: self.focus_loss.release,
            background: self.base.background,
        }
    }
}

/// The copy of the set `T` the preparation was given; its declared default when none was.
fn copy_of<T: SettingSetValue + Clone + Default>(
    context: &PrepareContext<'_>,
    set: &'static SettingSetDecl,
) -> T {
    context
        .settings(set)
        .and_then(|copy| value_as::<T>(copy))
        .cloned()
        .unwrap_or_default()
}

/// What the settings that give no size failed to size.
#[derive(Clone, Copy)]
enum Unsized {
    /// The rings: `input.ring_records`, `input.touch.max_points`.
    Rings,
    /// The slots of the board: `input.devices.max`, `input.inject.devices`.
    Slots,
}

/// The refusal of settings whose values give no size: a zero, or slots past what a slot number
/// holds; the settings named in the fixed text of each case, never in an argument, which a
/// message cuts. The registry holds each setting within its bounds, and the module checks no
/// bound again: only a host that gives values the registry did not check sees it.
fn out_of_bounds(what: Unsized) -> EngineError {
    let message = match what {
        Unsized::Rings => t3dd_base::message!(
            "the settings input.ring_records and input.touch.max_points give no size to the rings of the input";
            hint = "give each setting a value within its bounds"
        ),
        Unsized::Slots => t3dd_base::message!(
            "the settings input.devices.max and input.inject.devices give no size to the slots of the devices";
            hint = "give each setting a value within its bounds"
        ),
    };
    EngineError::new(t3dd_settings::codes::OUT_OF_RANGE, message)
}

/// The refusal of the name of an injected device: the code of `error` kept, its cause in the
/// fixed text of each variant, never in an argument, which a message cuts.
fn unnamed(error: &NameError) -> EngineError {
    let message = match *error {
        NameError::TooLong { bytes, max_bytes } => t3dd_base::message!(
            "the preparation of the module input could not name an injected device: its name of {bytes} bytes is longer than name.max_bytes ({max_bytes})",
            bytes = bytes,
            max_bytes = max_bytes
        ),
        NameError::TableFull => t3dd_base::message!(
            "the preparation of the module input could not name an injected device: every 32-bit name number is taken"
        ),
    };
    EngineError::new(error.code(), message)
}

/// The refusal of the injected devices: the code of `error` kept. The door refuses them when
/// the table has no slot for them; any other refusal names no table.
fn not_attached(error: InputError) -> EngineError {
    let message = if error == InputError::DeviceTableFull {
        t3dd_base::message!(
            "the preparation of the module input could not attach the injected devices: the table of the devices has no slot for them";
            hint = "give input.devices.max and input.inject.devices values within their bounds"
        )
    } else {
        t3dd_base::message!(
            "the preparation of the module input could not attach the injected devices: the door of the injection refused them; its code says why"
        )
    };
    EngineError::new(error.code(), message)
}

/// The refusal of the thread of a producer of the kit: the code of `error` kept, its cause in
/// the fixed text of each variant, never in an argument, which a message cuts. Only the places
/// all taken are lifted by a setting; the short reason of a refusal of the system comes last,
/// alone, so that a cut only takes its end.
fn thread_refused(error: &TaskError) -> EngineError {
    let message = match *error {
        TaskError::TooManyThreads { .. } => t3dd_base::message!(
            "the preparation of the module input could not start the thread of a producer of the kit: every place for the dedicated threads is taken (task.max_dedicated_threads)";
            hint = "raise task.max_dedicated_threads, or give the module fewer producers of a kit"
        ),
        TaskError::ThreadSpawnFailed { reason } => t3dd_base::message!(
            "the preparation of the module input could not start the thread of a producer of the kit: the system or the provider refused a new thread: {reason}",
            reason = reason
        ),
        _ => t3dd_base::message!(
            "the preparation of the module input could not start the thread of a producer of the kit: the scheduler refused it; its code says why"
        ),
    };
    EngineError::new(error.code(), message)
}

impl ModuleDefinition for InputModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(codes::ALL);
        declared.resources(&INPUT_RESOURCES);
        declared.commands(&commands::SET);
        declared.offers(WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if self.platform.len() > PLATFORM_PRODUCERS_MOST {
            return Err(EngineError::new(
                codes::TOO_MANY_PLATFORM_PRODUCERS,
                t3dd_base::message!(
                    "the host gives {given} producers of the kit of a console, more than {most}: one byte numbers them",
                    given = self.platform.len(),
                    most = PLATFORM_PRODUCERS_MOST
                ),
            ));
        }
        let values = Values::read(context);
        let sizes = values.ring_sizes()?;
        let shared = Arc::new(InputShared::new(
            values.shape()?,
            values.stamps(),
            values.focus(),
            sizes,
            self.platform.len(),
        ));
        let mut rings = InputRings::new(Arc::clone(&shared), sizes);
        let names = (0..values.inject.devices)
            .map(|n| intern(&format!("{INJECTED_NAME}{n}")))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| unnamed(&error))?;
        let port = rings
            .open_injection(&names)
            .ok_or_else(|| open_twice(OpenedOnce::InjectionDoor))?
            .map_err(not_attached)?;
        let window = rings
            .open_producer(ProducerKind::Window)
            .ok_or_else(|| open_twice(OpenedOnce::WindowRing))?;
        context.offer(WINDOW_RING, Box::new(window))?;
        let mut kit = Kit::default();
        for (n, maker) in self.platform.iter().enumerate() {
            kit.start(n, *maker, &mut rings, context)?;
        }
        let state = InputState {
            shared,
            port,
            clock: context.clock(),
            read_retries: values.base.read_retries,
            max_events: values.inject.max_events,
            time_window_ms: values.inject.time_window_ms,
            max_motion: values.inject.max_motion,
            kit_paths: self
                .platform
                .iter()
                .map(|maker| maker.path_name())
                .collect(),
        };
        Ok(Box::new(Prepared { rings, kit, state }))
    }
}

/// The refusal of the state of the module by the world: the code of `error` kept, its cause in
/// the fixed text of each variant, never in an argument, which a message cuts.
fn not_in_world(error: &EcsError) -> EngineError {
    let message = match *error {
        EcsError::UnknownType => t3dd_base::message!(
            "the state of the module input does not enter the world: the world does not know its type";
            hint = "make the world with the types of the resources the modules present declare"
        ),
        EcsError::Busy => t3dd_base::message!(
            "the state of the module input does not enter the world: its place is borrowed"
        ),
        _ => t3dd_base::message!(
            "the state of the module input does not enter the world: the world refused it; its code says why"
        ),
    };
    EngineError::new(error.code(), message)
}

/// What the preparation opens once per life of the module.
#[derive(Clone, Copy)]
enum OpenedOnce {
    /// The door of the injection.
    InjectionDoor,
    /// The ring of the window, offered to the module `window`.
    WindowRing,
    /// The ring of a producer of the kit of a console.
    KitRing,
}

/// The refusal of something the preparation opens a second time: its code kept, what it is in
/// the fixed text of each case, never in an argument, which a message cuts.
fn open_twice(what: OpenedOnce) -> EngineError {
    let message = match what {
        OpenedOnce::InjectionDoor => t3dd_base::message!(
            "the preparation of the module input could not make the door of the injection"
        ),
        OpenedOnce::WindowRing => t3dd_base::message!(
            "the preparation of the module input could not make the ring of the window"
        ),
        OpenedOnce::KitRing => t3dd_base::message!(
            "the preparation of the module input could not make the ring of a producer of the kit"
        ),
    };
    EngineError::new(t3dd_module::codes::OFFER_TWICE, message)
}

/// The producers of the kit of a console: the ring of each, which lives with the module and is
/// lent to each life of its thread. Their threads belong to the life of the module, which the
/// host closes after its stop: it asks each to stop, and never waits for it.
#[derive(Default)]
struct Kit {
    /// The home of the ring of each producer, which nothing reads: held here, it lives as long
    /// as the module, between two lives of its thread.
    homes: Vec<LentRing>,
}

impl Kit {
    /// Opens the ring of the producer `n`, made by `maker`, and starts its thread
    /// (`t3dd-input-platform-<n>`), off the frame.
    fn start(
        &mut self,
        n: usize,
        maker: &dyn InputProducerMaker,
        rings: &mut InputRings,
        context: &PrepareContext<'_>,
    ) -> Result<(), EngineError> {
        let Some(kind @ ProducerKind::Platform(index)) = ProducerKind::platform(n) else {
            return Err(open_twice(OpenedOnce::KitRing));
        };
        let ring = rings
            .open_producer(kind)
            .ok_or_else(|| open_twice(OpenedOnce::KitRing))?;
        let lent = LentRing::new(ring);
        let spec = DedicatedSpec {
            name: PLATFORM_THREAD,
            role: DedicatedRole::Peripheral { clock: false },
            class: None,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        context
            .opener()
            .spawn_dedicated_indexed(spec, u32::from(index), lent.body(maker.make()))
            .map_err(|error| thread_refused(&error))?;
        self.homes.push(lent);
        Ok(())
    }
}

/// The module prepared: its rings, the producers of the kit, and the state its commands read.
struct Prepared {
    rings: InputRings,
    kit: Kit,
    state: InputState,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Self { rings, kit, state } = *self;
        ctx.world
            .insert_resource(state)
            .map_err(|error| not_in_world(&error))?;
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
        Ok(Box::new(Running {
            _rings: rings,
            _kit: kit,
        }))
    }
}

/// Applies the values of the set `set` that take effect at the service point that receives
/// them, at node S3, off the frame: the rules of the time and of the focus, each written where
/// the producers and the rings read it, at their next event or their next change of focus; the
/// bounds of the reads of the axes and of an injection (its events, its times, its motions),
/// which the commands read. A set whose values wait for a restart of the module changes nothing
/// here.
fn apply(state: &mut InputState, values: &dyn SettingSetValue) {
    if let Some(base) = value_as::<InputBaseSettings>(values) {
        state.read_retries = base.read_retries;
        state
            .shared
            .stamps
            .set_use_system(base.os_timestamp == OsTimestamp::Auto);
        state.shared.set_background(base.background);
    } else if let Some(timestamp) = value_as::<InputTimestampSettings>(values) {
        state.shared.stamps.set_max_skew_ms(timestamp.max_skew_ms);
    } else if let Some(focus_loss) = value_as::<InputFocusLossSettings>(values) {
        state.shared.set_focus_release(focus_loss.release);
    } else if let Some(inject) = value_as::<InputInjectSettings>(values) {
        state.max_events = inject.max_events;
        state.time_window_ms = inject.time_window_ms;
        state.max_motion = inject.max_motion;
    }
}

/// Takes the state of the module out of `world`: whether it was there.
fn remove_state(world: &mut World) -> bool {
    matches!(world.remove_resource::<InputState>(), Ok(Some(_)))
}

/// The module running: the reading side of its rings, which the boundary of the steps reads,
/// and the producers of the kit.
struct Running {
    _rings: InputRings,
    _kit: Kit,
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        if let Ok(mut state) = ctx.world.resource_mut::<InputState>() {
            apply(&mut state, values);
        }
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        // The state and its door leave the world; the rings drop with the module: the ring of
        // the window lent to the module `window` came back when that module stopped, before
        // this one. The host then asks the threads of the kit to stop, as it closes what the
        // life of a module still runs, and never waits for them: each gives its ring back to
        // its place as it ends.
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests;
