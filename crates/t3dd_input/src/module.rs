//! The module `input`: what makes the input a feature a project chooses (DEC-101). It declares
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
use t3dd_base::{EngineError, ErrorCode, HasErrorCode};
use t3dd_collections::intern;
use t3dd_ecs::World;
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::value_as;
use t3dd_settings::{SettingSetDecl, SettingSetValue};

use crate::board::BoardShape;
use crate::codes;
use crate::commands::status::STATE_RESOURCE;
use crate::commands::{self, InputState};
use crate::inject::InjectionPort;
use crate::producer::ProducerKind;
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

/// The module `input`. The crate writes its one value (`MODULE`).
#[derive(Debug)]
pub struct InputModule;

/// The module `input`, which the generated list of a game names.
pub static MODULE: InputModule = InputModule;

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
            _ => Err(out_of_bounds("input.ring_records, input.touch.max_points")),
        }
    }

    /// The shape of the board: a slot per real device and per injected device, every code of
    /// the format.
    fn shape(&self) -> Result<BoardShape, EngineError> {
        let slots = self
            .devices
            .max
            .checked_add(self.inject.devices)
            .and_then(NonZeroU16::new);
        match (
            slots,
            NonZeroU16::new(BUTTON_CODES),
            NonZeroU16::new(AXIS_CODES),
        ) {
            (Some(slots), Some(button_codes), Some(axes)) => Ok(BoardShape {
                slots,
                button_codes,
                axes,
            }),
            _ => Err(out_of_bounds("input.devices.max, input.inject.devices")),
        }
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

/// The refusal of settings whose values give no size: the registry holds them within their
/// bounds, so only a host that gives values outside them sees it.
fn out_of_bounds(settings: &'static str) -> EngineError {
    EngineError::new(
        t3dd_settings::codes::OUT_OF_RANGE,
        t3dd_base::message!(
            "the settings {settings} give no size to the rings of the input",
            settings = settings;
            hint = "give each setting a value within its bounds"
        ),
    )
}

/// A refusal of the preparation, about `what`, its code kept.
fn refusal(code: ErrorCode, what: &'static str) -> EngineError {
    EngineError::new(
        code,
        t3dd_base::message!(
            "the preparation of the module input could not make {what}",
            what = what
        ),
    )
}

impl ModuleDefinition for InputModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        for set in SETTING_SETS {
            declared.settings(set);
        }
        declared.error_codes(codes::ALL);
        declared.commands(&commands::SET);
        declared.offers(WINDOW_RING);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let values = Values::read(context);
        let sizes = values.ring_sizes()?;
        let shared = Arc::new(InputShared::new(
            values.shape()?,
            values.stamps(),
            values.focus(),
            sizes,
        ));
        let mut rings = InputRings::new(Arc::clone(&shared), sizes);
        let name = intern(&format!("{INJECTED_NAME}0"))
            .map_err(|error| refusal(error.code(), "the name of an injected device"))?;
        let port = InjectionPort::open(Arc::clone(&shared), name)
            .map_err(|error| refusal(error.code(), "an injected device"))?;
        let window = rings.open_producer(ProducerKind::Window).ok_or_else(|| {
            refusal(
                t3dd_module::codes::OFFER_TWICE,
                "the ring of the window, open already",
            )
        })?;
        context.offer(WINDOW_RING, Box::new(window))?;
        let state = InputState {
            shared,
            port,
            clock: context.clock(),
            read_retries: values.base.read_retries,
            max_events: values.inject.max_events,
            os_timestamp: values.base.os_timestamp,
        };
        Ok(Box::new(Prepared { rings, state }))
    }
}

/// The module prepared: its rings, and the state its commands read.
struct Prepared {
    rings: InputRings,
    state: InputState,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Self { rings, state } = *self;
        ctx.world.insert_resource(state).map_err(|error| {
            EngineError::new(
                error.code(),
                t3dd_base::message!(
                    "the state of the module input does not enter the world: {error}",
                    error = error.to_string()
                ),
            )
        })?;
        output.resource(HeldResource {
            name: STATE_RESOURCE,
            remove: remove_state,
        });
        Ok(Box::new(Running { _rings: rings }))
    }
}

/// Takes the state of the module out of `world`: whether it was there.
fn remove_state(world: &mut World) -> bool {
    matches!(world.remove_resource::<InputState>(), Ok(Some(_)))
}

/// The module running: the reading side of its rings, which the boundary of the steps reads.
struct Running {
    _rings: InputRings,
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        // The state and its door leave the world first; the rings drop with the module after:
        // the ring of the window lent to the module `window` came back when that module
        // stopped, before this one.
        context.remove_resource(STATE_RESOURCE);
    }
}

#[cfg(test)]
mod tests;
