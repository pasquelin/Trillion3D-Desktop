//! The table of the windows (`docs/design/presentation.md` §3.7): `window.max` slots, reserved
//! when the module starts. Two sides:
//!
//! - **the board**, shared: the state and the generation of each slot, changed by exchange (a
//!   client reserves a slot for a window asked, the main thread opens and frees it), and what the
//!   commands read of a window (its size, its flags, its title), written by the main thread alone
//!   under a sequence number, read by any thread without a lock, a read that crosses a write
//!   trying again;
//! - **the table**, the main thread's alone: the window of the system of each slot, its focus,
//!   and the turn asked for it (16.17 (n) (3)), the nearest kept in one field.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering, fence};

use t3dd_base::{Nanos, RawHandle};
use t3dd_collections::NameId;

use crate::backend::{NativeWindowId, PAIR};
use crate::client::{WindowId, WindowView};
use crate::cursor::CursorMode;

/// Fixed (format): the life of a slot, its number in the word of the board.
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SlotState {
    /// No window.
    Free = 0,
    /// Reserved by a client for a window asked; the main thread creates it at its next turn.
    Asked = 1,
    /// The window of the system exists.
    Open = 2,
    /// Its surface is released, then its window destroyed, on the main thread.
    Closing = 3,
}

impl SlotState {
    /// The state of its number.
    fn of(number: u8) -> Self {
        match number {
            1 => Self::Asked,
            2 => Self::Open,
            3 => Self::Closing,
            _ => Self::Free,
        }
    }
}

/// Fixed (format): the bits of the flags of a window on the board.
pub(crate) mod flag {
    /// Fixed (format): it has the focus.
    pub(crate) const FOCUSED: u32 = 1;
    /// Fixed (format): it is hidden from sight.
    pub(crate) const OCCLUDED: u32 = 1 << 1;
    /// Fixed (format): it is minimised.
    pub(crate) const MINIMIZED: u32 = 1 << 2;
    /// Fixed (format): it is maximised.
    pub(crate) const MAXIMIZED: u32 = 1 << 3;
    /// Fixed (format): it is shown.
    pub(crate) const VISIBLE: u32 = 1 << 4;
    /// Fixed (format): the method of input is open for it.
    pub(crate) const IME: u32 = 1 << 5;
    /// Fixed (format): it takes the whole display.
    pub(crate) const BORDERLESS: u32 = 1 << 6;
}

/// Fixed (math): the bits of a 32-bit half of a packed pair.
const HALF_BITS: u32 = 32;

/// Packs two 32-bit numbers into a word.
fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << HALF_BITS) | u64::from(low)
}

/// The two 32-bit numbers of a word.
fn unpack(word: u64) -> (u32, u32) {
    // The cast keeps the low half, as asked.
    ((word >> HALF_BITS) as u32, word as u32)
}

/// One slot of the board.
#[derive(Default)]
struct BoardSlot {
    /// Its life, changed by exchange.
    state: AtomicU8,
    /// Its generation, raised when it is freed: a handle of an older one is refused.
    generation: AtomicU32,
    /// Even when its fields are whole; odd while the main thread writes them.
    seq: AtomicU32,
    /// The raw number of its title; 0 for none.
    title: AtomicU32,
    /// Its size, width high.
    size: AtomicU64,
    /// Its position, x high, each the bits of an `i32`.
    position: AtomicU64,
    /// The bits of its scale.
    scale: AtomicU64,
    /// Its flags (`flag`).
    flags: AtomicU32,
    /// The number of its cursor mode.
    cursor: AtomicU8,
    /// The holders of its native window.
    holders: AtomicU32,
}

/// What the commands read of a window, written by the main thread under the sequence number.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Described {
    pub(crate) title: Option<NameId>,
    pub(crate) size_px: [u32; PAIR],
    pub(crate) position_px: [i32; PAIR],
    pub(crate) scale: f64,
    pub(crate) flags: u32,
    pub(crate) cursor: CursorMode,
    pub(crate) holders: u32,
}

/// The shared side of the table.
pub(crate) struct WindowBoard {
    slots: Box<[BoardSlot]>,
}

/// Fixed (math): the generation a slot starts at, and the one after the last.
const FIRST_GENERATION: NonZeroU32 = NonZeroU32::MIN;

impl WindowBoard {
    /// A board of `slots` slots, all free.
    pub(crate) fn new(slots: NonZeroUsize) -> Self {
        let slots: Box<[BoardSlot]> = (0..slots.get())
            .map(|_| {
                let slot = BoardSlot::default();
                slot.generation
                    .store(FIRST_GENERATION.get(), Ordering::Relaxed);
                slot
            })
            .collect();
        Self { slots }
    }

    /// The slots.
    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    /// The handle of the window of `slot` at its generation now.
    fn id_of(&self, slot: usize) -> Option<WindowId> {
        let index = u32::try_from(slot).ok()?;
        let generation = NonZeroU32::new(self.slots.get(slot)?.generation.load(Ordering::Acquire))?;
        Some(WindowId::from_raw(RawHandle::new(index, generation)))
    }

    /// The slot of `id` when its generation is the slot's.
    fn slot_of(&self, id: WindowId) -> Option<(usize, &BoardSlot)> {
        let raw = id.raw();
        let at = usize::try_from(raw.index()).ok()?;
        let slot = self.slots.get(at)?;
        (slot.generation.load(Ordering::Acquire) == raw.generation().get()).then_some((at, slot))
    }

    /// Reserves a free slot for a window asked: `None` when every slot is taken. A scan of at most
    /// `window.max` slots, one exchange per free slot met.
    pub(crate) fn claim(&self) -> Option<WindowId> {
        for (at, slot) in self.slots.iter().enumerate() {
            if slot
                .state
                .compare_exchange(
                    SlotState::Free as u8,
                    SlotState::Asked as u8,
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                )
                .is_ok()
            {
                return self.id_of(at);
            }
        }
        None
    }

    /// Gives back a slot reserved whose request did not enter the queue: no handle was given out.
    pub(crate) fn unclaim(&self, id: WindowId) {
        if let Some((_, slot)) = self.slot_of(id) {
            slot.state.store(SlotState::Free as u8, Ordering::Release);
        }
    }

    /// The state of the window `id`; `None` when its slot moved to another generation.
    pub(crate) fn state_of(&self, id: WindowId) -> Option<SlotState> {
        self.slot_of(id)
            .map(|(_, slot)| SlotState::of(slot.state.load(Ordering::Acquire)))
    }

    /// Moves the window `id` from `from` to `to`, on the main thread: whether it was at `from`.
    pub(crate) fn move_state(&self, id: WindowId, from: SlotState, to: SlotState) -> bool {
        self.slot_of(id).is_some_and(|(_, slot)| {
            slot.state
                .compare_exchange(from as u8, to as u8, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        })
    }

    /// Frees the slot of `id`, its generation raised first, so that a client never reserves it
    /// under the old one; on the main thread.
    pub(crate) fn free(&self, id: WindowId) {
        if let Some((_, slot)) = self.slot_of(id) {
            let next = NonZeroU32::new(id.raw().generation().get().wrapping_add(1))
                .unwrap_or(FIRST_GENERATION);
            slot.generation.store(next.get(), Ordering::Release);
            slot.state.store(SlotState::Free as u8, Ordering::Release);
        }
    }

    /// Writes what the commands read of the window of `slot`, on the main thread, its one writer.
    pub(crate) fn describe(&self, slot: usize, described: &Described) {
        let Some(cell) = self.slots.get(slot) else {
            return;
        };
        let seq = cell.seq.load(Ordering::Relaxed);
        cell.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        cell.title
            .store(described.title.map_or(0, NameId::raw), Ordering::Relaxed);
        cell.size.store(
            pack(described.size_px[0], described.size_px[1]),
            Ordering::Relaxed,
        );
        cell.position.store(
            pack(
                described.position_px[0].cast_unsigned(),
                described.position_px[1].cast_unsigned(),
            ),
            Ordering::Relaxed,
        );
        cell.scale
            .store(described.scale.to_bits(), Ordering::Relaxed);
        cell.flags.store(described.flags, Ordering::Relaxed);
        cell.cursor
            .store(described.cursor.number(), Ordering::Relaxed);
        cell.holders.store(described.holders, Ordering::Relaxed);
        cell.seq
            .store(seq.wrapping_add(1).wrapping_add(1), Ordering::Release);
    }

    /// What the commands read of the window `id`, in at most `tries` reads.
    pub(crate) fn view(&self, id: WindowId, tries: u32) -> Option<WindowView> {
        let (at, _) = self.slot_of(id)?;
        self.view_slot(at, tries).filter(|view| view.id == id)
    }

    /// What the commands read of the window of `slot`: `None` for a free slot, or a read that
    /// crossed the writes of the main thread `tries` times (`window.display.read_retries`, which
    /// bounds the reads of the table as those of the displays).
    pub(crate) fn view_slot(&self, slot: usize, tries: u32) -> Option<WindowView> {
        let cell = self.slots.get(slot)?;
        let state = SlotState::of(cell.state.load(Ordering::Acquire));
        if state == SlotState::Free {
            return None;
        }
        let id = self.id_of(slot)?;
        for _ in 0..tries.max(1) {
            let before = cell.seq.load(Ordering::Acquire);
            if before & 1 != 0 {
                core::hint::spin_loop();
                continue;
            }
            let title = NameId::from_raw(cell.title.load(Ordering::Relaxed));
            let (width, height) = unpack(cell.size.load(Ordering::Relaxed));
            let (x, y) = unpack(cell.position.load(Ordering::Relaxed));
            let scale = f64::from_bits(cell.scale.load(Ordering::Relaxed));
            let flags = cell.flags.load(Ordering::Relaxed);
            let cursor = CursorMode::of_number(cell.cursor.load(Ordering::Relaxed));
            let holders = cell.holders.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            if cell.seq.load(Ordering::Relaxed) != before {
                continue;
            }
            return Some(WindowView {
                id,
                created: state != SlotState::Asked,
                title,
                size_px: [width, height],
                position_px: [x.cast_signed(), y.cast_signed()],
                scale,
                focused: flags & flag::FOCUSED != 0,
                occluded: flags & flag::OCCLUDED != 0,
                minimized: flags & flag::MINIMIZED != 0,
                maximized: flags & flag::MAXIMIZED != 0,
                visible: flags & flag::VISIBLE != 0,
                cursor,
                ime: flags & flag::IME != 0,
                borderless: flags & flag::BORDERLESS != 0,
                holders,
            });
        }
        None
    }
}

/// The main thread's side of one slot.
#[derive(Clone, Copy, Default)]
struct TableSlot {
    /// The window of the system, once created.
    native: Option<NativeWindowId>,
    /// The handle of the window.
    id: Option<WindowId>,
    /// What the commands read of it, as last written.
    described: Described,
    /// The time of the turn asked for it, on the clock of the engine.
    turn_at: Option<Nanos>,
    /// Marked due at the passage whose time reached its turn: what the writer of the tests reads.
    #[cfg(any(test, feature = "conformance"))]
    due: bool,
}

/// The main thread's side of the table.
pub(crate) struct WindowTable {
    slots: Box<[TableSlot]>,
    /// The windows that have the focus: the process has it while one does.
    focused: u32,
    /// The slot of the last window an event named: the events of one window come in runs.
    last_hit: usize,
    /// The nearest turn asked, kept in one field, computed again only when a turn is posed,
    /// taken off, served, or its window destroyed.
    nearest: Option<Nanos>,
}

impl WindowTable {
    /// A table of `slots` slots.
    pub(crate) fn new(slots: NonZeroUsize) -> Self {
        Self {
            slots: vec![TableSlot::default(); slots.get()].into_boxed_slice(),
            focused: 0,
            last_hit: 0,
            nearest: None,
        }
    }

    /// Notes the window `id` created as `native`, in its slot; its first description.
    pub(crate) fn open(&mut self, id: WindowId, native: NativeWindowId, described: Described) {
        if let Some(slot) = self.slots.get_mut(index_of(id)) {
            *slot = TableSlot {
                native: Some(native),
                id: Some(id),
                described,
                ..TableSlot::default()
            };
        }
    }

    /// The window of the system of `id`, when its slot holds it.
    pub(crate) fn native_of(&self, id: WindowId) -> Option<NativeWindowId> {
        self.slots
            .get(index_of(id))
            .filter(|slot| slot.id == Some(id))
            .and_then(|slot| slot.native)
    }

    /// The slot and the handle of the window of the system `native`: the slot of the last hit
    /// first, then a scan.
    pub(crate) fn find(&mut self, native: NativeWindowId) -> Option<(usize, WindowId)> {
        let hit = |slot: &TableSlot| slot.native == Some(native);
        let at = if self.slots.get(self.last_hit).is_some_and(hit) {
            self.last_hit
        } else {
            self.slots.iter().position(hit)?
        };
        self.last_hit = at;
        self.slots
            .get(at)
            .and_then(|slot| slot.id)
            .map(|id| (at, id))
    }

    /// The description of the window of `slot`, to change and write back.
    pub(crate) fn described_mut(&mut self, slot: usize) -> Option<&mut Described> {
        self.slots.get_mut(slot).map(|slot| &mut slot.described)
    }

    /// Notes the focus of the window of `slot`: whether at least one window has it now.
    pub(crate) fn set_focus(&mut self, slot: usize, focused: bool) -> bool {
        if let Some(kept) = self.slots.get_mut(slot) {
            let was = kept.described.flags & flag::FOCUSED != 0;
            if was != focused {
                if focused {
                    kept.described.flags |= flag::FOCUSED;
                    self.focused += 1;
                } else {
                    kept.described.flags &= !flag::FOCUSED;
                    self.focused = self.focused.saturating_sub(1);
                }
            }
        }
        self.any_focused()
    }

    /// Whether the window `id` has the focus.
    pub(crate) fn is_focused(&self, id: WindowId) -> bool {
        self.slots
            .get(index_of(id))
            .is_some_and(|slot| slot.id == Some(id) && slot.described.flags & flag::FOCUSED != 0)
    }

    /// Whether at least one window has the focus.
    pub(crate) fn any_focused(&self) -> bool {
        self.focused > 0
    }

    /// Forgets the window of `id`: its focus, its turn; the nearest turn computed again when it had
    /// one. Gives its window of the system back.
    pub(crate) fn close(&mut self, id: WindowId) -> Option<NativeWindowId> {
        let slot = self.slots.get_mut(index_of(id))?;
        if slot.id != Some(id) {
            return None;
        }
        if slot.described.flags & flag::FOCUSED != 0 {
            self.focused = self.focused.saturating_sub(1);
        }
        let native = slot.native;
        let had_turn = slot.turn_at.is_some();
        *slot = TableSlot::default();
        if had_turn {
            self.recompute_nearest();
        }
        native
    }

    /// Every window open, in the order of the slots.
    pub(crate) fn open_ids(&self) -> impl Iterator<Item = WindowId> + '_ {
        self.slots.iter().filter_map(|slot| slot.id)
    }

    /// Poses or takes off the time of the turn asked for `window` (16.17 (n) (3)): the nearest
    /// computed again. Its only caller in this lot is the writer of the tests; the line of the
    /// hook of the main thread (`fenetre-systeme`) calls it in the module shipped.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn ask_turn_at(&mut self, window: WindowId, at: Option<Nanos>) {
        let Some(slot) = self.slots.get_mut(index_of(window)) else {
            return;
        };
        if slot.id != Some(window) {
            return;
        }
        slot.turn_at = at;
        self.recompute_nearest();
    }

    /// The nearest turn asked.
    pub(crate) fn nearest(&self) -> Option<Nanos> {
        self.nearest
    }

    /// (a) of the order of a passage: the windows whose turn `now` reached are marked due, their
    /// time taken off at this very passage — a time served left posed would turn the loop without
    /// end — and the nearest computed again. A walk of the slots only when a turn is due.
    pub(crate) fn mark_due(&mut self, now: Nanos) {
        if self.nearest.is_none_or(|nearest| nearest > now) {
            return;
        }
        for slot in &mut self.slots {
            if slot.turn_at.is_some_and(|at| at <= now) {
                slot.turn_at = None;
                #[cfg(any(test, feature = "conformance"))]
                {
                    slot.due = true;
                }
            }
        }
        self.recompute_nearest();
    }

    /// The windows marked due at this passage, their marks taken off: what (b) of the order of a
    /// passage serves.
    #[cfg(any(test, feature = "conformance"))]
    pub(crate) fn take_due(&mut self, out: &mut Vec<WindowId>) {
        for slot in &mut self.slots {
            if core::mem::take(&mut slot.due)
                && let Some(id) = slot.id
            {
                out.push(id);
            }
        }
    }

    /// The nearest of the times asked: a walk of the slots.
    fn recompute_nearest(&mut self) {
        self.nearest = self.slots.iter().filter_map(|slot| slot.turn_at).min();
    }
}

/// The slot of a handle.
fn index_of(id: WindowId) -> usize {
    usize::try_from(id.raw().index()).unwrap_or(usize::MAX)
}

/// Fixed (format): the bits of the slot in the compact form of a window written in a record of
/// input, beside its generation; one more than the slot, so that 0 stays `NO_WINDOW`. Nine bits
/// hold the 256 slots `window.max` allows at most.
const COMPACT_SLOT_BITS: u32 = 9;

/// The compact form of a window in a record of input (`InputRecord::window`): its slot plus one
/// in the low bits, its generation above, never `NO_WINDOW`.
pub(crate) fn compact(id: WindowId) -> u32 {
    let raw = id.raw();
    (raw.generation().get() << COMPACT_SLOT_BITS) | (raw.index() + 1)
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use t3dd_base::Nanos;

    use super::{SlotState, WindowBoard, WindowTable, compact};
    use crate::backend::NativeWindowId;

    fn four() -> NonZeroUsize {
        NonZeroUsize::new(4).unwrap_or(NonZeroUsize::MIN)
    }

    #[test]
    fn stale_window_handle_refused() {
        let board = WindowBoard::new(four());
        let Some(first) = board.claim() else {
            panic!("a free slot is claimed");
        };
        assert!(board.move_state(first, SlotState::Asked, SlotState::Open));
        assert_eq!(board.state_of(first), Some(SlotState::Open));
        board.free(first);
        // The slot is free under a new generation: the old handle is refused.
        assert_eq!(board.state_of(first), None);
        assert!(board.view(first, 1).is_none());
        let Some(second) = board.claim() else {
            panic!("the freed slot is claimed again");
        };
        assert_eq!(second.raw().index(), first.raw().index());
        assert_ne!(second, first);
        assert_ne!(compact(second), compact(first));
        assert_ne!(compact(second), t3dd_input::NO_WINDOW);
    }

    #[test]
    fn a_full_board_claims_nothing_and_a_claim_given_back_frees_its_slot() {
        let board = WindowBoard::new(four());
        let claimed: Vec<_> = (0..4).filter_map(|_| board.claim()).collect();
        assert_eq!(claimed.len(), 4);
        assert!(board.claim().is_none());
        board.unclaim(claimed[2]);
        assert_eq!(board.claim(), Some(claimed[2]));
    }

    #[test]
    fn the_nearest_turn_follows_the_times_posed_served_and_destroyed() {
        let board = WindowBoard::new(four());
        let mut table = WindowTable::new(four());
        let ids: Vec<_> = (0..2).filter_map(|_| board.claim()).collect();
        for (n, id) in ids.iter().enumerate() {
            table.open(*id, NativeWindowId(n as u64), super::Described::default());
        }
        table.ask_turn_at(ids[0], Some(Nanos(300)));
        table.ask_turn_at(ids[1], Some(Nanos(200)));
        assert_eq!(table.nearest(), Some(Nanos(200)));
        table.ask_turn_at(ids[1], None);
        assert_eq!(table.nearest(), Some(Nanos(300)));
        table.mark_due(Nanos(299));
        assert_eq!(table.nearest(), Some(Nanos(300)));
        table.mark_due(Nanos(300));
        assert_eq!(table.nearest(), None);
        let mut due = Vec::new();
        table.take_due(&mut due);
        assert_eq!(due, vec![ids[0]]);
        table.ask_turn_at(ids[0], Some(Nanos(500)));
        assert_eq!(table.close(ids[0]), Some(NativeWindowId(0)));
        assert_eq!(table.nearest(), None);
    }
}
