//! The work of an image on a device (§3.10, §3.11): the tapes of the image lent by whoever
//! builds the graph of the image, before the encoding, and given back after the submission.
//!
//! **Where it lives.** The nodes of an image receive only `&self`; what they change lives in
//! the device (`ImageWork`), made at its opening and dropped before the realization. Each part
//! is a cell borrowed without waiting (`AtomicRefCell::try_borrow_mut`, one compare-exchange):
//! a borrow refused is a fault of construction, two images of one device at once or a caller
//! that keeps a borrow, never a wait and never a panic.
//!
//! **The tapes of an image** (`ImageTapes`) are made off the image with their places reserved,
//! `gpu.tape.tapes_per_image` × `gpu.tape.max_growth_factor`, the bound up to which the
//! reservoir of chunks grows; they are filled in the order of submission, with the waits of
//! each queue on the others, lent to the device, then taken back and drained by their owner,
//! who pushes its kept tapes again at the next image: nothing is allocated per image.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_journal::journal;
use t3dd_tasks::{BlockOutput, FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan};

use crate::backend::DeviceOptions;
use crate::backend::objects::{GrowthRefusal, NativeQueue, NativeSlot, NativeWait};
use crate::backend::submit::{
    BatchKind, BatchList, EncodeReport, HeadCuts, KeptBatch, NativeBatch, SkipReason,
};
use crate::device::GpuDevice;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::image_gate::{AskedPanics, CardStep};
use crate::image_gate::{
    CardNode, ImageAccess, ImageShortfall, ShortfallWords, SlotShared, TapesHome,
};
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::queue::timeline::TimelinePoint;
use crate::queue::{QueueMap, QueueRole};
use crate::retire::widen;
use crate::settings::memory::within;
use crate::settings::tape::GpuTapeSettings;
use crate::tape::cut::PassKinds;
use crate::tape::kept::KeptTape;
use crate::tape::recorder::CommandTape;
use crate::verify::entry::declared_entry_places;

/// A tape of an image, owned: recorded for this image, or kept from one image to the next. A
/// kept tape whose form the plan chose counts for no word and enters no block: its native form
/// is resubmitted at its place in the list of its queue.
#[derive(Debug)]
pub enum ImageTape {
    /// A tape recorded for this image.
    Recorded(CommandTape),
    /// A tape kept from one image to the next.
    Kept(KeptTape),
}

/// The tapes of an image in their order of submission, and the waits of each logical queue on
/// the others: its places reserved off the image, never grown.
#[derive(Debug)]
pub struct ImageTapes {
    tapes: Vec<ImageTape>,
    /// Its waits and what the plan reads of its logical queues, apart: reserved with its places,
    /// so that the list moves in a few words.
    waits: Box<ImageWaits>,
    /// The case of the tapes of its output, when one made it (`ImageTapesSlot::new`): whoever
    /// takes the list back gives it home through it.
    home: Option<TapesHome>,
}

/// The waits of the tapes of an image, and the logical queues they hold.
#[derive(Debug)]
struct ImageWaits {
    /// Per pair of two logical queues, the value the second must reach before the submission
    /// of the first in this image (`wait_place`): the highest kept, 0 for none.
    values: [u64; WAIT_PAIRS],
    /// One bit per pair of two logical queues (`wait_place`): the first waits for the
    /// submission of the second in this image (`ImageTapes::wait_this_image`).
    this_image: u16,
    /// One bit per logical queue that holds a tape of at least one word.
    present: u8,
    /// The logical queues present in the order of their first tape, two bits each: the
    /// first at the lowest bits.
    arrival: u8,
}

impl ImageWaits {
    /// No wait, no tape.
    const NONE: Self = Self {
        values: [0; WAIT_PAIRS],
        this_image: 0,
        present: 0,
        arrival: 0,
    };
}

/// Fixed (structure): the pairs of two different logical queues; a queue never waits for
/// itself, the order of its submissions holds it.
const WAIT_PAIRS: usize = QueueRole::COUNT * (QueueRole::COUNT - 1);

/// Fixed (structure): a wait of this image per pair holds in the bits of a `u16`, a set of
/// logical or native queues in those of a byte, and the order of the first tapes of the logical
/// queues in two bits each of a byte.
const _: () = assert!(
    WAIT_PAIRS <= u16::BITS as usize
        && QueueRole::COUNT <= (u8::BITS / ARRIVAL_BITS) as usize
        && QueueRole::COUNT <= 1 << ARRIVAL_BITS
);

/// Fixed (structure): the bits of a logical queue in the order of the first tapes.
const ARRIVAL_BITS: u32 = 2;
/// Fixed (structure): the mask of a logical queue in the order of the first tapes.
const ARRIVAL_MASK: u8 = (1 << ARRIVAL_BITS) - 1;
/// Fixed (structure): the fewest groups of a native queue that are ordered and shared apart.
const GROUPS_APART: usize = 2;

/// The bit of the queue of rank `rank` in a set of queues: none past them.
const fn bit(rank: usize) -> u8 {
    if rank < QueueRole::COUNT {
        1 << rank
    } else {
        0
    }
}

/// The place of the wait of `on` on `of` among the pairs, `None` when they are one queue.
const fn wait_place(on: QueueRole, of: QueueRole) -> Option<usize> {
    let (on, of) = (on.rank(), of.rank());
    if on == of {
        return None;
    }
    // The queues other than `on`, in their order, `of` among them.
    Some(on * (QueueRole::COUNT - 1) + of - (of > on) as usize)
}

/// The bit of the wait of `on` on `of` among the waits of this image: none when they are one
/// queue.
fn pair_bit(on: QueueRole, of: QueueRole) -> u16 {
    wait_place(on, of)
        .and_then(|place| u32::try_from(place).ok())
        .and_then(|place| 1_u16.checked_shl(place))
        .unwrap_or(0)
}

impl ImageTapes {
    /// Adds `tape` at the end, in the order of submission, without allocation.
    ///
    /// # Errors
    ///
    /// The tape itself when the list is full: whoever pushes it skips its pass and says it, as
    /// a tape refused (`gpu.tape_full`; the setting to raise is `gpu.tape.tapes_per_image`).
    pub fn push(&mut self, tape: ImageTape) -> Result<(), ImageTape> {
        if self.is_full() {
            return Err(tape);
        }
        self.add(tape);
        Ok(())
    }

    /// Adds `kept` at the end, as `push` does: the place it took.
    pub(crate) fn push_kept(&mut self, kept: KeptTape) -> Result<usize, KeptTape> {
        if self.is_full() {
            return Err(kept);
        }
        let place = self.tapes.len();
        self.add(ImageTape::Kept(kept));
        Ok(place)
    }

    /// Whether every place is taken.
    fn is_full(&self) -> bool {
        self.tapes.len() >= self.tapes.capacity()
    }

    /// Adds `tape` at the end, a place left: its queue noted present.
    fn add(&mut self, tape: ImageTape) {
        let command = tape.command();
        let role = command.header().queue.rank();
        let waits = &mut self.waits;
        if command.words() > 0 && waits.present & bit(role) == 0 {
            let place = waits.present.count_ones() * ARRIVAL_BITS;
            waits.arrival |= u8::try_from(role).unwrap_or(0) << place;
            waits.present |= bit(role);
        }
        self.tapes.push(tape);
    }

    /// The submission of `on` in this image waits for `point`, a value already submitted on
    /// the queue of its role: the highest value is kept. A point of `on` itself is left out:
    /// the order of its submissions holds it. A value not submitted yet is refused at the
    /// submission of the image (`gpu.wait_not_submitted`): a wait on the submission of this
    /// image is named by its queue, `wait_this_image`.
    ///
    /// A wait by value orders nothing of this image: on a queue folded with `on`, the tapes of
    /// `on` begin with a cut all the same, but their order and the order of the submissions are
    /// left as they are.
    pub fn wait(&mut self, on: QueueRole, point: TimelinePoint) {
        if let Some(wait) =
            wait_place(on, point.role).and_then(|place| self.waits.values.get_mut(place))
        {
            *wait = (*wait).max(point.value);
        }
    }

    /// The submission of `on` in this image waits for the submission of `of` in this image,
    /// whatever its value, which no caller knows before it: on separate native queues, `on` is
    /// submitted after the value `of` received; folded on one native queue, the tapes of `of`
    /// come before those of `on` in its list, and the first tape of `on` begins with a cut, so
    /// that the same structure gives the same image on every machine.
    ///
    /// `on == of` poses nothing: a queue keeps the order of its tapes. A queue `of` without a
    /// tape in the image, or whose list is refused, gives no wait.
    ///
    /// # A cycle is refused
    ///
    /// The waits of this image make no cycle, directly or through a third queue: an image whose
    /// waits make one would block on separate queues too, and is refused on every realization
    /// alike, never encoded (`gpu.usage_mismatch`, counted by `encode.wait_cycles` of
    /// `gpu.status`, said once in the journal until an image passes). A cycle that only the
    /// folding of the queues of the machine makes, between native queues, is refused the same
    /// way and counted apart (`encode.folded_wait_cycles`): the one refusal that depends on the
    /// machine. A wait by value (`wait`) never takes part in a cycle.
    pub fn wait_this_image(&mut self, on: QueueRole, of: QueueRole) {
        self.waits.this_image |= pair_bit(on, of);
    }

    /// The value of `of` that `on` waits for, already submitted; 0 for none (`gpu-L5`, the declared
    /// waits of a list,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9).
    pub(crate) fn wait_value(&self, on: QueueRole, of: QueueRole) -> u64 {
        wait_place(on, of)
            .and_then(|place| self.waits.values.get(place).copied())
            .unwrap_or(0)
    }

    /// Whether `on` waits for the submission of `of` in this image.
    pub(crate) fn waits_this_image(&self, on: QueueRole, of: QueueRole) -> bool {
        self.waits.this_image & pair_bit(on, of) != 0
    }

    /// Whether `on` waits for a value of `of` already submitted.
    fn waits_by_value(&self, on: QueueRole, of: QueueRole) -> bool {
        wait_place(on, of)
            .and_then(|place| self.waits.values.get(place))
            .is_some_and(|value| *value > 0)
    }

    /// Whether `role` holds a tape of at least one word in this image.
    pub(crate) fn holds(&self, role: QueueRole) -> bool {
        self.waits.present & bit(role.rank()) != 0
    }

    /// Its tapes.
    pub fn len(&self) -> usize {
        self.tapes.len()
    }

    /// Whether it holds no tape.
    pub fn is_empty(&self) -> bool {
        self.tapes.is_empty()
    }

    /// Gives its tapes back to their owner, in their order, and sets its waits back to none. A
    /// list of a case gives its kept tapes to the caller too, never back to their ranks.
    pub fn drain(&mut self) -> std::vec::Drain<'_, ImageTape> {
        // An empty list has no place to forget: its case not even raised.
        if !self.tapes.is_empty()
            && let Some(case) = self.home.as_ref().and_then(TapesHome::case)
        {
            case.forget_places(self.tapes.len());
        }
        *self.waits = ImageWaits::NONE;
        self.tapes.drain(..)
    }

    /// Its tapes with their places, in their order, its waits set back to none: what its case
    /// empties.
    pub(crate) fn drain_placed(&mut self) -> core::iter::Enumerate<std::vec::Drain<'_, ImageTape>> {
        *self.waits = ImageWaits::NONE;
        self.tapes.drain(..).enumerate()
    }

    /// The places reserved for its tapes.
    pub(crate) fn places(&self) -> usize {
        self.tapes.capacity()
    }

    /// Its way back to its case.
    pub(crate) fn home(&self) -> Option<&TapesHome> {
        self.home.as_ref()
    }

    /// Poses its way back to its case, once, as the case makes it.
    pub(crate) fn set_home(&mut self, home: TapesHome) {
        self.home = Some(home);
    }
}

impl ImageTape {
    /// The tape to encode.
    fn command(&self) -> &CommandTape {
        match self {
            Self::Recorded(tape) => tape,
            Self::Kept(kept) => kept.tape(),
        }
    }

    /// Whether the plan of the image in progress on `device` chose its kept form: it enters no
    /// block.
    fn resubmitted(&self, device: &GpuDevice) -> bool {
        matches!(self, Self::Kept(kept) if kept.is_chosen(device))
    }
}

/// A kept form the plan of the image in progress chose, noted at its verification: its native
/// queue, its part, its native object, the rank of its tape, and the blocks of its queue before
/// it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeptNote {
    /// Its native queue.
    pub(crate) queue: NativeQueue,
    /// Its part of the kept table.
    pub(crate) part: u32,
    /// Its native object: what a list discards when the form is gone from its cell.
    pub(crate) slot: NativeSlot,
    /// The rank of its tape in the image.
    rank: u32,
    /// The blocks of its queue before it, written by the second pass of the plan.
    pub(crate) before: u32,
}

impl ImageTapes {
    /// The waits of the submission of the native queue `queue` in this image, through the map
    /// of the queues, into `out`: the highest value per other native queue, a wait on `queue`
    /// itself left out (the order of the queue holds it). The number written.
    pub(crate) fn native_waits(
        &self,
        queues: &QueueMap,
        queue: NativeQueue,
        out: &mut [NativeWait; QueueRole::COUNT],
    ) -> usize {
        let mut written = 0;
        for on in QueueRole::ALL {
            if queues.native(on) != queue {
                continue;
            }
            for of in QueueRole::ALL {
                let value = wait_place(on, of)
                    .and_then(|place| self.waits.values.get(place).copied())
                    .unwrap_or(0);
                let native = queues.native(of);
                if value == 0 || native == queue {
                    continue;
                }
                written = note_wait(
                    out,
                    written,
                    NativeWait {
                        queue: native,
                        value,
                    },
                );
            }
        }
        written
    }
}

/// Notes `wait` in `waits`, whose first `count` are held: the highest value per native queue.
/// The count after it.
pub(crate) fn note_wait(
    waits: &mut [NativeWait; QueueRole::COUNT],
    count: usize,
    wait: NativeWait,
) -> usize {
    let held = waits.get_mut(..count).unwrap_or(&mut []);
    if let Some(same) = held.iter_mut().find(|noted| noted.queue == wait.queue) {
        same.value = same.value.max(wait.value);
        count
    } else if let Some(free) = waits.get_mut(count) {
        *free = wait;
        count + 1
    } else {
        count
    }
}

/// Sorts the queues of `nodes` (one bit each) so that each comes after those of `after` it
/// waits for (`after[q]`: one bit per queue `q` comes after), ties broken by the smallest
/// `key`; the order written at the head of `out`, its length returned. `None` for a cycle: no
/// queue left is free to come. At most `QueueRole::COUNT` queues: a few dozen comparisons, no
/// allocation.
fn sort_by_waits(
    nodes: u8,
    after: &[u8; QueueRole::COUNT],
    key: impl Fn(usize) -> u32,
    out: &mut [u8; QueueRole::COUNT],
) -> Option<u8> {
    let mut placed = 0_u8;
    let mut len = 0_u8;
    while placed != nodes {
        let mut next: Option<usize> = None;
        for (queue, waits) in after.iter().enumerate() {
            let free =
                nodes & bit(queue) != 0 && placed & bit(queue) == 0 && waits & nodes & !placed == 0;
            if free && next.is_none_or(|best| key(queue) < key(best)) {
                next = Some(queue);
            }
        }
        let queue = next?;
        placed |= bit(queue);
        if let Some(slot) = out.get_mut(usize::from(len)) {
            *slot = t3dd_base::saturated_u8(queue);
        }
        len += 1;
    }
    Some(len)
}

/// Why the waits of an image give no order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WaitCycle {
    /// A cycle of the waits of this image between logical queues: it would block on separate
    /// queues too.
    OfTheImage,
    /// A cycle between native queues that the folding of the queues alone makes.
    OfTheFolding,
}

/// The order of an image, made by its plan from the waits of this image
/// (`ImageTapes::wait_this_image`), before anything is chosen or shared: per native queue, its
/// logical queues present in the order of their groups; every native queue in the order of
/// their submissions; the logical queues whose first tape begins with a cut. Fixed arrays.
#[derive(Clone, Copy, Debug, Default)]
struct ImageOrder {
    /// Per native queue, its logical queues present, in the order of their groups.
    groups: [[u8; QueueRole::COUNT]; QueueRole::COUNT],
    /// Per native queue, its groups.
    group_count: [u8; QueueRole::COUNT],
    /// Every native queue, in the order of their submissions: those that hold a tape by the
    /// waits of this image, then the others by their rank; `u8::MAX` past them.
    natives: [u8; QueueRole::COUNT],
    /// One bit per logical queue whose first tape begins with a cut: it waits for another
    /// folded on its native queue, by value or in this image.
    marked: u8,
}

impl ImageOrder {
    /// The order of `tapes` on the first `natives` native queues of `queues`.
    fn of(tapes: &ImageTapes, queues: &QueueMap, natives: u32) -> Result<Self, WaitCycle> {
        let present = tapes.waits.present;
        let native_of = |rank: usize| {
            QueueRole::from_rank(rank).map_or(usize::MAX, |role| widen(queues.native(role).0))
        };
        // Per logical queue, the place of its first tape among those of the others: read once,
        // the sorts below compare them many times.
        let mut firsts = [u32::MAX; QueueRole::COUNT];
        for place in 0..present.count_ones() {
            let rank = usize::from((tapes.waits.arrival >> (place * ARRIVAL_BITS)) & ARRIVAL_MASK);
            if let Some(first) = firsts.get_mut(rank) {
                *first = place;
            }
        }
        let first = |rank: usize| firsts.get(rank).copied().unwrap_or(u32::MAX);
        // Per logical queue present, those present whose submission of this image it waits for.
        let mut after = [0_u8; QueueRole::COUNT];
        for (on, after) in QueueRole::ALL.iter().zip(after.iter_mut()) {
            if present & bit(on.rank()) == 0 {
                continue;
            }
            for of in QueueRole::ALL {
                if present & bit(of.rank()) != 0 && tapes.waits_this_image(*on, of) {
                    *after |= bit(of.rank());
                }
            }
        }
        // The places past the native queues name none (`u8::MAX`), never the queue of rank 0.
        let mut order = Self {
            natives: [u8::MAX; QueueRole::COUNT],
            ..Self::default()
        };
        let mut sorted = [0_u8; QueueRole::COUNT];
        sort_by_waits(present, &after, first, &mut sorted).ok_or(WaitCycle::OfTheImage)?;
        // The same waits between the native queues: a cycle there is the folding's alone.
        let mut native_nodes = 0_u8;
        let mut native_after = [0_u8; QueueRole::COUNT];
        for (on, waits) in after.iter().enumerate() {
            let native = native_of(on);
            if present & bit(on) == 0 || native >= widen(natives) {
                continue;
            }
            native_nodes |= bit(native);
            for of in (0..QueueRole::COUNT).filter(|of| waits & bit(*of) != 0) {
                if native_of(of) != native
                    && let Some(slot) = native_after.get_mut(native)
                {
                    *slot |= bit(native_of(of));
                }
            }
        }
        let held = sort_by_waits(
            native_nodes,
            &native_after,
            t3dd_base::saturated_u32,
            &mut order.natives,
        )
        .ok_or(WaitCycle::OfTheFolding)?;
        // The native queues without a tape after, by their rank.
        let mut len = usize::from(held);
        for native in 0..QueueRole::COUNT.min(widen(natives)) {
            if native_nodes & bit(native) == 0
                && let Some(slot) = order.natives.get_mut(len)
            {
                *slot = t3dd_base::saturated_u8(native);
                len += 1;
            }
        }
        for (native, (groups, count)) in order
            .groups
            .iter_mut()
            .zip(order.group_count.iter_mut())
            .enumerate()
        {
            let roles = (0..QueueRole::COUNT)
                .filter(|role| native_of(*role) == native)
                .fold(0_u8, |roles, role| roles | bit(role));
            // A part of an order without a cycle has none.
            *count = sort_by_waits(present & roles, &after, first, groups).unwrap_or(0);
            for on in QueueRole::ALL
                .iter()
                .filter(|on| present & roles & bit(on.rank()) != 0)
            {
                let waits_folded = QueueRole::ALL.iter().any(|of| {
                    of != on
                        && roles & bit(of.rank()) != 0
                        && (tapes.waits_by_value(*on, *of)
                            || after
                                .get(on.rank())
                                .is_some_and(|after| after & bit(of.rank()) != 0))
                });
                if waits_folded {
                    order.marked |= bit(on.rank());
                }
            }
        }
        Ok(order)
    }

    /// The logical queues of the native queue `native`, in the order of their groups.
    fn groups_of(&self, native: usize) -> &[u8] {
        let count = self.group_count.get(native).copied().unwrap_or(0);
        self.groups
            .get(native)
            .and_then(|groups| groups.get(..usize::from(count)))
            .unwrap_or(&[])
    }

    /// The place of the group of `role` in the list of its native queue `native`.
    fn place_of(&self, native: usize, role: usize) -> usize {
        self.groups_of(native)
            .iter()
            .position(|held| usize::from(*held) == role)
            .unwrap_or(QueueRole::COUNT)
    }
}

/// Gives back the right to encode `tapes`, nothing encoded.
pub(crate) fn give_encoding_back(tapes: &[&CommandTape]) {
    for tape in tapes {
        tape.give_encoding_back();
    }
}

/// The native queue of rank `rank` among the queues of a device.
pub(crate) fn queue_at(rank: usize) -> NativeQueue {
    NativeQueue(t3dd_base::saturated_u32(rank))
}

/// A block of an image (§3.10 points 2 and 3): its batch, the ranks in the image of its first
/// and of its last tape, the logical queues of its tapes (one group, or several whole groups
/// that follow each other), the tapes that begin with a cut and the sorts each holds back, and
/// what its encoding did. Written by the plan, then by the part that encodes it, read in the
/// order of the blocks by the submission.
#[derive(Debug)]
pub(crate) struct ImageBlock {
    batch: NativeBatch,
    first: u32,
    last: u32,
    /// One bit per logical queue with tapes in it.
    mask: u8,
    /// Its logical queues, in the order of their groups, and their count.
    roles: [u8; QueueRole::COUNT],
    role_count: u8,
    /// Per logical queue, the ranks in the image of its first and of its last tape here.
    spans: [(u32, u32); QueueRole::COUNT],
    /// The ranks in the image of the tapes that begin with a cut, and its sorts: the first tape
    /// of a logical queue that waits for another folded on its native queue (every sort); the
    /// first tape that enters a batch while a cut is owed to its native queue (the sorts owed).
    marks: HeadCuts,
    report: EncodeReport,
}

impl ImageBlock {
    /// An empty block on the first native queue.
    fn empty() -> Self {
        Self {
            batch: NativeBatch::empty(BatchKind::Image, NativeQueue(0)),
            first: 0,
            last: 0,
            mask: 0,
            roles: [0; QueueRole::COUNT],
            role_count: 0,
            spans: [(0, 0); QueueRole::COUNT],
            marks: HeadCuts::NONE,
            report: EncodeReport::default(),
        }
    }

    /// Opens it for the plan of an image, on `queue`: no tape, no mark.
    fn open(&mut self, queue: NativeQueue) {
        self.batch = NativeBatch::empty(BatchKind::Image, queue);
        self.first = u32::MAX;
        self.last = 0;
        self.mask = 0;
        self.role_count = 0;
        self.marks = HeadCuts::NONE;
    }

    /// Adds the tapes of `role` from `first` to `last`, ranks in the image.
    fn hold(&mut self, role: usize, first: u32, last: u32) {
        self.mask |= bit(role);
        if let Some(span) = self.spans.get_mut(role) {
            *span = (first, last);
        }
        self.first = self.first.min(first);
        self.last = self.last.max(last);
    }

    /// Calls `each` with every tape of `tapes` the block encodes, in the order of its encoding
    /// (group by group, in the order of the image within a group), and the sorts of the cut at its
    /// head (`gpu-L5`, the declared entry of a list): a tape of a lease, without a word, or whose
    /// kept form the plan chose on `device` (its entry made with its form) is passed over, its mark
    /// moving on to the next.
    pub(crate) fn each_tape(
        &self,
        device: &GpuDevice,
        tapes: &ImageTapes,
        each: &mut dyn FnMut(&CommandTape, PassKinds) -> bool,
    ) -> bool {
        let mut pending = PassKinds::NONE;
        for role in self
            .roles
            .get(..usize::from(self.role_count))
            .unwrap_or(&[])
        {
            let role = usize::from(*role);
            let (from, to) = self.spans.get(role).copied().unwrap_or((1, 0));
            let held = tapes.tapes.get(widen(from)..=widen(to)).unwrap_or(&[]);
            for (rank, image_tape) in (from..).zip(held) {
                let tape = image_tape.command();
                if tape.header().queue.rank() != role || tape.words() == 0 {
                    continue;
                }
                pending = pending.with(self.marks.after_of(rank).unwrap_or_default());
                if tape.header().region.lease().is_some() || image_tape.resubmitted(device) {
                    continue;
                }
                if !each(tape, pending) {
                    return false;
                }
                pending = PassKinds::NONE;
            }
        }
        true
    }

    /// Takes its batch and its report, leaving an empty batch of the same queue and kind and
    /// a report of nothing.
    pub(crate) fn take(&mut self) -> (NativeBatch, EncodeReport) {
        let empty = NativeBatch::empty(self.batch.kind(), self.batch.queue());
        (
            core::mem::replace(&mut self.batch, empty),
            core::mem::take(&mut self.report),
        )
    }

    /// For the tests: the native queue of its batch, kept when the batch is taken.
    #[cfg(test)]
    pub(crate) fn queue(&self) -> NativeQueue {
        self.batch.queue()
    }
}

/// What the nodes of an image change on a device: made at its opening, dropped before the
/// realization.
pub(crate) struct ImageWork {
    /// The tapes lent for the image in progress.
    tapes: AtomicRefCell<Option<ImageTapes>>,
    /// The places of a list of the tapes of an image.
    tape_places: usize,
    /// The blocks of the image, `gpu.pools.max_per_queue` + (native queues) cases.
    pub(crate) blocks: BlockOutput<ImageBlock>,
    /// Per native queue, the list of the batches the submission hands to the realization.
    pub(crate) lists: Box<[AtomicRefCell<BatchList>]>,
    /// Whether the image in progress is refused: what it neither submitted nor deposited is
    /// discarded; the lists of its other queues submitted or deposited run.
    refused: AtomicBool,
    /// The code of the first refusal of the image in progress, for the journal.
    refusal: AtomicRefCell<Option<ErrorCode>>,
    /// The images refused since the opening.
    refused_images: AtomicU64,
    /// `gpu.pools.max_per_queue`: the bound of the parts of the encoding.
    max_per_queue: u32,
    /// The bound of the cases of image, B (`DeviceOptions::image_case_bound`), fixed for the
    /// life of the device: the most parts `claim_image_cases` asks reserves for.
    pub(crate) case_bound: u32,
    /// `gpu.pools.image_cases` at the opening, as `gpu.status` says it.
    pub(crate) image_cases: u32,
    /// The parts the plan of the last image wanted, min(participants, `max_per_queue`), taken
    /// before its bringing down to `reserved_parts`: written by the plan, read by
    /// `claim_image_cases`, which takes as many reserves for the next image, at most
    /// `case_bound`. A thin image narrows the one image claimed after it, never the ones after:
    /// its plan sees the participants again. `gpu.pools.image_cases` at the opening.
    pub(crate) last_parts: AtomicU32,
    /// The parts whose reserves `claim_image_cases` took for the image in progress: written by
    /// it, read by the plan, which never shares the image in more parts. `gpu.pools.image_cases`
    /// at the opening.
    pub(crate) reserved_parts: AtomicU32,
    /// Per native queue, its first block in the round, then the end of the last one: the
    /// blocks of the queue `q` are `starts[q]` to `starts[q + 1]` − 1.
    pub(crate) starts: Box<[AtomicU32]>,
    /// `gpu.encode.min_block_words`, carried at each change.
    pub(crate) min_block_words: AtomicU32,
    /// The region of image of the image in progress, written by `claim_image_cases` once its
    /// checks passed and read by the submission for its case of image, the order of the graph
    /// giving the before and after.
    pub(crate) region: AtomicU32,
    /// The commands the images skipped at their encoding since the opening, by reason, in the
    /// order of `SkipReason::ALL`: `encode.skipped` of `gpu.status`.
    skipped: [AtomicU64; SkipReason::COUNT],
    /// What the card skipped of the image in progress, and the code of the command that said it,
    /// written by its submission: read by the taking back of its tapes (`shortfall`).
    fell_short: ShortfallWords,
    /// The kept forms the plan of the image in progress chose, in the order of submission,
    /// `gpu.kept.max_tapes` places reserved: one per part, never full. Emptied by the
    /// submission, or thrown by the next plan.
    pub(crate) kept: AtomicRefCell<Vec<KeptNote>>,
    /// The kept tapes encoded in an image instead of resubmitted since the opening:
    /// `encode.kept_reencoded` of `gpu.status`.
    kept_reencoded: AtomicU64,
    /// `encode.image_case_growth_refused` of `gpu.status`: the growths of the cases of image
    /// refused at the service point since the opening.
    image_case_growth_refused: AtomicU64,
    /// The native queues of the image in progress, by their rank, in the order of their
    /// submissions: written by the plan, read by the submission, which the graph orders after.
    native_order: [AtomicU8; QueueRole::COUNT],
    /// `encode.wait_cycles` of `gpu.status`: the images refused for a cycle of their waits.
    wait_cycles: AtomicU64,
    /// `encode.folded_wait_cycles` of `gpu.status`: the images refused for a cycle the folding
    /// of the queues alone makes.
    folded_wait_cycles: AtomicU64,
    /// Whether a cycle of waits was said in the journal since an image last passed its plan.
    cycle_said: AtomicBool,
    /// Whether the refusal of the image in progress was said by its plan already: the
    /// submission counts it without a second line.
    refusal_said: AtomicBool,
    /// The cuts owed to each native queue of the device (§3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`):
    /// in its twelve low bits, three per native queue, the sorts of the cuts no
    /// command of their sort followed in the lists that took their place in it; in its
    /// thirty-two high bits, the count of the lifts, wrapped, which every write that adds bits
    /// outside the publication of an image raises (the lift of a background batch, the giving
    /// back of a deposit refused). Written only by complete operations (`fetch_update`,
    /// `AcqRel`), read in `Acquire`. Never at the plan: always when a list takes its place in
    /// the order of its native queue (submitted or deposited), after it took it. Invariant:
    /// the images are planned in the order of their sends, one list of tapes lent at a time
    /// (`lend_image_tapes`), the plan of an image after the send of the one before.
    owed_cuts: AtomicU64,
    /// The word of the cuts owed the plan of the image in progress read, whole: its count of
    /// lifts is compared by its publications.
    owed_seen: AtomicU64,
    /// Per native queue, the sorts owed the plan of the image in progress read (the word, or the
    /// bits of the images deposited and not submitted), and those its lists leave owed: written
    /// by the plan, read by the submission, which the graph orders after.
    owed_read: [AtomicU8; QueueRole::COUNT],
    owed_out: [AtomicU8; QueueRole::COUNT],
    /// Per tape of the image in progress that enters its block, the sorts owed before it on its
    /// native queue, folded before the choice of the forms: one byte per place of a list of
    /// tapes, reserved at the opening, read again by the marks.
    tape_owed: Box<[AtomicU8]>,
    /// Whether the encoding of the image in progress panicked: written by its plan and its parts,
    /// said by the submission (`CardNode::lost_before`), which the graph orders after.
    pub(crate) panicked: AtomicBool,
    /// The region of the image whose lists leave now, `NO_REGION` for none: nothing proves its end
    /// meanwhile (`GpuDevice::prove_doubtful_regions`).
    pub(crate) leaving: AtomicU32,
    /// The panics the tests ask of the nodes of the card.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) asked_panics: AskedPanics,
    /// For the tests: called at the points of stop of the cuts owed.
    #[cfg(test)]
    pub(crate) owed_stop: AtomicRefCell<Option<OwedStopHook>>,
}

/// Fixed (structure): where the count of the lifts starts in the word of the cuts owed.
const LIFTS_SHIFT: u32 = 32;
/// Fixed (structure): the bits of the cuts owed in their word, three per native queue.
const OWED_BITS: u64 = (1 << (PassKinds::BITS * QueueRole::COUNT as u32)) - 1;
// The bits owed of every native queue hold under the count of the lifts.
const _: () = assert!(PassKinds::BITS * QueueRole::COUNT as u32 <= LIFTS_SHIFT);

/// Where the sorts owed to `queue` lie in the word of the cuts owed.
fn owed_shift(queue: NativeQueue) -> u32 {
    queue.0.saturating_mul(PassKinds::BITS).min(LIFTS_SHIFT)
}

/// The sorts owed to `queue` in the word `word`.
fn owed_in_word(word: u64, queue: NativeQueue) -> PassKinds {
    let bits = (word & OWED_BITS) >> owed_shift(queue);
    PassKinds::of_bits(u8::try_from(bits & u64::from(PassKinds::ALL.bits())).unwrap_or(0))
}

/// For the tests: the points where a write or a reading of the cuts owed stops.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OwedStop {
    /// Between the place a list took and its publication: after the `Ok` of its submission, or
    /// after its deposit entered its queue.
    BeforePublication,
    /// In a drain, a deposit of image refused: its bits given back, before its count goes down.
    BeforeCountDown,
    /// The same, after its count went down.
    AfterCountDown,
    /// In a background batch, after its count went up, before its lift.
    BeforeLift,
    /// In a reading, between the cases of the deposits and the word.
    BeforeWord,
}

/// For the tests: what a point of stop of the cuts owed calls, with the device and the queue.
#[cfg(test)]
pub(crate) type OwedStopHook = fn(&GpuDevice, NativeQueue, OwedStop);

impl core::fmt::Debug for ImageWork {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ImageWork")
            .field("tape_places", &self.tape_places)
            .field("max_per_queue", &self.max_per_queue)
            .finish_non_exhaustive()
    }
}

impl ImageWork {
    /// The work of a device opened with `device_options`, on `natives` native queues.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a value of `device_options` outside its range, or places
    /// of reserves that `DeviceOptions::image_case_bound` refuses.
    pub(crate) fn new(device_options: &DeviceOptions, natives: u32) -> Result<Self, GpuError> {
        let case_bound = device_options.image_case_bound()?.get();
        let options = &device_options.tapes;
        let per_image = within(
            GpuTapeSettings::TAPES_PER_IMAGE,
            GpuTapeSettings::TAPES_PER_IMAGE_RANGE,
            options.tape.tapes_per_image,
        )?;
        let growth = options.sizes()?.growth_factor;
        let max_per_queue = options.max_per_queue()?.get();
        let image_cases = options.image_cases()?.get();
        let places = widen(max_per_queue);
        let kept_places = widen(options.kept_tapes()?);
        let tape_places = usize::try_from(per_image.saturating_mul(growth)).unwrap_or(usize::MAX);
        let entry_places = declared_entry_places(device_options)?;
        Ok(Self {
            tapes: AtomicRefCell::new(None),
            tape_places,
            blocks: BlockOutput::with_capacity(
                max_per_queue.saturating_add(natives),
                ImageBlock::empty,
            ),
            lists: (0..natives)
                .map(|_| {
                    AtomicRefCell::new(
                        BatchList::with_places(places, kept_places).declaring(entry_places),
                    )
                })
                .collect(),
            refused: AtomicBool::new(false),
            refusal: AtomicRefCell::new(None),
            refused_images: AtomicU64::new(0),
            max_per_queue,
            case_bound,
            image_cases,
            last_parts: AtomicU32::new(image_cases),
            reserved_parts: AtomicU32::new(image_cases),
            starts: (0..=natives).map(|_| AtomicU32::new(0)).collect(),
            min_block_words: AtomicU32::new(options.encode.min_block_words),
            region: AtomicU32::new(0),
            skipped: core::array::from_fn(|_| AtomicU64::new(0)),
            fell_short: ShortfallWords::whole(),
            kept: AtomicRefCell::new(Vec::with_capacity(kept_places)),
            kept_reencoded: AtomicU64::new(0),
            image_case_growth_refused: AtomicU64::new(0),
            // Before the first plan: the native queues by their rank, none past them.
            native_order: core::array::from_fn(|rank| {
                AtomicU8::new(
                    u8::try_from(rank)
                        .ok()
                        .filter(|_| rank < widen(natives))
                        .unwrap_or(u8::MAX),
                )
            }),
            wait_cycles: AtomicU64::new(0),
            folded_wait_cycles: AtomicU64::new(0),
            cycle_said: AtomicBool::new(false),
            refusal_said: AtomicBool::new(false),
            owed_cuts: AtomicU64::new(0),
            owed_seen: AtomicU64::new(0),
            owed_read: core::array::from_fn(|_| AtomicU8::new(0)),
            owed_out: core::array::from_fn(|_| AtomicU8::new(0)),
            tape_owed: (0..tape_places).map(|_| AtomicU8::new(0)).collect(),
            panicked: AtomicBool::new(false),
            leaving: AtomicU32::new(crate::submit::NO_REGION),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            asked_panics: AskedPanics::default(),
            #[cfg(test)]
            owed_stop: AtomicRefCell::new(None),
        })
    }

    /// For the tests: calls the hook of the points of stop of the cuts owed, if one is set.
    #[cfg(test)]
    pub(crate) fn stop_owed(&self, device: &GpuDevice, queue: NativeQueue, stop: OwedStop) {
        let hook = self.owed_stop.try_borrow().ok().and_then(|hook| *hook);
        if let Some(hook) = hook {
            hook(device, queue, stop);
        }
    }

    /// The sorts owed to `queue` now, read in the order that loses no cut
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9, order (3)): the bits of the images deposited on it and not submitted first, then the
    /// word (`Acquire`). What a background batch reads at its encoding; it never erases anything.
    pub(crate) fn owed_now(&self, device: &GpuDevice, queue: NativeQueue) -> PassKinds {
        let deposited = device.owed_in_deposits(queue);
        #[cfg(test)]
        self.stop_owed(device, queue, OwedStop::BeforeWord);
        deposited.with(owed_in_word(self.owed_cuts.load(Ordering::Acquire), queue))
    }

    /// The sorts owed to each of the first `natives` native queues, as the plan of an image reads
    /// them once, before the choice of the forms: the bits of the images deposited and not
    /// submitted of every queue, then the word (`Acquire`), kept whole and per queue for the
    /// publications of the image.
    fn read_owed(&self, device: &GpuDevice, natives: usize) -> [PassKinds; QueueRole::COUNT] {
        let mut owed = [PassKinds::NONE; QueueRole::COUNT];
        for (rank, owed) in owed.iter_mut().enumerate().take(natives) {
            *owed = device.owed_in_deposits(queue_at(rank));
        }
        #[cfg(test)]
        self.stop_owed(device, queue_at(0), OwedStop::BeforeWord);
        let seen = self.owed_cuts.load(Ordering::Acquire);
        // Relaxed: read by the submission of this image, which the graph orders after.
        self.owed_seen.store(seen, Ordering::Relaxed);
        for (rank, (owed, read)) in owed.iter_mut().zip(&self.owed_read).enumerate() {
            *owed = owed.with(owed_in_word(seen, queue_at(rank)));
            read.store(owed.bits(), Ordering::Relaxed);
        }
        owed
    }

    /// The sorts owed to `queue` the plan of the image in progress read: what a deposit of its
    /// list keeps in its case.
    pub(crate) fn owed_read_of(&self, queue: NativeQueue) -> PassKinds {
        self.owed_read
            .get(widen(queue.0))
            // Relaxed: written by the plan, which the graph orders before the submission.
            .map_or(PassKinds::NONE, |read| {
                PassKinds::of_bits(read.load(Ordering::Relaxed))
            })
    }

    /// Publishes the cuts the list of `queue` of the image in progress leaves owed, once the list
    /// took its place in its queue (submitted, or its deposit in the queue of deposits), by one
    /// complete operation (`AcqRel`): when the count of the lifts is still the one the plan read,
    /// the bits the plan read are erased and those the list leaves added; otherwise those are
    /// added alone, nothing erased (a cut too many at worst, never one lost).
    pub(crate) fn publish_owed(&self, queue: NativeQueue) {
        let rank = widen(queue.0);
        let (Some(read), Some(out)) = (self.owed_read.get(rank), self.owed_out.get(rank)) else {
            return;
        };
        let shift = owed_shift(queue);
        // Relaxed: written by the plan, which the graph orders before the submission.
        let read = u64::from(read.load(Ordering::Relaxed)) << shift;
        let out = u64::from(out.load(Ordering::Relaxed)) << shift;
        let seen = self.owed_seen.load(Ordering::Relaxed) >> LIFTS_SHIFT;
        self.owed_cuts
            .update(Ordering::AcqRel, Ordering::Acquire, |word| {
                let kept = if word >> LIFTS_SHIFT == seen {
                    word & !read
                } else {
                    word
                };
                kept | out
            });
    }

    /// Adds `owed` to the cuts owed to `queue` outside the publication of an image (the lift of a
    /// background batch as it enters the queue of deposits, the giving back of a deposit of image
    /// refused at its drain), by one complete operation (`AcqRel`) that raises the count of the
    /// lifts, wrapped; nothing for no sort.
    pub(crate) fn lift_owed(&self, queue: NativeQueue, owed: PassKinds) {
        if owed.is_empty() {
            return;
        }
        let bits = u64::from(owed.bits()) << owed_shift(queue);
        self.owed_cuts
            .update(Ordering::AcqRel, Ordering::Acquire, |word| {
                let lifts = (word >> LIFTS_SHIFT).wrapping_add(1) << LIFTS_SHIFT;
                lifts | (word & OWED_BITS) | bits
            });
    }

    /// For the tests: the sorts owed to `queue` in the word, the deposits apart.
    #[cfg(test)]
    pub(crate) fn owed_in_the_word(&self, queue: NativeQueue) -> PassKinds {
        owed_in_word(self.owed_cuts.load(Ordering::Acquire), queue)
    }

    /// The sorts owed before the tape of rank `rank` of the image in progress, as the fold before
    /// the choice of the forms left them; every sort for a rank past the places, a cut too many
    /// and never one lost.
    fn tape_owed(&self, rank: usize) -> PassKinds {
        self.tape_owed
            .get(rank)
            // Relaxed: written and read by the plan alone.
            .map_or(PassKinds::ALL, |owed| {
                PassKinds::of_bits(owed.load(Ordering::Relaxed))
            })
    }

    /// The fold of the cuts owed of the image in progress
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9), before the choice of the forms, without allocation: the tapes that enter folded per
    /// logical queue into the sorts they serve and owe, the groups composed in the order of each
    /// native queue from the sorts `owed` the plan read, then one byte per tape that enters, the
    /// sorts owed before it; the sorts each native queue leaves owed kept for the publications. A
    /// kept tape folds as its tape, chosen or not.
    fn fold_owed(
        &self,
        tapes: &[ImageTape],
        order: &ImageOrder,
        owed: &[PassKinds; QueueRole::COUNT],
        natives: usize,
    ) {
        let entering = |tape: &ImageTape| {
            let command = tape.command();
            (command.words() > 0 && enters(command))
                .then(|| (command.header().queue.rank(), command.kinds()))
        };
        // Per logical queue, what its tapes that enter serve and owe, composed.
        let mut folded = [(PassKinds::NONE, PassKinds::NONE); QueueRole::COUNT];
        for (role, (serves, owes)) in tapes.iter().filter_map(entering) {
            if let Some((all_serve, all_owe)) = folded.get_mut(role) {
                *all_owe = all_owe.followed_by(serves, owes);
                *all_serve = all_serve.with(serves);
            }
        }
        // Per logical queue, the sorts owed before its group, in the order of its native queue.
        let mut running = [PassKinds::NONE; QueueRole::COUNT];
        for (native, (owed, out)) in owed.iter().zip(&self.owed_out).enumerate() {
            let mut debt = *owed;
            if native < natives {
                for role in order.groups_of(native) {
                    let role = usize::from(*role);
                    if let (Some(before), Some((serves, owes))) =
                        (running.get_mut(role), folded.get(role))
                    {
                        *before = debt;
                        debt = debt.followed_by(*serves, *owes);
                    }
                }
            }
            // Relaxed: read by the submission of this image, which the graph orders after.
            out.store(debt.bits(), Ordering::Relaxed);
        }
        for (tape, place) in tapes.iter().zip(self.tape_owed.iter()) {
            let before = entering(tape).map_or(PassKinds::NONE, |(role, (serves, owes))| {
                running.get_mut(role).map_or(PassKinds::NONE, |debt| {
                    let before = *debt;
                    *debt = before.followed_by(serves, owes);
                    before
                })
            });
            // Relaxed: written and read by the plan alone.
            place.store(before.bits(), Ordering::Relaxed);
        }
    }

    /// The kept tapes encoded in an image instead of resubmitted since the opening.
    pub(crate) fn kept_reencoded(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.kept_reencoded.load(Ordering::Relaxed)
    }

    /// Counts a growth of the cases of image the realization refused at the service point, and
    /// says it in the journal, channel `gpu`: once per note, the realization trying it again
    /// only once something changed.
    pub(crate) fn say_growth_refused(&self, refusal: GrowthRefusal) {
        // Relaxed: a count shown, never a proof.
        self.image_case_growth_refused
            .fetch_add(1, Ordering::Relaxed);
        journal!(
            warn,
            GPU_CHANNEL,
            "the reserves of image of {} parts were refused at the service point ({}); the next images take the parts reserved",
            refusal.wanted,
            refusal.error.code()
        );
    }

    /// The growths of the cases of image refused at the service point since the opening.
    pub(crate) fn image_case_growth_refused(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.image_case_growth_refused.load(Ordering::Relaxed)
    }

    /// The images refused since the opening for a cycle of the waits of this image.
    pub(crate) fn wait_cycles(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.wait_cycles.load(Ordering::Relaxed)
    }

    /// The images refused since the opening for a cycle the folding of the queues alone makes.
    pub(crate) fn folded_wait_cycles(&self) -> u64 {
        // Relaxed: a count shown, never a proof.
        self.folded_wait_cycles.load(Ordering::Relaxed)
    }

    /// The native queues of the image in progress, by their rank, in the order of their
    /// submissions.
    pub(crate) fn native_order(&self) -> [u8; QueueRole::COUNT] {
        // Relaxed: written by the plan, which the graph orders before the submission.
        core::array::from_fn(|place| {
            self.native_order
                .get(place)
                .map_or(u8::MAX, |rank| rank.load(Ordering::Relaxed))
        })
    }

    /// Refuses the image in progress for `cycle`, never encoded: counted, and said once in the
    /// journal until an image passes its plan.
    fn refuse_cycle(&self, cycle: WaitCycle) {
        let (count, what) = match cycle {
            WaitCycle::OfTheImage => (
                &self.wait_cycles,
                "a cycle of waits between the queues of an image",
            ),
            WaitCycle::OfTheFolding => (
                &self.folded_wait_cycles,
                "a cycle of waits made by the folding of the queues",
            ),
        };
        // Relaxed: a count shown, never a proof.
        let refused = count.fetch_add(1, Ordering::Relaxed) + 1;
        let error = GpuError::UsageMismatch { what };
        self.refuse(error.code());
        // Relaxed: read by the submission after the plan, which the graph orders.
        self.refusal_said.store(true, Ordering::Relaxed);
        if !self.cycle_said.swap(true, Ordering::Relaxed) {
            journal!(
                warn,
                GPU_CHANNEL,
                "an image refused by {}: {}, never encoded ({} since the opening); said once until an image passes",
                error.code(),
                what,
                refused
            );
        }
    }

    /// Puts each kept form of `notes` into the list of its queue, then discards the lists:
    /// each epoch token given back, as for a batch not submitted. A note whose list is
    /// borrowed stays, for the next plan.
    pub(crate) fn throw_kept(&self, device: &GpuDevice, notes: &mut Vec<KeptNote>) {
        if notes.is_empty() {
            return;
        }
        notes.retain(|note| !self.throw_note(device, note));
        for cell in &self.lists {
            if let Ok(mut list) = cell.try_borrow_mut() {
                self.discard_list(device, &mut list);
            }
        }
    }

    /// Puts the kept form of `note` into the list of its queue, to be discarded with it; a
    /// full list is discarded first. `false` when the list is borrowed: nothing done.
    fn throw_note(&self, device: &GpuDevice, note: &KeptNote) -> bool {
        let Some(cell) = self.lists.get(widen(note.queue.0)) else {
            return true;
        };
        let Ok(mut list) = cell.try_borrow_mut() else {
            return false;
        };
        // By its slot: a round that never reached its submission may have let its tape go.
        let form = KeptBatch::new(note.slot, note.queue);
        self.push_kept_or_discard(device, &mut list, &form, None);
        true
    }

    /// Pushes `batch` into `list`. A full list is first noted as the refusal `full` of the
    /// image when given, then discarded, and takes it empty.
    pub(crate) fn push_or_discard(
        &self,
        device: &GpuDevice,
        list: &mut BatchList,
        batch: NativeBatch,
        full: Option<ErrorCode>,
    ) {
        if let Err(batch) = list.push(batch) {
            self.discard_full(device, list, full);
            let _ = list.push(batch);
        }
    }

    /// Pushes the kept form `form` into `list`, as `push_or_discard` pushes a batch: an empty
    /// list takes it, its entries holding every part.
    pub(crate) fn push_kept_or_discard(
        &self,
        device: &GpuDevice,
        list: &mut BatchList,
        form: &KeptBatch,
        full: Option<ErrorCode>,
    ) {
        if list.push_kept(form).is_err() {
            self.discard_full(device, list, full);
            let _ = list.push_kept(form);
        }
    }

    /// Discards the full `list`, first noted as the refusal `full` of the image when given.
    fn discard_full(&self, device: &GpuDevice, list: &mut BatchList, full: Option<ErrorCode>) {
        if let Some(code) = full {
            self.refuse(code);
        }
        self.discard_list(device, list);
    }

    /// Marks the image in progress refused by `code` (see `refused`), its first code kept for
    /// the journal.
    pub(crate) fn refuse(&self, code: ErrorCode) {
        // Relaxed: read by the submission after the node, which the graph orders.
        self.refused.store(true, Ordering::Relaxed);
        if let Ok(mut first) = self.refusal.try_borrow_mut() {
            first.get_or_insert(code);
        }
    }

    /// Whether the image in progress is refused.
    pub(crate) fn is_refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed)
    }

    /// Counts the image in progress refused and says it in the journal, channel `gpu`, unless
    /// its plan said it already.
    pub(crate) fn say_refused(&self) {
        let code = self
            .refusal
            .try_borrow_mut()
            .ok()
            .and_then(|mut first| first.take())
            .unwrap_or(codes::USAGE_MISMATCH);
        let count = self.refused_images.fetch_add(1, Ordering::Relaxed) + 1;
        // Relaxed: written by the plan, which the graph orders before.
        if self.refusal_said.load(Ordering::Relaxed) {
            return;
        }
        journal!(
            warn,
            GPU_CHANNEL,
            "an image refused by {}: what it had neither submitted nor deposited was discarded, the lists of its other queues already submitted or deposited run ({} images refused since the opening)",
            code,
            count
        );
    }

    /// Adds the commands an image skipped, by reason, to the counts since the opening, and notes
    /// what they lack to the image, with their code: one atomic addition per reason that skipped
    /// any, one atomic store.
    pub(crate) fn count_skipped(&self, report: &EncodeReport) {
        let skipped = &report.skipped;
        for (count, more) in self.skipped.iter().zip(skipped) {
            if *more > 0 {
                // Relaxed: a count shown, never a proof.
                count.fetch_add(u64::from(*more), Ordering::Relaxed);
            }
        }
        self.fell_short.write(ImageShortfall::of(report));
    }

    /// What the card was not given of the image submitted last, and the code that says it when one
    /// does; `None` for an image given whole. Read after its submission, in its own graph. Two
    /// atomic loads for an image given whole.
    pub(crate) fn shortfall(&self) -> Option<(ImageShortfall, Option<ErrorCode>)> {
        if self.is_refused() {
            return Some((ImageShortfall::Refused, None));
        }
        let shortfall = self.fell_short.read()?;
        Some((shortfall, self.fell_short.take_code()))
    }

    /// The commands the images skipped at their encoding since the opening, by reason, in the
    /// order of `SkipReason::ALL`.
    pub(crate) fn skipped(&self) -> [u64; SkipReason::COUNT] {
        // Relaxed: a count shown, never a proof.
        core::array::from_fn(|reason| {
            self.skipped
                .get(reason)
                .map_or(0, |count| count.load(Ordering::Relaxed))
        })
    }

    /// Counts an image whose deposited batches the submission refused by `code`, and says it
    /// in the journal, channel `gpu`: its batches were discarded, its case says it refused.
    pub(crate) fn say_deposit_refused(&self, code: ErrorCode) {
        let count = self.refused_images.fetch_add(1, Ordering::Relaxed) + 1;
        journal!(
            warn,
            GPU_CHANNEL,
            "the deposited batches of an image refused by {}: discarded ({} images refused since the opening)",
            code,
            count
        );
    }

    /// The tapes lent, borrowed for reading by the plan or by a part; `None` when the cell is
    /// held (the image refused) or nothing is lent.
    pub(crate) fn lent(&self) -> Option<AtomicRef<'_, ImageTapes>> {
        let Ok(tapes) = self.tapes.try_borrow() else {
            self.refuse(codes::USAGE_MISMATCH);
            return None;
        };
        AtomicRef::filter_map(tapes, Option::as_ref)
    }

    /// The tapes lent, borrowed for the submission; `None` as for `lent`.
    pub(crate) fn lent_mut(&self) -> Option<AtomicRefMut<'_, ImageTapes>> {
        let Ok(tapes) = self.tapes.try_borrow_mut() else {
            self.refuse(codes::USAGE_MISMATCH);
            return None;
        };
        AtomicRefMut::filter_map(tapes, Option::as_mut)
    }

    /// Discards every batch of `list`, a fault of the device noted as the refusal of the image.
    pub(crate) fn discard_list(&self, device: &GpuDevice, list: &mut BatchList) {
        if list.holds_nothing() {
            return;
        }
        if let Err(error) = device.backend_ref().discard(list) {
            self.refuse(error.code());
        }
        device.serve_after_list(None);
    }

    /// Puts `batch` in the list of its queue to be discarded with it; a full list is discarded
    /// first.
    fn throw(&self, device: &GpuDevice, batch: NativeBatch) {
        let Some(cell) = self.lists.get(widen(batch.queue().0)) else {
            return;
        };
        let Ok(mut list) = cell.try_borrow_mut() else {
            // The batch stays with nobody to end it: the list is held by a fault of
            // construction, said by the refusal of the image.
            self.refuse(codes::USAGE_MISMATCH);
            drop(batch);
            return;
        };
        self.push_or_discard(device, &mut list, batch, None);
    }

    /// The plan of the encoding: throws what a round before left, orders the queues by the
    /// waits of this image (a cycle refuses the image, never encoded), reads the cuts owed to
    /// each native queue and folds them tape by tape, then shares the tapes in blocks queue by
    /// queue, the tapes of a native queue in the order of its groups, marks the tapes that begin
    /// with a cut, and starts the round. It writes no cut owed: the submission publishes them.
    /// The most blocks of a queue.
    fn plan(&self, device: &GpuDevice, participants: u32) -> u32 {
        // Relaxed: the plan runs before the parts and the submission, ordered by the graph.
        self.refused.store(false, Ordering::Relaxed);
        self.refusal_said.store(false, Ordering::Relaxed);
        if let Ok(mut first) = self.refusal.try_borrow_mut() {
            *first = None;
        }
        // A batch left filled in a case of the round before (an image refused, or a panic
        // between `encode` and `submit`): thrown, with what the list of its queue held.
        let mut thrown = false;
        for block in 0..self.blocks.cases() {
            match self.blocks.write(block, |case| case.take().0) {
                Ok(batch) if !batch.is_empty() => {
                    thrown = true;
                    self.throw(device, batch);
                }
                Ok(_) => {}
                Err(error) => {
                    self.refuse(error.code());
                    return 0;
                }
            }
        }
        // The kept forms a round before noted and no list received: thrown the same way.
        let Ok(mut notes) = self.kept.try_borrow_mut() else {
            self.refuse(codes::USAGE_MISMATCH);
            return 0;
        };
        self.throw_kept(device, &mut notes);
        if thrown {
            for cell in &self.lists {
                if let Ok(mut list) = cell.try_borrow_mut() {
                    self.discard_list(device, &mut list);
                }
            }
        }
        let Some(tapes) = self.lent() else {
            return 0;
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.asked_panics.play(CardStep::EncodePlan);
        let queues = device.queues();
        let natives = t3dd_base::saturated_u32(self.lists.len());
        let order = match ImageOrder::of(&tapes, queues, natives) {
            Ok(order) => order,
            Err(cycle) => {
                self.refuse_cycle(cycle);
                return 0;
            }
        };
        // Relaxed: a flag of the journal, read by the next plan alone.
        self.cycle_said.store(false, Ordering::Relaxed);
        for (kept, rank) in self.native_order.iter().zip(order.natives) {
            // Relaxed: read by the submission, which the graph orders after.
            kept.store(rank, Ordering::Relaxed);
        }
        // The cuts owed, read once, then folded tape by tape before the forms are chosen.
        let owed = self.read_owed(device, widen(natives));
        self.fold_owed(&tapes.tapes, &order, &owed, widen(natives));
        // The parts the plan wants, noted before their bringing down to the reserves taken, so
        // that the next image takes as many; a part past the reserves taken never exists:
        // workers come since the reservation help elsewhere in this image.
        let wanted = participants.clamp(1, self.max_per_queue.max(1));
        // Relaxed: read by `claim_image_cases` of the next image, which the graph orders after.
        self.last_parts.store(wanted, Ordering::Relaxed);
        // Relaxed: written by `claim_image_cases` before the image, which the graph orders.
        let workers = wanted
            .min(self.reserved_parts.load(Ordering::Relaxed))
            .max(1);
        // Per native queue, whether its groups are more than the parts: packed whole.
        let packed: [bool; QueueRole::COUNT] =
            core::array::from_fn(|native| order.groups_of(native).len() > widen(workers));
        // Three passes over the tapes in all: the forms chosen and the words to encode summed,
        // the blocks of every logical queue counted, then written.
        let role_words =
            self.choose_forms(device, &tapes.tapes, workers, &order, &packed, &mut notes);
        let words = role_words
            .iter()
            .fold(0_u64, |sum, more| sum.saturating_add(*more));
        // Relaxed: a value of a setting, read alone.
        let floor = self.min_block_words.load(Ordering::Relaxed);
        let target = block_target(words, workers, floor).unwrap_or(u64::MAX);
        let layout = Layout::new(&order, &role_words, workers, target, &packed);
        let shared = share(
            &tapes.tapes,
            device,
            natives,
            &layout.targets,
            |_, _, _, _| {},
            |_, _, _| {},
        );
        let (bases, counts) = layout.place(&order, &shared, natives);
        // The starts of the blocks of each queue, summed.
        let mut starts = [0_u32; QueueRole::COUNT];
        let mut total = 0_u32;
        for (queue, (count, start)) in counts.iter().zip(&mut starts).enumerate() {
            *start = total;
            if let Some(shared) = self.starts.get(queue).filter(|_| queue < widen(natives)) {
                shared.store(total, Ordering::Relaxed);
            }
            total = total.saturating_add(*count);
        }
        let most = counts.iter().copied().max().unwrap_or(0);
        if let Some(end) = self.starts.get(widen(natives)) {
            end.store(total, Ordering::Relaxed);
        }
        if let Err(error) = self.blocks.begin(total) {
            self.refuse(error.code());
            return 0;
        }
        for (native, (start, count)) in starts.iter().zip(&counts).enumerate() {
            for block in *start..start.saturating_add(*count) {
                if let Err(error) = self.blocks.write(block, |case| case.open(queue_at(native))) {
                    self.refuse(error.code());
                }
            }
        }
        // Each block's tapes written into its case, by logical queue, and each form chosen its
        // blocks before it, in the order of its native queue.
        let native_of =
            |role: usize| QueueRole::from_rank(role).map_or(0, |role| widen(queues.native(role).0));
        let block_of = |role: usize, local: u32| {
            let start = starts.get(native_of(role)).copied().unwrap_or(u32::MAX);
            let base = bases.get(role).copied().unwrap_or(u32::MAX);
            start.saturating_add(base).saturating_add(local)
        };
        let mut cursor = 0;
        share(
            &tapes.tapes,
            device,
            natives,
            &layout.targets,
            |role, local, first, last| {
                if let Err(error) = self
                    .blocks
                    .write(block_of(role, local), |case| case.hold(role, first, last))
                {
                    self.refuse(error.code());
                }
            },
            |role, rank, local| {
                while let Some(note) = notes.get_mut(cursor) {
                    cursor += 1;
                    if note.rank == rank {
                        note.before = bases.get(role).copied().unwrap_or(0).saturating_add(local);
                        break;
                    }
                }
            },
        );
        // The kept forms in the order of their native queue: by the blocks before them, then by
        // their group, then by their rank.
        let role_of = |rank: u32| {
            tapes
                .tapes
                .get(widen(rank))
                .map_or(0, |tape| tape.command().header().queue.rank())
        };
        notes.sort_unstable_by_key(|note| {
            let role = role_of(note.rank);
            (
                note.queue.0,
                note.before,
                order.place_of(native_of(role), role),
                note.rank,
            )
        });
        self.mark(
            device,
            &tapes.tapes,
            &order,
            &shared,
            (&starts, &counts),
            &block_of,
        );
        if self.is_refused() { 0 } else { most }
    }

    /// Writes, into the cases of the blocks of the round, their logical queues in the order of
    /// their groups and their marks: the first tape of each logical queue `order` marks, in the
    /// block that holds it, towards every sort; the first tape that enters each batch (the first
    /// of a block, or the first after a kept form resubmitted) towards the sorts owed before it,
    /// read in the byte the fold left
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
    /// §3.9), nothing folded again. A pass over the blocks and their tapes.
    fn mark(
        &self,
        device: &GpuDevice,
        tapes: &[ImageTape],
        order: &ImageOrder,
        shared: &[Shared; QueueRole::COUNT],
        (starts, counts): (&[u32; QueueRole::COUNT], &[u32; QueueRole::COUNT]),
        block_of: &impl Fn(usize, u32) -> u32,
    ) {
        for (native, (start, count)) in starts.iter().zip(counts).enumerate() {
            let groups = order.groups_of(native);
            for block in *start..start.saturating_add(*count) {
                let written = self.blocks.write(block, |case| {
                    let mut held = 0_u8;
                    for role in groups
                        .iter()
                        .filter(|role| case.mask & bit(usize::from(**role)) != 0)
                    {
                        if let Some(slot) = case.roles.get_mut(usize::from(held)) {
                            *slot = *role;
                            held += 1;
                        }
                        let role = usize::from(*role);
                        if order.marked & bit(role) == 0 {
                            continue;
                        }
                        if let Some(Some((local, rank))) =
                            shared.get(role).map(|shared| shared.first_in)
                            && block_of(role, local) == block
                        {
                            // At most a mark per logical queue: never full.
                            let _ = case.marks.add(rank, PassKinds::ALL);
                        }
                    }
                    case.role_count = held;
                    // The first tape that enters each batch of the block, in its order.
                    let (roles, spans) = (case.roles, case.spans);
                    let mut opens = true;
                    for role in roles.get(..usize::from(held)).unwrap_or(&[]) {
                        let role = usize::from(*role);
                        let (from, to) = spans.get(role).copied().unwrap_or((1, 0));
                        let spanned = tapes.get(widen(from)..=widen(to)).unwrap_or(&[]);
                        for (rank, tape) in (from..).zip(spanned) {
                            let command = tape.command();
                            if command.header().queue.rank() != role || command.words() == 0 {
                                continue;
                            }
                            if tape.resubmitted(device) {
                                opens = true;
                            } else if enters(command) {
                                if opens {
                                    // A mark at the head of each batch: never full.
                                    let _ = case.marks.add(rank, self.tape_owed(widen(rank)));
                                }
                                opens = false;
                            }
                        }
                    }
                });
                if let Err(error) = written {
                    self.refuse(error.code());
                }
            }
        }
    }

    /// The first pass of the plan over the kept tapes, in the order of submission: each asks its
    /// form when it is to ask; a form made is chosen, a closure of a block reserved from the
    /// budget (`gpu.pools.max_per_queue` − W') when it closes the current block of its group
    /// that holds tapes (or, its groups packed, may close the block of the group before it),
    /// then verified, and noted in `notes`; the others are encoded in their block and counted.
    /// The form of a tape that is to begin with a cut is not chosen at this image, by a folded
    /// wait or by a cut owed before it, which the fold read: a form takes no new cut. The service
    /// of the module asked once when a request entered. The words of the tapes to encode per
    /// logical queue, a form chosen counting for none.
    fn choose_forms(
        &self,
        device: &GpuDevice,
        tapes: &[ImageTape],
        workers: u32,
        order: &ImageOrder,
        packed: &[bool; QueueRole::COUNT],
        notes: &mut Vec<KeptNote>,
    ) -> [u64; QueueRole::COUNT] {
        let queues = device.queues();
        let mut closures = self.max_per_queue.saturating_sub(workers);
        // Per logical queue, whether its current block holds a tape, and whether it had any.
        let mut open = [false; QueueRole::COUNT];
        let mut started = [false; QueueRole::COUNT];
        // The logical queues whose first tape encoded is still to come, to begin with a cut.
        let mut to_mark = order.marked;
        let mut asked = false;
        let mut reencoded = 0_u64;
        let mut words = [0_u64; QueueRole::COUNT];
        for (rank, tape) in tapes.iter().enumerate() {
            let command = tape.command();
            if command.words() == 0 {
                continue;
            }
            let role = command.header().queue.rank();
            let queue = queues.native(command.header().queue);
            let (Some(open), Some(started), Some(words)) = (
                open.get_mut(role),
                started.get_mut(role),
                words.get_mut(role),
            ) else {
                continue;
            };
            if let ImageTape::Kept(kept) = tape {
                // Packed, its first form may close the block of the group before it.
                let first_of_packed = packed.get(widen(queue.0)).copied().unwrap_or(false)
                    && !*started
                    && order.place_of(widen(queue.0), role) > 0;
                // A tape to mark, by a folded wait or by a cut owed before it: the form is not
                // chosen, its part told so (a form takes no new cut).
                let mut none = 0;
                let owed = !self.tape_owed(rank).is_empty();
                let (closes, budget) = if to_mark & bit(role) != 0 || owed {
                    (true, &mut none)
                } else {
                    (*open || first_of_packed, &mut closures)
                };
                if let Some((part, slot)) = kept.choose(device, queue, closes, budget, &mut asked) {
                    let note = KeptNote {
                        queue,
                        part,
                        slot,
                        rank: t3dd_base::saturated_u32(rank),
                        before: 0,
                    };
                    if notes.len() < notes.capacity() {
                        notes.push(note);
                    } else {
                        // Never: a note per part, and the table has a place per part.
                        self.refuse(codes::TABLE_FULL);
                    }
                    *open = false;
                    *started = true;
                    continue;
                }
                reencoded += 1;
            }
            // Encoded in its block.
            *open = true;
            *started = true;
            if enters(command) {
                to_mark &= !bit(role);
            }
            *words = words.saturating_add(command.words());
        }
        if reencoded > 0 {
            // Relaxed: a count shown, never a proof.
            self.kept_reencoded.fetch_add(reencoded, Ordering::Relaxed);
        }
        if asked {
            device.ask_kept_service();
        }
        words
    }

    /// Encodes, for each part of `parts`, the block of that rank of each native queue: its
    /// tapes group by group, in the order of the image within a group, each that the plan
    /// marked beginning with a cut towards the sorts of its mark.
    fn encode_parts(&self, device: &GpuDevice, ctx: &TaskContext<'_>, parts: Range<u32>) {
        let Some(tapes) = self.lent() else {
            return;
        };
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        self.asked_panics.play(CardStep::Encode);
        // Relaxed: written by the claim of this image, which the graph orders before.
        let handles = device
            .handles()
            .of_image(self.region.load(Ordering::Relaxed));
        for part in parts {
            let ends = self.starts.iter().skip(1);
            for (start, end) in self.starts.iter().zip(ends) {
                // Relaxed: written by the plan, which the scheduler orders before the parts.
                let block = start.load(Ordering::Relaxed).saturating_add(part);
                if block >= end.load(Ordering::Relaxed) {
                    continue;
                }
                let written = self.blocks.write(block, |case| {
                    let first = widen(case.first);
                    let last = widen(case.last);
                    let mut run = ctx
                        .scratch()
                        .vec_with_capacity(last.saturating_sub(first).saturating_add(1));
                    let mut cuts = HeadCuts::NONE;
                    let encode = |run: &[&CommandTape], cuts: HeadCuts, case: &mut ImageBlock| {
                        let report =
                            device
                                .backend_ref()
                                .encode(run, &handles, part, cuts, &mut case.batch);
                        if report.refused.is_some() {
                            // Nothing encoded: the retry encodes them as the first time.
                            give_encoding_back(run);
                        }
                        add(&mut case.report, &report);
                    };
                    let (roles, spans, marks) = (case.roles, case.spans, case.marks);
                    // A mark waits for the next tape encoded: one of a tape not encoded moves on.
                    let mut pending = PassKinds::NONE;
                    // The tapes of each group of the block, in the order of the image, in one
                    // call: those of the other queues and the empty ones are passed over without
                    // cutting the run, which only a kept form resubmitted cuts (never in the
                    // middle of a block, which closes at each).
                    for role in roles.get(..usize::from(case.role_count)).unwrap_or(&[]) {
                        let role = usize::from(*role);
                        let (from, to) = spans.get(role).copied().unwrap_or((1, 0));
                        let held = tapes.tapes.get(widen(from)..=widen(to)).unwrap_or(&[]);
                        for (rank, image_tape) in (from..).zip(held) {
                            let tape = image_tape.command();
                            if tape.header().queue.rank() != role || tape.words() == 0 {
                                continue;
                            }
                            pending = pending.with(marks.after_of(rank).unwrap_or_default());
                            if image_tape.resubmitted(device) {
                                if !run.is_empty() {
                                    encode(&run, cuts, case);
                                    run.clear();
                                    cuts = HeadCuts::NONE;
                                }
                            } else if tape.header().region.lease().is_some() {
                                // The region of a lease is the background's alone: in every
                                // build, the tape is skipped and said.
                                skip_faulty(&mut case.report, tape, LEASE_IN_IMAGE);
                            } else if tape.take_encoding() {
                                // At most a mark per group and one at the head: never full.
                                let _ = cuts.add(t3dd_base::saturated_u32(run.len()), pending);
                                pending = PassKinds::NONE;
                                run.push(tape);
                            } else {
                                skip_faulty(&mut case.report, tape, ENCODED_AGAIN);
                            }
                        }
                    }
                    if !run.is_empty() {
                        encode(&run, cuts, case);
                    }
                });
                if let Err(error) = written {
                    self.refuse(error.code());
                }
            }
        }
    }
}

/// Whether `tape`, not resubmitted, is encoded in its block: it names no lease and was not
/// encoded already. What the plan reads to place a mark on it, before any part takes it.
fn enters(tape: &CommandTape) -> bool {
    tape.header().region.lease().is_none() && !tape.encoded_already()
}

/// A tape that writes a case of reading back and was encoded already: encoded again, it would
/// write a case its ring may have given to a new ticket.
pub(crate) const ENCODED_AGAIN: GpuError = GpuError::UsageMismatch {
    what: "a tape that reads back, encoded again",
};

/// A tape of the image that names the background region of a lease.
const LEASE_IN_IMAGE: GpuError = GpuError::UsageMismatch {
    what: "a tape of an image that names a background region",
};

/// Counts in `sum` the commands of `tape`, refused before the encoding by `refusal`: at fault.
fn skip_faulty(sum: &mut EncodeReport, tape: &CommandTape, refusal: GpuError) {
    sum.count_skips(SkipReason::Faulty, tape.commands(), refusal);
}

/// Adds what an encoding did to `sum`: the counts added, the first skip and the first refusal
/// kept.
pub(crate) fn add(sum: &mut EncodeReport, report: &EncodeReport) {
    sum.commands = sum.commands.saturating_add(report.commands);
    for (count, more) in sum.skipped.iter_mut().zip(report.skipped) {
        *count = count.saturating_add(more);
    }
    if sum.first_skip.is_none() {
        sum.first_skip = report.first_skip;
    }
    if sum.refused.is_none() {
        sum.refused = report.refused;
    }
}

/// The words a block aims at (§3.10 point 2): `total`, the words of the image to encode,
/// divided by `workers`, rounded up, never under `floor`; `None` when the image has no word to
/// encode.
fn block_target(total: u64, workers: u32, floor: u32) -> Option<u64> {
    (total > 0).then(|| {
        total
            .div_ceil(u64::from(workers.max(1)))
            .max(u64::from(floor))
    })
}

/// The sharing of one logical queue on the way: its blocks closed, the words of its current
/// block, the ranks of the first and of the last tape of that block, and what the plan reads of
/// it once shared.
#[derive(Clone, Copy, Default)]
struct Sharing {
    count: u32,
    words: u64,
    open: Option<(u32, u32)>,
    /// Whether a tape or a form of it came already.
    seen: bool,
    shared: Shared,
}

/// What the sharing of one logical queue gave.
#[derive(Clone, Copy, Debug, Default)]
struct Shared {
    /// Its blocks.
    count: u32,
    /// Whether its first tape is not a kept form resubmitted: its first block opens with it.
    leading: bool,
    /// Whether its last tape is in a block, not a kept form resubmitted: its last block stays
    /// open to the group after it, when packed with it.
    trailing: bool,
    /// Its block and the rank of its first tape encoded (`enters`), local to the logical
    /// queue: what a mark names.
    first_in: Option<(u32, u32)>,
}

/// How the tapes of each native queue are cut in blocks: per logical queue, the words a block
/// aims at, and per native queue whose groups are more than the parts, the pack of each group.
struct Layout {
    targets: [u64; QueueRole::COUNT],
    packs: [u8; QueueRole::COUNT],
    packed: [bool; QueueRole::COUNT],
}

impl Layout {
    /// The layout of an image of `words` per logical queue, in `workers` parts, a block aiming
    /// at `target` words: one group alone is cut as before; G groups under the parts give each
    /// group at least one block, the blocks left shared in proportion of their words; G groups
    /// past the parts are packed whole in at most `workers` blocks, in their order. Never more
    /// than `workers` blocks per native queue but the closures of the kept forms.
    fn new(
        order: &ImageOrder,
        words: &[u64; QueueRole::COUNT],
        workers: u32,
        target: u64,
        packed: &[bool; QueueRole::COUNT],
    ) -> Self {
        let mut layout = Self {
            targets: [target; QueueRole::COUNT],
            packs: [0; QueueRole::COUNT],
            packed: *packed,
        };
        let words_of = |role: u8| words.get(usize::from(role)).copied().unwrap_or(0);
        for native in 0..QueueRole::COUNT {
            let groups = order.groups_of(native);
            if groups.len() < GROUPS_APART {
                continue;
            }
            let all = groups
                .iter()
                .fold(0_u64, |sum, role| sum.saturating_add(words_of(*role)));
            if layout.packed.get(native).copied().unwrap_or(false) {
                // Whole groups: a pack closes once it holds its share of the words.
                let share = all.div_ceil(u64::from(workers.max(1))).max(1);
                let (mut pack, mut held) = (0_u8, 0_u64);
                for &byte in groups {
                    let role = usize::from(byte);
                    if let (Some(target), Some(slot)) =
                        (layout.targets.get_mut(role), layout.packs.get_mut(role))
                    {
                        *target = u64::MAX;
                        *slot = pack;
                    }
                    held = held.saturating_add(words_of(byte));
                    if held >= share {
                        pack = pack.saturating_add(1);
                        held = 0;
                    }
                }
            } else {
                let spare = u64::from(workers)
                    .saturating_sub(u64::try_from(groups.len()).unwrap_or(u64::MAX));
                for role in groups {
                    let held = words_of(*role);
                    let blocks = 1 + spare.saturating_mul(held).checked_div(all).unwrap_or(0);
                    if let Some(aim) = layout.targets.get_mut(usize::from(*role)) {
                        *aim = held.div_ceil(blocks).max(target);
                    }
                }
            }
        }
        layout
    }

    /// The first block of each logical queue in its native queue, and the blocks of each of the
    /// first `natives` native queues: the groups one after the other, two whole groups of one
    /// pack sharing the block where the first ends open and the second begins with a tape.
    fn place(
        &self,
        order: &ImageOrder,
        shared: &[Shared; QueueRole::COUNT],
        natives: u32,
    ) -> ([u32; QueueRole::COUNT], [u32; QueueRole::COUNT]) {
        let mut bases = [0_u32; QueueRole::COUNT];
        let mut counts = [0_u32; QueueRole::COUNT];
        for (native, count) in counts.iter_mut().enumerate().take(widen(natives)) {
            let packed = self.packed.get(native).copied().unwrap_or(false);
            let mut blocks = 0_u32;
            let mut before: Option<usize> = None;
            for role in order
                .groups_of(native)
                .iter()
                .map(|role| usize::from(*role))
            {
                let (Some(own), Some(base)) = (shared.get(role), bases.get_mut(role)) else {
                    continue;
                };
                let joined = packed
                    && own.leading
                    && before.is_some_and(|before| {
                        self.packs.get(before) == self.packs.get(role)
                            && shared.get(before).is_some_and(|before| before.trailing)
                    });
                *base = blocks.saturating_sub(u32::from(joined));
                blocks = base.saturating_add(own.count);
                before = Some(role);
            }
            *count = blocks;
        }
        (bases, counts)
    }
}

/// Shares the tapes of the first `natives` native queues in blocks (§3.10 point 3), every
/// logical queue in the same pass: the tapes of a logical queue, in the order of submission,
/// are added to its current block while it stays under its target. Calls `block` with the
/// logical queue, the rank of the block among its own, and the ranks of its first and of its
/// last tape; returns what each logical queue gave. A tape without a word enters no block. A
/// kept form resubmitted on the device enters none either: it closes the current block of its
/// logical queue, and `form` is called with the logical queue, the rank of its tape and the
/// blocks of that queue before it, in the order of submission. A tape that suspends its render
/// pass never ends a block, whatever its words: the tapes of one pass stay in one batch, where a
/// realization can go on in one pass (a pass left open costs no store and no load of its targets).
/// One pass over the tapes, no allocation.
fn share(
    tapes: &[ImageTape],
    device: &GpuDevice,
    natives: u32,
    targets: &[u64; QueueRole::COUNT],
    mut block: impl FnMut(usize, u32, u32, u32),
    mut form: impl FnMut(usize, u32, u32),
) -> [Shared; QueueRole::COUNT] {
    let queues = device.queues();
    let mut sharing = [Sharing::default(); QueueRole::COUNT];
    for (rank, image_tape) in tapes.iter().enumerate() {
        let tape = image_tape.command();
        let role = tape.header().queue;
        let (Some(on), Some(target)) = (sharing.get_mut(role.rank()), targets.get(role.rank()))
        else {
            continue;
        };
        if tape.words() == 0 || queues.native(role).0 >= natives {
            continue;
        }
        let rank = t3dd_base::saturated_u32(rank);
        if image_tape.resubmitted(device) {
            if let Some((first, last)) = on.open.take() {
                block(role.rank(), on.count, first, last);
                on.count += 1;
                on.words = 0;
            }
            on.seen = true;
            form(role.rank(), rank, on.count);
            on.shared.trailing = false;
            continue;
        }
        if !on.seen {
            on.seen = true;
            on.shared.leading = true;
        }
        if on.shared.first_in.is_none() && enters(tape) {
            on.shared.first_in = Some((on.count, rank));
        }
        on.shared.trailing = true;
        let (first, _) = on.open.unwrap_or((rank, rank));
        on.open = Some((first, rank));
        on.words = on.words.saturating_add(tape.words());
        if on.words >= *target && !tape.cuts_inside().suspends() {
            block(role.rank(), on.count, first, rank);
            on.count += 1;
            on.words = 0;
            on.open = None;
        }
    }
    let mut shared = [Shared::default(); QueueRole::COUNT];
    for (role, (on, out)) in sharing.iter_mut().zip(&mut shared).enumerate() {
        if let Some((first, last)) = on.open {
            block(role, on.count, first, last);
            on.count += 1;
        }
        *out = Shared {
            count: on.count,
            ..on.shared
        };
    }
    shared
}

/// The node that encodes the tapes of an image (§3.10, §13): its plan shares them in blocks,
/// queue by queue; its part of rank j encodes the block of rank j of each native queue. It holds
/// its device through the gate of the image only, for the time of its plan and of each part:
/// the gate closed, it does nothing. A panic of either loses the image and fails its run
/// (`gpu.node_panicked`).
#[derive(Debug)]
pub struct NativeEncodeTask {
    card: CardNode,
}

impl NativeEncodeTask {
    /// The encoding node of the device of `access`, off the image.
    pub fn new(access: &ImageAccess) -> Self {
        Self {
            card: CardNode::new("encoding", access),
        }
    }
}

impl FrameTask for NativeEncodeTask {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        let blocks = self
            .card
            .plan(&mut |device| device.image.plan(device, input.participants));
        WorkPlan { blocks, rows: None }
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        self.card
            .part(&mut |device| device.image.encode_parts(device, ctx, blocks.clone()));
        Ok(())
    }
}

impl GpuDevice {
    /// A list of the tapes of an image, its places and its waits reserved now: off the image,
    /// two allocations.
    pub fn new_image_tapes(&self) -> ImageTapes {
        ImageTapes {
            tapes: Vec::with_capacity(self.image.tape_places),
            waits: Box::new(ImageWaits::NONE),
            home: None,
        }
    }

    /// Lends `tapes` for the image about to be encoded, before its encoding node. Never waits,
    /// never allocates.
    ///
    /// # Errors
    ///
    /// The list itself when one is lent already or the cell is borrowed: a fault of
    /// construction the caller says; the image then has nothing to encode nor to submit.
    pub fn lend_image_tapes(&self, tapes: ImageTapes) -> Result<(), ImageTapes> {
        let Ok(mut lent) = self.image.tapes.try_borrow_mut() else {
            return Err(tapes);
        };
        if lent.is_some() {
            return Err(tapes);
        }
        *lent = Some(tapes);
        Ok(())
    }

    /// Takes back the tapes lent, after the submission of the image; `None` when nothing is
    /// lent or the cell is borrowed. Never waits, never allocates.
    pub fn take_back_image_tapes(&self) -> Option<ImageTapes> {
        self.image.tapes.try_borrow_mut().ok()?.take()
    }

    /// Takes back the tapes lent when their way back leads to `case`: a list of another case
    /// stays lent. Never waits, never allocates.
    pub(crate) fn take_back_image_tapes_of(&self, case: &Arc<SlotShared>) -> Option<ImageTapes> {
        self.take_back_image_tapes_if(|home| home.is(case))
    }

    /// Takes back the tapes lent when their case is gone (its graph dropped after an image
    /// ended by a fault): no image of that case can be in progress, and nobody else would take
    /// them back. Never waits, never allocates.
    pub(crate) fn take_back_orphan_image_tapes(&self) -> Option<ImageTapes> {
        self.take_back_image_tapes_if(|home| home.case().is_none())
    }

    /// Takes back the tapes lent by the case of an output, whichever, the image that lent them lost;
    /// a list lent by hand stays its owner's. Never waits, never allocates.
    pub(crate) fn take_back_image_tapes_of_a_case(&self) -> Option<ImageTapes> {
        self.take_back_image_tapes_if(|_| true)
    }

    /// Takes back the tapes lent when `home_says` holds of their way back.
    fn take_back_image_tapes_if(
        &self,
        home_says: impl FnOnce(&TapesHome) -> bool,
    ) -> Option<ImageTapes> {
        let mut lent = self.image.tapes.try_borrow_mut().ok()?;
        if lent.as_ref()?.home().is_some_and(home_says) {
            lent.take()
        } else {
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backend::submit::{BatchKind, BatchList, NativeBatch};
    use crate::handle_table::Resolved;
    use crate::memory::kinds::{BufferDesc, BufferUsage};
    use crate::model::handles::BufferId;
    use crate::readback::{ReadOutcome, ReadSource, ReadTicket, ReadbackRing};
    use crate::retire::tests::{buffer_desc, device, reference};
    use crate::settings::surface::SURFACE_MAX_LOWEST;
    use crate::settings::tape::{
        GpuPoolSettings, POOL_BACKGROUND_LOWEST, POOL_GROWTH_LOWEST, POOL_SPARE_LOWEST,
    };
    use crate::tape::format::{BufferRange, BufferRef, HandleKind, HandleWord};
    use crate::tape::recorder::{PassHeader, PassRegion};

    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_tasks::SchedulerConfig;
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    use crate::test_images::TestImages;

    /// The graph of the images of `device` on `frame` workers of frame and one of service, which
    /// never helps the frame: its encoding, then its submission when `submits`.
    pub(crate) fn images(device: &Arc<GpuDevice>, frame: u32, submits: bool) -> TestImages {
        let config = SchedulerConfig::for_tests(frame, 1);
        TestImages::new(device, &one_level_machine(TEST_CORES), &config, submits)
    }

    /// A buffer of `words` words of four bytes on `device`, a source and a target of copies.
    pub(crate) fn buffer(device: &GpuDevice, words: u64) -> BufferId {
        let desc = buffer_desc(words * 4);
        let desc = BufferDesc {
            usage: desc.usage.with(BufferUsage::COPY_SOURCE),
            ..desc
        };
        device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    }

    /// The words of `buffer` on `device`.
    pub(crate) fn words(device: &GpuDevice, buffer: BufferId) -> Vec<u32> {
        let word = HandleWord::of(HandleKind::Buffer, buffer.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live buffer");
        };
        let mut read = Vec::new();
        assert!(reference(device).read_content(slot, &mut |bytes| {
            read = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| u32::from_le_bytes(*word))
                .collect();
        }));
        read
    }

    #[test]
    fn a_block_is_encoded_in_one_call() {
        use crate::retire::tests::{device_counting_encodes, every_queue_native};

        let mut options = every_queue_native();
        // One block per queue: the floor of a block past every word of the image.
        options.tapes.encode.min_block_words = 1 << 20;
        let (device, encodes) = device_counting_encodes(&options);
        let device = Arc::new(device);
        let mut images = images(&device, 2, true);
        let (main_last, main_each) = (buffer(&device, 1), buffer(&device, 4));
        let (copy_last, copy_each) = (buffer(&device, 1), buffer(&device, 4));
        let empty = || ImageTape::Recorded(tape_on(&device, QueueRole::Main, 9, |_| {}));
        // The tapes of the main queue and of the copy queue alternate, with empty tapes between.
        assert_eq!(device.claim_image_cases(0), Ok(()));
        let mut tapes = Vec::new();
        for rank in 0..4 {
            let main = ranked_tape(&device, QueueRole::Main, rank, main_last, main_each);
            let copy = ranked_tape(&device, QueueRole::Copy, rank, copy_last, copy_each);
            tapes.extend([main, empty(), copy, empty()]);
        }
        lend_all(&device, tapes);
        encodes.store(0, Ordering::SeqCst);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        // One call per block, one block per queue; each queue ran its commands in their order.
        assert_eq!(encodes.load(Ordering::SeqCst), 2);
        assert_eq!(words(&device, main_each), [1, 2, 3, 4]);
        assert_eq!(words(&device, main_last), [4]);
        assert_eq!(words(&device, copy_each), [1, 2, 3, 4]);
        assert_eq!(words(&device, copy_last), [4]);
    }

    /// A tape on `role` of rank `rank`: it fills the whole of `last` with `rank` + 1, then the
    /// word `rank` of `each` with `rank` + 1.
    pub(crate) fn ranked_tape(
        device: &GpuDevice,
        role: QueueRole,
        rank: u32,
        last: BufferId,
        each: BufferId,
    ) -> ImageTape {
        ImageTape::Recorded(tape_on(device, role, rank + 1, |pass| {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(last),
                    offset: 0,
                    bytes: 4,
                },
                rank + 1,
            );
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(each),
                    offset: u64::from(rank) * 4,
                    bytes: 4,
                },
                rank + 1,
            );
        }))
    }

    /// Lends `count` ranked tapes of the main queue to `device`, filling `last` and `each`.
    pub(crate) fn lend_ranked(device: &GpuDevice, count: u32, last: BufferId, each: BufferId) {
        let tapes = (0..count)
            .map(|rank| ranked_tape(device, QueueRole::Main, rank, last, each))
            .collect();
        lend_all(device, tapes);
    }

    /// The blocks of the last round, with their first and last tapes.
    pub(crate) fn blocks_of(device: &GpuDevice) -> Vec<(u32, u32)> {
        device
            .image
            .blocks
            .read_in_order()
            .filter_map(|case| case.value().map(|block| (block.first, block.last)))
            .collect()
    }

    /// `options` with `image_cases` cases of image, the reservoirs and the surfaces at their
    /// lowest bounds, and `gpu.pools.max_per_queue` at its floor, the fewest places that hold
    /// them all: B is `image_cases`. The floor read from the refusal of
    /// `gpu.pools.max_per_queue` one place under it; any other answer is a fault of the test.
    pub(crate) fn at_the_case_floor(mut options: DeviceOptions, image_cases: u32) -> DeviceOptions {
        let pools = &mut options.tapes.pools;
        pools.spare = POOL_SPARE_LOWEST;
        pools.background = POOL_BACKGROUND_LOWEST;
        pools.max_growth_factor = POOL_GROWTH_LOWEST;
        pools.image_cases = image_cases;
        options.surfaces.surface.max = SURFACE_MAX_LOWEST;
        options.tapes.pools.max_per_queue = 1;
        let max_per_queue = GpuPoolSettings::MAX_PER_QUEUE.name();
        match options.image_case_bound() {
            Err(GpuError::SettingOutOfRange { key, lowest, .. }) if key == max_per_queue => {
                options.tapes.pools.max_per_queue = t3dd_base::saturated_u32_of(lowest);
            }
            other => panic!("one place is under the floor of {max_per_queue}: {other:?}"),
        }
        options
    }

    /// The images refused since the opening.
    pub(crate) fn refused_images(device: &GpuDevice) -> u64 {
        device.image.refused_images.load(Ordering::Relaxed)
    }

    #[test]
    fn parts_stay_under_max_per_queue() {
        // Reserves and participants both past `gpu.pools.max_per_queue`: the plan shares the
        // image in `max_per_queue` parts, never more.
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 2)));
        let most = device.image.max_per_queue;
        let past = most + 2;
        // `past` tapes per part: shared among `past` parts, a block would hold fewer, and the
        // blocks would pass `most`.
        let tapes = most * past;
        let (last, each) = (buffer(&device, 1), buffer(&device, u64::from(tapes)));
        lend_ranked(&device, tapes, last, each);
        // No floor of words: only the parts bound the blocks.
        device.image.min_block_words.store(1, Ordering::Relaxed);
        device.image.reserved_parts.store(past, Ordering::Relaxed);
        assert_eq!(
            device.image.plan(&device, past),
            most,
            "the blocks of the queue"
        );
        assert!(!device.image.is_refused());
        assert_eq!(
            device.image.last_parts.load(Ordering::Relaxed),
            most,
            "the parts the plan wanted"
        );
        assert_eq!(blocks_of(&device).len(), widen(most));
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn a_plan_never_passes_the_reserved_parts() {
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 4)));
        // The realization takes two parts: its other cases are not made yet.
        reference(&device).reserve_at_most(2);
        let (last, each) = (buffer(&device, 1), buffer(&device, 8));
        let mut images = images(&device, 4, true);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_ranked(&device, 8, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 0);
        assert_eq!(
            blocks_of(&device),
            [(0, 3), (4, 7)],
            "four workers, two parts reserved, two blocks"
        );
        assert_eq!(words(&device, each), [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_thin_image_does_not_narrow_the_next_ones() {
        let device = device(&at_the_case_floor(DeviceOptions::default(), 4));
        let (last, each) = (buffer(&device, 1), buffer(&device, 8));
        // One image at one participant, then three at four: each claimed before its plan.
        let mut parts = Vec::new();
        for participants in [1, 4, 4, 4] {
            assert_eq!(device.claim_image_cases(0), Ok(()));
            lend_ranked(&device, 8, last, each);
            parts.push(device.image.plan(&device, participants));
            assert!(device.take_back_image_tapes().is_some());
        }
        // The thin image takes one part; the next one, claimed with its plan, still one; then
        // as many as the workers.
        assert_eq!(parts, [1, 1, 4, 4]);
    }

    #[test]
    fn encode_blocks_follow_worker_count() {
        let device = device(&at_the_case_floor(DeviceOptions::default(), 64));
        let (last, each) = (buffer(&device, 1), buffer(&device, 12));
        lend_ranked(&device, 12, last, each);
        for (workers, expected) in [
            (1, &[(0, 11)][..]),
            (2, &[(0, 5), (6, 11)][..]),
            (3, &[(0, 3), (4, 7), (8, 11)][..]),
        ] {
            let parts = device.image.plan(&device, workers);
            assert_eq!(parts, workers);
            assert_eq!(blocks_of(&device), expected, "at {workers} workers");
        }
        // At 64 workers, one tape per block, in the order of submission, never past 64 parts.
        assert_eq!(device.image.plan(&device, 64), 12);
        let blocks = blocks_of(&device);
        assert_eq!(blocks.len(), 12);
        assert!(
            blocks
                .iter()
                .zip(0..)
                .all(|(block, rank)| *block == (rank, rank))
        );
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn a_borrowed_image_list_refuses_its_image() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let mut images = images(&device, 2, true);
        lend_ranked(&device, 2, last, each);
        let held = device
            .image
            .lists
            .first()
            .map(AtomicRefCell::try_borrow_mut);
        assert!(matches!(held, Some(Ok(_))));
        images.run();
        drop(held);
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 1, "the fault counted");
        assert_eq!(words(&device, each), [0, 0], "nothing submitted");
        let left = device
            .image
            .blocks
            .read_in_order()
            .filter(|case| case.value().is_some_and(|block| !block.batch.is_empty()))
            .count();
        assert!(left > 0, "the batches stayed in their cases");
        // The next image throws them, then submits its own.
        lend_ranked(&device, 2, last, each);
        images.run();
        assert!(device.take_back_image_tapes().is_some());
        assert_eq!(refused_images(&device), 1);
        assert_eq!(words(&device, each), [1, 2]);
        assert!(
            device
                .image
                .blocks
                .read_in_order()
                .all(|case| case.value().is_some_and(|block| block.batch.is_empty()))
        );
        // A kept form of the copy queue, noted at the plan of an image whose main list is
        // borrowed: put in the list of its queue and discarded, none left noted.
        let ImageTape::Recorded(copy) = ranked_tape(&device, QueueRole::Copy, 0, last, each) else {
            panic!("a recorded tape");
        };
        let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        lend_all(
            &device,
            vec![
                ranked_tape(&device, QueueRole::Main, 1, last, each),
                ImageTape::Kept(kept),
            ],
        );
        let held = device
            .image
            .lists
            .first()
            .map(AtomicRefCell::try_borrow_mut);
        assert!(matches!(held, Some(Ok(_))));
        images.run();
        drop(held);
        assert_eq!(refused_images(&device), 2, "the fault counted");
        let noted = device.image.kept.try_borrow().map(|notes| notes.len());
        assert_eq!(noted.ok(), Some(0), "no kept form left noted");
        drop(device.take_back_image_tapes());
    }

    #[test]
    fn an_unsubmitted_batch_is_discarded_in_its_image() {
        use crate::memory::kinds::DeviceObject;

        let device = Arc::new(device(&DeviceOptions::default()));
        let (last, each) = (buffer(&device, 1), buffer(&device, 2));
        let mut images = images(&device, 2, true);
        assert_eq!(device.claim_image_cases(0), Ok(()));
        lend_ranked(&device, 2, last, each);
        // The tapes kept borrowed for reading: the encoding runs, the submission cannot take
        // them, and the image is refused after its batches were encoded.
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        images.run();
        drop(held);
        assert_eq!(refused_images(&device), 1, "the fault counted");
        assert_eq!(words(&device, each), [0, 0], "nothing submitted");
        assert!(device.take_back_image_tapes().is_some());
        let left = |device: &GpuDevice| {
            device.image.lists.iter().any(|cell| {
                cell.try_borrow()
                    .map_or(true, |list| !list.as_slice().is_empty())
            }) || device
                .image
                .blocks
                .read_in_order()
                .any(|case| case.value().is_some_and(|block| !block.batch.is_empty()))
        };
        assert!(!left(&device), "no batch left after its image");
        // On the reference, which holds no epoch per batch, each case of a batch of images free.
        for queue in 0..device.queues().native_count() {
            assert_eq!(
                reference(&device).image_cases_taken(NativeQueue(queue)),
                0,
                "every case of the queue {queue} free"
            );
        }
        // Its batches discarded in the same image: their epoch closes, and the buffer they
        // named, destroyed, is given back by the service points that follow.
        assert_eq!(device.destroy(DeviceObject::Buffer(each)), Ok(()));
        let released: u32 = (0..3).map(|_| device.serve_objects().released).sum();
        assert_eq!(released, 1, "the buffer given back");
    }

    /// A tape that reads the word of `buffer` back into `ring`, and its ticket.
    pub(crate) fn read_word(
        device: &GpuDevice,
        ring: &ReadbackRing,
        buffer: BufferId,
    ) -> (CommandTape, ReadTicket) {
        let mut ticket = None;
        let tape = tape_on(device, QueueRole::Main, 1, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: 4,
            };
            ticket = pass.read_back(ring, ReadSource::Buffer(whole)).ok();
        });
        (tape, ticket.unwrap_or_else(|| panic!("a ticket")))
    }

    /// Lends `tapes` to `device` for its next image.
    pub(crate) fn lend(device: &GpuDevice, tapes: Vec<CommandTape>) {
        lend_all(device, tapes.into_iter().map(ImageTape::Recorded).collect());
    }

    /// Takes the tapes of the last image back, recorded ones in their order.
    pub(crate) fn taken_back(device: &GpuDevice) -> Vec<CommandTape> {
        let mut tapes = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes given back"));
        tapes
            .drain()
            .filter_map(|tape| match tape {
                ImageTape::Recorded(tape) => Some(tape),
                ImageTape::Kept(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_kept_tape_gets_its_form_at_the_service_point() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let target = buffer(&device, 1);
        let fill = tape_on(&device, QueueRole::Main, 1, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(target),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, 1);
        });
        let kept = fill.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        lend_all(&device, vec![ImageTape::Kept(kept)]);
        let mut images = images(&device, 1, true);
        // Image 1: no form yet; the plan asks it.
        images.run();
        let mut tapes = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes given back"));
        assert_eq!(words(&device, target), [1], "the tape encoded in the image");
        let has_form = |tapes: &ImageTapes| {
            tapes.tapes.iter().any(|tape| match tape {
                ImageTape::Kept(kept) => kept.form_guard().is_some(),
                ImageTape::Recorded(_) => false,
            })
        };
        assert!(!has_form(&tapes), "no form made in the image");
        assert_eq!(device.image.kept_reencoded(), 1, "encoded, counted");
        // The service point makes it.
        device.serve_kept_forms();
        assert!(has_form(&tapes), "the form made at the service point");
        // Image 2: a recorded tape sets the target to 0, then the form runs after it.
        let zero = tape_on(&device, QueueRole::Main, 1, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(target),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, 0);
        });
        let kept = tapes.drain().find_map(|tape| match tape {
            ImageTape::Kept(kept) => Some(kept),
            ImageTape::Recorded(_) => None,
        });
        lend_all(
            &device,
            vec![
                ImageTape::Recorded(zero),
                ImageTape::Kept(kept.unwrap_or_else(|| panic!("the kept tape"))),
            ],
        );
        images.run();
        assert_eq!(words(&device, target), [1], "the form ran after the tape");
        assert_eq!(blocks_of(&device), [(0, 0)], "no block carries the form");
        assert_eq!(
            device.image.kept_reencoded(),
            1,
            "resubmitted, not encoded again"
        );
        assert_eq!(refused_images(&device), 0);
        drop(taken_back(&device));
    }

    /// A tape of the main queue that fills the word of `buffer` with `value`.
    pub(crate) fn fill_word(device: &GpuDevice, buffer: BufferId, value: u32) -> CommandTape {
        tape_on(device, QueueRole::Main, 1, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(buffer),
                offset: 0,
                bytes: 4,
            };
            pass.fill_buffer(whole, value);
        })
    }

    /// A kept tape of the main queue that copies the word of `from` into `to`, its form made.
    pub(crate) fn kept_copy_word(device: &GpuDevice, from: BufferId, to: BufferId) -> KeptTape {
        kept_with_form(
            device,
            tape_on(device, QueueRole::Main, 1, |pass| {
                copy_word(pass, from, to);
            }),
        )
    }

    /// As [`kept_copy_word`], the tape pushing data too, in the region of its image.
    pub(crate) fn kept_copy_pushing(device: &GpuDevice, from: BufferId, to: BufferId) -> KeptTape {
        let header = PassHeader::main(1, PassRegion::image(0));
        kept_with_form(
            device,
            copy_tape(device, &header, |pass| {
                assert_eq!(pass.push_data(&[7; 16]), Ok(()));
                copy_word(pass, from, to);
            }),
        )
    }

    /// Records the copy of the word of `from` into `to`.
    fn copy_word(pass: &mut crate::tape::recorder::PassRecorder<'_>, from: BufferId, to: BufferId) {
        pass.copy_buffer(&crate::tape::format::BufferCopy {
            from: BufferRange {
                buffer: BufferRef::Buffer(from),
                offset: 0,
                bytes: 4,
            },
            to,
            to_offset: 0,
        });
    }

    /// `tape` kept, its form made.
    fn kept_with_form(device: &GpuDevice, tape: CommandTape) -> KeptTape {
        let kept = tape.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "its form made");
        kept
    }

    /// Lends `tapes` to `device`, in their order.
    pub(crate) fn lend_all(device: &GpuDevice, tapes: Vec<ImageTape>) {
        let mut lent = device.new_image_tapes();
        for tape in tapes {
            assert!(lent.push(tape).is_ok());
        }
        assert!(device.lend_image_tapes(lent).is_ok());
    }

    #[test]
    fn a_queue_says_what_was_submitted() {
        use crate::commands::memory::queue_list_of;

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let said = |device: &GpuDevice| {
            queue_list_of(device)
                .queues
                .iter()
                .find(|line| line.role == QueueRole::Main.as_str())
                .map(|line| line.submitted)
        };
        assert_eq!(said(&device), Some(0), "nothing submitted yet");
        let x = buffer(&device, 1);
        lend_all(&device, vec![ImageTape::Recorded(fill_word(&device, x, 1))]);
        let mut images = images(&device, 1, true);
        images.run();
        assert_eq!(refused_images(&device), 0);
        let submitted = device.last_submitted(main);
        assert_ne!(submitted, 0);
        assert_eq!(said(&device), Some(submitted), "the value of the image");
        drop(taken_back(&device));
    }

    #[test]
    fn a_kept_form_keeps_its_place_in_its_queue() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        let kept = kept_copy_word(&device, x, y);
        lend_all(
            &device,
            vec![
                ImageTape::Recorded(fill_word(&device, x, 1)),
                ImageTape::Kept(kept),
                ImageTape::Recorded(fill_word(&device, x, 2)),
            ],
        );
        let mut images = images(&device, 2, true);
        let before = device.last_submitted(main);
        images.run();
        assert_eq!(refused_images(&device), 0);
        // The count first: a form sent apart, before or after its neighbours, is one
        // submission too many even when the order holds.
        assert_eq!(
            device.last_submitted(main),
            before + 1,
            "one submission on the queue"
        );
        assert_eq!(words(&device, y), [1], "the form ran between the two fills");
        assert_eq!(words(&device, x), [2]);
        assert_eq!(device.image.kept_reencoded(), 0, "resubmitted");
        drop(taken_back(&device));
    }

    /// Takes the tapes of the last image back: its kept tape.
    pub(crate) fn kept_back(device: &GpuDevice) -> KeptTape {
        device
            .take_back_image_tapes()
            .and_then(|mut tapes| {
                tapes.drain().find_map(|tape| match tape {
                    ImageTape::Kept(kept) => Some(kept),
                    ImageTape::Recorded(_) => None,
                })
            })
            .unwrap_or_else(|| panic!("the kept tape given back"))
    }

    #[test]
    fn a_form_retired_after_the_plan_still_runs_in_its_image() {
        use crate::memory::kinds::DeviceObject;

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let realization = reference(&device);
        let mut encoding = images(&device, 2, false);
        let mut image = |tapes: Vec<ImageTape>| {
            lend_all(&device, tapes);
            encoding.run();
        };
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        image(vec![ImageTape::Recorded(fill_word(&device, x, 1))]);
        device.submit_image(None);
        drop(taken_back(&device));
        // The buffer the form names destroyed between the plan and the submission, with no
        // service point between: the form runs in its submission.
        realization.hold_queue(main, true);
        image(vec![ImageTape::Kept(kept_copy_word(&device, x, y))]);
        assert_eq!(noted(&device), 1, "the form chosen at the plan");
        assert_eq!(device.destroy(DeviceObject::Buffer(x)), Ok(()));
        device.submit_image(None);
        assert_eq!(words(&device, y), [1], "the form ran in its submission");
        // The next plan finds it stale: in retreat, given back only once its queue reached the
        // value of that submission.
        image(vec![ImageTape::Kept(kept_back(&device))]);
        assert_eq!(noted(&device), 0, "stale at the plan");
        device.submit_image(None);
        let sent = device.last_submitted(main);
        let kept = kept_back(&device);
        device.serve_kept_forms();
        assert_eq!(device.kept_forms_in_retreat(), 1, "not before its value");
        realization.hold_queue(main, false);
        realization.simulate_progress(main, sent);
        device.serve_kept_forms();
        assert_eq!(device.kept_forms_in_retreat(), 0, "given back after it");
        // The buffer given back at the service point that follows the value of the submission.
        assert!(device.resource(DeviceObject::Buffer(x)).is_some());
        let _ = device.serve_objects();
        assert_eq!(device.resource(DeviceObject::Buffer(x)), None);
        drop(kept);
        // A buffer destroyed and given back by a service point between the plan and the
        // submission: the reference skips the command and counts it, never a run on it.
        let (x, y) = (buffer(&device, 1), buffer(&device, 1));
        image(vec![ImageTape::Recorded(fill_word(&device, x, 5))]);
        device.submit_image(None);
        drop(taken_back(&device));
        image(vec![ImageTape::Kept(kept_copy_word(&device, x, y))]);
        assert_eq!(noted(&device), 1, "the form chosen at the plan");
        assert_eq!(device.destroy(DeviceObject::Buffer(x)), Ok(()));
        let _ = device.serve_objects();
        assert_eq!(device.resource(DeviceObject::Buffer(x)), None, "given back");
        let skipped = realization.skipped_at_submit();
        device.submit_image(None);
        assert_eq!(
            words(&device, y),
            [0],
            "nothing read from a buffer given back"
        );
        assert_eq!(
            realization.skipped_at_submit(),
            skipped + 1,
            "skipped, counted"
        );
        drop(kept_back(&device));
        assert_eq!(refused_images(&device), 0);
    }

    /// A kept tape of the main queue that fills the word of `buffer` with `value`, its form
    /// made.
    fn kept_fill_word(device: &GpuDevice, buffer: BufferId, value: u32) -> ImageTape {
        let kept = fill_word(device, buffer, value)
            .keep()
            .unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "its form made");
        ImageTape::Kept(kept)
    }

    /// The kept forms the last plan noted.
    fn noted(device: &GpuDevice) -> usize {
        device
            .image
            .kept
            .try_borrow()
            .map_or(0, |notes| notes.len())
    }

    #[test]
    fn kept_closures_stay_within_the_table() {
        let workers = 2;
        let mut options = at_the_case_floor(DeviceOptions::default(), workers);
        options.tapes.kept.max_tapes = 64;
        let max_per_queue = options.tapes.pools.max_per_queue;
        // The closures the budget holds, `gpu.pools.max_per_queue` − W'.
        let budget = max_per_queue - workers;
        let device = device(&options);
        let target = buffer(&device, 1);
        // A still scene: forty forms and no recorded tape, all resubmitted, no block closed.
        let tapes = (0..40)
            .map(|value| kept_fill_word(&device, target, value))
            .collect();
        lend_all(&device, tapes);
        assert_eq!(device.image.plan(&device, workers), 0, "nothing to encode");
        assert!(!device.image.is_refused());
        assert!(blocks_of(&device).is_empty(), "no block");
        assert_eq!(noted(&device), 40, "every form chosen");
        assert_eq!(device.image.kept_reencoded(), 0);
        drop(device.take_back_image_tapes());
        // Forms between recorded tapes, two more than the budget: as many closures as it
        // holds, the two others encoded.
        let mut tapes = vec![ImageTape::Recorded(fill_word(&device, target, 1))];
        for value in 0..budget + 2 {
            tapes.push(kept_fill_word(&device, target, 2 * value + 2));
            tapes.push(ImageTape::Recorded(fill_word(
                &device,
                target,
                2 * value + 3,
            )));
        }
        lend_all(&device, tapes);
        let parts = device.image.plan(&device, workers);
        assert!(!device.image.is_refused(), "no refusal of place");
        assert!(parts > 0 && parts <= max_per_queue, "{parts}");
        let blocks = blocks_of(&device);
        assert!(blocks.len() <= widen(max_per_queue), "{blocks:?}");
        assert_eq!(
            blocks.first(),
            Some(&(0, 0)),
            "the first form closes its block"
        );
        assert_eq!(noted(&device), widen(budget), "the closures of the budget");
        assert_eq!(device.image.kept_reencoded(), 2, "the others encoded");
        drop(device.take_back_image_tapes());
    }

    /// The word the reading of `ticket` gives, its copy done.
    fn word_read(device: &GpuDevice, ring: &ReadbackRing, ticket: ReadTicket) -> Option<u32> {
        let mut word = None;
        let outcome = ring.try_take(device, ticket, &mut |bytes| {
            word = bytes
                .as_chunks::<4>()
                .0
                .first()
                .map(|w| u32::from_le_bytes(*w));
        });
        assert_eq!(outcome, Ok(ReadOutcome::Ready));
        word
    }

    #[test]
    fn a_tape_that_reads_back_is_encoded_once() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (old, new) = (buffer(&device, 1), buffer(&device, 1));
        let mut images = images(&device, 2, true);
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        let seed = tape_on(&device, QueueRole::Main, 1, |pass| {
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(old),
                    offset: 0,
                    bytes: 4,
                },
                1,
            );
            pass.fill_buffer(
                BufferRange {
                    buffer: BufferRef::Buffer(new),
                    offset: 0,
                    bytes: 4,
                },
                2,
            );
        });
        lend(&device, vec![seed]);
        images.run();
        drop(taken_back(&device));
        // A read whose image is refused after its encoding: its batch discarded.
        let (read, ticket) = read_word(&device, &ring, old);
        lend(&device, vec![read]);
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        images.run();
        drop(held);
        // Given to the encoding again: refused by the layer, counted; its case stays its ticket's.
        let faulty = || device.image.skipped()[SkipReason::Faulty.rank()];
        let before = faulty();
        lend(&device, taken_back(&device));
        images.run();
        assert_eq!(
            faulty(),
            before + 1,
            "the second encoding refused and counted"
        );
        assert_eq!(
            ring.try_take(&device, ticket, &mut |_| ()),
            Ok(ReadOutcome::Unwritten)
        );
        // The case taken by a new read; the old tape given again before it never writes it.
        let mut tapes = taken_back(&device);
        let (fresh, ticket) = read_word(&device, &ring, new);
        tapes.push(fresh);
        lend(&device, tapes);
        images.run();
        drop(taken_back(&device));
        assert_eq!(
            word_read(&device, &ring, ticket),
            Some(2),
            "the new ticket reads its own bytes"
        );
    }

    /// Two images in flight, the second one encoding again a tape the first one recorded, as a kept
    /// tape is: its pushed data are taken from the region of the second one, the card still reading
    /// that of the first (request 162). Fault seen failing: the region of the header of the tape, its commands
    /// skipped, the image shown without them.
    #[test]
    fn a_tape_encoded_again_pushes_its_data_in_the_region_of_its_image() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut images = images(&device, 1, true);
        let main = device.queues().native(QueueRole::Main);
        reference(&device).hold_queue(main, true);
        let faulty = || device.image.skipped()[SkipReason::Faulty.rank()];
        let taken = |region| device.backend_ref().upload_taken(region).unwrap_or(0);
        let mut tapes = vec![copy_tape(
            &device,
            &PassHeader::main(1, PassRegion::image(0)),
            |pass| assert_eq!(pass.push_data(&[7; 16]), Ok(())),
        )];
        for region in 0..device.upload_ring().regions() {
            assert_eq!(device.claim_image_cases(region), Ok(()));
            assert!(device.hold_image_region(region), "region {region}");
            lend(&device, tapes);
            images.run();
            tapes = taken_back(&device);
            assert_eq!(
                faulty(),
                0,
                "nothing skipped in the image of region {region}"
            );
            assert!(taken(region) > 0, "pushed in the region {region}");
        }
        assert_eq!(refused_images(&device), 0);
    }

    #[test]
    fn a_read_refused_for_room_is_encoded_on_its_retry() {
        // The fewest cases of image: the places of one part beside the reservoirs.
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 1)));
        let source = buffer(&device, 1);
        let mut images = images(&device, 1, true);
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        // Every case of the images of the main queue held: the encoding is refused for room.
        let main = device.objects.queues.native(QueueRole::Main);
        let mut held = BatchList::with_capacity(64);
        loop {
            let mut batch = NativeBatch::empty(BatchKind::Image, main);
            let report =
                device
                    .backend_ref()
                    .encode(&[], &device.handles(), 0, HeadCuts::NONE, &mut batch);
            if report.refused.is_some() {
                break;
            }
            assert!(held.push(batch).is_ok());
        }
        let (read, ticket) = read_word(&device, &ring, source);
        lend(&device, vec![read]);
        images.run();
        assert_eq!(refused_images(&device), 1, "refused for room");
        assert!(device.backend_ref().discard(&mut held).is_ok());
        // Taken again once the room is back: encoded as the first time.
        lend(&device, taken_back(&device));
        images.run();
        drop(taken_back(&device));
        assert_eq!(word_read(&device, &ring, ticket), Some(0));
    }

    /// A tape of an empty pass of copies on `role`.
    fn empty_tape(device: &GpuDevice, role: QueueRole) -> CommandTape {
        tape_on(device, role, 1, |_| {})
    }

    /// A texture a render pass draws in.
    fn a_target(device: &GpuDevice) -> crate::TextureId {
        use crate::memory::kinds::{TextureDesc, TextureUsage};

        device
            .create_texture(
                &TextureDesc {
                    usage: TextureUsage::RENDER_TARGET,
                    ..crate::retire::tests::texture_desc(4)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a target: {error}"))
    }

    #[test]
    fn an_empty_tape_enters_no_block() {
        use crate::tape::format::{
            ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
        };

        let device = Arc::new(device(&DeviceOptions::default()));
        let main = device.queues().native(QueueRole::Main);
        let mut images = images(&device, 2, true);
        // A tape of copies without a command: no block, no batch.
        let before = device.last_submitted(main);
        lend(&device, vec![empty_tape(&device, QueueRole::Main)]);
        images.run();
        assert!(blocks_of(&device).is_empty(), "no block");
        assert_eq!(device.last_submitted(main), before, "no batch submitted");
        drop(taken_back(&device));
        // A pass of rendering that only clears its target: encoded, the target cleared.
        let texture = a_target(&device);
        let colors = [ColorAttachment {
            target: TextureRegion::corner(texture),
            load: LoadAction::Clear([1.0, 0.0, 0.0, 1.0]),
            store: StoreAction::Store,
        }];
        let header = PassHeader::main(1, PassRegion::without());
        let clear = device
            .begin_render(
                &RenderPassDesc {
                    colors: &colors,
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &header,
            )
            .and_then(crate::tape::recorder::PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a pass that clears: {error}"));
        lend(&device, vec![clear]);
        images.run();
        assert_eq!(blocks_of(&device).len(), 1, "one block");
        drop(taken_back(&device));
        let word = HandleWord::of(HandleKind::Texture, texture.raw());
        let Resolved::Live(slot) = device.handles().resolve(word) else {
            panic!("a live target");
        };
        let mut cleared = Vec::new();
        assert!(reference(&device).read_content(slot, &mut |bytes| cleared = bytes.to_vec()));
        let (texels, rest) = cleared.as_chunks::<4>();
        assert!(rest.is_empty() && !texels.is_empty());
        assert!(
            texels.iter().all(|texel| *texel == [255, 0, 0, 255]),
            "the target cleared"
        );
        assert_eq!(refused_images(&device), 0);
    }

    /// The tapes of one render pass stay in one block, whatever the workers: a realization goes on
    /// in one pass from one to the next (request 106). Fault seen failing: the suspended pass not
    /// looked at, each tape in a block of its own.
    #[test]
    fn a_pass_in_several_tapes_stays_in_one_block() {
        use crate::tape::format::{
            ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
        };

        let device = device(&at_the_case_floor(DeviceOptions::default(), 64));
        let texture = a_target(&device);
        let part = |resumes, suspends| {
            let colors = [ColorAttachment {
                target: TextureRegion::corner(texture),
                load: LoadAction::Clear([0.0; 4]),
                store: StoreAction::Store,
            }];
            let pass = RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes,
                suspends,
            };
            device
                .begin_render(&pass, &PassHeader::main(1, PassRegion::without()))
                .and_then(crate::tape::recorder::PassRecorder::finish)
                .unwrap_or_else(|error| panic!("a tape of the pass: {error}"))
        };
        lend(
            &device,
            vec![
                part(false, false),
                part(false, true),
                part(true, true),
                part(true, false),
                part(false, false),
            ],
        );
        assert!(device.image.plan(&device, 64) > 1, "several parts");
        assert_eq!(blocks_of(&device), [(0, 0), (1, 3), (4, 4)]);
        drop(taken_back(&device));
    }

    #[test]
    fn image_tapes_are_lent_and_given_back() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut images = images(&device, 2, true);
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        for role in [QueueRole::Main, QueueRole::Copy, QueueRole::Main] {
            assert!(
                tapes
                    .push(ImageTape::Recorded(empty_tape(&device, role)))
                    .is_ok()
            );
        }
        // A value the copy queue submitted already.
        let copied = TimelinePoint {
            role: QueueRole::Copy,
            value: device.completed(QueueRole::Copy),
        };
        tapes.wait(QueueRole::Main, copied);
        assert!(device.lend_image_tapes(tapes).is_ok());
        let second = device.new_image_tapes();
        assert!(
            device.lend_image_tapes(second).is_err(),
            "a second loan while one is lent gives its list back"
        );
        // The image encoded and submitted between the loan and the taking back.
        images.run();
        assert_eq!(refused_images(&device), 0);
        let mut back = device
            .take_back_image_tapes()
            .unwrap_or_else(|| panic!("the tapes come back"));
        let waited = |tapes: &ImageTapes| {
            wait_place(QueueRole::Main, QueueRole::Copy)
                .and_then(|place| tapes.waits.values.get(place).copied())
        };
        assert_eq!(back.len(), 3);
        assert_eq!(
            back.tapes.capacity(),
            capacity,
            "the capacity has not changed"
        );
        assert_eq!(waited(&back), Some(copied.value));
        assert_eq!(back.drain().count(), 3);
        assert_eq!(waited(&back), Some(0));
        // The next image lends again.
        assert!(device.lend_image_tapes(back).is_ok());
        assert!(device.take_back_image_tapes().is_some());
        assert!(device.take_back_image_tapes().is_none());
        // A cell borrowed refuses the loan at once, never a wait nor a panic.
        let held = device.image.tapes.try_borrow();
        assert!(held.is_ok());
        assert!(device.lend_image_tapes(device.new_image_tapes()).is_err());
        assert!(device.take_back_image_tapes().is_none());
        drop(held);
    }

    #[test]
    fn every_pair_of_queues_has_its_own_wait() {
        let mut seen = [false; WAIT_PAIRS];
        for on in QueueRole::ALL {
            for of in QueueRole::ALL {
                match wait_place(on, of) {
                    None => assert_eq!(on, of),
                    Some(place) => {
                        assert!(!seen[place], "{on:?} on {of:?} shares a place");
                        seen[place] = true;
                    }
                }
            }
        }
        assert!(seen.iter().all(|seen| *seen));
    }

    #[test]
    fn a_wait_on_its_own_role_notes_nothing() {
        let device = device(&DeviceOptions::default());
        let mut tapes = device.new_image_tapes();
        tapes.wait(
            QueueRole::Main,
            TimelinePoint {
                role: QueueRole::Main,
                value: 9,
            },
        );
        assert_eq!(tapes.waits.values, [0; WAIT_PAIRS], "no place changed");
    }

    #[test]
    fn a_full_list_of_tapes_gives_the_tape_back() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.max_growth_factor = 1;
        let device = device(&options);
        let mut tapes = device.new_image_tapes();
        let capacity = tapes.tapes.capacity();
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..capacity {
                let tape = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
                assert!(tapes.push(tape).is_ok());
            }
        });
        assert_eq!(counted, 0, "no allocation");
        let over = ImageTape::Recorded(empty_tape(&device, QueueRole::Main));
        assert!(tapes.push(over).is_err());
        assert_eq!(tapes.tapes.capacity(), capacity);
    }

    /// A tape on `role`, pass `pass`, recorded by `record`.
    pub(crate) fn tape_on(
        device: &GpuDevice,
        role: QueueRole,
        pass: u32,
        record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
    ) -> CommandTape {
        copy_tape(
            device,
            &PassHeader::on(pass, role, PassRegion::without()),
            record,
        )
    }

    /// A tape of the pass of copies `header` on `device`, what `record` writes.
    pub(crate) fn copy_tape(
        device: &GpuDevice,
        header: &PassHeader,
        record: impl FnOnce(&mut crate::tape::recorder::PassRecorder<'_>),
    ) -> CommandTape {
        let mut recorder = device
            .begin_copy(header)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        record(&mut recorder);
        recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"))
    }

    /// The word of `buffer`, whole.
    pub(crate) fn word_of(buffer: BufferId) -> BufferRange {
        BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes: 4,
        }
    }

    /// A tape on `role` that fills the word of `buffer` with `value`.
    pub(crate) fn fill_on(
        device: &GpuDevice,
        role: QueueRole,
        buffer: BufferId,
        value: u32,
    ) -> ImageTape {
        ImageTape::Recorded(tape_on(device, role, value, |pass| {
            pass.fill_buffer(word_of(buffer), value);
        }))
    }

    /// A tape on `role` that copies the word of `from` into `to`.
    pub(crate) fn copy_on(
        device: &GpuDevice,
        role: QueueRole,
        from: BufferId,
        to: BufferId,
    ) -> ImageTape {
        ImageTape::Recorded(tape_on(device, role, 1, |pass| {
            pass.copy_buffer(&crate::tape::format::BufferCopy {
                from: word_of(from),
                to,
                to_offset: 0,
            });
        }))
    }

    /// Options whose every logical queue is folded on the main one.
    pub(crate) fn every_queue_folded() -> DeviceOptions {
        use crate::model::path::{PathForce, Technique};
        let mut options = DeviceOptions::default();
        for technique in [
            Technique::AsyncCompute,
            Technique::CopyQueue,
            Technique::BackgroundQueue,
        ] {
            assert!(options.paths.set(technique, PathForce::Fallback).is_ok());
        }
        options
    }

    /// The options of these tests: the default one (the compute queue folded on the main one,
    /// the copy queue apart), then every queue native.
    fn folded_then_separate() -> [DeviceOptions; 2] {
        [
            DeviceOptions::default(),
            crate::retire::tests::every_queue_native(),
        ]
    }

    /// Runs one image of `tapes` on `device`, the waits of this image `waits` posed.
    pub(crate) fn run_waiting(
        device: &Arc<GpuDevice>,
        images: &mut TestImages,
        tapes: Vec<ImageTape>,
        waits: &[(QueueRole, QueueRole)],
    ) {
        assert_eq!(device.claim_image_cases(0), Ok(()));
        let mut lent = device.new_image_tapes();
        for tape in tapes {
            assert!(lent.push(tape).is_ok());
        }
        for (on, of) in waits {
            lent.wait_this_image(*on, *of);
        }
        assert!(device.lend_image_tapes(lent).is_ok());
        images.run();
        assert!(device.take_back_image_tapes().is_some());
    }

    /// An image run on `images` whose copy of the main queue waits for a fill of 7 of the compute
    /// queue, the tape of the copy pushed before the one of the fill it waits for, no image
    /// refused: the buffer of a word the copy wrote.
    fn copy_after_fill(device: &Arc<GpuDevice>, images: &mut TestImages) -> BufferId {
        let (from, to) = (buffer(device, 1), buffer(device, 1));
        let tapes = vec![
            copy_on(device, QueueRole::Main, from, to),
            fill_on(device, QueueRole::Compute, from, 7),
        ];
        run_waiting(
            device,
            images,
            tapes,
            &[(QueueRole::Main, QueueRole::Compute)],
        );
        assert_eq!(refused_images(device), 0);
        to
    }

    /// The marks of the blocks of the last round: their image ranks, each with its sorts.
    pub(crate) fn marks_of(device: &GpuDevice) -> Vec<Vec<(u32, PassKinds)>> {
        device
            .image
            .blocks
            .read_in_order()
            .filter_map(|case| {
                case.value().map(|block| {
                    block
                        .marks
                        .ranks()
                        .iter()
                        .map(|rank| (*rank, block.marks.after_of(*rank).unwrap_or_default()))
                        .collect()
                })
            })
            .collect()
    }

    #[test]
    fn folded_tapes_follow_the_order_of_the_waits() {
        for options in folded_then_separate() {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let to = copy_after_fill(&device, &mut images);
            assert_eq!(
                words(&device, to),
                [7],
                "the copy after the fill it waits for"
            );
        }
    }

    #[test]
    fn a_wait_on_a_past_value_makes_no_cycle() {
        for options in folded_then_separate() {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let (from, to, other) = (buffer(&device, 1), buffer(&device, 1), buffer(&device, 1));
            run_waiting(
                &device,
                &mut images,
                vec![fill_on(&device, QueueRole::Main, other, 1)],
                &[],
            );
            let past = TimelinePoint {
                role: QueueRole::Main,
                value: device.last_submitted(device.queues().native(QueueRole::Main)),
            };
            assert!(past.value > 0);
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(
                lent.push(copy_on(&device, QueueRole::Main, from, to))
                    .is_ok()
            );
            assert!(
                lent.push(fill_on(&device, QueueRole::Compute, from, 5))
                    .is_ok()
            );
            lent.wait(QueueRole::Compute, past);
            lent.wait_this_image(QueueRole::Main, QueueRole::Compute);
            assert!(device.lend_image_tapes(lent).is_ok());
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            assert_eq!(refused_images(&device), 0, "no cycle");
            assert_eq!(device.image.wait_cycles(), 0);
            assert_eq!(device.image.folded_wait_cycles(), 0);
            // Ordered by the wait of this image alone: the fill of the compute queue first.
            assert_eq!(words(&device, to), [5]);
        }
    }

    /// The order of the native queues names each queue once, and no queue past those the device
    /// has: with every logical queue folded on one native queue, the places past it name none.
    /// Fault seen failing: the places past the queues left at 0, the main queue named four times.
    #[test]
    fn the_native_order_names_each_queue_once() {
        for options in folded_then_separate() {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let target = buffer(&device, 1);
            run_waiting(
                &device,
                &mut images,
                vec![fill_on(&device, QueueRole::Main, target, 1)],
                &[],
            );
            let natives = device.queues().native_count();
            let order = device.image.native_order();
            let named: Vec<u8> = order.into_iter().filter(|rank| *rank != u8::MAX).collect();
            assert_eq!(named.len(), widen(natives), "{order:?}");
            assert!(
                (0..natives).all(|rank| named.contains(&t3dd_base::saturated_u8_of_u32(rank))),
                "{order:?}"
            );
        }
    }

    #[test]
    fn a_cycle_made_by_folding_is_refused_and_counted() {
        for (options, refused) in folded_then_separate().into_iter().zip([true, false]) {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let words_of = [buffer(&device, 1), buffer(&device, 1), buffer(&device, 1)];
            let tapes = vec![
                fill_on(&device, QueueRole::Main, words_of[0], 1),
                fill_on(&device, QueueRole::Compute, words_of[1], 2),
                fill_on(&device, QueueRole::Copy, words_of[2], 3),
            ];
            run_waiting(
                &device,
                &mut images,
                tapes,
                &[
                    (QueueRole::Compute, QueueRole::Copy),
                    (QueueRole::Copy, QueueRole::Main),
                ],
            );
            let written: Vec<u32> = words_of
                .iter()
                .flat_map(|buffer| words(&device, *buffer))
                .collect();
            if refused {
                assert_eq!(refused_images(&device), 1, "folded: refused");
                assert_eq!(device.image.folded_wait_cycles(), 1);
                assert_eq!(device.image.wait_cycles(), 0, "not a cycle of the caller");
                assert_eq!(written, [0, 0, 0], "never encoded");
            } else {
                assert_eq!(refused_images(&device), 0, "separate: it passes");
                assert_eq!(written, [1, 2, 3]);
            }
        }
    }

    #[test]
    fn a_cycle_of_waits_is_refused_everywhere() {
        for options in folded_then_separate() {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let (one, two) = (buffer(&device, 1), buffer(&device, 1));
            let tapes = vec![
                fill_on(&device, QueueRole::Main, one, 1),
                fill_on(&device, QueueRole::Compute, two, 2),
            ];
            let cycle = [
                (QueueRole::Main, QueueRole::Compute),
                (QueueRole::Compute, QueueRole::Main),
            ];
            run_waiting(&device, &mut images, tapes, &cycle);
            assert_eq!(refused_images(&device), 1);
            assert_eq!(device.image.wait_cycles(), 1);
            assert_eq!(device.image.folded_wait_cycles(), 0);
            assert_eq!(
                (words(&device, one), words(&device, two)),
                (vec![0], vec![0])
            );
            // An image that passes ends the refusal: the next cycle is said again.
            run_waiting(
                &device,
                &mut images,
                vec![fill_on(&device, QueueRole::Main, one, 3)],
                &[],
            );
            assert!(!device.image.cycle_said.load(Ordering::Relaxed));
        }
    }

    #[test]
    fn a_wait_on_this_image_survives_a_background_submission() {
        for options in folded_then_separate() {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 2, true);
            let (from, to, aside) = (buffer(&device, 1), buffer(&device, 1), buffer(&device, 1));
            assert_eq!(device.claim_image_cases(0), Ok(()));
            let mut lent = device.new_image_tapes();
            assert!(
                lent.push(copy_on(&device, QueueRole::Main, from, to))
                    .is_ok()
            );
            assert!(
                lent.push(fill_on(&device, QueueRole::Compute, from, 7))
                    .is_ok()
            );
            lent.wait_this_image(QueueRole::Main, QueueRole::Compute);
            // A background submission on the native queue of `of` between the recording and the
            // submission of the image.
            let ImageTape::Recorded(background) = fill_on(&device, QueueRole::Compute, aside, 4)
            else {
                panic!("a recorded tape");
            };
            assert!(
                device
                    .submit_background(QueueRole::Compute, &[&background], &[], None)
                    .is_ok()
            );
            let (on, of) = (
                device.queues().native(QueueRole::Main),
                device.queues().native(QueueRole::Compute),
            );
            let aside_value = device.last_submitted(of);
            assert!(device.lend_image_tapes(lent).is_ok());
            images.run();
            assert!(device.take_back_image_tapes().is_some());
            assert_eq!(refused_images(&device), 0);
            assert_eq!(words(&device, to), [7]);
            // The waits the last submission of the native queue of `on` received.
            let mut received = [NativeWait {
                queue: on,
                value: 0,
            }; QueueRole::COUNT];
            let count = reference(&device).last_waits(on, &mut received);
            let received = received.get(..count).unwrap_or(&[]);
            if on == of {
                // Folded: the mark at the head of `on` takes the place of the wait.
                assert!(
                    received.iter().all(|wait| wait.queue != on),
                    "no wait towards its own native queue: {received:?}"
                );
            } else {
                // Separate: the value the submission of `of` of this image received, past
                // that of the background submission.
                let image_value = device.last_submitted(of);
                assert!(image_value > aside_value);
                assert_eq!(
                    received,
                    [NativeWait {
                        queue: of,
                        value: image_value,
                    }],
                    "the wait names the submission of `of` of this image"
                );
            }
        }
    }

    #[test]
    fn a_wait_on_this_image_follows_a_deposited_list() {
        let device = Arc::new(device(&crate::retire::tests::every_queue_native()));
        let mut images = images(&device, 2, true);
        let compute = device.queues().native(QueueRole::Compute);
        let copy = device.queues().native(QueueRole::Copy);
        let (from, to) = (buffer(&device, 1), buffer(&device, 1));
        reference(&device).hold_token(compute, true);
        let tapes = vec![
            copy_on(&device, QueueRole::Copy, from, to),
            fill_on(&device, QueueRole::Compute, from, 7),
        ];
        run_waiting(
            &device,
            &mut images,
            tapes,
            &[(QueueRole::Copy, QueueRole::Compute)],
        );
        assert_eq!(
            refused_images(&device),
            0,
            "never a wait on a value not submitted"
        );
        assert_eq!(
            device.image_case_word(compute, 0),
            Some(u64::MAX),
            "deposited"
        );
        assert_eq!(
            device.image_case_word(copy, 0),
            Some(u64::MAX),
            "deposited behind it"
        );
        assert_eq!(words(&device, to), [0]);
        // The token given back: both submitted by the drain of the compute queue, without
        // another image nor a service point.
        reference(&device).hold_token(compute, false);
        device.reread_after_token(compute);
        assert_ne!(
            device.image_case_word(copy, 0),
            Some(u64::MAX),
            "the copy submitted"
        );
        assert_eq!(words(&device, to), [7]);
    }

    #[test]
    fn grouped_blocks_never_pass_the_reserved_parts() {
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 4)));
        reference(&device).reserve_at_most(1);
        device.image.min_block_words.store(1, Ordering::Relaxed);
        let mut images = images(&device, 4, true);
        let to = copy_after_fill(&device, &mut images);
        assert_eq!(blocks_of(&device), [(0, 1)], "one block, two groups");
        assert_eq!(words(&device, to), [7]);
    }

    #[test]
    fn ordering_the_folded_tapes_allocates_nothing() {
        let device = Arc::new(device(&every_queue_folded()));
        let buffers: Vec<BufferId> = (0..4).map(|_| buffer(&device, 1)).collect();
        assert_eq!(device.claim_image_cases(0), Ok(()));
        let mut lent = device.new_image_tapes();
        for (role, buffer) in QueueRole::ALL.into_iter().zip(&buffers) {
            assert!(lent.push(fill_on(&device, role, *buffer, 1)).is_ok());
        }
        // A chain: each queue waits for the one before it.
        for pair in QueueRole::ALL.windows(2) {
            if let [of, on] = pair {
                lent.wait_this_image(*on, *of);
            }
        }
        assert!(device.lend_image_tapes(lent).is_ok());
        let counted = t3dd_base::test_support::allocations_of!(|| {
            assert!(device.image.plan(&device, 2) > 0);
        });
        assert_eq!(counted, 0, "the plan allocates nothing");
        assert!(!device.image.is_refused());
        assert!(device.take_back_image_tapes().is_some());
    }

    #[test]
    fn folded_wait_cuts_before_the_first_tape_of_its_role() {
        for (options, waits, marked) in [
            (DeviceOptions::default(), true, true),
            (DeviceOptions::default(), false, false),
            (crate::retire::tests::every_queue_native(), true, false),
        ] {
            let device = Arc::new(device(&options));
            let mut images = images(&device, 1, true);
            let buffers = [buffer(&device, 1), buffer(&device, 1), buffer(&device, 1)];
            let tapes = vec![
                fill_on(&device, QueueRole::Main, buffers[0], 1),
                fill_on(&device, QueueRole::Compute, buffers[1], 2),
                fill_on(&device, QueueRole::Compute, buffers[2], 3),
            ];
            let wait = [(QueueRole::Compute, QueueRole::Main)];
            let before = reference(&device).head_cuts_received();
            run_waiting(&device, &mut images, tapes, if waits { &wait } else { &[] });
            let marks: Vec<u32> = marks_of(&device)
                .into_iter()
                .flat_map(|marks| marks.into_iter().map(|(rank, _)| rank))
                .collect();
            if marked {
                assert_eq!(marks, [1], "the first tape of the compute queue");
                assert_eq!(reference(&device).head_cuts_received(), before + 1);
            } else {
                assert!(marks.is_empty(), "no mark without a folding and a wait");
                assert_eq!(reference(&device).head_cuts_received(), before);
            }
            assert_eq!(refused_images(&device), 0);
        }
    }

    #[test]
    fn a_mark_on_a_skipped_tape_moves_to_the_next() {
        use crate::retire::tests::device_noting_cuts;

        let (device, passes) = device_noting_cuts(&DeviceOptions::default());
        let device = Arc::new(device);
        let mut images = images(&device, 1, true);
        let (first, next) = (buffer(&device, 1), buffer(&device, 1));
        // The first tape of the queue that waits is empty; then, another time, a tape of a lease.
        crate::submit::tests::service_point(&device);
        let leased = device
            .begin_background_region()
            .unwrap_or_else(|error| panic!("a lease: {error}"));
        let header = PassHeader::main(40, leased.pass_region());
        let lease = ImageTape::Recorded(copy_tape(&device, &header, |pass| {
            pass.fill_buffer(word_of(first), 40);
        }));
        for skipped in [
            ImageTape::Recorded(empty_tape(&device, QueueRole::Main)),
            lease,
        ] {
            let tapes = vec![
                fill_on(&device, QueueRole::Compute, first, 30),
                skipped,
                fill_on(&device, QueueRole::Main, next, 50),
            ];
            passes.locked().clear();
            run_waiting(
                &device,
                &mut images,
                tapes,
                &[(QueueRole::Main, QueueRole::Compute)],
            );
            assert_eq!(
                *passes.locked(),
                [50],
                "the cut moves to the next tape of the queue that waits"
            );
            assert_eq!(words(&device, next), [50]);
        }
        drop(leased);
    }

    /// `an_encoded_tape_pushed_again_keeps_the_order_of_its_queue`: queues folded, `Main` waits for
    /// `Compute` by `wait_this_image`; the first tape of `Main` is a tape that reads back, encoded
    /// at the image before and pushed again, alone in its block: it is skipped and said, and the
    /// mark moves to the rank 0 of the next block of the native queue, whose pass begins with a
    /// cut; the copy of `Main` reads what `Compute` wrote. Fault seen failing: `enters` that
    /// ignores `encoded_already`, the mark stays on the tape skipped and falls at the end of its
    /// block, no pass of `Main` begins with a cut.
    #[test]
    fn an_encoded_tape_pushed_again_keeps_the_order_of_its_queue() {
        use crate::retire::tests::device_noting_cuts;

        /// Fixed (test): the pass of the copy of the queue that waits.
        const COPY_PASS: u32 = 60;
        let (device, passes) = device_noting_cuts(&at_the_case_floor(DeviceOptions::default(), 6));
        let device = Arc::new(device);
        device.image.min_block_words.store(1, Ordering::Relaxed);
        let mut images = images(&device, 6, true);
        let (first, next) = (buffer(&device, 1), buffer(&device, 1));
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        // The image before: the read encoded once.
        let (read, _ticket) = read_word(&device, &ring, first);
        lend(&device, vec![read]);
        images.run();
        let read = taken_back(&device)
            .pop()
            .unwrap_or_else(|| panic!("the read given back"));
        let faulty = || device.image.skipped()[SkipReason::Faulty.rank()];
        let before = faulty();
        passes.locked().clear();
        let copy = tape_on(&device, QueueRole::Main, COPY_PASS, |pass| {
            pass.copy_buffer(&crate::tape::format::BufferCopy {
                from: word_of(first),
                to: next,
                to_offset: 0,
            });
        });
        run_waiting(
            &device,
            &mut images,
            vec![
                fill_on(&device, QueueRole::Compute, first, 30),
                ImageTape::Recorded(read),
                ImageTape::Recorded(copy),
            ],
            &[(QueueRole::Main, QueueRole::Compute)],
        );
        assert_eq!(refused_images(&device), 0);
        assert_eq!(
            blocks_of(&device),
            [(0, 0), (1, 1), (2, 2)],
            "one tape a block"
        );
        assert_eq!(faulty(), before + 1, "the read skipped and said");
        assert_eq!(
            *passes.locked(),
            [COPY_PASS],
            "the mark moves to the rank 0 of the next block of the queue"
        );
        assert_eq!(
            words(&device, next),
            [30],
            "the copy reads what Compute wrote"
        );
    }

    #[test]
    fn a_trailing_cut_marks_the_next_block() {
        let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), 2)));
        device.image.min_block_words.store(1, Ordering::Relaxed);
        let mut images = images(&device, 2, true);
        let (one, two) = (buffer(&device, 1), buffer(&device, 1));
        let owes_a_cut = tape_on(&device, QueueRole::Main, 1, |pass| {
            pass.fill_buffer(word_of(one), 1);
            pass.cuts(&[crate::tape::cut::SyncCut::Stages {
                before: crate::tape::cut::StageMask::COPY,
                after: crate::tape::cut::StageMask::COPY,
                before_access: crate::tape::cut::AccessMask::COPY_WRITE,
                after_access: crate::tape::cut::AccessMask::COPY_READ,
            }]);
        });
        assert_eq!(owes_a_cut.kinds().1, PassKinds::COPY, "it owes the copies");
        let tapes = vec![
            ImageTape::Recorded(owes_a_cut),
            copy_on(&device, QueueRole::Main, one, two),
        ];
        run_waiting(&device, &mut images, tapes, &[]);
        assert_eq!(blocks_of(&device), [(0, 0), (1, 1)], "two blocks");
        assert_eq!(
            marks_of(&device),
            [vec![], vec![(1, PassKinds::COPY)]],
            "the head of the next block begins with a cut towards the copies"
        );
        assert_eq!(words(&device, two), [1]);
    }

    #[test]
    fn head_cuts_hold_every_folded_role_and_a_trailing_cut() {
        // Every logical queue and a trailing cut: never full.
        let mut cuts = HeadCuts::NONE;
        for rank in 0..=t3dd_base::saturated_u32(QueueRole::COUNT) {
            assert!(
                cuts.add(rank, PassKinds::ALL),
                "the mark {rank} has its place"
            );
        }
        assert_eq!(cuts.ranks().len(), QueueRole::COUNT + 1);
        // On a device that folds every queue, four queues that wait for each other in a chain:
        // three marks of the plan, each kept, and the reference counts them.
        let device = Arc::new(device(&every_queue_folded()));
        let mut images = images(&device, 1, true);
        let buffers: Vec<BufferId> = (0..4).map(|_| buffer(&device, 1)).collect();
        let tapes = QueueRole::ALL
            .into_iter()
            .zip(&buffers)
            .map(|(role, buffer)| fill_on(&device, role, *buffer, 1))
            .collect();
        let chain = [
            (QueueRole::Compute, QueueRole::Main),
            (QueueRole::Copy, QueueRole::Compute),
            (QueueRole::Background, QueueRole::Copy),
        ];
        let before = reference(&device).head_cuts_received();
        run_waiting(&device, &mut images, tapes, &chain);
        assert_eq!(refused_images(&device), 0);
        assert_eq!(reference(&device).head_cuts_received(), before + 3);
    }
}

#[cfg(test)]
pub(crate) mod owed_tests;
