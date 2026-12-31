//! `input.event.simulate`: the events of a call, checked all before any is written, then
//! pushed one by one through the door of the injection, the path of a real input. A text is
//! cut at the bounds of its characters, each piece a whole keystroke pushed as an event of its
//! own.

use t3dd_base::{HasErrorCode, NanoDuration, Nanos};
use t3dd_command::CommandError;
use t3dd_math::PAIR_PARTS;

use super::status::{InputState, kind_name};
use crate::devices::AttachedDevice;
use crate::inject::{CheckedInjection, InjectedEvent, InputError, QueueFull};
use crate::record::{AXIS_VALUE_MOST, InputKind, NO_WINDOW, TouchPhase, text_pieces};
use crate::settings::InputInjectSettings;

/// One event to inject, as a call writes it.
#[t3dd_command::command_args]
#[reflect(name = "input.simulated_event", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SimulatedEvent {
    /// What it is.
    #[reflect(pattern = "^(key|button|axis|relative|wheel|touch|text|attach|detach)$")]
    pub kind: String,
    /// The element: the key, the button, the axis, or the place of the finger of a touch;
    /// unread for a motion, a wheel and a text.
    pub code: u16,
    /// For a key or a button, pressed when the first is not zero; for an axis, the first;
    /// for a motion or a wheel, both displacements; for a touch, its position.
    pub value: [f64; PAIR_PARTS],
    /// The injected device, as `input.device.list` writes it; the first when absent.
    #[reflect(length(1..=super::DEVICE_ARG_MAX_BYTES))]
    pub device: Option<String>,
    /// The compact window; none when absent.
    pub window: Option<u32>,
    /// Its instant on the engine's clock, in nanoseconds (the replay of a recorded
    /// sequence), within `input.inject.time_window_ms` of the acceptance of the command,
    /// before or after; that acceptance when absent.
    pub at_ns: Option<u64>,
    /// The phase of a touch.
    #[reflect(pattern = "^(start|move|end|cancel)$")]
    pub phase: Option<String>,
    /// The pressure of a touch, from 0 to 1.
    #[reflect(range(0.0..=1.0))]
    pub pressure: Option<f32>,
    /// The text of a text: cut into whole keystrokes, each counting as one event. No call
    /// carries a longer one than the most pieces a call may inject; an empty one is refused by
    /// the command.
    #[reflect(length(0..=super::TEXT_ARG_MAX_BYTES))]
    pub text: Option<String>,
}

/// The arguments of `input.event.simulate`.
#[t3dd_command::command_args]
#[reflect(name = "input.simulate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SimulateArgs {
    /// The events, in their order: at most `input.inject.max_events`, a text counting one
    /// event per piece.
    pub events: Vec<SimulatedEvent>,
}

/// What `input.event.simulate` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.simulate_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SimulateResult {
    /// The number of each injection that passed, in the order of the events.
    pub injections: Vec<u64>,
    /// The events that passed: all of them, or those before the queue filled.
    pub accepted: u32,
}

/// The refusal of `error`, about the event at `at` of a call: each reason is in the text of
/// its message, never in an argument, which a message cuts.
fn refused(error: InputError, at: usize, now: Nanos) -> CommandError {
    let message = match error {
        InputError::UnknownCode => t3dd_base::message!(
            "the event {at} of the call is refused: its element is past what a device slot holds",
            at = at;
            hint_command = super::InputDeviceListCommand::NAME
        ),
        // A device the event names is refused by `unknown_named_device`, which names it: here,
        // the door has no injected device to give an event that names none.
        InputError::UnknownDevice => t3dd_base::message!(
            "the event {at} of the call is refused: the door of the injection holds no injected device",
            at = at;
            hint_command = super::InputDeviceListCommand::NAME
        ),
        InputError::KindNotInjectable => t3dd_base::message!(
            t3dd_base::joined_text!(
                "the event {at} of the call is refused: an attach and a detach are not injected, the module opens the injected devices (",
                InputInjectSettings::DEVICES_NAME,
                ")"
            ),
            at = at;
            hint_command = super::InputDeviceListCommand::NAME
        ),
        InputError::MissingArgument => t3dd_base::message!(
            "the event {at} of the call is refused: the kind touch needs phase, the kind text needs a non-empty text",
            at = at
        ),
        InputError::TextTooLong => t3dd_base::message!(
            t3dd_base::joined_text!(
                "the event {at} of the call is refused: this text needs more pieces than ",
                InputInjectSettings::MAX_EVENTS_NAME,
                ", cut it into several calls; or a piece given alone to the door of the injection is longer than TEXT_PIECE_BYTES bytes"
            ),
            at = at
        ),
        InputError::DeviceTableFull => t3dd_base::message!(
            "the event {at} of the call is refused: the table of the devices is full",
            at = at;
            hint_command = super::InputDeviceListCommand::NAME
        ),
        InputError::TimeOutOfRange => t3dd_base::message!(
            t3dd_base::joined_text!(
                "the event {at} of the call is refused: its at_ns is farther than ",
                InputInjectSettings::TIME_WINDOW_MS_NAME,
                " from the acceptance of the call ({now} ns on the clock of the engine), before or after; at_ns counts in nanoseconds of the clock of the engine"
            ),
            at = at,
            now = now.0
        ),
        InputError::ValueOutOfRange => t3dd_base::message!(
            t3dd_base::joined_text!(
                "the event {at} of the call is refused: its value is past what its kind takes (an axis from -1 to 1, a motion of at most ",
                InputInjectSettings::MAX_MOTION_NAME,
                ", a finite position)"
            ),
            at = at
        ),
    };
    CommandError::new(error.code(), message)
}

/// The refusal of the event at `at` of a call, which names the device `id` the table does not
/// hold now, or that is not injected: its rank and the identifier, two short arguments.
fn unknown_named_device(id: &str, at: usize) -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_DEVICE,
        t3dd_base::message!(
            "the event {at} of the call is refused: the device {id} no longer exists, or is not an injected device",
            at = at,
            id = id;
            hint_command = super::InputDeviceListCommand::NAME
        ),
    )
}

/// The refusal of a call of more events than `input.inject.max_events`, a text counting one
/// event per piece.
fn too_many(most: u32) -> CommandError {
    CommandError::new(
        t3dd_command::codes::LIMIT_EXCEEDED,
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the call injects more events than ",
                InputInjectSettings::MAX_EVENTS_NAME,
                " ({most}), a text counting one event per piece"
            ),
            most = most;
            hint = "inject fewer events per call"
        ),
    )
}

/// Fixed (format): the phase of a touch of each name the command takes.
pub(super) fn phase_of(name: &str) -> Option<TouchPhase> {
    match name {
        "start" => Some(TouchPhase::Start),
        "move" => Some(TouchPhase::Move),
        "end" => Some(TouchPhase::End),
        "cancel" => Some(TouchPhase::Cancel),
        _ => None,
    }
}

impl InputState {
    /// The events of `args`, each checked as the door checks it and its record made, a text
    /// cut into its pieces: its first piece checked, its pieces counted before any other is
    /// made, each made from the first without reading its device again. Nothing is written.
    /// One pass, in the order of the call.
    ///
    /// # Errors
    ///
    /// The first refusal met: more events in the call than `input.inject.max_events`
    /// (`command.limit_exceeded`), before anything is reserved; then, event by event, a time
    /// out of the window (`input.time_out_of_range`), a value past its kind
    /// (`input.value_out_of_range`), what the door refuses, or a text of more pieces than that
    /// bound (`input.text_too_long`); and,
    /// once the pieces of the events so far are more than it, `command.limit_exceeded`.
    pub(crate) fn check(&self, args: &SimulateArgs) -> Result<Vec<CheckedInjection>, CommandError> {
        let most = usize::try_from(self.max_events).unwrap_or(usize::MAX);
        if args.events.len() > most {
            return Err(too_many(self.max_events));
        }
        let now = self.clock.now();
        let window = NanoDuration::from_millis(u64::from(self.time_window_ms)).0;
        let mut checked = Vec::with_capacity(args.events.len());
        for (at, asked) in args.events.iter().enumerate() {
            let kind = InputKind::ALL
                .iter()
                .copied()
                .find(|kind| kind_name(*kind) == asked.kind)
                .ok_or_else(|| refused(InputError::UnknownCode, at, now))?;
            let device = asked
                .device
                .as_deref()
                .map(|named| {
                    AttachedDevice::parse(named).map_err(|_| unknown_named_device(named, at))
                })
                .transpose()?;
            if asked
                .at_ns
                .is_some_and(|given| outside_window(given, now, window))
            {
                return Err(refused(InputError::TimeOutOfRange, at, now));
            }
            if !value_fits(kind, asked.value, self.max_motion) {
                return Err(refused(InputError::ValueOutOfRange, at, now));
            }
            let event = InjectedEvent {
                kind,
                code: asked.code,
                value: asked.value,
                device,
                window: asked.window.unwrap_or(NO_WINDOW),
                at: asked.at_ns.map_or(now, Nanos),
                phase: asked.phase.as_deref().and_then(phase_of),
                pressure: asked.pressure,
                text: None,
            };
            let refusal = |error| match (error, asked.device.as_deref()) {
                (InputError::UnknownDevice, Some(named)) => unknown_named_device(named, at),
                (error, _) => refused(error, at, now),
            };
            if kind == InputKind::Text {
                let text = asked
                    .text
                    .as_deref()
                    .filter(|text| !text.is_empty())
                    .ok_or_else(|| refused(InputError::MissingArgument, at, now))?;
                // The first piece checked as the door checks it: its device is refused before
                // the length of its text.
                let first = self
                    .port
                    .check(&InjectedEvent {
                        text: text_pieces(text).next(),
                        ..event
                    })
                    .map_err(refusal)?;
                // Then the pieces counted, none made: a text too long, or one past the bound of
                // the call, is refused before anything is reserved for it.
                let pieces = text_pieces(text).take(most.saturating_add(1)).count();
                if pieces > most {
                    return Err(refused(InputError::TextTooLong, at, now));
                }
                if checked.len() + pieces > most {
                    return Err(too_many(self.max_events));
                }
                checked.reserve(pieces);
                checked.push(first);
                for piece in text_pieces(text).skip(1) {
                    checked.push(
                        first
                            .with_text(piece)
                            .ok_or_else(|| refused(InputError::TextTooLong, at, now))?,
                    );
                }
            } else {
                checked.push(self.port.check(&event).map_err(refusal)?);
            }
            if checked.len() > most {
                return Err(too_many(self.max_events));
            }
        }
        Ok(checked)
    }

    /// Injects the events of `args`, in their order, and writes what passed in `result`:
    /// whether the queue filled before the last. Each was checked once, before any is
    /// written: only a full queue stops the call, and the events from the first that did not
    /// fit on are not injected.
    ///
    /// # Errors
    ///
    /// As `check`: then nothing is written.
    pub(crate) fn simulate(
        &self,
        args: &SimulateArgs,
        result: &mut SimulateResult,
    ) -> Result<bool, CommandError> {
        let checked = self.check(args)?;
        // One reservation for the numbers of the answer, never one per event.
        result.injections.reserve(checked.len());
        // One count in flight and one reservation of numbers for the whole call.
        let mut call = self.port.begin(checked.len());
        for (passed, event) in checked.iter().enumerate() {
            match call.write(event, || {}) {
                Ok(number) => {
                    result.injections.push(number.0);
                    result.accepted += 1;
                }
                Err(QueueFull) => {
                    call.not_injected(checked.len() - passed);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// Whether the time `given` an event gives lies farther than `window` nanoseconds from `now`,
/// the acceptance of its call, before or after: at the bound, it passes.
pub(crate) fn outside_window(given: u64, now: Nanos, window: u64) -> bool {
    given.abs_diff(now.0) > window
}

/// Whether `value` lies within what an injected event of `kind` takes: an axis within
/// `AXIS_VALUE_MOST` of rest, each value of a motion or a wheel within `max_motion`; each
/// position of a touch finite, nothing more: its record keeps it in 64 bits, a position outside
/// the window is a real one (a finger leaving the window gives it), and no sum folds over a
/// position. Anything for a key, a button or a text, which read no number. JSON carries no
/// infinity nor « not a number »: only a caller in the process that makes its arguments itself
/// meets the check of a touch, which keeps the record sound.
pub(crate) fn value_fits(kind: InputKind, value: [f64; PAIR_PARTS], max_motion: u32) -> bool {
    let within = |most: f64| value.iter().all(|number| number.abs() <= most);
    match kind {
        InputKind::Axis => value[0].abs() <= AXIS_VALUE_MOST,
        InputKind::Relative | InputKind::Wheel => within(f64::from(max_motion)),
        InputKind::Touch => value.iter().all(|number| number.is_finite()),
        InputKind::Key
        | InputKind::Button
        | InputKind::Text
        | InputKind::Attach
        | InputKind::Detach => true,
    }
}
