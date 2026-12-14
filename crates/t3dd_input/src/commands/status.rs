//! What the commands `input.*` read: the state of the module, a resource of the world of the
//! main track that its installation places and its stop takes out. It holds what the producers
//! and the boundary share, which every read takes without a lock and without consuming: the
//! counts of each producer, the table of the devices, the board.

use std::sync::Arc;

use t3dd_base::MonotonicClock;
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_reflect::Reflect;

use crate::board::{AxisSnapshot, BITS_PER_WORD, MotionSum, from_sum_steps};
use crate::devices::{AttachedDevice, DeviceKind, DeviceState, DeviceView, InputPath};
use crate::inject::InjectionPort;
use crate::producer::ProducerKind;
use crate::record::InputKind;
use crate::ring::InputShared;
use crate::settings::OsTimestamp;

/// The name of the state of the module, as its installation registers it: its stable name.
pub(crate) const STATE_RESOURCE: &str = <InputState as Resource>::DECL.desc.stable_name;

/// The state of the module that its commands read, and the door they inject through. Changed
/// only by the module, at node S3, when one of its settings changes.
#[derive(Reflect, Resource)]
#[reflect(name = "input.state")]
pub(crate) struct InputState {
    #[reflect(skip)]
    pub(crate) shared: Arc<InputShared>,
    #[reflect(skip)]
    pub(crate) port: InjectionPort,
    #[reflect(skip)]
    pub(crate) clock: MonotonicClock,
    /// `input.read_retries`, for the reads of the axes.
    pub(crate) read_retries: u32,
    /// `input.inject.max_events`.
    pub(crate) max_events: u32,
    /// `input.inject.time_window_ms`.
    pub(crate) time_window_ms: u32,
    /// `input.inject.max_motion`.
    pub(crate) max_motion: u32,
    /// The name of the path of each producer of the kit of a console, as its maker gives it.
    #[reflect(skip)]
    pub(crate) kit_paths: Box<[&'static str]>,
}

/// The resources of the module `input`, for the registry of the types of its world: its state.
pub(crate) static INPUT_RESOURCES: ResourceSet = ResourceSet {
    module: crate::MODULE_NAME.0,
    resources: &[InputState::DECL],
    events: &[],
};

impl core::fmt::Debug for InputState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("InputState")
            .field("read_retries", &self.read_retries)
            .field("max_events", &self.max_events)
            .finish_non_exhaustive()
    }
}

/// One producer, as `input.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "input.producer_status_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProducerStatusLine {
    /// `window`, `game_controller`, `pads`, `raw`, `injection`, or `platform-<n>` for the
    /// producer `n` of the kit of a console.
    #[reflect(trusted)]
    pub producer: String,
    /// The name of the path of a producer of the kit, as the kit gives it; empty otherwise.
    #[reflect(trusted)]
    pub path: String,
    /// Whether its ring exists: it keeps what it holds, even while no writer writes in it; for
    /// the injection, whether its door is open.
    pub open: bool,
    /// The free places of its ring, or of the injection queue.
    pub free_slots: u64,
    /// The records pushed; for the injection, the injections accepted.
    pub pushed: u64,
    /// The records that did not fit; for the injection, the events of the calls a full queue
    /// did not take.
    pub overflowed: u64,
    /// The source of the time of its records, `input.os_timestamp`: `auto` (the system's time
    /// where the path gives one) or `reception`; `command` for the injection, dated by its
    /// calls.
    #[reflect(trusted)]
    pub time_source: String,
    /// The times of the system refused, the receipt's taken; 0 for the injection.
    pub stamp_rejected: u64,
    /// The records dated earlier than the record before them, given its time; for the
    /// injection, raised by the boundary as it takes the queue.
    pub time_raised: u64,
    /// The events refused for a device no longer in its slot; 0 for the injection, whose
    /// refusals go back to their call.
    pub refused_device: u64,
    /// The events refused for an element past what a device slot holds; 0 for the injection.
    pub refused_element: u64,
    /// The starts of a finger refused for want of a place; 0 for the injection.
    pub touch_points_full: u64,
    /// The moves and ends of a finger the ring does not follow; 0 for the injection.
    pub touch_unknown_finger: u64,
}

/// What `input.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InputStatus {
    /// Each producer, in the order of equal times.
    pub producers: Vec<ProducerStatusLine>,
    /// The devices present now.
    pub devices_present: u32,
    /// The devices refused because every slot was taken.
    pub device_table_full: u64,
}

/// One device, as `input.device.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "input.device_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceEntry {
    /// Its identifier, as the commands take it.
    #[reflect(trusted)]
    pub id: String,
    /// `keyboard`, `mouse`, `gamepad`, `touch` or `injected`.
    #[reflect(trusted)]
    pub kind: String,
    /// Its name, as its system gives it.
    #[reflect(untrusted)]
    pub name: String,
    /// The path it is read by: `window_events`, `raw_input`, `gilrs`, `xinput`, `game_input`,
    /// `game_controller`, `injection`, or the name the kit of a console gives its path.
    #[reflect(trusted)]
    pub path: String,
    /// `attached`, or `detached` until the boundary reads its detach.
    #[reflect(trusted)]
    pub state: String,
}

/// What `input.device.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.device_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceList {
    /// The devices, in the order of their slots.
    pub devices: Vec<DeviceEntry>,
}

/// The current state of a device: what it holds, its axes, its sums, its last time.
#[t3dd_command::command_result]
#[reflect(name = "input.device_state", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceStateEntry {
    /// Its identifier.
    #[reflect(trusted)]
    pub id: String,
    /// The codes of the buttons and keys it holds, lowest first.
    pub held: Vec<u16>,
    /// The value of each absolute axis.
    pub axes: Vec<f32>,
    /// The sums of its relative motions and of its wheel since it was attached: x, y, then the
    /// wheel's x and y.
    pub sums: Vec<f64>,
    /// The instant of its newest event, in nanoseconds of the engine's clock.
    pub newest_at_ns: u64,
}

/// What `input.device.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.device_detail", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeviceDetail {
    /// What the device is.
    pub device: DeviceEntry,
    /// What it holds now.
    pub state: DeviceStateEntry,
}

/// What `input.state.get` answers.
#[t3dd_command::command_result]
#[reflect(name = "input.state_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StateList {
    /// The state of each device asked, in the order of their slots.
    pub devices: Vec<DeviceStateEntry>,
}

/// Fixed (format): the source of the time of the injection queue, as `input.status` writes it:
/// the acceptance of the call, or the `at_ns` it gives.
const COMMAND_TIME: &str = "command";

/// Fixed (format): the name of the producer of the handlers of GameController, and of the path
/// it reads by, as `input.status` writes them: one name for the two.
const GAME_CONTROLLER: &str = "game_controller";
/// Fixed (format): the name of the producer of the gamepads.
const PADS: &str = "pads";
/// Fixed (format): the name of the producer of the raw input.
const RAW: &str = "raw";
/// Fixed (format): the name of the injection by command, its producer and its path: one name for
/// the two.
pub(crate) const INJECTION: &str = "injection";
/// Fixed (format): the start of the name of the producer `n` of the kit of a console,
/// `platform-<n>`.
pub(crate) const PLATFORM_PREFIX: &str = "platform-";

/// The name of each producer, as the commands write it: the window producer is named after the
/// module of the windows that lends its ring; `platform-<n>` for the producer `n` of the kit of a
/// console.
fn producer_name(kind: ProducerKind) -> String {
    match kind {
        ProducerKind::Window => t3dd_module::MAIN_THREAD_MODULE.0.to_owned(),
        ProducerKind::GameController => GAME_CONTROLLER.to_owned(),
        ProducerKind::Pads => PADS.to_owned(),
        ProducerKind::Raw => RAW.to_owned(),
        ProducerKind::Injection => INJECTION.to_owned(),
        ProducerKind::Platform(n) => format!("{PLATFORM_PREFIX}{n}"),
    }
}

/// Fixed (format): the name of each kind of device, as the commands write it.
pub(crate) fn device_kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Mouse => "mouse",
        DeviceKind::Gamepad => "gamepad",
        DeviceKind::Touch => "touch",
        DeviceKind::Injected => "injected",
    }
}

/// Fixed (format): the name of each path of the engine, as the commands write it; `None` for
/// the kit of a console, whose maker names its path.
fn path_name(path: InputPath) -> Option<&'static str> {
    match path {
        InputPath::WindowEvents => Some("window_events"),
        InputPath::RawInput => Some("raw_input"),
        InputPath::Gilrs => Some("gilrs"),
        InputPath::XInput => Some("xinput"),
        InputPath::GameInput => Some("game_input"),
        InputPath::GameController => Some(GAME_CONTROLLER),
        InputPath::Injection => Some(INJECTION),
        InputPath::Platform => None,
    }
}

/// Fixed (format): the name of each state of a device, as the commands write it.
fn state_name(state: DeviceState) -> &'static str {
    match state {
        DeviceState::Free => "free",
        DeviceState::Claiming => "claiming",
        DeviceState::Attached => "attached",
        DeviceState::Detached => "detached",
    }
}

/// Fixed (format): the name of each kind of record, as the commands take and write it.
pub(crate) fn kind_name(kind: InputKind) -> &'static str {
    match kind {
        InputKind::Key => "key",
        InputKind::Button => "button",
        InputKind::Axis => "axis",
        InputKind::Relative => "relative",
        InputKind::Wheel => "wheel",
        InputKind::Touch => "touch",
        InputKind::Text => "text",
        InputKind::Attach => "attach",
        InputKind::Detach => "detach",
    }
}

/// The word of the source of the time of the records, as `input.os_timestamp` takes it: the name
/// the reflection publishes for the choice.
pub(crate) fn time_source_word(choice: OsTimestamp) -> &'static str {
    let rank = match t3dd_settings::SettingType::to_value(&choice) {
        t3dd_settings::SettingValue::Choice(rank) => usize::from(rank),
        _ => return "",
    };
    <OsTimestamp as t3dd_reflect::Reflected>::TYPE_DESC
        .variants
        .get(rank)
        .map_or("", |variant| variant.name)
}

/// The identifier of `id`, as the commands write it.
pub(crate) fn id_text(id: AttachedDevice) -> String {
    id.raw().to_string()
}

impl InputState {
    /// What `input.status` answers.
    pub(crate) fn status(&self) -> InputStatus {
        // `input.os_timestamp`, read where the producers read it.
        let time_source = time_source_word(if self.shared.stamps.uses_system() {
            OsTimestamp::Auto
        } else {
            OsTimestamp::Reception
        });
        // At most one producer per number of a byte: the counts are kept for no more.
        let producers = (0..=u8::MAX)
            .take(self.shared.producer_count())
            .map(ProducerKind::from_number)
            .map(|kind| {
                // The times of the injection queue are those of the calls.
                let counts = self.shared.producer_status(kind);
                let source = if kind == ProducerKind::Injection {
                    COMMAND_TIME
                } else {
                    time_source
                };
                ProducerStatusLine {
                    producer: producer_name(kind),
                    path: self.kit_path(kind).unwrap_or_default().to_owned(),
                    open: counts.open,
                    free_slots: counts.free_slots,
                    pushed: counts.pushed,
                    overflowed: counts.overflowed,
                    time_source: source.to_owned(),
                    stamp_rejected: counts.stamp_rejected,
                    time_raised: counts.time_raised,
                    refused_device: counts.stale_device,
                    refused_element: counts.unknown_code,
                    touch_points_full: counts.touch_points_full,
                    touch_unknown_finger: counts.touch_unknown_finger,
                }
            })
            .collect();
        InputStatus {
            producers,
            devices_present: self.shared.devices.present(),
            device_table_full: self.shared.devices.full_refusals(),
        }
    }

    /// The devices of the table, attached or detached, of `kind` when given.
    pub(crate) fn devices(&self, kind: Option<DeviceKind>) -> impl Iterator<Item = DeviceView> {
        let table = &self.shared.devices;
        (0..table.capacity())
            .filter_map(|slot| table.view_slot(slot))
            .filter(move |view| kind.is_none_or(|kind| view.description.kind == kind))
    }

    /// The device of the text `id`: `None` when it names no device of the table now.
    pub(crate) fn device(&self, id: &str) -> Option<DeviceView> {
        let id = AttachedDevice::parse(id).ok()?;
        self.shared.devices.view(id).ok()
    }

    /// The name of the path of the producer `kind` of the kit of a console, as its maker gives
    /// it; `None` for a producer of the engine.
    fn kit_path(&self, kind: ProducerKind) -> Option<&'static str> {
        match kind {
            ProducerKind::Platform(n) => self.kit_paths.get(usize::from(n)).copied(),
            _ => None,
        }
    }

    /// What `input.device.list` says of `view`.
    pub(crate) fn entry(&self, view: &DeviceView) -> DeviceEntry {
        let path = path_name(view.description.path)
            .or_else(|| self.kit_path(view.description.producer))
            .unwrap_or_default();
        DeviceEntry {
            id: id_text(view.id),
            kind: device_kind_name(view.description.kind).to_owned(),
            name: view.description.name.text().to_owned(),
            path: path.to_owned(),
            state: state_name(view.state).to_owned(),
        }
    }

    /// The current state of the device of `view`, read from the board without consuming.
    pub(crate) fn state_of(&self, view: &DeviceView) -> DeviceStateEntry {
        let board = &self.shared.board;
        let slot = view.id.slot();
        let mut held = Vec::new();
        for word in 0..board.held_words_per_slot() {
            // One step per bit set, never one per place of the word.
            held.extend(
                t3dd_collections::WordOnes::new(board.held_bits(slot, word), word * BITS_PER_WORD)
                    .filter_map(|number| u16::try_from(number).ok()),
            );
        }
        let mut axes = AxisSnapshot::new(board.shape().axes);
        board.read_axes(slot, &mut axes, self.read_retries);
        DeviceStateEntry {
            id: id_text(view.id),
            held,
            axes: axes.values().to_vec(),
            sums: MotionSum::ALL
                .iter()
                .map(|&sum| from_sum_steps(board.motion_sum(slot, sum)))
                .collect(),
            newest_at_ns: board.newest_at(slot).0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OsTimestamp, ProducerKind, path_name, producer_name, time_source_word};
    use crate::devices::InputPath;

    #[test]
    fn every_producer_has_its_visible_name() {
        // The names `input.status` shows, pinned here: a change of one is a change of the answer.
        let named = [
            (ProducerKind::Window, "window"),
            (ProducerKind::GameController, "game_controller"),
            (ProducerKind::Pads, "pads"),
            (ProducerKind::Raw, "raw"),
            (ProducerKind::Injection, "injection"),
            (ProducerKind::Platform(3), "platform-3"),
        ];
        for (kind, name) in named {
            assert_eq!(producer_name(kind), name);
        }
        assert_eq!(time_source_word(OsTimestamp::Auto), "auto");
        assert_eq!(time_source_word(OsTimestamp::Reception), "reception");
    }

    #[test]
    fn every_path_of_the_engine_has_its_name() {
        let named = [
            (InputPath::WindowEvents, "window_events"),
            (InputPath::RawInput, "raw_input"),
            (InputPath::Gilrs, "gilrs"),
            (InputPath::XInput, "xinput"),
            (InputPath::GameInput, "game_input"),
            (InputPath::GameController, "game_controller"),
            (InputPath::Injection, "injection"),
        ];
        for (path, name) in named {
            assert_eq!(path_name(path), Some(name));
        }
        // The kit of a console names its own path.
        assert_eq!(path_name(InputPath::Platform), None);
    }
}
