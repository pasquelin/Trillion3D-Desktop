//! `input.event.simulate`: the events of a call, checked all before any is written, then
//! pushed one by one through the door of the injection, the path of a real input.

use t3dd_base::{HasErrorCode, Nanos};
use t3dd_command::CommandError;

use super::status::{InputState, kind_name};
use crate::inject::{InjectedEvent, InputError};
use crate::record::{InputKind, NO_WINDOW, PAIR};

/// One event to inject, as a call writes it.
#[t3dd_command::command_args]
#[reflect(name = "input.simulated_event", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimulatedEvent {
    /// What it is.
    #[reflect(pattern = "^(key|button|axis|relative|wheel|touch|text|attach|detach)$")]
    pub kind: String,
    /// The element: the key, the button or the axis; unread for a motion and a wheel.
    pub code: u16,
    /// For a key or a button, pressed when the first is not zero; for an axis, the first;
    /// for a motion or a wheel, both displacements.
    pub value: [f64; PAIR],
    /// The compact window; none when absent.
    pub window: Option<u32>,
    /// Its instant on the engine's clock, in nanoseconds (the replay of a recorded
    /// sequence); the acceptance of the command when absent.
    pub at_ns: Option<u64>,
}

/// The arguments of `input.event.simulate`.
#[t3dd_command::command_args]
#[reflect(name = "input.simulate_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimulateArgs {
    /// The events, in their order: at most `input.inject.max_events`.
    pub events: Vec<SimulatedEvent>,
}

/// What `input.event.simulate` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.simulate_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimulateResult {
    /// The number of each injection that passed, in the order of the events.
    pub injections: Vec<u64>,
    /// The events that passed: all of them, or those before the queue filled.
    pub accepted: u32,
}

/// The refusal of `error`, about the event at `at` of a call.
fn refused(error: InputError, at: usize) -> CommandError {
    let what = match error {
        InputError::RingFull => "the injection queue is full: retry after the next step",
        InputError::UnknownCode => {
            "its element is past what a device slot holds, or its kind is not injected"
        }
        InputError::DeviceTableFull => "the table of the devices is full",
    };
    CommandError::new(
        error.code(),
        t3dd_base::message!(
            "the event {at} of the call is refused: {what}",
            at = at,
            what = what;
            hint_command = "input.status"
        ),
    )
}

/// The refusal of a call of more events than `input.inject.max_events`.
fn too_many(events: usize, most: u32) -> CommandError {
    CommandError::new(
        t3dd_command::codes::LIMIT_EXCEEDED,
        t3dd_base::message!(
            "the call injects {events} events, more than input.inject.max_events ({most})",
            events = events,
            most = most;
            hint = "inject fewer events per call"
        ),
    )
}

impl InputState {
    /// The events of `args`, each checked as the door checks it: nothing is written.
    ///
    /// # Errors
    ///
    /// More events than `input.inject.max_events`, or the first event the door refuses.
    pub(crate) fn check(&self, args: &SimulateArgs) -> Result<Vec<InjectedEvent>, CommandError> {
        let most = usize::try_from(self.max_events).unwrap_or(usize::MAX);
        if args.events.len() > most {
            return Err(too_many(args.events.len(), self.max_events));
        }
        let now = self.clock.now();
        args.events
            .iter()
            .enumerate()
            .map(|(at, asked)| {
                let kind = InputKind::ALL
                    .iter()
                    .copied()
                    .find(|kind| kind_name(*kind) == asked.kind)
                    .ok_or_else(|| refused(InputError::UnknownCode, at))?;
                let event = InjectedEvent {
                    kind,
                    code: asked.code,
                    value: asked.value,
                    window: asked.window.unwrap_or(NO_WINDOW),
                    at: asked.at_ns.map_or(now, Nanos),
                };
                self.port
                    .check(&event)
                    .map_err(|error| refused(error, at))?;
                Ok(event)
            })
            .collect()
    }

    /// Injects the events of `args`, in their order, and writes what passed in `result`:
    /// whether the queue filled before the last.
    ///
    /// # Errors
    ///
    /// As `check`: then nothing is written.
    pub(crate) fn simulate(
        &self,
        args: &SimulateArgs,
        result: &mut SimulateResult,
    ) -> Result<bool, CommandError> {
        for event in self.check(args)? {
            match self.port.push(&event) {
                Ok(number) => {
                    result.injections.push(number.0);
                    result.accepted += 1;
                }
                Err(InputError::RingFull) => return Ok(true),
                Err(error) => return Err(refused(error, result.injections.len())),
            }
        }
        Ok(false)
    }
}
