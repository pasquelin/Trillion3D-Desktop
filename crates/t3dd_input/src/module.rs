//! The module `input`: what makes the input a feature a project chooses (§3.3). It declares
//! its settings, its commands, its topics and its codes, and the ring of the window it offers
//! to the module `window`; its preparation, off the frame, reserves the board, the table of
//! the devices, the rings and the injection queue, opens the injected devices and the ring of
//! the window, and makes the emitters of its events; its stop gives everything back.
//!
//! Not chosen, the crate is not in the game. Chosen and switched off, it has made nothing: no
//! ring, no device, no thread, nothing in the world. Running, nothing of it is on the path of
//! an image but the boundary that reads its rings, which tells a device attached or gone and
//! asks the service of the module when it sees a ring that overflowed; the module then tells
//! the overflows, at most once per `input.report_interval_ms` and per producer, and one that
//! waits is told at the end of its interval, the due of service of the module. The ring of the
//! window is opened and offered only when a module present takes it.

use core::num::{NonZeroU16, NonZeroUsize};
use std::sync::Arc;

use t3dd_base::{EngineError, HasErrorCode, MonotonicClock, NS_PER_MS, NanoDuration, Nanos};
use t3dd_collections::{NameError, intern};
use t3dd_ecs::{EcsError, World};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext, TopicEmitter,
};
use t3dd_reflect::value_as;
use t3dd_settings::{FieldBits, SettingSetDecl, SettingSetValue};
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec, TaskError, TaskSettings};

use crate::board::BoardShape;
use crate::codes;
use crate::commands::status::STATE_RESOURCE;
use crate::commands::{
    self, DEVICE_ADDED, DEVICE_REMOVED, INPUT_RESOURCES, InputState, RING_OVERFLOWED,
    overflow_words,
};
use crate::inject::InputError;
use crate::producer::{InputProducerMaker, LentRing, PLATFORM_PRODUCERS_MOST, ProducerKind};
use crate::record::{AXIS_CODES, BUTTON_CODES};
use crate::ring::{BoundaryTeller, FocusRules, InputRings, InputShared, RingSizes, StampRules};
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

/// Fixed (format): the name a project takes the module under, as its manifest writes it
/// (`[package.metadata.t3dd.module]` of `t3dd_input`): the owner of the reserved domain
/// `input` the grammar declares, so that the name is written once.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_command::grammar::INPUT_MODULE;

/// What every refusal of a preparation of the module begins with, its name the declaration's.
const PREPARATION_FAILED: &str = t3dd_base::joined_text!(
    "the preparation of the module ",
    MODULE_NAME.0,
    " could not "
);
/// What every refusal of the state of the module by the world begins with.
const NOT_IN_WORLD: &str = t3dd_base::joined_text!(
    "the state of the module ",
    MODULE_NAME.0,
    " does not enter the world: "
);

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
            base: context.settings_or_default(InputBaseSettings::DECL),
            devices: context.settings_or_default(InputDevicesSettings::DECL),
            touch: context.settings_or_default(InputTouchSettings::DECL),
            timestamp: context.settings_or_default(InputTimestampSettings::DECL),
            focus_loss: context.settings_or_default(InputFocusLossSettings::DECL),
            inject: context.settings_or_default(InputInjectSettings::DECL),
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
            t3dd_base::joined_text!(
                "the settings ",
                InputBaseSettings::RING_RECORDS_NAME,
                " and ",
                InputTouchSettings::MAX_POINTS_NAME,
                " give no size to the rings of the input"
            );
            hint = "give each setting a value within its bounds"
        ),
        Unsized::Slots => t3dd_base::message!(
            t3dd_base::joined_text!(
                "the settings ",
                InputDevicesSettings::MAX_NAME,
                " and ",
                InputInjectSettings::DEVICES_NAME,
                " give no size to the slots of the devices"
            );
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
            t3dd_base::joined_text!(
                PREPARATION_FAILED,
                "name an injected device: its name of {bytes} bytes is longer than ",
                t3dd_collections::settings::names::NAME_MAX_BYTES,
                " ({max_bytes})"
            ),
            bytes = bytes,
            max_bytes = max_bytes
        ),
        NameError::TableFull => t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "name an injected device: every 32-bit name number is taken"
        )),
    };
    EngineError::new(error.code(), message)
}

/// The refusal of the injected devices: the code of `error` kept. The door refuses them when
/// the table has no slot for them; any other refusal names no table.
fn not_attached(error: InputError) -> EngineError {
    let message = if error == InputError::DeviceTableFull {
        t3dd_base::message!(
            t3dd_base::joined_text!(PREPARATION_FAILED, "attach the injected devices: the table of the devices has no slot for them");
            hint = t3dd_base::joined_text!(
                "give ",
                InputDevicesSettings::MAX_NAME,
                " and ",
                InputInjectSettings::DEVICES_NAME,
                " values within their bounds"
            )
        )
    } else {
        t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "attach the injected devices: the door of the injection refused them; its code says why"
        ))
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
            t3dd_base::joined_text!(
                PREPARATION_FAILED, "start the thread of a producer of the kit: every place for the dedicated threads is taken (",
                TaskSettings::MAX_DEDICATED_THREADS_NAME,
                ")"
            );
            hint = t3dd_base::joined_text!(
                "raise ",
                TaskSettings::MAX_DEDICATED_THREADS_NAME,
                ", or give the module fewer producers of a kit"
            )
        ),
        TaskError::ThreadSpawnFailed { reason } => t3dd_base::message!(
            t3dd_base::joined_text!(
                PREPARATION_FAILED,
                "start the thread of a producer of the kit: the system or the provider refused a new thread: {reason}"
            ),
            reason = reason
        ),
        _ => t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "start the thread of a producer of the kit: the scheduler refused it; its code says why"
        )),
    };
    EngineError::new(error.code(), message)
}

impl ModuleDefinition for InputModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(&codes::LIST);
        declared.resources(&INPUT_RESOURCES);
        declared.commands(&commands::SET);
        declared.offers(WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(self.prepared(context)?))
    }
}

impl InputModule {
    /// The preparation of the module, off the frame: the board, the table of the devices, the
    /// rings, the door of the injection, the ring of the window offered, the threads of the
    /// kit, the emitters of its events and the state its commands read.
    fn prepared(&self, context: &mut PrepareContext<'_>) -> Result<Prepared, EngineError> {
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
        let overflows = OverflowReport::new(context, &values.base, &shared)?;
        let mut rings = InputRings::new(Arc::clone(&shared), sizes);
        rings.tell_through(BoundaryTeller {
            added: context.emitter(DEVICE_ADDED.name)?,
            removed: context.emitter(DEVICE_REMOVED.name)?,
            service: context.opener().service_requester(),
        });
        let names = (0..values.inject.devices)
            .map(|n| intern(&format!("{INJECTED_NAME}{n}")))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| unnamed(&error))?;
        let port = rings
            .open_injection(&names)
            .ok_or_else(|| open_twice(OpenedOnce::InjectionDoor))?
            .map_err(not_attached)?;
        // The ring of the window only when a module present takes it, switched on or not: a host
        // without a window reserves neither its records nor its places of fingers.
        if context.offer_taken(WINDOW_RING)? {
            let window = rings
                .open_producer(ProducerKind::Window)
                .ok_or_else(|| open_twice(OpenedOnce::WindowRing))?;
            context.offer(WINDOW_RING, Box::new(window))?;
        }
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
        Ok(Prepared {
            rings,
            kit,
            state,
            overflows,
        })
    }
}

/// `input.report_interval_ms`, as the module tells the overflows.
fn report_interval(base: &InputBaseSettings) -> NanoDuration {
    NanoDuration(u64::from(base.report_interval_ms) * NS_PER_MS)
}

/// What the module last told of the overflows of one producer.
#[derive(Clone, Copy, Default)]
struct Told {
    /// The records that did not fit, as last told.
    count: u64,
    /// When they were told; `None` before the first event.
    at: Option<Nanos>,
}

/// What tells the overflows of the rings (`input.ring_overflowed`), at the service point the
/// boundary asks when it sees one: per producer, at most one event per
/// `input.report_interval_ms`, which says the records that did not fit since the last event.
/// An overflow seen within the interval after an event waits, counted, until the end of that
/// interval: the nearest of those ends is the due of service of the module, at which the host
/// serves it again without a request.
struct OverflowReport {
    emitter: TopicEmitter,
    clock: MonotonicClock,
    /// `input.report_interval_ms`.
    interval: NanoDuration,
    shared: Arc<InputShared>,
    /// What was told of each producer whose counts are kept, by its number.
    told: Box<[Told]>,
    /// The nearest end of an interval after which an overflow waits to be told, as the last
    /// service left it; `None` when nothing waits.
    due: Option<Nanos>,
}

impl OverflowReport {
    /// What tells the overflows of the rings of `shared`, made by the preparation `context`, at
    /// the interval `base` gives: nothing told yet, nothing waiting.
    fn new(
        context: &PrepareContext<'_>,
        base: &InputBaseSettings,
        shared: &Arc<InputShared>,
    ) -> Result<Self, EngineError> {
        Ok(Self {
            emitter: context.emitter(RING_OVERFLOWED.name)?,
            clock: context.clock(),
            interval: report_interval(base),
            shared: Arc::clone(shared),
            told: vec![Told::default(); shared.producer_count()].into_boxed_slice(),
            due: None,
        })
    }

    /// Tells each open ring that overflowed since its last event, when the interval since that
    /// event has passed; of those whose interval has not, keeps the nearest end as the due of
    /// the module. One reading of the clock, then two relaxed loads and a comparison per
    /// producer; nothing allocated, no lock.
    fn tell(&mut self) {
        let now = self.clock.now();
        let mut due: Option<Nanos> = None;
        for (number, told) in (0..=u8::MAX).zip(self.told.iter_mut()) {
            let kind = ProducerKind::from_number(number);
            let Some(overflowed) = self.shared.ring_overflowed(kind) else {
                continue;
            };
            if overflowed <= told.count {
                continue;
            }
            let end = told.at.map(|at| at.saturating_add(self.interval));
            if let Some(end) = end
                && now < end
            {
                due = Some(due.map_or(end, |nearest| nearest.min(end)));
                continue;
            }
            self.emitter.emit(overflow_words(
                kind,
                overflowed - told.count,
                overflowed,
                now,
            ));
            *told = Told {
                count: overflowed,
                at: Some(now),
            };
        }
        self.due = due;
    }
}

/// The refusal of the state of the module by the world: the code of `error` kept, its cause in
/// the fixed text of each variant, never in an argument, which a message cuts.
fn not_in_world(error: &EcsError) -> EngineError {
    let message = match *error {
        EcsError::UnknownType => t3dd_base::message!(
            t3dd_base::joined_text!(NOT_IN_WORLD, "the world does not know its type");
            hint = "make the world with the types of the resources the modules present declare"
        ),
        EcsError::Busy => t3dd_base::message!(t3dd_base::joined_text!(
            NOT_IN_WORLD,
            "its place is borrowed"
        )),
        _ => t3dd_base::message!(t3dd_base::joined_text!(
            NOT_IN_WORLD,
            "the world refused it; its code says why"
        )),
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
        OpenedOnce::InjectionDoor => t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "make the door of the injection"
        )),
        OpenedOnce::WindowRing => t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "make the ring of the window"
        )),
        OpenedOnce::KitRing => t3dd_base::message!(t3dd_base::joined_text!(
            PREPARATION_FAILED,
            "make the ring of a producer of the kit"
        )),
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
            waited: false,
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

/// The module prepared: its rings, the producers of the kit, the state its commands read, and
/// what tells the overflows.
struct Prepared {
    rings: InputRings,
    kit: Kit,
    state: InputState,
    overflows: OverflowReport,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Self {
            rings,
            kit,
            state,
            overflows,
        } = *self;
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
            overflows,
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
/// the producers of the kit, and what tells the overflows.
struct Running {
    _rings: InputRings,
    _kit: Kit,
    overflows: OverflowReport,
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        values: &dyn SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        if let Some(base) = value_as::<InputBaseSettings>(values) {
            self.overflows.interval = report_interval(base);
        }
        if let Ok(mut state) = ctx.world.resource_mut::<InputState>() {
            apply(&mut state, values);
        }
    }

    /// Asked by the boundary when it saw a ring overflow, or due at the end of an interval after
    /// which an overflow waits: tells the overflows.
    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.overflows.tell();
    }

    /// The nearest end of an interval after which an overflow waits to be told; `None` when
    /// nothing waits. A changed interval counts for the dues the next service gives.
    fn service_due(&self) -> Option<Nanos> {
        self.overflows.due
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
