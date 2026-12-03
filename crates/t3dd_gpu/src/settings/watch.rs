//! The settings a realization reads at the opening of a device for the parts of the layer that
//! watch the card: the table of the rings of reading back, the deadline and the class of the
//! thread that watches the counters, and the wait of the closing of the device. Each default and
//! each bound is written once, here; the methods of `WatchOptions` are the places that apply
//! them.

use core::num::NonZeroU32;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FactView, SettingSetValue, SettingValue, Settings};
use t3dd_tasks::DedicatedClass;
use t3dd_topology::ThreadClass;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::settings::memory::{setting_key, within};

/// Setting bound (gpu.watch.hang_ms): `reasoning:` a tenth of a second, under which a sound
/// card under a heavy image would be called hung.
pub(crate) const HANG_MS_LOWEST: u32 = 100;
/// Setting bound (gpu.watch.hang_ms): `reasoning:` a minute, past which no tool waits for one
/// value.
pub(crate) const HANG_MS_HIGHEST: u32 = 60_000;

/// The settings `gpu.watch.*`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.watch_settings", version = 1, default)]
#[settings(domain = "gpu.watch", group = none)]
pub struct GpuWatchSettings {
    /// How long the thread that watches the card waits for a value armed before its deadline
    /// passes: the deadline of a hang (§3.11).
    #[reflect(range(HANG_MS_LOWEST..=HANG_MS_HIGHEST), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "standard: the default delay of the detection of a hung GPU under Windows, two seconds; past it the system resets the driver, and one value for every platform keeps one behaviour",
              sources = "project, platform, user, session", writer = author)]
    pub hang_ms: u32,

    /// The class of the thread that watches the card, among those of the scheduler: its wake
    /// gives back a place of an image in flight.
    #[setting(default = DedicatedClass::Prompt, machine = none,
              origin = "reasoning: the wake serves the bound of the images in flight",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the watcher takes its class once, when the device opens"))]
    pub thread_class: DedicatedClass,
}

/// Setting bound (gpu.device.close_wait_ms): `reasoning:` a millisecond: some APIs count the wait
/// of the card in whole milliseconds, where a wait of 0 ms returns at once and a watcher waiting
/// by slices would spin without sleeping.
pub(crate) const CLOSE_WAIT_MS_LOWEST: u32 = 1;
/// Setting bound (gpu.device.close_wait_ms): `reasoning:` ten minutes, past which no stop of a
/// module is held.
pub(crate) const CLOSE_WAIT_MS_HIGHEST: u32 = 600_000;

/// The setting `gpu.device.close_wait_ms`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.device_settings", version = 1, default)]
#[settings(domain = "gpu.device", group = none)]
pub struct GpuDeviceSettings {
    /// How long the closing of a device, off the image, waits once for each queue to reach the
    /// last value submitted on it; past it, the card is held hung and the native objects are kept
    /// until the end of the process, never given back under it. Counted from the instant the stop
    /// cut the wait of the watcher, from the start of the closing otherwise.
    #[reflect(range(CLOSE_WAIT_MS_LOWEST..=CLOSE_WAIT_MS_HIGHEST), unit = "ms")]
    #[setting(default = derived(close_wait_rule, reads = ["gpu.watch.hang_ms"]),
              origin = "reasoning: the closing waits once for the work in flight as long as a sound card may take, the deadline of a hang; counted from the instant the stop cut the wait of the watcher, from the start of the closing otherwise",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "given to the realization with the options of the opening: a change holds for the device opened next"))]
    pub close_wait_ms: u32,
}

/// `gpu.device.close_wait_ms`: the value of `gpu.watch.hang_ms`, its default while the view
/// does not read it.
fn close_wait_rule(view: &FactView<'_>) -> SettingValue {
    let hang_ms = view
        .setting(HANG_MS_SETTING)
        .and_then(SettingValue::as_unsigned)
        .unwrap_or(u64::from(GpuWatchSettings::HANG_MS_DEFAULT));
    SettingValue::Unsigned(hang_ms)
}

/// Fixed (format): the key of the deadline of a hang, which the rule of the wait of a closing
/// reads.
const HANG_MS_SETTING: &str = "gpu.watch.hang_ms";

/// Setting bound (gpu.wait.max_ms): `reasoning:` a millisecond, the shortest wait a tool asks.
pub(crate) const WAIT_MAX_MS_LOWEST: u32 = 1;
/// Setting bound (gpu.wait.max_ms): `reasoning:` ten minutes, past which no tool waits for one
/// value.
pub(crate) const WAIT_MAX_MS_HIGHEST: u32 = 600_000;
/// Setting bound (gpu.wait.max_waiters): `reasoning:` one thread, a tool alone.
pub(crate) const MAX_WAITERS_LOWEST: u32 = 1;
/// Setting bound (gpu.wait.max_waiters): `reasoning:` the most jobs of the commands, plus the
/// thread of a tool.
pub(crate) const MAX_WAITERS_HIGHEST: u32 = 65_537;

/// The settings `gpu.wait.*`: the waits of the tools for the card and for a service point.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.wait_settings", version = 1, default)]
#[settings(domain = "gpu.wait", group = none)]
pub struct GpuWaitSettings {
    /// The longest delay a tool may give a wait for the card (`wait_until`, `gpu.queue.wait`)
    /// or for a service point: past it the wait is refused, never brought back in silence.
    #[reflect(range(WAIT_MAX_MS_LOWEST..=WAIT_MAX_MS_HIGHEST), unit = "ms")]
    #[setting(default = 10_000, machine = none,
              origin = "reasoning: the bound of the waits of the tools (gpu.queue.wait); ten seconds hold a heavy copy of a slow card",
              sources = "project, platform, user, session", writer = author)]
    pub max_ms: u32,

    /// The threads that wait at once for a service point, and, apart, those that wait for a
    /// value of the card: the places of each box, reserved at the opening; past it a wait for
    /// a service point returns `false` at once, and a wait for a value `gpu.table_full`, both
    /// counted.
    #[reflect(range(MAX_WAITERS_LOWEST..=MAX_WAITERS_HIGHEST), unit = "count(threads)")]
    #[setting(default = derived(max_waiters_rule, reads = ["job.max_running"]),
              origin = "reasoning: each background job of the commands may wait, plus the thread of a tool",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the boxes of the waits are reserved when the device opens"))]
    pub max_waiters: u32,
}

/// Fixed (format): the key of the jobs of the commands running at once, which the rule of the
/// places of the waits reads.
const JOB_MAX_RUNNING_SETTING: &str = "job.max_running";

/// `gpu.wait.max_waiters`: `job.max_running` + 1, its default while the view does not read it.
fn max_waiters_rule(view: &FactView<'_>) -> SettingValue {
    let jobs = view
        .setting(JOB_MAX_RUNNING_SETTING)
        .and_then(SettingValue::as_unsigned)
        .unwrap_or(u64::from(t3dd_command::settings::defaults::JOB_MAX_RUNNING));
    SettingValue::Unsigned(jobs.saturating_add(1))
}

/// Setting bound (gpu.read.max_bytes): `reasoning:` a page, the least a read of a tool asks.
pub(crate) const READ_MAX_BYTES_LOWEST: u64 = 4 << 10;
/// Setting bound (gpu.read.max_bytes): `reasoning:` four gibibytes, past which a read of a tool
/// would empty the memory of a small machine.
pub(crate) const READ_MAX_BYTES_HIGHEST: u64 = 4 << 30;

/// The setting `gpu.read.max_bytes`: the reads of the commands.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.read_settings", version = 1, default)]
#[settings(domain = "gpu.read", group = none)]
pub struct GpuReadSettings {
    /// The most bytes one read of `gpu.resource.read` or `gpu.texture.export` brings back to
    /// the processor: past it, the read is refused before any ring of reading back is made.
    #[reflect(range(READ_MAX_BYTES_LOWEST..=READ_MAX_BYTES_HIGHEST), unit = "bytes")]
    #[setting(default = 64 << 20, machine = none,
              origin = "reasoning: a command of reading does not empty the memory",
              sources = "project, platform, user, session", writer = author)]
    pub max_bytes: u64,
}

/// Carries a change of `gpu.watch.hang_ms`, of `gpu.wait.max_ms` or of `gpu.read.max_bytes` to
/// the open `device`: at the service point of the module, once per change; the next wait or read
/// reads it.
pub(crate) fn carry_watch_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(watch) = value_as::<GpuWatchSettings>(values) {
        device.watch.set_hang_ms(watch.hang_ms);
    }
    if let Some(wait) = value_as::<GpuWaitSettings>(values) {
        device.watch.set_wait_max_ms(wait.max_ms);
    }
    if let Some(read) = value_as::<GpuReadSettings>(values) {
        device.watch.set_read_max_bytes(read.max_bytes);
    }
}

/// Setting bound (gpu.readback.max_rings): `reasoning:` one ring at least, the one of the
/// opening.
pub(crate) const MAX_RINGS_LOWEST: u32 = 1;
/// Setting bound (gpu.readback.max_rings): `reasoning:` sixteen bytes a place, a table of a
/// mebibyte at most, reserved at the opening.
pub(crate) const MAX_RINGS_HIGHEST: u32 = 65_536;

/// The setting `gpu.readback.max_rings`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.readback_settings", version = 1, default)]
#[settings(domain = "gpu.readback", group = none)]
pub struct GpuReadbackSettings {
    /// The rings of reading back a device holds alive at once: the places of its table,
    /// reserved at the opening; past it, a creation is refused (`gpu.table_full`).
    #[reflect(range(MAX_RINGS_LOWEST..=MAX_RINGS_HIGHEST), unit = "count(rings)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: six uses of a ring, one per use and per image in flight make 18 by default and 24 at most, and 64 leave 40 to the rings of a game",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table of the rings is reserved at the opening"))]
    pub max_rings: u32,
}

/// What a realization reads at the opening of a device for the parts that watch the card: the
/// values of their settings, taken once by the module.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct WatchOptions {
    /// `gpu.readback.*`.
    pub readback: GpuReadbackSettings,
    /// `gpu.watch.*`.
    pub watch: GpuWatchSettings,
    /// `gpu.device.*`.
    pub device: GpuDeviceSettings,
    /// `gpu.wait.*`.
    pub wait: GpuWaitSettings,
    /// `gpu.read.*`.
    pub read: GpuReadSettings,
}

impl WatchOptions {
    /// The deadline of a hang, `gpu.watch.hang_ms`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn hang_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuWatchSettings::HANG_MS,
            GpuWatchSettings::HANG_MS_RANGE,
            self.watch.hang_ms,
        )
    }

    /// How long the closing of the device waits for the work in flight,
    /// `gpu.device.close_wait_ms`, checked against its range: what a realization reads at the
    /// opening for its destruction.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn close_wait_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuDeviceSettings::CLOSE_WAIT_MS,
            GpuDeviceSettings::CLOSE_WAIT_MS_RANGE,
            self.device.close_wait_ms,
        )
    }

    /// The longest delay of a wait of a tool, `gpu.wait.max_ms`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn wait_max_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuWaitSettings::MAX_MS,
            GpuWaitSettings::MAX_MS_RANGE,
            self.wait.max_ms,
        )
    }

    /// The most bytes a read of a command brings back, `gpu.read.max_bytes`, checked against its
    /// range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn read_max_bytes(&self) -> Result<u64, GpuError> {
        within(
            GpuReadSettings::MAX_BYTES,
            GpuReadSettings::MAX_BYTES_RANGE,
            self.read.max_bytes,
        )
    }

    /// The places of each box of the waits of the tools, `gpu.wait.max_waiters`, checked
    /// against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn max_waiters(&self) -> Result<NonZeroU32, GpuError> {
        let waiters = within(
            GpuWaitSettings::MAX_WAITERS,
            GpuWaitSettings::MAX_WAITERS_RANGE,
            self.wait.max_waiters,
        )?;
        NonZeroU32::new(waiters).ok_or(GpuError::SettingOutOfRange {
            key: setting_key(GpuWaitSettings::MAX_WAITERS),
            value: 0,
            lowest: u64::from(MAX_WAITERS_LOWEST),
            highest: u64::from(MAX_WAITERS_HIGHEST),
        })
    }

    /// The class of the thread that watches the card, `gpu.watch.thread_class`.
    pub(crate) fn thread_class(&self) -> ThreadClass {
        self.watch.thread_class.class()
    }

    /// The places of the table of the rings of reading back, `gpu.readback.max_rings`, checked
    /// against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn max_rings(&self) -> Result<NonZeroU32, GpuError> {
        let rings = within(
            GpuReadbackSettings::MAX_RINGS,
            GpuReadbackSettings::MAX_RINGS_RANGE,
            self.readback.max_rings,
        )?;
        NonZeroU32::new(rings).ok_or(GpuError::SettingOutOfRange {
            key: setting_key(GpuReadbackSettings::MAX_RINGS),
            value: 0,
            lowest: u64::from(MAX_RINGS_LOWEST),
            highest: u64::from(MAX_RINGS_HIGHEST),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rings_of_reading_back_are_checked_against_their_range() {
        let options = WatchOptions::default();
        assert_eq!(options.max_rings().map(NonZeroU32::get), Ok(64));
        let outside = WatchOptions {
            readback: GpuReadbackSettings { max_rings: 0 },
            ..WatchOptions::default()
        };
        assert!(matches!(
            outside.max_rings(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
    }

    #[test]
    fn the_deadline_of_a_hang_is_checked_against_its_range() {
        let options = WatchOptions::default();
        assert_eq!(options.hang_ms(), Ok(2_000));
        let outside = WatchOptions {
            watch: GpuWatchSettings {
                hang_ms: HANG_MS_LOWEST - 1,
                ..GpuWatchSettings::default()
            },
            ..WatchOptions::default()
        };
        assert!(matches!(
            outside.hang_ms(),
            Err(GpuError::SettingOutOfRange { .. })
        ));
    }

    #[test]
    fn the_places_of_the_waits_follow_the_jobs_of_the_commands() {
        let options = WatchOptions::default();
        let jobs = t3dd_command::settings::defaults::JOB_MAX_RUNNING;
        assert_eq!(options.max_waiters().map(NonZeroU32::get), Ok(jobs + 1));
        assert_eq!(options.wait_max_ms(), Ok(10_000));
        let outside = WatchOptions {
            wait: GpuWaitSettings {
                max_waiters: 0,
                ..GpuWaitSettings::default()
            },
            ..WatchOptions::default()
        };
        assert!(matches!(
            outside.max_waiters(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
    }

    #[test]
    fn a_closing_wait_takes_a_millisecond_at_least() {
        let at = |close_wait_ms| WatchOptions {
            device: GpuDeviceSettings { close_wait_ms },
            ..WatchOptions::default()
        };
        assert_eq!(at(1).close_wait_ms(), Ok(1));
        assert!(matches!(
            at(0).close_wait_ms(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
    }
}
