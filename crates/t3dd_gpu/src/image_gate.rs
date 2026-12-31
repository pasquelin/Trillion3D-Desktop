//! The gate of the image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the one way a task of an image
//! holds the device, and the four nodes of the card a graph of an image places.
//!
//! **The gate.** One atomic word per device: its bit 31 says the gate closed, its other bits
//! count the tasks inside. A task enters by `fetch_add(Acquire)`, and only then raises its weak
//! reference to the device; it leaves by letting its strong reference go, then by
//! `fetch_sub(Release)`. The watcher of the device, on every end of the device, closes the gate
//! (`fetch_or(AcqRel)`) and waits until the word says "closed, nobody inside", read in
//! `Acquire`, before it writes its end and lets the device go. Every operation on the word is a
//! read-modify-write of one atomic, so they lie in one total order: an entry placed before the
//! closing is counted in the word the watcher reads after it, and waited for; an entry placed
//! after it sees the bit and leaves before it raises anything. The device therefore never ends
//! on a worker of the image. A task that never leaves (a worker frozen by a fault) is waited for
//! `gpu.device.close_wait_ms` at most: the watcher then keeps the device until the end of the
//! process (`KeptDevices`), so that it never ends on that worker either.
//!
//! **The nodes of the card.** The list of the tapes of an image goes from node to node through
//! the case of the tapes of its output (`ImageTapesSlot`, a queue of one place), and each kept
//! tape comes back to the place of the rank of the node that added it: a node that records
//! takes the list, adds its tapes, puts it back; then `LendTapesTask` lends it to the device,
//! `NativeEncodeTask` encodes, `SubmitTask` submits, and `TakeBackTapesTask` takes it back,
//! empties it and puts it back. Nothing here waits, locks or allocates once built: every place
//! is reserved at the construction, off the image.

use core::num::NonZeroUsize;
use core::ops::Deref;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, OnceLock, Weak};
use std::thread::{self, Thread};
use std::time::Instant;

use atomic_refcell::AtomicRefCell;
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::BoundedQueue;
use t3dd_journal::journal;
use t3dd_tasks::{
    ExclusiveOutcome, ExclusiveTask, NodeCatch, RunInput, Scheduler, TaskContext, TaskFault,
};

use crate::backend::DeviceOptions;
use crate::backend::submit::{EncodeReport, SkipReason};
use crate::commands::status::ImageGateStatus;
use crate::device::GpuDevice;
use crate::encode::{ImageTape, ImageTapes};
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::retire::widen;
use crate::tape::kept::KeptTape;

/// Fixed (structure): the bit of the word of the gate that says it closed; the bits under it
/// count the tasks inside, far more than a process runs threads.
const CLOSED: u32 = 1 << 31;

/// A device, by its number in its module
/// (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/005-api-publique.md`
/// §4): what the commands and the modules above the layer name a device by, the same number as the
/// group of its images (`ImageAccess::group`). Two devices of two identical cards have two numbers.
/// A device opened outside a module has a number of its own, drawn at its opening, which no device
/// of a module shares. Said by a command as the number itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct DeviceId(pub u32);

/// The gate of the image of one device: made at its opening, held by the device, by its watcher
/// and by every `ImageAccess`.
pub(crate) struct ImageGate {
    /// Bit 31: closed; the others: the tasks inside.
    word: AtomicU32,
    /// The device, weakly: set by the first `image_access`, the device then in its `Arc`.
    device: OnceLock<Weak<GpuDevice>>,
    /// The thread of the watcher, which the last task to leave a closed gate wakes: set as the
    /// watcher starts.
    watcher: OnceLock<Thread>,
    /// The number of the device in its module (the index of its watcher): the group of its
    /// images, and its `DeviceId`.
    device_number: AtomicU32,
    /// `gpu.device.image_exit_warn_ms`: the wait past which a task late to leave is said.
    exit_warn_ms: AtomicU32,
    /// `gpu.device.kept_max`: the places of the box of the devices kept, read at the first
    /// abandon of the process.
    kept_max: AtomicU32,
    /// `gpu.device.close_wait_ms` at the opening: the wait past which a task that does not leave
    /// makes the watcher keep the device.
    close_wait_ms: u32,
    /// The watcher stopped waiting for a task that did not leave: whoever lets the device go
    /// keeps it instead.
    abandoned: AtomicBool,
    /// The closings whose wait passed `exit_warn_ms`, since the opening.
    late_image_exits: AtomicU64,
    /// The closings the watcher stopped waiting for, the device kept.
    image_exits_abandoned: AtomicU64,
    /// The lists of tapes found left by a fault of a node and emptied back to their case.
    image_tapes_recovered: AtomicU64,
    /// The lends refused for a list lent already (`gpu.usage_mismatch`): a fault of
    /// construction.
    lends_refused: AtomicU64,
    /// The device kept until the end of the process that this one, kept as well, holds: the
    /// oldest of the box of the devices kept, taken out when the box was full. Set once.
    holds_kept: OnceLock<Arc<GpuDevice>>,
}

impl ImageGate {
    /// The gate of a device opened with `options`: open, nobody inside.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `gpu.device.*` outside its declaration.
    pub(crate) fn new(options: &DeviceOptions) -> Result<Self, GpuError> {
        let watch = &options.watch;
        Ok(Self {
            word: AtomicU32::new(0),
            device: OnceLock::new(),
            watcher: OnceLock::new(),
            // A number of its own, outside every module, until a module notes its number in it
            // (`note_group`) before its watcher starts.
            device_number: AtomicU32::new(outside_number()),
            exit_warn_ms: AtomicU32::new(watch.image_exit_warn_ms()?),
            kept_max: AtomicU32::new(watch.kept_max()?),
            close_wait_ms: watch.close_wait_ms()?,
            abandoned: AtomicBool::new(false),
            late_image_exits: AtomicU64::new(0),
            image_exits_abandoned: AtomicU64::new(0),
            image_tapes_recovered: AtomicU64::new(0),
            lends_refused: AtomicU64::new(0),
            holds_kept: OnceLock::new(),
        })
    }

    /// Notes the number of the device in its module, the group of its images: before its
    /// watcher starts, so before any access is given.
    pub(crate) fn note_group(&self, index: u32) {
        // Relaxed: read by `device`, off the image, after the access is given, which `running()`
        // (`SeqCst`) orders after the start of the watcher.
        self.device_number.store(index, Ordering::Relaxed);
    }

    /// The device, by its number in its module: the group of its images
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/005-api-publique.md`
    /// §4).
    pub(crate) fn device(&self) -> DeviceId {
        // Relaxed: noted before the watcher starts, which every reader comes after.
        DeviceId(self.device_number.load(Ordering::Relaxed))
    }

    /// Notes the watcher as it starts: the thread the last task to leave wakes.
    pub(crate) fn note_watcher(&self) {
        // Never taken: one watcher per device.
        let _ = self.watcher.set(thread::current());
    }

    /// Takes a change of `gpu.device.image_exit_warn_ms` (at the next closing) or of
    /// `gpu.device.kept_max` (at the first abandon).
    pub(crate) fn set_limits(&self, exit_warn_ms: u32, kept_max: u32) {
        // Relaxed: values of settings, read alone by the watcher as it closes.
        self.exit_warn_ms.store(exit_warn_ms, Ordering::Relaxed);
        self.kept_max.store(kept_max, Ordering::Relaxed);
    }

    /// Closes the gate and waits until no task is inside, on the thread of the watcher, before
    /// it writes its end: by sleeps of `gpu.device.image_exit_warn_ms` at most, woken by the last
    /// task to leave. Past that delay the wait is said once and counted; past
    /// `gpu.device.close_wait_ms` from the closing, the watcher stops waiting, and whoever lets
    /// the device go keeps it (`let_go`).
    pub(crate) fn close_and_empty(&self) {
        self.word.fetch_or(CLOSED, Ordering::AcqRel);
        let closed_at = Instant::now();
        let abandon = Duration::from_millis(u64::from(self.close_wait_ms));
        let mut said = false;
        loop {
            // Acquire: synchronizes with the `Release` of each exit, so that every strong
            // reference a task let go dropped before what the watcher does next.
            if self.word.load(Ordering::Acquire) == CLOSED {
                return;
            }
            let waited = closed_at.elapsed();
            if waited >= abandon {
                self.abandoned.store(true, Ordering::SeqCst);
                let count = self.image_exits_abandoned.fetch_add(1, Ordering::Relaxed) + 1;
                journal!(
                    error,
                    GPU_CHANNEL,
                    t3dd_base::joined_text!(
                        "a task of an image did not leave the gate within ",
                        crate::GpuDeviceSettings::CLOSE_WAIT_MS_NAME,
                        " ({} ms): the device is kept until the end of the process ({} closings abandoned)"
                    ),
                    self.close_wait_ms,
                    count
                );
                return;
            }
            // Relaxed: a value of a setting.
            let warn_ms = self.exit_warn_ms.load(Ordering::Relaxed);
            let warn_after = Duration::from_millis(u64::from(warn_ms));
            if !said && waited >= warn_after {
                said = true;
                let count = self.late_image_exits.fetch_add(1, Ordering::Relaxed) + 1;
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "a task of an image is still in the gate {} ms after the closing of its device ({} late closings)",
                    warn_ms,
                    count
                );
            }
            let next = if said {
                warn_after
            } else {
                warn_after.saturating_sub(waited)
            };
            thread::park_timeout(next.min(abandon.saturating_sub(waited)));
        }
    }

    /// Lets `device` go off the image: kept until the end of the process when its watcher
    /// stopped waiting for a task inside the gate, which would otherwise end it on its worker.
    pub(crate) fn let_go(&self, device: Arc<GpuDevice>) {
        if self.abandoned.load(Ordering::SeqCst) {
            keep_device(device, self.kept_max.load(Ordering::Relaxed));
        } else {
            drop(device);
        }
    }

    /// What `image_gate` of `gpu.status` says now.
    pub(crate) fn reading(&self) -> ImageGateStatus {
        // Relaxed: counts shown, never a proof.
        let word = self.word.load(Ordering::Relaxed);
        ImageGateStatus {
            closed: word & CLOSED != 0,
            inside: word & !CLOSED,
            late_image_exits: self.late_image_exits.load(Ordering::Relaxed),
            image_exits_abandoned: self.image_exits_abandoned.load(Ordering::Relaxed),
            image_tapes_recovered: self.image_tapes_recovered.load(Ordering::Relaxed),
            lends_refused: self.lends_refused.load(Ordering::Relaxed),
        }
    }
}

/// The devices whose watcher stopped waiting for a task of an image, kept until the end of the
/// process: `gpu.device.kept_max` places, made at the first abandon, each the head of a chain of
/// devices kept (`holds_kept`).
static KEPT_DEVICES: OnceLock<BoundedQueue<Arc<GpuDevice>>> = OnceLock::new();

/// The devices kept until the end of the process, since its start: `devices_kept` of
/// `gpu.status`.
static DEVICES_KEPT: AtomicU64 = AtomicU64::new(0);

/// Keeps `device` until the end of the process, never dropped: in the box of `places` places,
/// made at the first call. The box full, the oldest device kept is taken out and held by
/// `device` (at the end of its chain, `holds_kept`), which then takes its place: every device
/// kept stays held by the static, through the chains, and nothing is allocated at the fault.
pub(crate) fn keep_device(device: Arc<GpuDevice>, places: u32) {
    let kept = KEPT_DEVICES.get_or_init(|| {
        BoundedQueue::new(NonZeroUsize::new(widen(places)).unwrap_or(NonZeroUsize::MIN))
    });
    let mut device = device;
    loop {
        match kept.push(device) {
            Ok(()) => break,
            Err(back) => {
                if let Some(oldest) = kept.pop() {
                    hold_at_the_end(&back, oldest);
                }
                device = back;
            }
        }
    }
    DEVICES_KEPT.fetch_add(1, Ordering::Relaxed);
}

/// Makes `holder`, or the last device of its chain, hold `held`: never dropped.
fn hold_at_the_end(holder: &Arc<GpuDevice>, held: Arc<GpuDevice>) {
    let mut held = held;
    loop {
        let mut end = holder;
        while let Some(next) = end.gate.holds_kept.get() {
            end = next;
        }
        // Taken meanwhile by another keeping: walk again to the new end.
        match end.gate.holds_kept.set(held) {
            Ok(()) => return,
            Err(back) => held = back,
        }
    }
}

/// For the tests: the places of the box of the devices kept, 0 before the first abandon.
#[cfg(test)]
pub(crate) fn kept_places() -> usize {
    KEPT_DEVICES.get().map_or(0, BoundedQueue::capacity)
}

/// The devices kept until the end of the process.
pub(crate) fn devices_kept() -> u64 {
    // Relaxed: a count shown.
    DEVICES_KEPT.load(Ordering::Relaxed)
}

/// The access of the graph of an image to its device: its gate, through which alone a task of
/// the image holds the device. It does not keep the device alive.
#[derive(Clone)]
pub struct ImageAccess {
    gate: Arc<ImageGate>,
}

impl core::fmt::Debug for ImageAccess {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageAccess").finish_non_exhaustive()
    }
}

impl ImageAccess {
    /// Enters the gate for one task of the image: the device held until the use drops.
    /// `None` when the gate is closed (the device ends) or the device is gone. Four atomic
    /// operations with the leaving, no wait, no allocation.
    #[inline]
    pub fn enter(&self) -> Option<ImageUse<'_>> {
        let gate = &*self.gate;
        let before = gate.word.fetch_add(1, Ordering::Acquire);
        // Made before anything is raised: it leaves the gate on every return below.
        let exit = GateExit(gate);
        if before & CLOSED != 0 {
            return None;
        }
        let device = gate.device.get()?.upgrade()?;
        Some(ImageUse {
            device,
            _exit: exit,
        })
    }

    /// The group of the images of the device: its number in its module (`GpuDevice::id`). Two
    /// outputs of one group never have two images out.
    pub fn group(&self) -> u32 {
        self.gate.device().0
    }

    /// Whether `other` is an access through this same gate: of the same opening of a device. A
    /// device opened again under the number of one that ended has another gate.
    pub fn same_gate(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.gate, &other.gate)
    }

    /// Whether `other` names the device of this gate.
    pub fn same_device(&self, other: &Weak<GpuDevice>) -> bool {
        self.gate
            .device
            .get()
            .is_some_and(|device| Weak::ptr_eq(device, other))
    }

    /// The gate, for the nodes and the tests of the crate.
    pub(crate) fn gate(&self) -> &ImageGate {
        &self.gate
    }
}

/// The device held by one task of the image, in its gate: it leaves the gate as it drops, panic
/// included, its strong reference let go first.
pub struct ImageUse<'a> {
    /// Declared first: dropped before the exit.
    device: Arc<GpuDevice>,
    _exit: GateExit<'a>,
}

impl Deref for ImageUse<'_> {
    type Target = GpuDevice;

    #[inline]
    fn deref(&self) -> &GpuDevice {
        &self.device
    }
}

impl core::fmt::Debug for ImageUse<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageUse").finish_non_exhaustive()
    }
}

/// The leaving of the gate: its drop counts the task out, after the strong reference fell, and
/// wakes the watcher when it was the last of a closed gate.
struct GateExit<'a>(&'a ImageGate);

impl Drop for GateExit<'_> {
    #[inline]
    fn drop(&mut self) {
        // Release: the reference let go before is seen by the watcher's `Acquire`.
        if self.0.word.fetch_sub(1, Ordering::Release) == CLOSED | 1
            && let Some(watcher) = self.0.watcher.get()
        {
            watcher.unpark();
        }
    }
}

impl GpuDevice {
    /// The device, by its number in its module
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/005-api-publique.md`
    /// §4): the group of its images. Noted before its watcher starts; one relaxed load.
    pub fn id(&self) -> DeviceId {
        self.gate.device()
    }

    /// The gate of the image of this device, given to whoever builds the graph of an image, off
    /// the image: the nodes of the card are made through it. A use of it never keeps the device
    /// alive past a task.
    ///
    /// # Errors
    ///
    /// `gpu.device_unwatched` when the watcher of the device does not run: not started
    /// (`start_watch_on` for a device opened outside the module), or ended as the device closes.
    pub fn image_access(self: &Arc<Self>) -> Result<ImageAccess, GpuError> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        if self.watch.withheld() {
            return Err(GpuError::DeviceUnwatched {
                why: "a test withholds its watcher",
            });
        }
        if !self.watch.running() {
            return Err(GpuError::DeviceUnwatched {
                why: "its watcher does not run",
            });
        }
        // The first sets it; the device is the same for every call.
        let _ = self.gate.device.set(Arc::downgrade(self));
        Ok(ImageAccess {
            gate: Arc::clone(&self.gate),
        })
    }

    /// Makes the gate of the image refuse this device as a device without a watcher
    /// (`gpu.device_unwatched`), `on`, or take it again: the hook of a test that plays a device
    /// whose watcher does not run, without stopping the watcher of a device of a module
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`; under the option of the tests only, absent otherwise).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn withhold_watch_for_tests(&self, on: bool) {
        self.watch.withhold(on);
    }

    /// The faults the strict verifier kept since the opening, the code and the resource of each:
    /// for the tests of what records passes (under the option of the tests only, absent otherwise).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn verify_faults_for_tests(&self) -> Vec<(ErrorCode, Option<crate::DeviceObject>)> {
        let mut faults = Vec::new();
        // Refused while a judgement holds the ring, for a moment: asked again, as its caller must.
        while let Err(error) = self.verify.status(true, &mut |fault| {
            faults.push((fault.code, fault.resource));
        }) {
            assert_eq!(error, crate::GpuError::QueueBusy, "a status");
            faults.clear();
            std::thread::yield_now();
        }
        faults
    }

    /// The layout the lists sent leave the first level of `texture` in, as the strict verifier
    /// follows it; `None` for a texture no pass declared, and while it does not track: for the
    /// tests of what uses a texture after a graph (under the option of the tests only, absent
    /// otherwise).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn layout_left_for_tests(&self, texture: crate::TextureId) -> Option<crate::Layout> {
        let layout = self.verify.layout_of(texture);
        // The state was held: a judgement refused meanwhile is read again, as after any other.
        if self.verify.take_contended() {
            self.reread_every_queue();
        }
        layout
    }

    /// Gives this device the number `number`, as the module gives it one: the hook of a test that
    /// plays a device opened again under the number of one that ended (under the option of the
    /// tests only, absent otherwise).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn number_for_tests(&self, number: u32) {
        self.gate.note_group(number);
    }

    /// Starts the watcher of a device opened outside the module (a bench, a tool, the aid of
    /// the tests) on a dedicated thread of `scheduler`, then readies its gate; its images take a
    /// group of their own, which no device of a module shares. Its owner runs its
    /// images only by waiting for their end, and lets the device go on its own thread after the
    /// last one returned: no task of an image is then inside the gate. Once only; a second call
    /// does nothing. Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.device_unwatched` when the scheduler refused the thread of the watcher.
    pub fn start_watch_on(self: &Arc<Self>, scheduler: &Scheduler) -> Result<(), GpuError> {
        // Its own number, drawn at its opening: the group of its images.
        let group = self.gate.device().0;
        self.start_watch(group, |spec, _index, body| {
            scheduler.spawn_dedicated(spec, body)
        })
        .map_err(|_| GpuError::DeviceUnwatched {
            why: "the scheduler refused the thread of its watcher",
        })?;
        self.image_access().map(drop)
    }
}

/// Fixed (structure): the bit of the group of the images of a device opened outside a module;
/// a module numbers its devices from 0, under it, so that no group is shared.
const OUTSIDE_GROUP: u32 = 1 << 31;

/// A number of a device opened outside a module, drawn once per opening: never one a module
/// gives, nor one of another device opened outside a module before it wraps.
fn outside_number() -> u32 {
    OUTSIDE_GROUP | (NEXT_OUTSIDE_GROUP.fetch_add(1, Ordering::Relaxed) & !OUTSIDE_GROUP)
}

/// The next number of a device opened outside a module, under `OUTSIDE_GROUP`.
static NEXT_OUTSIDE_GROUP: AtomicU32 = AtomicU32::new(0);

/// What the last image of an output said of its tapes, read by whoever built its graph when the
/// image returns (`ImageTapesSlot::last_outcome`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImageTapesOutcome {
    /// No image ran yet.
    NoImageYet,
    /// The list was lent; the image ended before it was taken back (a fault of a node).
    Lent,
    /// The list was taken back after the submission: the ordinary end.
    TakenBack,
    /// A list of another output was lent already: a fault of construction, counted
    /// (`gpu.usage_mismatch`); the image ended without an encoding.
    LendRefused,
    /// The gate was closed, the device ending: the image ended without the card.
    DeviceEnded,
    /// The list was not in its case: lost after a fault of a node; the output is to rebuild.
    NoList,
}

t3dd_base::define_choice_table!(pub(crate) ImageTapesOutcome {
    NoImageYet,
    Lent,
    TakenBack,
    LendRefused,
    DeviceEnded,
    NoList
} read byte);

/// What the card was not given of an image that went to its end: the first of these that holds. A
/// command on an object gone or not resident yet may put those after it at fault (a use the cut
/// skipped never declared): it is said before them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImageShortfall {
    /// The card refused the image.
    Refused,
    /// A command was skipped that names an object gone or destroyed since its recording.
    ObjectGone,
    /// A command was skipped that names a resource not resident yet.
    NotResidentYet,
    /// A command at fault of itself was skipped (`SkipReason::Faulty`): recorded wrong, it is
    /// skipped again each time.
    Faulty,
    /// A command was skipped that this card does not encode.
    PathBlocked,
}

t3dd_base::define_choice_table!(pub(crate) ImageShortfall {
    Refused,
    ObjectGone,
    NotResidentYet,
    Faulty,
    PathBlocked
} read byte);

/// Fixed (format): the byte of an image given whole, past every one of `ImageShortfall`.
const WHOLE: u8 = u8::MAX;

impl ImageShortfall {
    /// What the commands `report` counts skipped lack to their image, and the code of the first
    /// when it blames one; `None` when none was skipped.
    pub(crate) fn of(report: &EncodeReport) -> Option<(Self, Option<ErrorCode>)> {
        let skipped = |reason: SkipReason| {
            report
                .skipped
                .get(reason.rank())
                .is_some_and(|commands| *commands > 0)
        };
        let (reason, short) = [
            (SkipReason::StaleHandle, Self::ObjectGone),
            (SkipReason::UseAfterDestroy, Self::ObjectGone),
            (SkipReason::NotResidentYet, Self::NotResidentYet),
            (SkipReason::Faulty, Self::Faulty),
            (SkipReason::PathBlocked, Self::PathBlocked),
        ]
        .into_iter()
        .find(|(reason, _)| skipped(*reason))?;
        // The code of a command at fault is its own: the first refusal kept, unless a command this
        // card does not encode came before it.
        let own = || {
            report
                .first_skip
                .map(|error| error.code())
                .filter(|code| SkipReason::PathBlocked.code() != Some(*code))
        };
        Some((short, reason.code().or_else(own)))
    }
}

/// What the card was not given of one image, and the code that says it when one does: written by
/// the image, read without a wait.
#[derive(Debug)]
pub(crate) struct ShortfallWords {
    /// The byte of the `ImageShortfall`, `WHOLE` for nothing.
    short: AtomicU8,
    /// The code that says it. Written by the image, taken off it: never waited for.
    code: AtomicRefCell<Option<ErrorCode>>,
}

impl ShortfallWords {
    /// Those of an image given whole.
    pub(crate) fn whole() -> Self {
        Self {
            short: AtomicU8::new(WHOLE),
            code: AtomicRefCell::new(None),
        }
    }

    /// Writes what the image fell short by, with its code; `None` for one given whole, which
    /// leaves the code held.
    pub(crate) fn write(&self, short: Option<(ImageShortfall, Option<ErrorCode>)>) {
        if let Some((_, code)) = short
            && let Ok(mut held) = self.code.try_borrow_mut()
        {
            *held = code;
        }
        // Relaxed: read after the image, which the graph orders before.
        self.short.store(
            short.map_or(WHOLE, |(shortfall, _)| shortfall.byte()),
            Ordering::Relaxed,
        );
    }

    /// What the image written last fell short by; `None` for one given whole. One atomic load.
    pub(crate) fn read(&self) -> Option<ImageShortfall> {
        ImageShortfall::from_byte(self.short.load(Ordering::Relaxed))
    }

    /// The code held, taken; `None` without one, and while an image writes it.
    pub(crate) fn take_code(&self) -> Option<ErrorCode> {
        self.code.try_borrow_mut().ok()?.take()
    }
}

/// The last `ImageTapesOutcome` of an output, shared by the cases made with it
/// (`ImageTapesSlot::reporting`): an output that changes of graph changes of case, and whoever
/// reads the end of its images keeps one report for all of them. One image of an output runs at
/// a time: its nodes are the only writers.
#[derive(Clone)]
pub struct ImageTapesReport {
    words: Arc<ReportWords>,
}

/// The words of a report, shared by its clones.
struct ReportWords {
    /// The outcome, by its value.
    outcome: AtomicU8,
    /// What the card was not given of the image taken back last (`ImageTapesReport::shortfall`).
    short: ShortfallWords,
}

impl Default for ImageTapesReport {
    fn default() -> Self {
        Self {
            words: Arc::new(ReportWords {
                outcome: AtomicU8::new(ImageTapesOutcome::NoImageYet.byte()),
                short: ShortfallWords::whole(),
            }),
        }
    }
}

impl core::fmt::Debug for ImageTapesReport {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("ImageTapesReport")
            .field(&self.last())
            .finish()
    }
}

impl ImageTapesReport {
    /// Forgets the outcome of the image before, at the start of an image: an image that ends
    /// before its lend never reads as the one before it did. One atomic store.
    pub fn begin_image(&self) {
        self.say(ImageTapesOutcome::NoImageYet);
    }

    /// What the last image said of its tapes. One atomic load.
    pub fn last(&self) -> ImageTapesOutcome {
        ImageTapesOutcome::from_byte(self.words.outcome.load(Ordering::Relaxed))
            .unwrap_or(ImageTapesOutcome::NoImageYet)
    }

    /// What the card was not given of the last image, once taken back (`TakenBack`); `None` when
    /// it was given whole. An image that fell short went to its end, but what it draws is not what
    /// its passes recorded. One atomic load.
    pub fn shortfall(&self) -> Option<ImageShortfall> {
        self.words.short.read()
    }

    /// The code of the first command that made an image fall short by a command at fault or an
    /// object gone, since the last call: read by the owner of the output as the image returns, when it
    /// gives its graph up. `None` without one, and while an image writes it: never asked once another
    /// image may run, whose code would hide this one.
    pub fn take_code(&self) -> Option<ErrorCode> {
        self.words.short.take_code()
    }

    /// Writes the outcome of the image.
    fn say(&self, outcome: ImageTapesOutcome) {
        // Relaxed: read after the image returned, which the end of the run orders.
        self.words.outcome.store(outcome.byte(), Ordering::Relaxed);
    }

    /// Says the list taken back, what the card was not given of its image, with its code.
    fn say_taken_back(&self, short: Option<(ImageShortfall, Option<ErrorCode>)>) {
        self.words.short.write(short);
        self.say(ImageTapesOutcome::TakenBack);
    }

    /// Says the list taken back, its image having fallen `short` or not, as the last node of an
    /// image does: for the tests of another crate that play the nodes of an image without those
    /// of the card (under the option of the tests only, absent otherwise).
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn taken_back_for_tests(&self, short: Option<ImageShortfall>) {
        self.say_taken_back(short.map(|short| (short, None)));
    }

    /// `taken_back_for_tests`, of an image that fell `short` by a command refused with `code`.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn taken_back_by_for_tests(&self, short: ImageShortfall, code: ErrorCode) {
        self.say_taken_back(Some((short, Some(code))));
    }
}

/// The case of the tapes of one output, shared by its nodes and named by its list.
pub(crate) struct SlotShared {
    /// The list of the tapes of the image, between two nodes: one place.
    list: BoundedQueue<ImageTapes>,
    /// The kept tapes, one place per rank of a node that keeps one.
    kept: Box<[BoundedQueue<KeptTape>]>,
    /// Per place of the list, the rank of the kept tape `push_kept` placed there, plus one; 0
    /// for none.
    ranks: Box<[AtomicU32]>,
    /// The last outcome, shared with the other cases of its output.
    report: ImageTapesReport,
    /// The gate of its device, whose counts it raises.
    access: ImageAccess,
}

impl SlotShared {
    /// Writes the outcome of the image.
    fn say(&self, outcome: ImageTapesOutcome) {
        self.report.say(outcome);
    }

    /// Empties `tapes`, a list of this case: each recorded tape dropped, each kept tape given
    /// back to the place of its rank; its waits set back to none.
    fn empty(&self, tapes: &mut ImageTapes) {
        for (place, tape) in tapes.drain_placed() {
            let rank = self.ranks.get(place).map_or(0, |at| {
                // A load first: most places hold a recorded tape, whose rank is already 0.
                let rank = at.load(Ordering::Relaxed);
                if rank != 0 {
                    at.store(0, Ordering::Relaxed);
                }
                rank
            });
            if let ImageTape::Kept(kept) = tape
                && let Some(home) = rank
                    .checked_sub(1)
                    .and_then(|rank| self.kept.get(widen(rank)))
            {
                // One place per rank, and a rank adds one kept tape per image: never full;
                // otherwise the tape drops.
                let _ = home.push(kept);
            }
        }
    }

    /// Puts `tapes` back in the case; the case full (a fault of construction), empties it and
    /// lets it go.
    fn put(&self, tapes: ImageTapes) {
        if let Err(mut tapes) = self.list.push(tapes) {
            self.empty(&mut tapes);
        }
    }

    /// Empties `tapes` and puts it back in the case, for the next image.
    fn give_back(&self, mut tapes: ImageTapes) {
        self.empty(&mut tapes);
        self.put(tapes);
    }

    /// Takes back from `device` the list of this case left lent by a fault of an image before,
    /// empties it, counted; `None` when the device holds no list of this case.
    fn take_back_left(self: &Arc<Self>, device: &GpuDevice) -> Option<ImageTapes> {
        let mut left = device.take_back_image_tapes_of(self)?;
        self.empty(&mut left);
        self.count_recovered();
        Some(left)
    }

    /// Counts a list found left by a fault and emptied back.
    fn count_recovered(&self) {
        self.access
            .gate()
            .image_tapes_recovered
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Forgets the ranks of the first `places` places of the list: its tapes drained by their
    /// owner rather than by the case.
    pub(crate) fn forget_places(&self, places: usize) {
        for rank in self.ranks.iter().take(places) {
            rank.store(0, Ordering::Relaxed);
        }
    }
}

/// The way back of a list to its case: posed once in the list by `ImageTapesSlot::new`. Weak:
/// the list lies in its case, which would otherwise hold itself alive.
#[derive(Clone)]
pub(crate) struct TapesHome(Weak<SlotShared>);

impl TapesHome {
    /// The case, while it lives.
    pub(crate) fn case(&self) -> Option<Arc<SlotShared>> {
        self.0.upgrade()
    }

    /// Whether this is the way back to `case`.
    pub(crate) fn is(&self, case: &Arc<SlotShared>) -> bool {
        core::ptr::eq(self.0.as_ptr(), Arc::as_ptr(case))
    }
}

impl core::fmt::Debug for TapesHome {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TapesHome").finish_non_exhaustive()
    }
}

/// The case of the tapes of one output, held by its graph: the list of the tapes of its image
/// between two nodes, and the kept tapes of its nodes, one place per rank of a node that keeps
/// one. Its list knows its way back here. The case drops with its last clone, its list and its
/// kept tapes with it.
#[derive(Clone)]
pub struct ImageTapesSlot {
    shared: Arc<SlotShared>,
}

impl core::fmt::Debug for ImageTapesSlot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageTapesSlot")
            .field("kept_places", &self.shared.kept.len())
            .finish_non_exhaustive()
    }
}

impl ImageTapesSlot {
    /// The case of an output of the device of `access`, with `kept_places` ranks of nodes that
    /// keep a tape, and its list made now (`GpuDevice::new_image_tapes`): off the image.
    ///
    /// # Errors
    ///
    /// `gpu.device_unwatched` when the gate is closed: the device ends.
    pub fn new(access: &ImageAccess, kept_places: u32) -> Result<Self, GpuError> {
        Self::reporting(access, kept_places, &ImageTapesReport::default())
    }

    /// The case of `new`, which says the outcome of each image into `report`: one report for the
    /// cases of every graph of one output.
    ///
    /// # Errors
    ///
    /// As `new`.
    pub fn reporting(
        access: &ImageAccess,
        kept_places: u32,
        report: &ImageTapesReport,
    ) -> Result<Self, GpuError> {
        let device = access.enter().ok_or(GpuError::DeviceUnwatched {
            why: "its gate is closed, the device ending",
        })?;
        let mut tapes = device.new_image_tapes();
        let ranks = (0..tapes.places()).map(|_| AtomicU32::new(0)).collect();
        let shared = Arc::new(SlotShared {
            list: BoundedQueue::new(NonZeroUsize::MIN),
            kept: (0..kept_places)
                .map(|_| BoundedQueue::new(NonZeroUsize::MIN))
                .collect(),
            ranks,
            report: report.clone(),
            access: access.clone(),
        });
        tapes.set_home(TapesHome(Arc::downgrade(&shared)));
        shared.put(tapes);
        Ok(Self { shared })
    }

    /// Takes the list, for a node that records after the first one of the image; `None` when
    /// another node holds it, or it was lost.
    pub fn take(&self) -> Option<ImageTapes> {
        self.shared.list.pop()
    }

    /// Takes the list for the first node of the image that touches it: a list found full, left
    /// by a fault of a node before the lend, is emptied first (its kept tapes back at their
    /// ranks), counted; a list still lent to the device, left by a fault of a node after the
    /// lend, is taken back through the gate, emptied and counted the same. `None` when the list
    /// is lost, or the gate closed with the list lent.
    pub fn take_for_new_image(&self) -> Option<ImageTapes> {
        let shared = &self.shared;
        let Some(mut tapes) = shared.list.pop() else {
            // The fault path alone: the ordinary image finds its list in the case.
            let device = shared.access.enter()?;
            return shared.take_back_left(&device);
        };
        if !tapes.is_empty() {
            shared.empty(&mut tapes);
            shared.count_recovered();
        }
        Some(tapes)
    }

    /// Puts the list back, for the next node. A list of another case is not taken here: it goes
    /// back to its own case, so that its output keeps it; a list without a living case is let go.
    pub fn put(&self, tapes: ImageTapes) {
        if tapes.home().is_some_and(|home| home.is(&self.shared)) {
            self.shared.put(tapes);
        } else if let Some(home) = tapes.home().and_then(TapesHome::case) {
            home.put(tapes);
        }
    }

    /// Adds `kept`, the kept tape of the node of rank `rank`, at the end of `tapes`: it comes
    /// back to that rank once the list is emptied, for the node to take again at the next image
    /// (`take_kept`) rather than record it again.
    ///
    /// # Errors
    ///
    /// The tape itself when the list is full, when `rank` is past the places of the case, or
    /// when `tapes` is not the list of this case.
    pub fn push_kept(
        &self,
        tapes: &mut ImageTapes,
        rank: u32,
        kept: KeptTape,
    ) -> Result<(), KeptTape> {
        let mine = tapes.home().is_some_and(|home| home.is(&self.shared));
        if !mine || widen(rank) >= self.shared.kept.len() {
            return Err(kept);
        }
        let place = tapes.push_kept(kept)?;
        if let Some(at) = self.shared.ranks.get(place) {
            at.store(rank.saturating_add(1), Ordering::Relaxed);
        }
        Ok(())
    }

    /// Takes the kept tape of the node of rank `rank`, given back by the last image.
    pub fn take_kept(&self, rank: u32) -> Option<KeptTape> {
        self.shared.kept.get(widen(rank))?.pop()
    }

    /// What the last image of the output said of its tapes.
    pub fn last_outcome(&self) -> ImageTapesOutcome {
        self.shared.report.last()
    }
}

/// The node that lends the list of the image to the device, after the nodes that record and
/// before `NativeEncodeTask`, exclusive. A list of its own output left lent by a fault of an
/// image before is taken back first; a list lent whose case is gone is let go. Its list refused
/// (a list of another living output lent), the gate closed, or no list in its case: the image
/// ends here (`ExclusiveOutcome::EndRun`), without the card, and the case says why.
#[derive(Debug)]
pub struct LendTapesTask {
    node: TapesNode,
}

impl LendTapesTask {
    /// The node of the lend of the output of `slot`, on the device of `access`: off the image.
    pub fn new(access: &ImageAccess, slot: &ImageTapesSlot) -> Self {
        Self {
            node: TapesNode::new("lend", access, slot),
        }
    }
}

/// A node of the card, by its name, on the device of its `ImageAccess`, whose panics end in the
/// fault `gpu.node_panicked`: the image is lost and its run fails, which its stage counts; let out
/// of the node, a panic would suspend it for good (`NodeCatch`), and every image after would go on
/// without it: no encoding, or a submission that never comes, the end of an image before read for
/// theirs.
///
/// What the image held is found again by the next one: its list, given back to its case, its
/// batches in their cases (the plan of the encoding), its lists filled (the submission). Its region
/// of the upload ring is given back at once: held, it would keep the ring from ever changing. One the
/// card may read waits for the proof that it ended (`GpuDevice::prove_doubtful_regions`).
#[derive(Debug)]
pub(crate) struct CardNode {
    name: &'static str,
    panics: NodeCatch,
    pub(crate) access: ImageAccess,
}

impl CardNode {
    /// The node `name`, as the journal says it, on the device of `access`.
    pub(crate) fn new(name: &'static str, access: &ImageAccess) -> Self {
        Self {
            name,
            panics: NodeCatch::new(),
            access: access.clone(),
        }
    }

    /// Runs `body`, the whole work of an exclusive node.
    ///
    /// # Errors
    ///
    /// `gpu.node_panicked` for a panic of `body`, the region of the image given back.
    pub(crate) fn exclusive(
        &self,
        body: &mut dyn FnMut() -> ExclusiveOutcome,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let mut outcome = ExclusiveOutcome::Continue;
        self.panics.begin();
        match self.caught(&mut || outcome = body()) {
            Ok(()) => Ok(outcome),
            Err(_) => Err(self.lose()),
        }
    }

    /// Runs `body`, the plan of a parallel node, which starts the image: its panic plans nothing,
    /// and is said by the submission, as one of a part (`part`).
    pub(crate) fn plan(&self, body: &mut dyn FnMut(&GpuDevice) -> u32) -> u32 {
        self.panics.begin();
        let Some(device) = self.access.enter() else {
            return 0;
        };
        device.image.panicked.store(false, Ordering::Relaxed);
        let mut blocks = 0;
        if self.caught(&mut || blocks = body(&device)).is_err() {
            device.image.panicked.store(true, Ordering::Relaxed);
            return 0;
        }
        blocks
    }

    /// Runs `body`, the blocks a worker took of a parallel node; nothing once another worker
    /// panicked in this image, which is lost. The submission says it (`lost_before`): it alone runs
    /// once every worker is done with the region of the image.
    pub(crate) fn part(&self, body: &mut dyn FnMut(&GpuDevice)) {
        let Some(device) = self.access.enter() else {
            return;
        };
        // Relaxed: the graph orders the submission, its reader, after every part.
        let panicked = &device.image.panicked;
        if !panicked.load(Ordering::Relaxed) && self.caught(&mut || body(&device)).is_err() {
            panicked.store(true, Ordering::Relaxed);
        }
    }

    /// For the submission, the node after the encoding: the fault of an image whose encoding
    /// panicked, its region given back.
    pub(crate) fn lost_before(&self) -> Result<(), TaskFault> {
        let panicked = self
            .access
            .enter()
            .is_some_and(|device| device.image.panicked.swap(false, Ordering::Relaxed));
        if panicked { Err(self.lose()) } else { Ok(()) }
    }

    /// The fault of the image, its region and its list given back: left lent, the list would refuse
    /// the images of every other output until the next one of its own.
    fn lose(&self) -> TaskFault {
        if let Some(device) = self.access.enter() {
            device.abandon_image_region();
            if let Some(tapes) = device.take_back_image_tapes_of_a_case()
                && let Some(case) = tapes.home().and_then(TapesHome::case)
            {
                case.give_back(tapes);
                case.count_recovered();
            }
        }
        TaskFault {
            code: codes::NODE_PANICKED,
        }
    }

    /// Runs `body`, a part of the node.
    fn caught(&self, body: &mut dyn FnMut()) -> Result<(), TaskFault> {
        self.panics.caught(
            codes::NODE_PANICKED,
            format_args!("the {} of an image", self.name),
            body,
        )
    }
}

/// Where a test makes the nodes of the card panic (`GpuDevice::panic_for_tests`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardStep {
    /// In the plan of the encoding.
    EncodePlan,
    /// In the encoding of a part.
    Encode,
    /// In the submission of a list to its native queue, before the native call.
    Submit,
    /// In the same, once the native call took the list, its value not read.
    Submitted,
    /// In the taking back of the tapes.
    TakeBack,
}

/// Fixed (structure): the steps of `CardStep`, the last one named here.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
const CARD_STEPS: usize = CardStep::TakeBack as usize + 1;

/// The panics the tests ask of the nodes of the card, one count per `CardStep`.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Debug, Default)]
pub(crate) struct AskedPanics([AtomicU32; CARD_STEPS]);

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl AskedPanics {
    /// Panics when a test asks it at `step`, one fewer to come.
    pub(crate) fn play(&self, step: CardStep) {
        let taken = self.0[step as usize].try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
            left.checked_sub(1)
        });
        assert!(taken.is_err(), "a panic of the test at {step:?}");
    }
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl GpuDevice {
    /// Makes the next `times` passages at `step` panic; 0 takes the ask back.
    pub fn panic_for_tests(&self, step: CardStep, times: u32) {
        self.image.asked_panics.0[step as usize].store(times, Ordering::Release);
    }

    /// The panics asked at `step` and not played yet.
    pub fn panics_left_for_tests(&self, step: CardStep) -> u32 {
        self.image.asked_panics.0[step as usize].load(Ordering::Acquire)
    }
}

/// What a node of the list of the image holds, the lend's and the taking back's alike: the device
/// and the case of its output.
#[derive(Debug)]
struct TapesNode {
    card: CardNode,
    slot: ImageTapesSlot,
}

impl TapesNode {
    /// The node `name` of the output of `slot`, on the device of `access`.
    fn new(name: &'static str, access: &ImageAccess, slot: &ImageTapesSlot) -> Self {
        Self {
            card: CardNode::new(name, access),
            slot: slot.clone(),
        }
    }

    /// The case of the output and the device entered; `None` once the device ended, which the
    /// case then says (`DeviceEnded`): the image ends there.
    fn enter(&self) -> Option<(&Arc<SlotShared>, ImageUse<'_>)> {
        let case = &self.slot.shared;
        match self.card.access.enter() {
            Some(device) => Some((case, device)),
            None => {
                case.say(ImageTapesOutcome::DeviceEnded);
                None
            }
        }
    }
}

impl LendTapesTask {
    /// Lends the list of the image to the device.
    fn lend(&self) -> ExclusiveOutcome {
        let Some((case, device)) = self.node.enter() else {
            return ExclusiveOutcome::EndRun;
        };
        // Its case empty, its one list may be still lent: an image of it before ended by a
        // fault, as one image of an output runs at a time. Looked for only then: the ordinary
        // image never borrows the lent list.
        let tapes = case.list.pop().or_else(|| case.take_back_left(&device));
        let Some(tapes) = tapes else {
            case.say(ImageTapesOutcome::NoList);
            return ExclusiveOutcome::EndRun;
        };
        // A list lent whose case is gone is taken by nobody else: let go, then lend.
        let lent = device.lend_image_tapes(tapes).or_else(|tapes| {
            match device.take_back_orphan_image_tapes() {
                Some(orphan) => {
                    drop(orphan);
                    device.lend_image_tapes(tapes)
                }
                None => Err(tapes),
            }
        });
        match lent {
            Ok(()) => {
                case.say(ImageTapesOutcome::Lent);
                ExclusiveOutcome::Continue
            }
            Err(tapes) => {
                case.give_back(tapes);
                self.node
                    .card
                    .access
                    .gate()
                    .lends_refused
                    .fetch_add(1, Ordering::Relaxed);
                case.say(ImageTapesOutcome::LendRefused);
                ExclusiveOutcome::EndRun
            }
        }
    }
}

impl ExclusiveTask for LendTapesTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.node.card.exclusive(&mut || self.lend())
    }
}

/// The node that takes the list of the image back after `SubmitTask`, exclusive: emptied (its
/// kept tapes back at their ranks) and put back in its case for the next image.
#[derive(Debug)]
pub struct TakeBackTapesTask {
    node: TapesNode,
}

impl TakeBackTapesTask {
    /// The node of the taking back of the output of `slot`, on the device of `access`: off the
    /// image.
    pub fn new(access: &ImageAccess, slot: &ImageTapesSlot) -> Self {
        Self {
            node: TapesNode::new("taking back", access, slot),
        }
    }

    /// Takes the list of the image back, and says what the card was not given of it.
    fn take_back(&self) -> ExclusiveOutcome {
        let Some((case, device)) = self.node.enter() else {
            return ExclusiveOutcome::EndRun;
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        device.image.asked_panics.play(CardStep::TakeBack);
        let Some(tapes) = device.take_back_image_tapes_of(case) else {
            case.say(ImageTapesOutcome::NoList);
            return ExclusiveOutcome::EndRun;
        };
        case.give_back(tapes);
        case.report.say_taken_back(device.image.shortfall());
        ExclusiveOutcome::Continue
    }
}

impl ExclusiveTask for TakeBackTapesTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        self.node.card.exclusive(&mut || self.take_back())
    }
}
