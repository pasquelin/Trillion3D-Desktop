//! The commands `input.*` of the module, and the state they read. They are global: the
//! devices belong to the process, not to a track. Accepted at the boundary of the main track,
//! they run at node S2 of its service lot, on the state of the module in its world: a read
//! takes the counts, the table and the board without a lock and without consuming, never on
//! the path of an image; an injection writes into the queue the boundary reads, the path of a
//! real input.

pub(crate) mod inject;
pub(crate) mod status;

use t3dd_base::Nanos;
use t3dd_command::{CommandError, EventPayload};

use crate::devices::AttachedDevice;
use crate::producer::ProducerKind;

pub(crate) use set::{DEVICE_ADDED, DEVICE_REMOVED, InputDeviceListCommand, RING_OVERFLOWED, SET};
pub(crate) use status::{INPUT_RESOURCES, InputState};

/// The words of `input.device.added` and `input.device.removed` for `device`, of `producer`, at
/// `at`: its slot and its generation, the number of its producer, the instant, then whether the
/// boundary said the attach or the detach itself, in place of a record a full ring lost (1), or
/// not (0).
pub(crate) fn device_words(
    device: AttachedDevice,
    producer: ProducerKind,
    at: Nanos,
    lost: bool,
) -> EventPayload {
    let raw = device.raw();
    [
        u64::from(raw.index()),
        u64::from(raw.generation().get()),
        u64::from(producer.number()),
        at.0,
        u64::from(lost),
        0,
    ]
}

/// The words of `input.ring_overflowed` for `producer`, told at `at`: the number of the
/// producer, the records that did not fit since the last event of this producer, all those
/// that did not fit since the module started, then the instant.
pub(crate) fn overflow_words(
    producer: ProducerKind,
    since: u64,
    total: u64,
    at: Nanos,
) -> EventPayload {
    [u64::from(producer.number()), since, total, at.0, 0, 0]
}

/// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES`: the longest identifier of a device given in an
/// argument, the text of its handle, `<slot>v<generation>`, as `input.device.list` writes it;
/// narrowed exactly, at compile time.
pub(crate) const DEVICE_ARG_MAX_BYTES: u32 =
    t3dd_base::exact_u32_of_usize(t3dd_base::RAW_HANDLE_TEXT_BYTES);

/// Read from `INJECT_MAX_EVENTS_MOST` and `TEXT_PIECE_BYTES`: the longest text an argument
/// carries, which the registry counts in characters. A text of more characters has more bytes
/// still, so it needs more pieces than any call injects: the bound refuses nothing that could
/// pass; the product is computed and checked at compile time.
pub(crate) const TEXT_ARG_MAX_BYTES: u32 = {
    match crate::settings::INJECT_MAX_EVENTS_MOST.checked_mul(t3dd_base::exact_u32_of_usize(
        crate::record::TEXT_PIECE_BYTES,
    )) {
        Some(bytes) => bytes,
        None => panic!("the longest text of a call fits 32 bits"),
    }
};

/// The refusal of a device the table does not hold now, by a command that reads every device,
/// real or injected.
fn unknown_device() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_DEVICE,
        t3dd_base::message!(
            "this device no longer exists; input.device.list says which exist";
            hint_command = InputDeviceListCommand::NAME
        ),
    )
}

/// The commands and topics of the domain `input`.
///
/// In the words of its events, a producer is its number: 0 the window, 1 GameController, 2 the
/// gamepads, 3 the raw input, 5 + n the producer n of the kit of a console.
#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::inject::{SimulateArgs, SimulateResult};
    use super::status::{
        DeviceDetail, DeviceList, InputState, InputStatus, StateList, device_kind_name,
    };
    use super::unknown_device;
    use crate::codes::{
        KIND_NOT_INJECTABLE, MISSING_ARGUMENT, RING_FULL, TEXT_TOO_LONG, TIME_OUT_OF_RANGE,
        UNKNOWN_CODE, UNKNOWN_DEVICE, VALUE_OUT_OF_RANGE,
    };
    use crate::devices::DeviceKind;

    /// The producers, their rings and their counts; the table of the devices.
    ///
    /// For each producer: whether its ring exists (it keeps what it holds even while no
    /// writer writes in it), its free places, what it pushed and what did not fit, the source
    /// of its time, the times refused and raised, the events refused for their device or
    /// their element, the fingers past its places; then the devices present and those
    /// refused for want of a slot.
    #[command(
        name = "input.status",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn input_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<InputStatus, CommandError> {
        ctx.with_module_state::<InputState, _>(InputState::status)
    }

    /// The arguments of `input.device.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "input.device_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DeviceListArgs {
        /// Only the devices of this kind; every one when absent.
        #[reflect(pattern = "^(keyboard|mouse|gamepad|touch|injected)$")]
        pub kind: Option<String>,
    }

    /// The devices: identifier, kind, name, path and state.
    ///
    /// Every device of the table, attached, or detached until the boundary reads its detach,
    /// in the order of the slots; the injected devices the module opened are among them.
    #[command(
        name = "input.device.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
        example(args = "{\"kind\":\"injected\"}"),
    )]
    pub(crate) fn input_device_list(
        args: &DeviceListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DeviceList, CommandError> {
        let kind = args.kind.as_deref().and_then(|asked| {
            DeviceKind::ALL
                .iter()
                .copied()
                .find(|kind| device_kind_name(*kind) == asked)
        });
        ctx.with_module_state::<InputState, _>(|state| DeviceList {
            devices: state.devices(kind).map(|view| state.entry(&view)).collect(),
        })
    }

    /// The arguments of `input.device.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "input.device_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct DeviceGetArgs {
        /// The device, as `input.device.list` writes it.
        #[reflect(length(1..=crate::commands::DEVICE_ARG_MAX_BYTES))]
        pub id: String,
    }

    /// One device: what it is, the buttons it holds, its axes and its sums.
    ///
    /// Read from the board without consuming anything: what the device holds now, the value
    /// of each axis, the sums of its motions and of its wheel since it was attached, and the
    /// instant of its newest event.
    #[command(
        name = "input.device.get",
        effect = observe,
        scope = global,
        idempotent,
        errors(UNKNOWN_DEVICE),
        example(args = "{\"id\":\"0v1\"}"),
    )]
    fn input_device_get(
        args: &DeviceGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<DeviceDetail, CommandError> {
        ctx.with_module_state::<InputState, _>(|state| {
            state.device(&args.id).map(|view| DeviceDetail {
                device: state.entry(&view),
                state: state.state_of(&view),
            })
        })?
        .ok_or_else(unknown_device)
    }

    /// The arguments of `input.state.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "input.state_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StateGetArgs {
        /// Only this device; every attached device when absent.
        #[reflect(length(1..=crate::commands::DEVICE_ARG_MAX_BYTES))]
        pub device: Option<String>,
    }

    /// The current state of the devices: buttons held, axes, sums, and the newest instant.
    ///
    /// Of one device, or of every attached device, read from the board without consuming
    /// anything.
    #[command(
        name = "input.state.get",
        effect = observe,
        scope = global,
        idempotent,
        errors(UNKNOWN_DEVICE),
        example(args = "{}"),
        example(args = "{\"device\":\"0v1\"}"),
    )]
    fn input_state_get(
        args: &StateGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StateList, CommandError> {
        ctx.with_module_state::<InputState, _>(|state| match &args.device {
            Some(id) => state
                .device(id)
                .map(|view| StateList {
                    devices: vec![state.state_of(&view)],
                })
                .ok_or_else(unknown_device),
            None => Ok(StateList {
                devices: state
                    .devices(None)
                    .filter(|view| view.state == crate::devices::DeviceState::Attached)
                    .map(|view| state.state_of(&view))
                    .collect(),
            }),
        })?
    }

    /// Inject input events: the same path as a real input, the same boundary, the same order.
    ///
    /// Each event goes into the queue the boundary reads, then advances the slot of its
    /// injected device as a real device's: the next boundary hands it over in its order, by
    /// its time. Every event is checked before any is written, the first refusal met said; at
    /// a full queue, the event that does not fit and those after it are not injected, and the
    /// answer says those that passed (warning `input.ring_full`).
    #[command(
        name = "input.event.simulate",
        effect = control,
        scope = global,
        errors(RING_FULL, UNKNOWN_CODE, UNKNOWN_DEVICE, KIND_NOT_INJECTABLE, MISSING_ARGUMENT, TEXT_TOO_LONG, TIME_OUT_OF_RANGE, VALUE_OUT_OF_RANGE),
        example(args = "{\"events\":[{\"kind\":\"key\",\"code\":4,\"value\":[1.0,0.0]}]}"),
    )]
    pub(crate) fn input_event_simulate(
        args: &SimulateArgs,
        result: &mut SimulateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let full =
            ctx.with_module_state::<InputState, _>(|state| state.simulate(args, result))??;
        if full {
            ctx.site().warn(RING_FULL);
        }
        Ok(if result.accepted == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// What `input.event.simulate` would inject: the events checked, nothing written.
    #[plan]
    fn input_event_simulate_plan(
        args: &SimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let events = ctx.with_module_state::<InputState, _>(|state| state.check(args))??;
        Ok(Plan {
            summary: format!("{} events would be injected", events.len()),
            ..Plan::default()
        })
    }

    /// A device was attached: the boundary handed its attach over, or said it lost.
    ///
    /// Always told before the detach of the device.
    ///
    /// Its words: `{slot, generation, producer, at_ns, lost, 0}`. The identifier of the device
    /// in `input.device.list` is `<slot>v<generation>`; `at_ns` is the instant of its attach, on
    /// the clock of the engine; `lost` is 1 when its attach record did not fit its ring and the
    /// boundary said the attach itself, at its own instant, 0 otherwise.
    #[event_topic(name = "input.device.added")]
    pub(crate) type DeviceAdded;

    /// A device left: the boundary confirmed its detach, and its slot is free.
    ///
    /// Its words: those of `input.device.added`, `at_ns` the instant of its detach, `lost` 1 when
    /// its detach record did not fit its ring and the boundary gave the detach back itself, at
    /// its own instant, 0 otherwise.
    #[event_topic(name = "input.device.removed")]
    pub(crate) type DeviceRemoved;

    /// Records of a producer did not fit its ring.
    ///
    /// At most one event per producer and per `input.report_interval_ms`: the number of the
    /// producer, the records that did not fit since its last event, all those since the module
    /// started, and the instant the module told it; `input.status` gives the same count at any
    /// time.
    ///
    /// Its words: `{producer, since, total, at_ns, 0, 0}`.
    #[event_topic(name = "input.ring_overflowed")]
    pub(crate) type RingOverflowed;
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use t3dd_reflect::{Reflected, desc_of};

    use super::inject::SimulatedEvent;
    use super::inject::phase_of;
    use super::set::DeviceListArgs;
    use super::status::{device_kind_name, kind_name};
    use crate::codes;
    use crate::devices::DeviceKind;
    use crate::record::{InputKind, TouchPhase};

    /// The names the pattern `^(…|…)$` of the field `field` of `T` lets through, in its order.
    fn names_of<T: Reflected>(field: &str) -> Vec<&'static str> {
        desc_of::<T>()
            .fields
            .iter()
            .find(|desc| desc.name == field)
            .and_then(|desc| desc.pattern)
            .map(|pattern| pattern.text())
            .and_then(|pattern| pattern.strip_prefix("^("))
            .and_then(|pattern| pattern.strip_suffix(")$"))
            .map(|names| names.split('|').collect())
            .unwrap_or_default()
    }

    #[test]
    fn simulate_declares_every_code_it_returns() {
        let listed: BTreeSet<&str> = super::SET
            .commands
            .iter()
            .find(|command| command.name == super::set::InputEventSimulateCommand::NAME)
            .map(|command| command.errors)
            .unwrap_or_default()
            .iter()
            .map(|code| code.as_str())
            .collect();
        // Every code of the domain but those of the preparation of the module, which opens the
        // injected devices and the producers of a kit.
        let preparation = [
            &codes::DEVICE_TABLE_FULL,
            &codes::TOO_MANY_PLATFORM_PRODUCERS,
        ];
        let answered: BTreeSet<&str> = codes::ALL
            .iter()
            .filter(|code| !preparation.contains(code))
            .map(|code| code.as_str())
            .collect();
        assert_eq!(listed, answered);
    }

    #[test]
    fn each_pattern_lets_through_the_names_the_commands_read() {
        let kinds: Vec<&str> = InputKind::ALL.iter().map(|kind| kind_name(*kind)).collect();
        assert_eq!(names_of::<SimulatedEvent>("kind"), kinds);
        let phases: Vec<Option<TouchPhase>> = TouchPhase::ALL.into_iter().map(Some).collect();
        let named: Vec<Option<TouchPhase>> = names_of::<SimulatedEvent>("phase")
            .into_iter()
            .map(phase_of)
            .collect();
        assert_eq!(named, phases);
        let devices: Vec<&str> = DeviceKind::ALL
            .iter()
            .map(|kind| device_kind_name(*kind))
            .collect();
        assert_eq!(names_of::<DeviceListArgs>("kind"), devices);
    }

    #[test]
    fn a_reading_command_refuses_a_device_without_naming_the_injection() {
        // `input.device.get` and `input.state.get` read every device, real or injected: their
        // refusal says only that the device is not there, with the code of the injection's.
        let refused = super::unknown_device();
        assert_eq!(refused.code(), codes::UNKNOWN_DEVICE);
        assert_eq!(
            refused.0.message.to_string(),
            "this device no longer exists; input.device.list says which exist"
        );
    }
}

/// The public names of the commands `input.*`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 5] = [
        "input.device.get",
        "input.device.list",
        "input.event.simulate",
        "input.state.get",
        "input.status",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        let mut names: Vec<&str> = super::set::SET
            .commands
            .iter()
            .map(|decl| decl.name)
            .collect();
        names.sort_unstable();
        assert_eq!(names, NAMES);
    }
}
