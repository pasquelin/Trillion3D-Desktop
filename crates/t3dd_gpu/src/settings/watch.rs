//! The settings a realization reads at the opening of a device for the parts of the layer that
//! watch the card: the table of the rings of reading back, the deadline and the class of the
//! thread that watches the counters, and the wait of the closing of the device. Each default and
//! each bound is written once, here; the methods of `WatchOptions` are the places that apply
//! them.

use core::num::NonZeroU32;

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{FactView, SettingChoice, SettingSetValue, SettingValue, Settings};
use t3dd_tasks::DedicatedClass;
use t3dd_topology::ThreadClass;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::settings::memory::{GpuFlightSettings, within};
use crate::settings::tape::count_within;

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

    /// How the watcher waits under Metal: woken by the first queue that ends (`notify`), or, as
    /// a fallback, by slices of `gpu.watch.metal_slice_us` (`slices`); without effect off Metal.
    #[setting(default = MetalWatchMode::Notify, machine = none,
              origin = "to_measure: bench/gpu-soumission, the allocations of the system per notification; the first queue that ends wakes the watcher",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the watcher takes its way of waiting once, when the device opens"))]
    pub metal_mode: MetalWatchMode,

    /// Under Metal, in the fallback `slices`, the slice of the wait of the watcher: an armed
    /// queue that is not the oldest is seen at most one slice after its end. A slice is never
    /// longer than `gpu.device.close_wait_ms` (the lesser of the two holds), and it is waited in
    /// whole milliseconds rounded up: never a wait of 0 ms.
    #[reflect(range(METAL_SLICE_US_LOWEST..=METAL_SLICE_US_HIGHEST), unit = "us")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: in the fallback slices, an armed queue that is not the oldest is seen at most a millisecond after its end, the period of a screen at 1 000 Hz; to_measure: bench/gpu-soumission",
              sources = "project, platform, user, session", writer = author)]
    pub metal_slice_us: u32,
}

/// How the watcher of a device waits under Metal (`gpu.watch.metal_mode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.metal_watch_mode_choice")]
pub enum MetalWatchMode {
    /// The first queue that ends wakes the watcher.
    #[default]
    Notify,
    /// The watcher waits for the oldest queue by slices of `gpu.watch.metal_slice_us`, and reads
    /// the others at each wake.
    Slices,
}

/// Setting bound (gpu.watch.metal_slice_us): `reasoning:` a millisecond: the slice counts in
/// whole milliseconds, and under one it was 0 ms, the watcher spinning without sleeping.
pub(crate) const METAL_SLICE_US_LOWEST: u32 = 1_000;
/// Setting bound (gpu.watch.metal_slice_us): `reasoning:` a tenth of a second, past which a
/// queue that ends is seen too late for an image.
pub(crate) const METAL_SLICE_US_HIGHEST: u32 = 100_000;

/// Setting bound (gpu.device.close_wait_ms): `reasoning:` a millisecond: some APIs count the wait
/// of the card in whole milliseconds, where a wait of 0 ms returns at once and a watcher waiting
/// by slices would spin without sleeping.
pub(crate) const CLOSE_WAIT_MS_LOWEST: u32 = 1;
/// Setting bound (gpu.device.close_wait_ms): `reasoning:` ten minutes, past which no stop of a
/// module is held.
pub(crate) const CLOSE_WAIT_MS_HIGHEST: u32 = 600_000;

/// The settings `gpu.device.*`: how the closing of a device waits for the card,
/// `close_wait_ms`; under Metal, the step by which it sees a block of notification ended,
/// `metal_close_step_us`; how long it waits for a task of an image before it says it,
/// `image_exit_warn_ms`; and the places of the devices kept until the end of the process,
/// `kept_max`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.device_settings", version = 1, default)]
#[settings(domain = "gpu.device", group = none)]
pub struct GpuDeviceSettings {
    /// How long the closing of a device, off the image, waits once for each queue to reach the
    /// last value submitted on it; past it, the card is held hung and the native objects are kept
    /// until the end of the process, never given back under it. Counted from the instant the stop
    /// cut the wait of the watcher, from the start of the closing otherwise.
    #[reflect(range(CLOSE_WAIT_MS_LOWEST..=CLOSE_WAIT_MS_HIGHEST), unit = "ms")]
    #[setting(default = derived(close_wait_rule, reads = [GpuWatchSettings::HANG_MS_NAME]),
              origin = "reasoning: the closing waits once for the work in flight as long as a sound card may take, the deadline of a hang; counted from the instant the stop cut the wait of the watcher, from the start of the closing otherwise",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "given to the realization with the options of the opening: a change holds for the device opened next"))]
    pub close_wait_ms: u32,

    /// Under Metal, at the destruction of the device (off the image), the step by which a block
    /// of notification still in flight is seen ended: at most one step after its end, the
    /// cadence the fallback `slices` of the watcher accepts already to see an end of the card.
    #[reflect(range(METAL_CLOSE_STEP_US_LOWEST..=METAL_CLOSE_STEP_US_HIGHEST), unit = "us")]
    #[setting(default = derived(metal_close_step_rule, reads = [GpuWatchSettings::METAL_SLICE_US_NAME]),
              origin = "reasoning: a block of notification in flight is seen ended at most one step after its end, the cadence the fallback slices of the watcher accepts already; a step adds at most its length to a closing that gpu.device.close_wait_ms bounds, and wakes the thread at most once per step instead of spinning it",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "given to the realization with the options of the opening: a change holds for the device opened next"))]
    pub metal_close_step_us: u32,

    /// How long the watcher of a closing device waits for a task of an image still inside the
    /// gate of the image before it says it, once, in the journal and counts it
    /// (`late_image_exits` of `gpu.status`); it then goes on waiting, never past
    /// `gpu.device.close_wait_ms`. Not a cut: the wait is on the watcher, off the image. A change
    /// holds from the next closing.
    #[reflect(range(IMAGE_EXIT_WARN_MS_LOWEST..=IMAGE_EXIT_WARN_MS_HIGHEST), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "reasoning: a task of an image lasts from a few microseconds to a few milliseconds and never waits; 50 ms cover several time slices of the system for a worker it put aside; past it, the delay is said and counted",
              sources = "project, platform, user, session", writer = author)]
    pub image_exit_warn_ms: u32,

    /// The places of the box that keeps, until the end of the process, a device whose watcher
    /// stopped waiting for a task of an image that never left the gate (a frozen worker); past
    /// them, the device kept last holds the oldest of the box and takes its place, so that every
    /// device kept stays held, counted the same (`devices_kept`). Read once, at the first abandon
    /// of the process, when the box is made: a change after it takes effect in the next
    /// process.
    #[reflect(range(KEPT_MAX_LOWEST..=KEPT_MAX_HIGHEST), unit = "count(devices)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: an abandon is a fault, a frozen worker, a few at most in the life of a process; past them the device kept last holds the oldest one, counted the same",
              sources = "project, platform, user, session", writer = author)]
    pub kept_max: u32,
}

/// Setting bound (gpu.device.image_exit_warn_ms): `reasoning:` a millisecond, the shortest
/// sleep of the watcher that waits.
pub(crate) const IMAGE_EXIT_WARN_MS_LOWEST: u32 = 1;
/// Setting bound (gpu.device.image_exit_warn_ms): `reasoning:` a minute, past which a late task
/// is said too late to help.
pub(crate) const IMAGE_EXIT_WARN_MS_HIGHEST: u32 = 60_000;
/// Setting bound (gpu.device.kept_max): `reasoning:` one place, the first abandon.
pub(crate) const KEPT_MAX_LOWEST: u32 = 1;
/// Setting bound (gpu.device.kept_max): `reasoning:` sixty-four devices, more faults than a
/// process lives through.
pub(crate) const KEPT_MAX_HIGHEST: u32 = 64;

/// Setting bound (gpu.device.metal_close_step_us): `reasoning:` fifty microseconds, under which
/// the thread that closes the device would wake more often than any end of the card is seen.
pub(crate) const METAL_CLOSE_STEP_US_LOWEST: u32 = 50;
/// Setting bound (gpu.device.metal_close_step_us): `reasoning:` a tenth of a second, the
/// highest slice of the watcher.
pub(crate) const METAL_CLOSE_STEP_US_HIGHEST: u32 = 100_000;

/// `gpu.device.metal_close_step_us`: the value of `gpu.watch.metal_slice_us`, its default while
/// the view does not read it.
fn metal_close_step_rule(view: &FactView<'_>) -> SettingValue {
    let slice_us = view.setting_u32_or(
        GpuWatchSettings::METAL_SLICE_US_NAME,
        GpuWatchSettings::METAL_SLICE_US_DEFAULT,
    );
    SettingValue::Unsigned(u64::from(slice_us))
}

/// Setting bound (gpu.epoch.snapshots): `reasoning:` the rule at one image in flight,
/// 2 × (1 + 1), the fewest it gives.
pub(crate) const SNAPSHOTS_LOWEST: u32 = 4;
/// Setting bound (gpu.epoch.snapshots): `reasoning:` far past the rule at the most images in
/// flight, a ring of a few tens of kilobytes reserved at the opening.
pub(crate) const SNAPSHOTS_HIGHEST: u32 = 1_024;

/// Setting bound (gpu.epoch.stall_ms): `reasoning:` ten milliseconds, under an image.
pub(crate) const STALL_MS_LOWEST: u32 = 10;
/// Setting bound (gpu.epoch.stall_ms): `reasoning:` ten minutes.
pub(crate) const STALL_MS_HIGHEST: u32 = 600_000;
/// Setting bound (gpu.epoch.background_stall_ms): `reasoning:` a second, the default of a batch
/// of an image.
pub(crate) const BACKGROUND_STALL_MS_LOWEST: u32 = 1_000;
/// Setting bound (gpu.epoch.background_stall_ms): `reasoning:` an hour.
pub(crate) const BACKGROUND_STALL_MS_HIGHEST: u32 = 3_600_000;

/// The settings `gpu.epoch.*`.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.epoch_settings", version = 1, default)]
#[settings(domain = "gpu.epoch", group = none)]
pub struct GpuEpochSettings {
    /// The entries of the ring of the snapshots of the epochs of a boundary, reserved at the
    /// opening: an epoch closes per service point and the card is at most
    /// `gpu.images_in_flight_capacity` images late; full, the epoch no longer moves on (safe,
    /// counted).
    #[reflect(range(SNAPSHOTS_LOWEST..=SNAPSHOTS_HIGHEST), unit = "count(snapshots)")]
    #[setting(default = derived(snapshots_rule, reads = [GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME]),
              origin = "reasoning: an epoch closes per service point and the card is at most gpu.images_in_flight_capacity images late; the double leaves an image that spans a service point without blocking; full, the epoch no longer moves on (safe, counted)",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the ring of the snapshots is reserved at the opening"))]
    pub snapshots: u32,

    /// How long an epoch held by a batch of an image is let be before it is said by
    /// `gpu.epoch_stalled`: a token kept out of its batch, not a hung card.
    #[reflect(range(STALL_MS_LOWEST..=STALL_MS_HIGHEST), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: counts the batches of an image only, which close within their image; an epoch held a whole second by a batch of an image says a token kept out of its batch. This delay says a leak of a token, not a hung card: it is apart from gpu.watch.hang_ms",
              sources = "project, platform, user, session", writer = author)]
    pub stall_ms: u32,

    /// How long an epoch held by background batches only is let be before it is said by
    /// `gpu.epoch_stalled`, with the sort of the batch.
    #[reflect(range(BACKGROUND_STALL_MS_LOWEST..=BACKGROUND_STALL_MS_HIGHEST), unit = "ms")]
    #[setting(default = 60_000, machine = none,
              origin = "reasoning: a background batch (a loading, a background work) may stay open long without a fault; past a minute it is said as forgotten (gpu.epoch_stalled, with the sort of the batch). A signal, not an alarm of safety",
              sources = "project, platform, user, session", writer = author)]
    pub background_stall_ms: u32,
}

/// Fixed (structure): the rule of `gpu.epoch.snapshots` takes the double of the images in flight
/// plus one, which leaves an image that spans a service point without blocking.
const SNAPSHOTS_PER_EPOCH_SPAN: u64 = 2;

/// `gpu.epoch.snapshots` for `images` in flight: 2 × (`images` + 1), within its bounds.
fn snapshots_of(images: u32) -> u32 {
    let snapshots = u64::from(images)
        .saturating_add(1)
        .saturating_mul(SNAPSHOTS_PER_EPOCH_SPAN);
    count_within(snapshots, SNAPSHOTS_LOWEST..=SNAPSHOTS_HIGHEST)
}

/// `gpu.epoch.snapshots` on the settings the view reads; the images in flight absent, their
/// declared default.
fn snapshots_rule(view: &FactView<'_>) -> SettingValue {
    let images = view.setting_u32_or(
        GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_NAME,
        GpuFlightSettings::IMAGES_IN_FLIGHT_CAPACITY_DEFAULT,
    );
    SettingValue::Unsigned(u64::from(snapshots_of(images)))
}

/// `gpu.device.close_wait_ms`: the value of `gpu.watch.hang_ms`, its default while the view
/// does not read it.
fn close_wait_rule(view: &FactView<'_>) -> SettingValue {
    let hang_ms = view.setting_u32_or(
        GpuWatchSettings::HANG_MS_NAME,
        GpuWatchSettings::HANG_MS_DEFAULT,
    );
    SettingValue::Unsigned(u64::from(hang_ms))
}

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
    #[setting(default = derived(max_waiters_rule, reads = [t3dd_command::settings::names::JOB_MAX_RUNNING]),
              origin = "reasoning: each background job of the commands may wait, plus the thread of a tool",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the boxes of the waits are reserved when the device opens"))]
    pub max_waiters: u32,
}

/// `gpu.wait.max_waiters`: `job.max_running` + 1, its default while the view does not read it.
fn max_waiters_rule(view: &FactView<'_>) -> SettingValue {
    let jobs = view
        .setting_unsigned(t3dd_command::settings::names::JOB_MAX_RUNNING)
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

/// Carries a change of `gpu.watch.hang_ms`, of `gpu.watch.metal_slice_us`, of
/// `gpu.wait.max_ms`, of `gpu.read.max_bytes`, of `gpu.epoch.*`, of
/// `gpu.device.image_exit_warn_ms` or of `gpu.device.kept_max` to the open `device`: at the
/// service point of the module, once per change, never per image; the next wait, read or closing
/// reads it. The slice goes to the realization, which alone waits by slices.
pub(crate) fn carry_watch_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(watch) = value_as::<GpuWatchSettings>(values) {
        device.watch.set_hang_ms(watch.hang_ms);
        device.backend_ref().set_watch_slice(watch.metal_slice_us);
    }
    if let Some(wait) = value_as::<GpuWaitSettings>(values) {
        device.watch.set_wait_max_ms(wait.max_ms);
    }
    if let Some(read) = value_as::<GpuReadSettings>(values) {
        device.watch.set_read_max_bytes(read.max_bytes);
    }
    if let Some(epoch) = value_as::<GpuEpochSettings>(values) {
        device.set_epoch_delays(epoch.stall_ms, epoch.background_stall_ms);
    }
    if let Some(closing) = value_as::<GpuDeviceSettings>(values) {
        device
            .gate
            .set_limits(closing.image_exit_warn_ms, closing.kept_max);
    }
}

/// Setting bound (gpu.readback.max_rings): `reasoning:` one ring at least, the one of the
/// opening.
pub(crate) const MAX_RINGS_LOWEST: u32 = 1;
/// Setting bound (gpu.readback.max_rings): `reasoning:` sixteen bytes a place, a table of a
/// mebibyte at most, reserved at the opening.
pub(crate) const MAX_RINGS_HIGHEST: u32 = 65_536;

/// Setting bound (gpu.readback.slots): `reasoning:` four cases, the least a ring read over the
/// images in flight holds.
pub(crate) const SLOTS_LOWEST: u32 = 4;
/// Setting bound (gpu.readback.slots): `reasoning:` four thousand cases, past which a ring is a
/// recording, not a reading of an image.
pub(crate) const SLOTS_HIGHEST: u32 = 4_096;

/// The settings `gpu.readback.*`: the table of the rings, and the cases of a ring whose owner
/// takes the default count (`010-carte-graphique/amendements/020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil.md` line 11).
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

    /// The cases of a ring of reading back whose owner takes the default count: the rings of
    /// the timestamps of the card, one case per timestamp, per image in flight. An owner may
    /// ask a larger ring at its creation, within the same bounds.
    #[reflect(range(SLOTS_LOWEST..=SLOTS_HIGHEST), unit = "count(cases)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: several reads per image over gpu.images_in_flight_capacity images; the default of a ring, which an owner may ask larger at its creation, within the same bounds",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "a ring takes its cases at its creation; the rings of the timestamps are made at the opening of the device"))]
    pub slots: u32,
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
    /// `gpu.epoch.*`.
    pub epoch: GpuEpochSettings,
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

    /// How long the watcher of a closing device waits for a task of an image before it says it,
    /// `gpu.device.image_exit_warn_ms`, checked against its range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn image_exit_warn_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuDeviceSettings::IMAGE_EXIT_WARN_MS,
            GpuDeviceSettings::IMAGE_EXIT_WARN_MS_RANGE,
            self.device.image_exit_warn_ms,
        )
    }

    /// The places of the box of the devices kept, `gpu.device.kept_max`, checked against its
    /// range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn kept_max(&self) -> Result<u32, GpuError> {
        within(
            GpuDeviceSettings::KEPT_MAX,
            GpuDeviceSettings::KEPT_MAX_RANGE,
            self.device.kept_max,
        )
    }

    /// How the watcher waits under Metal, `gpu.watch.metal_mode`: what a realization under Metal
    /// reads at the opening.
    pub fn metal_mode(&self) -> MetalWatchMode {
        self.watch.metal_mode
    }

    /// The slice of the wait of the watcher under Metal in its fallback, in microseconds,
    /// `gpu.watch.metal_slice_us`, checked against its range: what a realization under Metal
    /// reads at the opening, then takes by `DeviceBackend::set_watch_slice` at each change.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn metal_slice_us(&self) -> Result<u32, GpuError> {
        within(
            GpuWatchSettings::METAL_SLICE_US,
            GpuWatchSettings::METAL_SLICE_US_RANGE,
            self.watch.metal_slice_us,
        )
    }

    /// The step of the closing of a device under Metal, in microseconds,
    /// `gpu.device.metal_close_step_us`, checked against its range: what a realization under
    /// Metal gives its boundary at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn metal_close_step_us(&self) -> Result<u32, GpuError> {
        within(
            GpuDeviceSettings::METAL_CLOSE_STEP_US,
            GpuDeviceSettings::METAL_CLOSE_STEP_US_RANGE,
            self.device.metal_close_step_us,
        )
    }

    /// The entries of the ring of the snapshots of the epochs, `gpu.epoch.snapshots`, checked
    /// against its range: what a realization gives its boundary at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn snapshots(&self) -> Result<u32, GpuError> {
        within(
            GpuEpochSettings::SNAPSHOTS,
            GpuEpochSettings::SNAPSHOTS_RANGE,
            self.epoch.snapshots,
        )
    }

    /// How long an epoch held by a batch of an image is let be, `gpu.epoch.stall_ms`, checked
    /// against its range: what the layer reads at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn stall_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuEpochSettings::STALL_MS,
            GpuEpochSettings::STALL_MS_RANGE,
            self.epoch.stall_ms,
        )
    }

    /// How long an epoch held by background batches only is let be,
    /// `gpu.epoch.background_stall_ms`, checked against its range: what the layer reads at the
    /// opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration: only a
    /// code that fills these options by hand, without the registry, can give one.
    pub fn background_stall_ms(&self) -> Result<u32, GpuError> {
        within(
            GpuEpochSettings::BACKGROUND_STALL_MS,
            GpuEpochSettings::BACKGROUND_STALL_MS_RANGE,
            self.epoch.background_stall_ms,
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
            key: GpuWaitSettings::MAX_WAITERS.name(),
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
            key: GpuReadbackSettings::MAX_RINGS.name(),
            value: 0,
            lowest: u64::from(MAX_RINGS_LOWEST),
            highest: u64::from(MAX_RINGS_HIGHEST),
        })
    }

    /// The cases of a ring of the default count, `gpu.readback.slots`, checked against its
    /// range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value set outside the range of its declaration.
    pub fn readback_slots(&self) -> Result<NonZeroU32, GpuError> {
        let slots = within(
            GpuReadbackSettings::SLOTS,
            GpuReadbackSettings::SLOTS_RANGE,
            self.readback.slots,
        )?;
        // The lowest bound is four: never zero once inside.
        Ok(NonZeroU32::new(slots).unwrap_or(NonZeroU32::MIN))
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
            readback: GpuReadbackSettings {
                max_rings: 0,
                ..GpuReadbackSettings::default()
            },
            ..WatchOptions::default()
        };
        assert!(matches!(
            outside.max_rings(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
        // The cases of a ring of the default count, within their own range.
        assert_eq!(options.readback_slots().map(NonZeroU32::get), Ok(64));
        let few = WatchOptions {
            readback: GpuReadbackSettings {
                slots: SLOTS_LOWEST - 1,
                ..GpuReadbackSettings::default()
            },
            ..WatchOptions::default()
        };
        assert!(matches!(
            few.readback_slots(),
            Err(GpuError::SettingOutOfRange { value: 3, .. })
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
    fn the_settings_of_the_watch_under_metal_are_checked_against_their_ranges() {
        let options = WatchOptions::default();
        assert_eq!(options.metal_mode(), MetalWatchMode::Notify);
        assert_eq!(options.metal_slice_us(), Ok(1_000));
        // The rule of the step of a closing: the slice of the watcher.
        assert_eq!(options.metal_close_step_us(), Ok(1_000));
        // The rule of the snapshots: 2 × (3 images in flight + 1).
        assert_eq!(options.snapshots(), Ok(8));
        assert_eq!(snapshots_of(1), SNAPSHOTS_LOWEST);
        let outside = WatchOptions {
            watch: GpuWatchSettings {
                metal_slice_us: METAL_SLICE_US_LOWEST - 1,
                ..GpuWatchSettings::default()
            },
            device: GpuDeviceSettings {
                metal_close_step_us: METAL_CLOSE_STEP_US_HIGHEST + 1,
                ..GpuDeviceSettings::default()
            },
            epoch: GpuEpochSettings {
                snapshots: SNAPSHOTS_LOWEST - 1,
                ..GpuEpochSettings::default()
            },
            ..WatchOptions::default()
        };
        assert!(matches!(
            outside.metal_slice_us(),
            Err(GpuError::SettingOutOfRange { .. })
        ));
        assert!(matches!(
            outside.metal_close_step_us(),
            Err(GpuError::SettingOutOfRange { .. })
        ));
        assert!(matches!(
            outside.snapshots(),
            Err(GpuError::SettingOutOfRange { .. })
        ));
    }

    #[test]
    fn a_closing_wait_takes_a_millisecond_at_least() {
        let at = |close_wait_ms| WatchOptions {
            device: GpuDeviceSettings {
                close_wait_ms,
                ..GpuDeviceSettings::default()
            },
            ..WatchOptions::default()
        };
        assert_eq!(at(1).close_wait_ms(), Ok(1));
        assert!(matches!(
            at(0).close_wait_ms(),
            Err(GpuError::SettingOutOfRange { value: 0, .. })
        ));
    }

    #[test]
    fn the_epoch_delays_are_read_within_their_bounds() {
        let options = WatchOptions::default();
        assert_eq!(options.stall_ms(), Ok(1_000));
        assert_eq!(options.background_stall_ms(), Ok(60_000));
        let at = |stall_ms: u32, background_stall_ms: u32| WatchOptions {
            epoch: GpuEpochSettings {
                stall_ms,
                background_stall_ms,
                ..GpuEpochSettings::default()
            },
            ..WatchOptions::default()
        };
        for stall_ms in [STALL_MS_LOWEST - 1, STALL_MS_HIGHEST + 1] {
            assert!(matches!(
                at(stall_ms, BACKGROUND_STALL_MS_LOWEST).stall_ms(),
                Err(GpuError::SettingOutOfRange { .. })
            ));
        }
        for background in [
            BACKGROUND_STALL_MS_LOWEST - 1,
            BACKGROUND_STALL_MS_HIGHEST + 1,
        ] {
            assert!(matches!(
                at(STALL_MS_LOWEST, background).background_stall_ms(),
                Err(GpuError::SettingOutOfRange { .. })
            ));
        }
        let lowest = at(STALL_MS_LOWEST, BACKGROUND_STALL_MS_LOWEST);
        assert_eq!(lowest.stall_ms(), Ok(10));
        assert_eq!(lowest.background_stall_ms(), Ok(1_000));
    }
}
