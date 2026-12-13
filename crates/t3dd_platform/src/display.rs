//! The displays (`docs/design/presentation.md` §3.8): what is read of each, read on the main
//! thread by the realisation (`DisplaySource`), compared with the list kept, and written for the
//! other threads only when something changed (D16). Nothing reads them at rest: the main thread
//! reads them again on a notice of the system where there is one, at the events of a window that
//! may change them, and at the request of a command.
//!
//! The other threads read the list without a lock: two copies, the main thread writing only the
//! one no reader is sent to, under its sequence number, then sending the readers to it. A read
//! that crosses a write tries again at most `window.display.read_retries` times, then gives the
//! previous list, kept beside, and says so.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};

use t3dd_base::{NanoDuration, Rate};
use t3dd_collections::NameId;
use t3dd_math::PAIR_PARTS;

/// The identity of a display, as the system gives it: the one type of the engine, shared with the
/// graphics card (the displays an adapter drives).
pub use t3dd_base::DisplayKey;

/// What the high dynamic range of a display allows, where it is read; absent elsewhere.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HdrCaps {
    /// The headroom above the white of the standard range now.
    pub current_headroom: Option<f32>,
    /// The headroom the display can reach.
    pub potential_headroom: Option<f32>,
    /// The peak luminance, in candelas per square metre.
    pub peak_nits: Option<f32>,
}

impl HdrCaps {
    /// Whether the display shows more than the standard range.
    pub fn is_hdr(&self) -> bool {
        self.potential_headroom
            .is_some_and(|headroom| headroom > 1.0)
            || self.current_headroom.is_some_and(|headroom| headroom > 1.0)
    }

    /// Whether `other` says the same range, each value compared by its bits as the board writes
    /// it (`bits_of`): a value the system gives as not a number is the same value from one read to
    /// the next, never a change at each read.
    pub fn same_as(&self, other: &Self) -> bool {
        let bits =
            |hdr: &Self| [hdr.current_headroom, hdr.potential_headroom, hdr.peak_nits].map(bits_of);
        bits(self) == bits(other)
    }
}

/// What is read of one display.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DisplayInfo {
    /// Its identity.
    pub key: DisplayKey,
    /// Its name, as the system gives it.
    pub name: Option<NameId>,
    /// Its position on the desktop, in pixels.
    pub position_px: [i32; PAIR_PARTS],
    /// Its size, in pixels.
    pub size_px: [u32; PAIR_PARTS],
    /// Its scale.
    pub scale: f64,
    /// Its nominal cadence, as a ratio: exact where the system gives a fraction; `None` when
    /// the system does not say it, never assumed.
    pub nominal: Option<Rate>,
    /// The least and the most interval between two refreshes of a variable refresh, when read.
    pub variable_range: Option<(NanoDuration, NanoDuration)>,
    /// What its high dynamic range allows.
    pub hdr: HdrCaps,
}

impl DisplayInfo {
    /// Its highest cadence, nominal or top of its variable range, in hertz; `None` when no
    /// cadence is read.
    pub fn max_refresh_hz(&self) -> Option<f64> {
        let nominal = self
            .nominal
            .map(|rate| f64::from(rate.num()) / f64::from(rate.den()));
        let top = self
            .variable_range
            .and_then(|(least, _)| (least.0 > 0).then(|| NS_PER_SECOND / least.0 as f64));
        match (nominal, top) {
            (Some(nominal), Some(top)) => Some(nominal.max(top)),
            (one, other) => one.or(other),
        }
    }
}

/// Fixed (math): the nanoseconds of a second, as a real number.
const NS_PER_SECOND: f64 = 1e9;

/// What a realisation writes the displays into: reserved when the module starts, at
/// `window.display.max` displays; a display past them is counted, not written.
#[derive(Clone, Debug)]
pub struct DisplayTable {
    displays: Vec<DisplayInfo>,
    capacity: usize,
    /// The displays the system gave past the capacity, at the last read.
    pub past_capacity: u32,
}

impl DisplayTable {
    /// A table of `capacity` displays.
    pub fn new(capacity: NonZeroUsize) -> Self {
        Self {
            displays: Vec::with_capacity(capacity.get()),
            capacity: capacity.get(),
            past_capacity: 0,
        }
    }

    /// Empties the table before a read.
    pub fn clear(&mut self) {
        self.displays.clear();
        self.past_capacity = 0;
    }

    /// Writes a display: past the capacity, counted only.
    pub fn push(&mut self, display: DisplayInfo) {
        if self.displays.len() < self.capacity {
            self.displays.push(display);
        } else {
            self.past_capacity = self.past_capacity.saturating_add(1);
        }
    }

    /// The displays written.
    pub fn displays(&self) -> &[DisplayInfo] {
        &self.displays
    }

    /// Copies `other` into this table, without allocating.
    fn copy_from(&mut self, other: &Self) {
        self.displays.clear();
        self.displays.extend_from_slice(&other.displays);
        self.past_capacity = other.past_capacity;
    }
}

/// How a read of the displays ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DisplayReadOutcome {
    /// The list is read.
    Read,
    /// The system gave no display: a session without a display.
    NoDisplay,
}

/// The displays of the system, read on the main thread (§3.20).
pub trait DisplaySource {
    /// Writes the displays into `out`, emptied first.
    fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome;

    /// Whether the system notifies a change of the displays (then they are read again on its
    /// notice; otherwise at the events of a window and at a request).
    fn notifies_changes(&self) -> bool;

    /// What this source reads of a display past its place, size, scale and cadence: the facts
    /// of what it does not read are absent, never `false`.
    fn reads(&self) -> DisplayReads;
}

/// What a source of displays reads of the high range and of the variable refresh.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DisplayReads {
    /// It reads the headroom of the high range of each display.
    pub hdr: bool,
    /// It reads the range of the variable refresh of each display.
    pub variable_range: bool,
}

/// What changed between two reads of the displays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct DisplayChanges {
    pub(crate) added: u32,
    pub(crate) removed: u32,
    pub(crate) changed: u32,
    /// Whether a display was added or removed, or one changed past the headroom of its high range
    /// now: what tells the lines. The version of the list moves at every change, the headroom now
    /// alone comprised, and the threads that present follow it; the lines (the module served)
    /// are told only when something else than the brightness changed.
    pub(crate) tells_lines: bool,
}

impl DisplayChanges {
    /// Whether anything changed.
    pub(crate) fn any(self) -> bool {
        self.added + self.removed + self.changed > 0
    }
}

/// The changes from `before` to `after`, by the identities of the displays.
pub(crate) fn changes(before: &[DisplayInfo], after: &[DisplayInfo]) -> DisplayChanges {
    let mut out = DisplayChanges::default();
    for display in after {
        match before.iter().find(|kept| kept.key == display.key) {
            None => out.added += 1,
            Some(kept) if !same_display(kept, display) => {
                out.changed += 1;
                out.tells_lines = out.tells_lines || !same_past_headroom(kept, display);
            }
            Some(_) => {}
        }
    }
    out.removed = u32::try_from(
        before
            .iter()
            .filter(|kept| !after.iter().any(|display| display.key == kept.key))
            .count(),
    )
    .unwrap_or(u32::MAX);
    out.tells_lines = out.tells_lines || out.added > 0 || out.removed > 0;
    out
}

/// Whether `kept` and `read` say the same of one display but for the headroom of its high range
/// now.
fn same_past_headroom(kept: &DisplayInfo, read: &DisplayInfo) -> bool {
    let mut with_read_headroom = *kept;
    with_read_headroom.hdr.current_headroom = read.hdr.current_headroom;
    same_display(&with_read_headroom, read)
}

/// Whether `kept` and `read` say the same of one display, the values of the high range compared
/// by their bits (`HdrCaps::same_as`).
fn same_display(kept: &DisplayInfo, read: &DisplayInfo) -> bool {
    if kept == read {
        return true;
    }
    let without_range = |display: &DisplayInfo| DisplayInfo {
        hdr: HdrCaps::default(),
        ..*display
    };
    kept.hdr.same_as(&read.hdr) && without_range(kept) == without_range(read)
}

/// One display in a copy of the board: each field an atomic word, written by the main thread
/// under the sequence number of its copy.
#[derive(Default)]
struct DisplayCell {
    key: AtomicU64,
    name: AtomicU32,
    position: AtomicU64,
    size: AtomicU64,
    scale: AtomicU64,
    /// The numerator high, the denominator low; 0 for none.
    nominal: AtomicU64,
    least: AtomicU64,
    most: AtomicU64,
    /// The bits of the three values of the high range, a missing one `NaN`.
    current_headroom: AtomicU32,
    potential_headroom: AtomicU32,
    peak_nits: AtomicU32,
}

/// One copy of the list.
struct DisplayCopy {
    seq: AtomicU32,
    count: AtomicU32,
    cells: Box<[DisplayCell]>,
}

impl DisplayCopy {
    fn new(capacity: usize) -> Self {
        Self {
            seq: AtomicU32::new(0),
            count: AtomicU32::new(0),
            cells: (0..capacity).map(|_| DisplayCell::default()).collect(),
        }
    }
}

/// Fixed (math): the bits of a 32-bit half of a word.
const HALF_BITS: u32 = 32;

/// An optional real number as the bits of a word, `NaN` for none.
fn bits_of(value: Option<f32>) -> u32 {
    value.unwrap_or(f32::NAN).to_bits()
}

/// The optional real number of its bits.
fn of_bits(bits: u32) -> Option<f32> {
    let value = f32::from_bits(bits);
    (!value.is_nan()).then_some(value)
}

/// Fixed (structure): the copies of the list, the one the readers are sent to and the other.
const COPIES: usize = 2;

/// The list of the displays the other threads read.
pub(crate) struct DisplayBoard {
    copies: [DisplayCopy; COPIES],
    /// The copy the readers are sent to.
    current: AtomicU8,
    /// `window.display.read_retries`, which also bounds the reads of the table of the windows.
    read_retries: AtomicU32,
    /// The reads that gave the previous list.
    stale_reads: AtomicU64,
    /// Whether the system notifies a change of the displays, as the realisation said.
    notified: AtomicBool,
    /// The displays the system gave past `window.display.max` at the last read.
    past_capacity: AtomicU32,
    /// The writes of the list: raised once the readers are sent to a list that changed, so that a
    /// reader that keeps the last it saw reads the list again only when it changed.
    version: AtomicU64,
}

impl DisplayBoard {
    /// A board of `capacity` displays.
    pub(crate) fn new(capacity: NonZeroUsize) -> Self {
        Self {
            copies: [
                DisplayCopy::new(capacity.get()),
                DisplayCopy::new(capacity.get()),
            ],
            current: AtomicU8::new(0),
            read_retries: AtomicU32::new(1),
            stale_reads: AtomicU64::new(0),
            notified: AtomicBool::new(false),
            past_capacity: AtomicU32::new(0),
            version: AtomicU64::new(0),
        }
    }

    /// The displays the system gave past `window.display.max` at the last read.
    pub(crate) fn past_capacity(&self) -> u32 {
        self.past_capacity.load(Ordering::Relaxed)
    }

    /// Sets `window.display.read_retries`.
    pub(crate) fn set_read_retries(&self, retries: u32) {
        self.read_retries.store(retries.max(1), Ordering::Relaxed);
    }

    /// Makes every read cross a write of the main thread (`held`), both copies said written,
    /// or ends it: a read gives then the previous list, or none. For the tests of a reader.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub(crate) fn hold_writes_for_tests(&self, held: bool) {
        for copy in &self.copies {
            let odd = copy.seq.load(Ordering::Acquire) & 1 == 1;
            if odd != held {
                copy.seq.fetch_add(1, Ordering::AcqRel);
            }
        }
    }

    /// `window.display.read_retries`.
    pub(crate) fn read_retries(&self) -> u32 {
        self.read_retries.load(Ordering::Relaxed)
    }

    /// The reads that gave the previous list.
    pub(crate) fn stale_reads(&self) -> u64 {
        self.stale_reads.load(Ordering::Relaxed)
    }

    /// Notes whether the system notifies a change of the displays.
    pub(crate) fn set_notified(&self, notified: bool) {
        self.notified.store(notified, Ordering::Relaxed);
    }

    /// Whether the system notifies a change of the displays.
    pub(crate) fn notified(&self) -> bool {
        self.notified.load(Ordering::Relaxed)
    }

    /// Writes `displays` into the copy no reader is sent to, then sends the readers to it, and
    /// raises the version: on the main thread, its one writer, only for a list that changed.
    pub(crate) fn write(&self, displays: &[DisplayInfo]) {
        let next = 1 - usize::from(self.current.load(Ordering::Relaxed) & 1);
        let copy = &self.copies[next];
        let seq = copy.seq.load(Ordering::Relaxed);
        copy.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        let written = displays.len().min(copy.cells.len());
        for (cell, display) in copy.cells.iter().zip(displays) {
            cell.key.store(display.key.0, Ordering::Relaxed);
            // One more than the number of the name, so that 0 stays "no name".
            cell.name.store(
                display.name.map_or(0, |name| name.raw().wrapping_add(1)),
                Ordering::Relaxed,
            );
            cell.position.store(
                pack(
                    display.position_px[0].cast_unsigned(),
                    display.position_px[1].cast_unsigned(),
                ),
                Ordering::Relaxed,
            );
            cell.size.store(
                pack(display.size_px[0], display.size_px[1]),
                Ordering::Relaxed,
            );
            cell.scale.store(display.scale.to_bits(), Ordering::Relaxed);
            cell.nominal.store(
                display
                    .nominal
                    .map_or(0, |rate| pack(rate.num(), rate.den())),
                Ordering::Relaxed,
            );
            let (least, most) = display
                .variable_range
                .map_or((0, 0), |(least, most)| (least.0, most.0));
            cell.least.store(least, Ordering::Relaxed);
            cell.most.store(most, Ordering::Relaxed);
            cell.current_headroom
                .store(bits_of(display.hdr.current_headroom), Ordering::Relaxed);
            cell.potential_headroom
                .store(bits_of(display.hdr.potential_headroom), Ordering::Relaxed);
            cell.peak_nits
                .store(bits_of(display.hdr.peak_nits), Ordering::Relaxed);
        }
        copy.count.store(
            u32::try_from(written).unwrap_or(u32::MAX),
            Ordering::Relaxed,
        );
        copy.seq
            .store(seq.wrapping_add(1).wrapping_add(1), Ordering::Release);
        // The cast is exact: `next` is 0 or 1.
        self.current.store(next as u8, Ordering::Release);
        // After the readers are sent to the new list: a reader that sees this version reads it,
        // or a later one.
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Reads the copy `at` into `out`: whether it was read whole.
    fn read_copy(&self, at: usize, out: &mut Vec<DisplayInfo>) -> bool {
        let copy = &self.copies[at];
        let before = copy.seq.load(Ordering::Acquire);
        if before & 1 != 0 {
            return false;
        }
        out.clear();
        let count = usize::try_from(copy.count.load(Ordering::Relaxed)).unwrap_or(0);
        for cell in copy.cells.iter().take(count) {
            let (x, y) = split(cell.position.load(Ordering::Relaxed));
            let (width, height) = split(cell.size.load(Ordering::Relaxed));
            let (num, den) = split(cell.nominal.load(Ordering::Relaxed));
            let least = cell.least.load(Ordering::Relaxed);
            let most = cell.most.load(Ordering::Relaxed);
            out.push(DisplayInfo {
                key: DisplayKey(cell.key.load(Ordering::Relaxed)),
                name: cell
                    .name
                    .load(Ordering::Relaxed)
                    .checked_sub(1)
                    .and_then(NameId::from_raw),
                position_px: [x.cast_signed(), y.cast_signed()],
                size_px: [width, height],
                scale: f64::from_bits(cell.scale.load(Ordering::Relaxed)),
                nominal: Rate::new(num, den).ok().filter(|_| den != 0),
                variable_range: (least > 0 && most > 0)
                    .then_some((NanoDuration(least), NanoDuration(most))),
                hdr: HdrCaps {
                    current_headroom: of_bits(cell.current_headroom.load(Ordering::Relaxed)),
                    potential_headroom: of_bits(cell.potential_headroom.load(Ordering::Relaxed)),
                    peak_nits: of_bits(cell.peak_nits.load(Ordering::Relaxed)),
                },
            });
        }
        fence(Ordering::Acquire);
        copy.seq.load(Ordering::Relaxed) == before
    }

    /// The view the commands read through.
    pub(crate) fn view(&self) -> DisplayListView<'_> {
        DisplayListView { board: self }
    }
}

/// Two 32-bit numbers in one word, the first high.
pub(crate) fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << HALF_BITS) | u64::from(low)
}

/// The two halves of a word.
pub(crate) fn split(word: u64) -> (u32, u32) {
    // The casts keep each half, as asked.
    ((word >> HALF_BITS) as u32, word as u32)
}

/// The list of the displays, read without a lock.
pub struct DisplayListView<'a> {
    board: &'a DisplayBoard,
}

impl DisplayListView<'_> {
    /// Writes the displays into `out`: the list now, or, when a read crossed the writes of the
    /// main thread `window.display.read_retries` times, the previous one, kept beside; whether
    /// the list given is the previous one.
    pub fn read(&self, out: &mut Vec<DisplayInfo>) -> bool {
        let board = self.board;
        for _ in 0..board.read_retries() {
            let at = usize::from(board.current.load(Ordering::Acquire) & 1);
            if board.read_copy(at, out) {
                return false;
            }
            core::hint::spin_loop();
        }
        board.stale_reads.fetch_add(1, Ordering::Relaxed);
        let previous = 1 - usize::from(board.current.load(Ordering::Acquire) & 1);
        if !board.read_copy(previous, out) {
            out.clear();
        }
        true
    }

    /// Whether the system notifies a change of the displays.
    pub fn notified(&self) -> bool {
        self.board.notified()
    }

    /// The version of the list: raised each time the loop writes a list that changed (a display
    /// added or removed, or one whose place, size, scale, cadence, range or high range changed),
    /// the headroom of the high range now alone comprised, which the threads that present follow
    /// (§3.13); never when a read finds the same. One load, no lock: a reader keeps the version it
    /// last read the list at, and reads the list again only when this one differs. Read before the
    /// list, so that a change written between the two is seen at the next look.
    pub fn version(&self) -> u64 {
        self.board.version.load(Ordering::Acquire)
    }
}

/// The main thread's side of the displays: the list kept, compared with each read.
pub(crate) struct DisplayKeeper {
    kept: DisplayTable,
    read: DisplayTable,
    /// What the source read last.
    reads: DisplayReads,
}

impl DisplayKeeper {
    /// A keeper of `capacity` displays.
    pub(crate) fn new(capacity: NonZeroUsize) -> Self {
        Self {
            kept: DisplayTable::new(capacity),
            read: DisplayTable::new(capacity),
            reads: DisplayReads::default(),
        }
    }

    /// Reads the displays of `source` and, when they changed, writes them on `board`: what
    /// changed.
    pub(crate) fn reread(
        &mut self,
        source: &mut dyn DisplaySource,
        board: &DisplayBoard,
    ) -> DisplayChanges {
        board.set_notified(source.notifies_changes());
        self.reads = source.reads();
        self.read.clear();
        if source.read(&mut self.read) == DisplayReadOutcome::NoDisplay {
            self.read.clear();
        }
        board
            .past_capacity
            .store(self.read.past_capacity, Ordering::Relaxed);
        let changed = changes(self.kept.displays(), self.read.displays());
        if changed.any() {
            board.write(self.read.displays());
            self.kept.copy_from(&self.read);
        }
        changed
    }

    /// The displays as last read.
    pub(crate) fn kept(&self) -> &[DisplayInfo] {
        self.kept.displays()
    }

    /// What the source read last.
    pub(crate) fn reads(&self) -> DisplayReads {
        self.reads
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_base::{NanoDuration, Rate};

    use super::{
        DisplayBoard, DisplayInfo, DisplayKeeper, DisplayKey, DisplayReadOutcome, DisplaySource,
        DisplayTable, HdrCaps,
    };

    fn display(key: u64, rate: Option<Rate>) -> DisplayInfo {
        DisplayInfo {
            key: DisplayKey(key),
            name: None,
            position_px: [0, 0],
            size_px: [1920, 1080],
            scale: 1.0,
            nominal: rate,
            variable_range: None,
            hdr: HdrCaps::default(),
        }
    }

    /// Displays given by the test, with the reads counted.
    struct Given(Vec<DisplayInfo>, u32);

    impl DisplaySource for Given {
        fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome {
            self.1 += 1;
            out.clear();
            for display in &self.0 {
                out.push(*display);
            }
            if self.0.is_empty() {
                DisplayReadOutcome::NoDisplay
            } else {
                DisplayReadOutcome::Read
            }
        }

        fn notifies_changes(&self) -> bool {
            false
        }

        fn reads(&self) -> super::DisplayReads {
            super::DisplayReads::default()
        }
    }

    fn two() -> NonZeroUsize {
        NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN)
    }

    #[test]
    fn display_rate_read_not_assumed() {
        // A cadence of 59.94 Hz is kept as its fraction; a display that says none has none.
        let Ok(ntsc) = Rate::new(60_000, 1_001) else {
            panic!("a rate of 60000/1001");
        };
        let board = DisplayBoard::new(two());
        let mut keeper = DisplayKeeper::new(two());
        let mut source = Given(vec![display(1, Some(ntsc)), display(2, None)], 0);
        let changed = keeper.reread(&mut source, &board);
        assert_eq!(changed.added, 2);
        let mut out = Vec::new();
        assert!(!board.view().read(&mut out));
        assert_eq!(out[0].nominal, Some(ntsc));
        assert_eq!(out[1].nominal, None);
        assert_eq!(out[1].max_refresh_hz(), None);
        let top = DisplayInfo {
            variable_range: Some((NanoDuration(4_166_667), NanoDuration(41_666_667))),
            ..display(3, Some(Rate::whole(60)))
        };
        assert!(
            top.max_refresh_hz()
                .is_some_and(|hz| hz > 239.0 && hz < 241.0)
        );
    }

    #[test]
    fn a_name_of_any_number_and_no_name_are_read_back() {
        // Every number of a name is written one more, so that no name, written 0, is never read
        // as a name, nor a name as none.
        let board = DisplayBoard::new(two());
        let named = t3dd_collections::NameId::from_raw(0);
        let mut first = display(1, None);
        first.name = named;
        let mut keeper = DisplayKeeper::new(two());
        let mut source = Given(vec![first, display(2, None)], 0);
        keeper.reread(&mut source, &board);
        let mut out = Vec::new();
        board.view().read(&mut out);
        assert_eq!(out[0].name, named);
        assert_eq!(out[1].name, None);
    }

    #[test]
    fn display_list_read_is_bounded() {
        // Past its capacity, a display is counted, not written; a read that changes nothing
        // writes nothing.
        let board = DisplayBoard::new(two());
        board.set_read_retries(4);
        let mut keeper = DisplayKeeper::new(two());
        let mut source = Given((1..=3).map(|key| display(key, None)).collect(), 0);
        keeper.reread(&mut source, &board);
        assert_eq!(keeper.kept().len(), 2);
        assert_eq!(keeper.read.past_capacity, 1);
        assert_eq!(board.past_capacity(), 1);
        let again = keeper.reread(&mut source, &board);
        assert!(!again.any());
        let mut out = Vec::new();
        board.view().read(&mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(board.stale_reads(), 0);
        source.0.clear();
        let gone = keeper.reread(&mut source, &board);
        assert_eq!(gone.removed, 2);
        board.view().read(&mut out);
        assert!(out.is_empty());
    }
}
