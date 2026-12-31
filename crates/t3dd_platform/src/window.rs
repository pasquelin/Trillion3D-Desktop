//! The table of the windows (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.7): `window.max` slots, reserved
//! when the module starts. Two sides:
//!
//! - **the board**, shared: the state and the generation of each slot, changed by exchange (a
//!   client reserves a slot for a window asked, the main thread opens and frees it), and what the
//!   commands read of a window (its title, its size, its flags, its mode), written by the main
//!   thread alone under a sequence number, read by any thread without a lock, a read that crosses
//!   a write trying again. The title lives in the slot, in `window.title_max_bytes` bytes, never
//!   in the table of the names, which keeps a name for the life of the process;
//! - **the table**, the main thread's alone: the window of the system of each slot, its focus, the
//!   bounds of the display it is on, and the turn asked for it (16.17 (n) (3)), the nearest kept
//!   in one field.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::Arc;

use arc_swap::ArcSwapOption;
use t3dd_base::{Nanos, RawHandle, pair_of_word, word_of_pair};
use t3dd_math::PAIR_PARTS;

use crate::backend::{NativeWindowId, WindowError};
use crate::client::{WindowId, WindowMode, WindowSpec, WindowView};
use crate::cursor::{CursorIcon, CursorMode};
use crate::display::{DisplayInfo, DisplayKey};
use crate::header::WindowHeader;
use crate::line::SurfaceState;
use crate::settings::WindowModeKind;
use crate::sight::SettlingSight;

/// Fixed (format): the life of a slot, its rank in the word of the board.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SlotState {
    /// No window.
    Free,
    /// Reserved by a client for a window asked; the main thread creates it at its next turn.
    Asked,
    /// The window of the system exists.
    Open,
    /// Its surface is released, then its window destroyed, on the main thread.
    Closing,
}

t3dd_base::define_choice_table!(pub(crate) SlotState { Free, Asked, Open, Closing } read byte);

impl SlotState {
    /// The state of its byte; a free slot for a byte no state has.
    fn of(byte: u8) -> Self {
        Self::from_byte(byte).unwrap_or(Self::Free)
    }

    /// Whether it holds a window asked or open.
    fn holds_window(self) -> bool {
        matches!(self, Self::Asked | Self::Open)
    }
}

/// Fixed (format): the bits of the flags of a window on the board.
pub(crate) mod flag {
    /// Fixed (format): it has the focus.
    pub(crate) const FOCUSED: u32 = 1;
    /// Fixed (format): the system says it out of sight.
    pub(crate) const OCCLUDED: u32 = 1 << 1;
    /// Fixed (format): it is minimised.
    pub(crate) const MINIMIZED: u32 = 1 << 2;
    /// Fixed (format): it is maximised.
    pub(crate) const MAXIMIZED: u32 = 1 << 3;
    /// Fixed (format): it is shown.
    pub(crate) const VISIBLE: u32 = 1 << 4;
    /// Fixed (format): the method of input is open for it.
    pub(crate) const IME: u32 = 1 << 5;
    /// Fixed (format): the system draws its frame.
    pub(crate) const DECORATED: u32 = 1 << 6;
    /// Fixed (format): its mode names a display.
    pub(crate) const NAMES_DISPLAY: u32 = 1 << 7;
    /// Fixed (format): the system gives it a display of the list.
    pub(crate) const ON_DISPLAY: u32 = 1 << 8;
    /// Fixed (format): its header is the interface's.
    pub(crate) const OWN_HEADER: u32 = 1 << 9;
    /// Fixed (format): its program draws in it by a surface of its own.
    pub(crate) const OWN_SURFACE: u32 = 1 << 10;
    /// Fixed (format): its program alone closes it.
    pub(crate) const OWN_CLOSE: u32 = 1 << 11;
    /// Fixed (format): what the system said last of its sight may be old: a menu of the system holds the
    /// main thread, where the changes of sight are told.
    pub(crate) const SIGHT_OLD: u32 = 1 << 12;
    /// Fixed (format): its document is marked as not saved.
    pub(crate) const DOCUMENT_EDITED: u32 = 1 << 13;
    /// Fixed (format): the area of its composition was given.
    pub(crate) const COMPOSITION_AREA: u32 = 1 << 14;
    /// Fixed (format): what is read of a window from the moment it is asked, before the main thread
    /// makes it.
    pub(crate) const ASKED: u32 = OWN_HEADER | OWN_CLOSE;

    /// Whether a window of these flags is hidden from sight: the system says it, or it is
    /// minimised, or not shown. The last two are known without the system, which says no change
    /// for a window it already held out of sight (behind a locked screen, from its start). What the
    /// system said is not believed while it may be old: a window that draws for nothing is better than
    /// one in sight that draws nothing.
    pub(crate) const fn hidden(flags: u32) -> bool {
        flags & (OCCLUDED | SIGHT_OLD) == OCCLUDED || flags & MINIMIZED != 0 || flags & VISIBLE == 0
    }
}

/// Fixed (math): the generation a slot starts at, and the one after the last.
const FIRST_GENERATION: NonZeroU32 = NonZeroU32::MIN;

/// One slot of the board.
struct BoardSlot {
    /// Its life, changed by exchange.
    state: AtomicU8,
    /// Its generation, raised when it is freed: a handle of an older one is refused.
    generation: AtomicU32,
    /// Even when its fields are whole; odd while the main thread writes them.
    seq: AtomicU32,
    /// The bytes of its title, `window.title_max_bytes` of them, and how many are written.
    title: Box<[AtomicU8]>,
    title_len: AtomicU32,
    /// Its size, width high.
    size: AtomicU64,
    /// Its position, x high, each the bits of an `i32`.
    position: AtomicU64,
    /// Its least size, width high; 0 for none.
    least_size: AtomicU64,
    /// The corner of the area of its composition, x high, and its size, width high, when
    /// `flag::COMPOSITION_AREA` says one.
    composition: [AtomicU64; PAIR_PARTS],
    /// The bits of its scale.
    scale: AtomicU64,
    /// Its flags (`flag`).
    flags: AtomicU32,
    /// The rank of its mode (`WindowModeKind::rank`).
    mode: AtomicU8,
    /// The display its mode names, when `flag::NAMES_DISPLAY` says one.
    display: AtomicU64,
    /// The display the system gives it, when `flag::ON_DISPLAY` says one.
    on_display: AtomicU64,
    /// The number of its cursor mode.
    cursor: AtomicU8,
    /// The number of the shape of its cursor.
    cursor_icon: AtomicU8,
    /// The holders of its native window.
    holders: AtomicU32,
    /// The number of the state of its surface (`SurfaceState`).
    surface: AtomicU8,
    /// The creations and changes asked of its window and not applied yet, by index, whatever
    /// the generation: raised by a client before it posts, lowered by the loop once applied.
    pending: AtomicU32,
    /// The changes of its window last refused, the same one never taken since; none of a window
    /// nothing was refused to. Written by the main thread alone, off the steady state.
    refused: ArcSwapOption<Vec<ChangeRefused>>,
    /// The window of the slot last refused as the loop was to make it, which no longer exists: kept
    /// past its slot, until the next one refused there. Written as `refused` is.
    uncreated: ArcSwapOption<CreationRefused>,
}

/// A window the loop could not make: the generation it was asked under, the code and the reason.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct CreationRefused {
    generation: NonZeroU32,
    pub(crate) code: t3dd_base::ErrorCode,
    pub(crate) message: String,
}

/// A change of a window refused, by the system or by the program that holds the window.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ChangeRefused {
    /// The change (`WindowChange::name`).
    pub(crate) change: &'static str,
    /// The code of the refusal, and why.
    pub(crate) code: t3dd_base::ErrorCode,
    pub(crate) message: String,
}

impl BoardSlot {
    /// A free slot of `title_bytes` bytes of title.
    fn new(title_bytes: usize) -> Self {
        Self {
            state: AtomicU8::new(SlotState::Free.byte()),
            generation: AtomicU32::new(FIRST_GENERATION.get()),
            seq: AtomicU32::new(0),
            title: (0..title_bytes).map(|_| AtomicU8::new(0)).collect(),
            title_len: AtomicU32::new(0),
            size: AtomicU64::new(0),
            position: AtomicU64::new(0),
            least_size: AtomicU64::new(0),
            composition: [const { AtomicU64::new(0) }; PAIR_PARTS],
            scale: AtomicU64::new(0),
            flags: AtomicU32::new(0),
            mode: AtomicU8::new(0),
            display: AtomicU64::new(0),
            on_display: AtomicU64::new(0),
            cursor: AtomicU8::new(0),
            cursor_icon: AtomicU8::new(0),
            holders: AtomicU32::new(0),
            surface: AtomicU8::new(0),
            pending: AtomicU32::new(0),
            refused: ArcSwapOption::empty(),
            uncreated: ArcSwapOption::empty(),
        }
    }
}

/// What the commands read of a window, written by the main thread under the sequence number.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Described {
    pub(crate) size_px: [u32; PAIR_PARTS],
    pub(crate) position_px: [i32; PAIR_PARTS],
    pub(crate) least_size_px: Option<[u32; PAIR_PARTS]>,
    /// The corner and the size of the area of its composition.
    pub(crate) composition_area: Option<([i32; PAIR_PARTS], [u32; PAIR_PARTS])>,
    pub(crate) scale: f64,
    pub(crate) flags: u32,
    pub(crate) mode: WindowModeKind,
    pub(crate) display: Option<DisplayKey>,
    pub(crate) on_display: Option<DisplayKey>,
    pub(crate) cursor: CursorMode,
    pub(crate) cursor_icon: CursorIcon,
    pub(crate) holders: u32,
    pub(crate) surface: SurfaceState,
    /// When the main thread reads its sight again of the system, which said it out of sight as it was
    /// shown (`window.sight_settle_ms`); never written on the board.
    pub(crate) sight: SettlingSight,
}

impl Described {
    /// Notes `mode`: its number and the display it names.
    pub(crate) fn set_mode(&mut self, mode: WindowMode) {
        self.mode = WindowModeKind::of_mode(mode);
        self.display = mode.display();
    }
}

/// How a read of a slot of the board ended: what was read of the window, its whole description
/// by default.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum BoardRead<T = WindowView> {
    /// What was read of the window, read whole.
    Read(T),
    /// No window under this handle: its slot is free, or holds a newer one.
    Stale,
    /// The read crossed the writes of the main thread every time it tried.
    Busy,
}

/// The words of a slot that describe its window, as one read under the sequence number found them.
struct RawDescription {
    size: u64,
    position: u64,
    least_size: u64,
    composition: [u64; PAIR_PARTS],
    scale: u64,
    flags: u32,
    mode: u8,
    display: u64,
    on_display: u64,
    cursor: u8,
    cursor_icon: u8,
    holders: u32,
    surface: u8,
}

/// The longest prefix of `title` of at most `bytes` bytes, cut at the bound of a character.
pub(crate) fn bounded_title(title: &str, bytes: usize) -> &str {
    &title[..title.floor_char_boundary(bytes)]
}

/// The shared side of the table.
pub(crate) struct WindowBoard {
    slots: Box<[BoardSlot]>,
}

impl WindowBoard {
    /// A board of `slots` slots, all free, each with `title_bytes` bytes of title.
    pub(crate) fn new(slots: NonZeroUsize, title_bytes: NonZeroUsize) -> Self {
        let slots: Box<[BoardSlot]> = (0..slots.get())
            .map(|_| BoardSlot::new(title_bytes.get()))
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
                    SlotState::Free.byte(),
                    SlotState::Asked.byte(),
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

    /// Notes what `spec` says of `id`, just claimed, that is read from now on, before the main thread
    /// makes the window (`flag::ASKED`): that its header is the interface's, that its program alone
    /// closes it. The caller alone holds the slot until its request is posted.
    pub(crate) fn ask_flags(&self, id: WindowId, spec: &WindowSpec) {
        let mut asked = 0;
        if spec.header == WindowHeader::Own {
            asked |= flag::OWN_HEADER;
        }
        if spec.placement.own_close {
            asked |= flag::OWN_CLOSE;
        }
        if asked != 0
            && let Some((_, slot)) = self.slot_of(id)
        {
            slot.flags.fetch_or(asked, Ordering::Release);
        }
    }

    /// Notes that the change `change` of `id` was refused with `error`, in place of its refusal
    /// before: on the main thread, its one writer.
    pub(crate) fn refuse(&self, id: WindowId, change: &'static str, error: &WindowError) {
        let Some((_, slot)) = self.slot_of(id) else {
            return;
        };
        let mut refused = slot.refused.load().as_deref().cloned().unwrap_or_default();
        refused.retain(|kept| kept.change != change);
        refused.push(ChangeRefused {
            change,
            code: error.code(),
            message: error.0.message.to_string(),
        });
        slot.refused.store(Some(Arc::new(refused)));
    }

    /// Notes that the change `change` of `id` was taken: its refusal before is no longer said. On the
    /// main thread; one load, nothing written nor allocated, when it had none.
    pub(crate) fn took(&self, id: WindowId, change: &'static str) {
        let Some((_, slot)) = self.slot_of(id) else {
            return;
        };
        let kept = slot.refused.load();
        let Some(refused) = kept
            .as_deref()
            .filter(|refused| refused.iter().any(|kept| kept.change == change))
        else {
            return;
        };
        let left: Vec<_> = refused
            .iter()
            .filter(|kept| kept.change != change)
            .cloned()
            .collect();
        slot.refused
            .store((!left.is_empty()).then(|| Arc::new(left)));
    }

    /// The changes of `id` last refused, the same one not taken since; none for a window gone.
    pub(crate) fn refusals(&self, id: WindowId) -> Option<Arc<Vec<ChangeRefused>>> {
        let (_, slot) = self.slot_of(id)?;
        let refused = slot.refused.load_full();
        // Its generation read again: those of the next window of the slot are not its own.
        self.slot_of(id).and(refused)
    }

    /// Notes that the window `id` was refused with `error` as it was to be made, before its slot is
    /// freed: on the main thread.
    pub(crate) fn refuse_creation(&self, id: WindowId, error: &WindowError) {
        if let Some((_, slot)) = self.slot_of(id) {
            slot.uncreated.store(Some(Arc::new(CreationRefused {
                generation: id.raw().generation(),
                code: error.code(),
                message: error.0.message.to_string(),
            })));
        }
    }

    /// Why the window `id`, no longer in the table, was never made; none for one that was, or once
    /// another was refused in its slot.
    pub(crate) fn creation_refused(&self, id: WindowId) -> Option<Arc<CreationRefused>> {
        let raw = id.raw();
        let slot = self.slots.get(usize::try_from(raw.index()).ok()?)?;
        let refused = slot.uncreated.load_full()?;
        (refused.generation == raw.generation()).then_some(refused)
    }

    /// Whether `slot` holds a window asked or open: its state only, no description read.
    pub(crate) fn holds_window(&self, slot: usize) -> bool {
        self.slots
            .get(slot)
            .is_some_and(|cell| SlotState::of(cell.state.load(Ordering::Acquire)).holds_window())
    }

    /// The counter of the requests waiting for the slot of `id`, by its index.
    fn pending_of(&self, id: WindowId) -> Option<&AtomicU32> {
        let at = usize::try_from(id.raw().index()).ok()?;
        self.slots.get(at).map(|slot| &slot.pending)
    }

    /// Notes a creation or a change of `id` about to be posted.
    pub(crate) fn note_pending(&self, id: WindowId) {
        if let Some(pending) = self.pending_of(id) {
            pending.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Notes a creation or a change of `id` applied by the loop, or never posted.
    pub(crate) fn done_pending(&self, id: WindowId) {
        if let Some(pending) = self.pending_of(id) {
            // A count already at nothing stays there: a request never noted is never lowered.
            let _was = pending.try_update(Ordering::AcqRel, Ordering::Relaxed, |count| {
                count.checked_sub(1)
            });
        }
    }

    /// Whether a creation or a change of `id` waits for the loop.
    pub(crate) fn has_pending(&self, id: WindowId) -> bool {
        self.pending_of(id)
            .is_some_and(|pending| pending.load(Ordering::Acquire) > 0)
    }

    /// Gives back a slot reserved whose request did not enter the queue: no handle was given out.
    pub(crate) fn unclaim(&self, id: WindowId) {
        if let Some((_, slot)) = self.slot_of(id) {
            slot.flags.fetch_and(!flag::ASKED, Ordering::Release);
            slot.state.store(SlotState::Free.byte(), Ordering::Release);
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
                .compare_exchange(from.byte(), to.byte(), Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        })
    }

    /// Frees the slot of `id`, on the main thread: its description and its title emptied first,
    /// so that the next window of the slot never shows them while it is asked; then its
    /// generation raised, so that a client never reserves it under the old one.
    pub(crate) fn free(&self, id: WindowId) {
        if let Some((at, slot)) = self.slot_of(id) {
            self.describe(at, &Described::default(), Some(""));
            slot.refused.store(None);
            let next = NonZeroU32::new(id.raw().generation().get().wrapping_add(1))
                .unwrap_or(FIRST_GENERATION);
            slot.generation.store(next.get(), Ordering::Release);
            slot.state.store(SlotState::Free.byte(), Ordering::Release);
        }
    }

    /// Writes what the commands read of the window of `slot`, and its title when `title` gives
    /// one, cut at `window.title_max_bytes`: on the main thread, its one writer.
    pub(crate) fn describe(&self, slot: usize, described: &Described, title: Option<&str>) {
        let Some(cell) = self.slots.get(slot) else {
            return;
        };
        let seq = cell.seq.load(Ordering::Relaxed);
        cell.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        if let Some(title) = title {
            let title = bounded_title(title, cell.title.len());
            for (byte, kept) in title.bytes().zip(cell.title.iter()) {
                kept.store(byte, Ordering::Relaxed);
            }
            cell.title_len
                .store(u32::try_from(title.len()).unwrap_or(0), Ordering::Relaxed);
        }
        cell.size
            .store(word_of_pair(described.size_px), Ordering::Relaxed);
        cell.position.store(
            word_of_pair(described.position_px.map(i32::cast_unsigned)),
            Ordering::Relaxed,
        );
        cell.least_size.store(
            described.least_size_px.map_or(0, word_of_pair),
            Ordering::Relaxed,
        );
        let mut flags = described.flags;
        if let Some((corner, size)) = described.composition_area {
            flags |= flag::COMPOSITION_AREA;
            let words = [
                word_of_pair(corner.map(i32::cast_unsigned)),
                word_of_pair(size),
            ];
            for (kept, word) in cell.composition.iter().zip(words) {
                kept.store(word, Ordering::Relaxed);
            }
        }
        cell.scale
            .store(described.scale.to_bits(), Ordering::Relaxed);
        if described.display.is_some() {
            flags |= flag::NAMES_DISPLAY;
        }
        if described.on_display.is_some() {
            flags |= flag::ON_DISPLAY;
        }
        cell.flags.store(flags, Ordering::Relaxed);
        cell.mode.store(described.mode.byte(), Ordering::Relaxed);
        cell.display
            .store(described.display.map_or(0, |key| key.0), Ordering::Relaxed);
        cell.on_display.store(
            described.on_display.map_or(0, |key| key.0),
            Ordering::Relaxed,
        );
        cell.cursor
            .store(described.cursor.byte(), Ordering::Relaxed);
        cell.cursor_icon
            .store(described.cursor_icon.byte(), Ordering::Relaxed);
        cell.holders.store(described.holders, Ordering::Relaxed);
        cell.surface
            .store(described.surface.byte(), Ordering::Relaxed);
        cell.seq
            .store(seq.wrapping_add(1).wrapping_add(1), Ordering::Release);
    }

    /// What the commands read of the window `id`, in at most `tries` reads.
    pub(crate) fn view(&self, id: WindowId, tries: u32) -> BoardRead {
        let Some((at, _)) = self.slot_of(id) else {
            return BoardRead::Stale;
        };
        self.judged(id, self.view_slot(at, tries))
    }

    /// What a read of the slot of `id` says of `id` itself.
    fn judged(&self, id: WindowId, read: BoardRead) -> BoardRead {
        match read {
            BoardRead::Read(view) if view.id == id => BoardRead::Read(view),
            BoardRead::Read(_) => BoardRead::Stale,
            // Busy on a slot that holds another window now (freed, then taken again, as it was
            // read): `id` is gone, never busy.
            BoardRead::Busy if self.slot_of(id).is_none() => BoardRead::Stale,
            other => other,
        }
    }

    /// One read of the slot `slot` under its sequence number, tried at most `tries` times:
    /// `extract` reads what it wants of the slot between the two loads of the number, and the
    /// handle of the window of the slot at its generation then is checked again after it. A slot
    /// freed and taken again between the two loads is tried again; one that holds no window asked
    /// or open when its state is read last is `Stale`; a window that opened as it was read is still
    /// `Asked`, its description being written before it opens; `Busy` when every try crossed a write of the
    /// main thread on a slot that still holds a window, `Stale` otherwise. Nothing allocated here.
    fn read_slot<T>(
        &self,
        slot: usize,
        tries: u32,
        mut extract: impl FnMut(&BoardSlot) -> T,
    ) -> BoardRead<(WindowId, SlotState, T)> {
        let Some(cell) = self.slots.get(slot) else {
            return BoardRead::Stale;
        };
        for _ in 0..tries.max(1) {
            let before = cell.seq.load(Ordering::Acquire);
            if before & 1 != 0 {
                core::hint::spin_loop();
                continue;
            }
            let Some(id) = self.id_of(slot) else {
                return BoardRead::Stale;
            };
            // Read first: once open, its description is whole, whatever comes after.
            let began = SlotState::of(cell.state.load(Ordering::Acquire));
            let read = extract(cell);
            fence(Ordering::Acquire);
            // The description and the generation both read again: a slot freed and taken again
            // between the two reads is the window of another handle.
            if cell.seq.load(Ordering::Relaxed) != before
                || cell.generation.load(Ordering::Relaxed) != id.raw().generation().get()
            {
                continue;
            }
            // Its state read last: a window closing, or gone, while it was read is no window.
            let state = SlotState::of(cell.state.load(Ordering::Relaxed));
            if !state.holds_window() {
                return BoardRead::Stale;
            }
            let state = if began == state {
                state
            } else {
                SlotState::Asked
            };
            return BoardRead::Read((id, state, read));
        }
        // Every read crossed a write: busy only for a window that is still one, its state read
        // last; the write of a window that goes (closing, then its slot emptied) is no window.
        if self.holds_window(slot) {
            BoardRead::Busy
        } else {
            BoardRead::Stale
        }
    }

    /// What the commands read of the window of `slot`: `Stale` for a slot that holds no window
    /// asked or open (free, or closing), `Busy` for a read that crossed the writes of the main
    /// thread `tries` times (`window.display.read_retries`, which bounds the reads of the table as
    /// those of the displays) on a slot that still holds a window asked or open: a window that
    /// goes (closing, or freed, as the main thread writes its slot empty) is `Stale`, never
    /// `Busy`.
    pub(crate) fn view_slot(&self, slot: usize, tries: u32) -> BoardRead {
        let mut title = Vec::new();
        let mut waiting = false;
        let read = self.read_slot(slot, tries, |cell| {
            // First: a request applied as the rest is read leaves the rest newer, never older.
            waiting = cell.pending.load(Ordering::Acquire) > 0;
            title.clear();
            let length = usize::try_from(cell.title_len.load(Ordering::Relaxed))
                .unwrap_or(0)
                .min(cell.title.len());
            title.reserve(length);
            title.extend(
                cell.title
                    .iter()
                    .take(length)
                    .map(|byte| byte.load(Ordering::Relaxed)),
            );
            RawDescription {
                size: cell.size.load(Ordering::Relaxed),
                position: cell.position.load(Ordering::Relaxed),
                least_size: cell.least_size.load(Ordering::Relaxed),
                composition: cell
                    .composition
                    .each_ref()
                    .map(|word| word.load(Ordering::Relaxed)),
                scale: cell.scale.load(Ordering::Relaxed),
                flags: cell.flags.load(Ordering::Relaxed),
                mode: cell.mode.load(Ordering::Relaxed),
                display: cell.display.load(Ordering::Relaxed),
                on_display: cell.on_display.load(Ordering::Relaxed),
                cursor: cell.cursor.load(Ordering::Relaxed),
                cursor_icon: cell.cursor_icon.load(Ordering::Relaxed),
                holders: cell.holders.load(Ordering::Relaxed),
                surface: cell.surface.load(Ordering::Relaxed),
            }
        });
        let (id, state, raw) = match read {
            BoardRead::Read(read) => read,
            BoardRead::Stale => return BoardRead::Stale,
            BoardRead::Busy => return BoardRead::Busy,
        };
        let [width, height] = pair_of_word(raw.size);
        let [x, y] = pair_of_word(raw.position);
        let flags = raw.flags;
        let [corner, composed] = raw.composition.map(pair_of_word);
        let display = (flags & flag::NAMES_DISPLAY != 0).then_some(DisplayKey(raw.display));
        let on_display = (flags & flag::ON_DISPLAY != 0).then_some(DisplayKey(raw.on_display));
        BoardRead::Read(WindowView {
            id,
            created: state != SlotState::Asked,
            title: String::from_utf8(title)
                .unwrap_or_else(|torn| String::from_utf8_lossy(torn.as_bytes()).into_owned()),
            size_px: [width, height],
            position_px: [x.cast_signed(), y.cast_signed()],
            scale: f64::from_bits(raw.scale),
            focused: flags & flag::FOCUSED != 0,
            occluded: flag::hidden(flags),
            minimized: flags & flag::MINIMIZED != 0,
            maximized: flags & flag::MAXIMIZED != 0,
            visible: flags & flag::VISIBLE != 0,
            cursor: CursorMode::from_byte(raw.cursor).unwrap_or_default(),
            cursor_icon: CursorIcon::from_byte(raw.cursor_icon).unwrap_or_default(),
            on_display,
            ime: flags & flag::IME != 0,
            least_size_px: (raw.least_size != 0).then(|| pair_of_word(raw.least_size)),
            composition_area: (flags & flag::COMPOSITION_AREA != 0)
                .then(|| (corner.map(u32::cast_signed), composed)),
            document_edited: flags & flag::DOCUMENT_EDITED != 0,
            mode: WindowModeKind::from_byte(raw.mode)
                .unwrap_or_default()
                .on(display),
            decorations: flags & flag::DECORATED != 0,
            header: if flags & flag::OWN_HEADER != 0 {
                WindowHeader::Own
            } else {
                WindowHeader::System
            },
            holders: raw.holders,
            surface: SurfaceState::from_byte(raw.surface).unwrap_or_default(),
            own_surface: flags & flag::OWN_SURFACE != 0,
            own_close: flags & flag::OWN_CLOSE != 0,
            waiting,
        })
    }

    /// The display the system gives the window `id`, read without a lock and without its title
    /// (nothing allocated), by the read of `view_slot` (`read_slot`): `Stale` for a window gone
    /// (its slot free, closing, or of another generation), `Busy` for a read that crossed the
    /// writes of the main thread `tries` times on a slot that still holds `id`.
    pub(crate) fn display_of(&self, id: WindowId, tries: u32) -> BoardRead<Option<DisplayKey>> {
        let Some((at, _)) = self.slot_of(id) else {
            return BoardRead::Stale;
        };
        let read = self.read_slot(at, tries, |cell| {
            (
                cell.flags.load(Ordering::Relaxed),
                cell.on_display.load(Ordering::Relaxed),
            )
        });
        match read {
            BoardRead::Read((read_id, _, (flags, on_display))) if read_id == id => {
                BoardRead::Read((flags & flag::ON_DISPLAY != 0).then_some(DisplayKey(on_display)))
            }
            BoardRead::Read(_) | BoardRead::Stale => BoardRead::Stale,
            // Busy on a slot that holds another window now: `id` is gone, never busy.
            BoardRead::Busy if self.slot_of(id).is_none() => BoardRead::Stale,
            BoardRead::Busy => BoardRead::Busy,
        }
    }

    /// Leaves the slot of `id` as if its writer were in the middle of a write, or ends that write
    /// when one is left so: for the tests of a read that crosses it.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
    pub(crate) fn hold_write_for_tests(&self, id: WindowId) {
        if let Some((_, slot)) = self.slot_of(id) {
            slot.seq.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The bounds of a display on the desktop, in pixels: what a window is checked against when it
/// moves, without a call to the system.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct DisplayBounds {
    origin: [i32; PAIR_PARTS],
    size: [u32; PAIR_PARTS],
}

impl DisplayBounds {
    /// The bounds of `display`.
    pub(crate) fn of(display: &DisplayInfo) -> Self {
        Self {
            origin: display.position_px,
            size: display.size_px,
        }
    }

    /// Whether the point `at` lies within.
    pub(crate) fn holds(self, at: [i64; PAIR_PARTS]) -> bool {
        (0..PAIR_PARTS).all(|axis| {
            let low = i64::from(self.origin[axis]);
            at[axis] >= low && at[axis] < low + i64::from(self.size[axis])
        })
    }
}

/// The centre of a window of `position` and `size`, in pixels of the desktop.
pub(crate) fn centre_of(position: [i32; PAIR_PARTS], size: [u32; PAIR_PARTS]) -> [i64; PAIR_PARTS] {
    [
        i64::from(position[0]) + i64::from(size[0] >> 1),
        i64::from(position[1]) + i64::from(size[1] >> 1),
    ]
}

/// The bounds of the display of `displays` that holds `centre`, when one does.
fn display_holding(displays: &[DisplayInfo], centre: [i64; PAIR_PARTS]) -> Option<DisplayBounds> {
    displays
        .iter()
        .map(DisplayBounds::of)
        .find(|bounds| bounds.holds(centre))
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
    /// The bounds of the display of the list that held its centre when the displays were last
    /// read; `None` when it was out of every display, a state of its own, left only when a
    /// display of the list holds its centre again. It only says when to read the displays again;
    /// the display published is the one the system gives (`Described::on_display`).
    holding: Option<DisplayBounds>,
    /// The time of the turn asked for it, on the clock of the engine.
    turn_at: Option<Nanos>,
    /// Marked due at the passage whose time reached its turn: what the writer of the tests reads.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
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

    /// The slot of `id` and its window of the system, when the slot holds it: by the index of
    /// the handle, the slot of the last hit of `find` left as it is.
    pub(crate) fn native_of(&self, id: WindowId) -> Option<(usize, NativeWindowId)> {
        let at = index_of(id);
        self.slots
            .get(at)
            .filter(|slot| slot.id == Some(id))
            .and_then(|slot| slot.native)
            .map(|native| (at, native))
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

    /// The description of the window of `slot`.
    pub(crate) fn described(&self, slot: usize) -> Option<&Described> {
        self.slots.get(slot).map(|slot| &slot.described)
    }

    /// Whether the window of `slot` holds the pointer in place.
    pub(crate) fn holds_pointer(&self, slot: usize) -> bool {
        self.described(slot)
            .is_some_and(|window| window.cursor == CursorMode::Locked)
    }

    /// The description of the window of `slot`, to change and write back.
    pub(crate) fn described_mut(&mut self, slot: usize) -> Option<&mut Described> {
        self.slots.get_mut(slot).map(|slot| &mut slot.described)
    }

    /// Whether the window of `slot` changed display since the displays were last read: its
    /// centre against the bounds kept, no call to the system. On a display, it changed when it
    /// left it; on none, when one of `displays`, the list kept, holds it again. A window that
    /// goes on moving out of every display changes nothing.
    pub(crate) fn changed_display(&self, slot: usize, displays: &[DisplayInfo]) -> bool {
        self.slots.get(slot).is_some_and(|kept| {
            let centre = centre_of(kept.described.position_px, kept.described.size_px);
            kept.id.is_some()
                && match kept.holding {
                    Some(bounds) => !bounds.holds(centre),
                    None => display_holding(displays, centre).is_some(),
                }
        })
    }

    /// The scale of the window of `slot`, as the system last gave it.
    pub(crate) fn scale_of(&self, slot: usize) -> f64 {
        self.slots
            .get(slot)
            .map_or(1.0, |kept| kept.described.scale)
    }

    /// The window of the system and the handle of the window open in `slot`.
    pub(crate) fn open_at(&self, slot: usize) -> Option<(NativeWindowId, WindowId)> {
        let kept = self.slots.get(slot)?;
        Some((kept.native?, kept.id?))
    }

    /// The slots of the table.
    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    /// Notes `key`, the display the system gives the window of `slot`, against `displays`, the
    /// list just read: whether it changed.
    pub(crate) fn set_display(
        &mut self,
        slot: usize,
        key: Option<DisplayKey>,
        displays: &[DisplayInfo],
    ) -> bool {
        let Some(kept) = self.slots.get_mut(slot) else {
            return false;
        };
        let centre = centre_of(kept.described.position_px, kept.described.size_px);
        kept.holding = display_holding(displays, centre);
        let key = key.filter(|key| displays.iter().any(|display| display.key == *key));
        let changed = kept.described.on_display != key;
        kept.described.on_display = key;
        changed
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

    /// The first window open, in the order of the slots.
    pub(crate) fn first_open(&self) -> Option<WindowId> {
        self.slots.iter().find_map(|slot| slot.id)
    }

    /// Poses or takes off the time of the turn asked for `window` (16.17 (n) (3)): the nearest
    /// computed again. Its only caller in this lot is the writer of the tests; the line of the
    /// hook of the main thread (`fenetre-systeme`) calls it in the module shipped.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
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
                #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
                {
                    slot.due = true;
                }
            }
        }
        self.recompute_nearest();
    }

    /// The windows marked due at this passage, their marks taken off: what (b) of the order of a
    /// passage serves.
    #[cfg(any(test, all(feature = "conformance", debug_assertions)))]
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
pub(crate) fn index_of(id: WindowId) -> usize {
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

    use super::{
        BoardRead, Described, SlotState, WindowBoard, WindowTable, bounded_title, compact, flag,
    };
    use crate::backend::NativeWindowId;
    use crate::client::{WindowMode, WindowSpec};
    use crate::display::DisplayKey;
    use crate::header::WindowHeader;

    fn sized(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN)
    }

    fn board() -> WindowBoard {
        WindowBoard::new(sized(4), sized(8))
    }

    #[test]
    fn stale_window_handle_refused() {
        let board = board();
        let Some(first) = board.claim() else {
            panic!("a free slot is claimed");
        };
        assert!(board.move_state(first, SlotState::Asked, SlotState::Open));
        assert_eq!(board.state_of(first), Some(SlotState::Open));
        board.free(first);
        // The slot is free under a new generation: the old handle is refused.
        assert_eq!(board.state_of(first), None);
        assert_eq!(board.view(first, 1), BoardRead::Stale);
        let Some(second) = board.claim() else {
            panic!("the freed slot is claimed again");
        };
        assert_eq!(second.raw().index(), first.raw().index());
        assert_ne!(second, first);
        assert_ne!(compact(second), compact(first));
        assert_ne!(compact(second), t3dd_input::NO_WINDOW);
    }

    #[test]
    fn a_window_closing_reads_as_no_window() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        assert!(matches!(board.view(id, 1), BoardRead::Read(view) if !view.created));
        // The header asked is read before the window is made, and never by the next window.
        let own = || matches!(board.view(id, 1), BoardRead::Read(view) if view.header == WindowHeader::Own);
        let mut asked = WindowSpec::windowed_for_tests("a", None);
        asked.header = WindowHeader::Own;
        board.ask_flags(id, &asked);
        assert!(own());
        board.unclaim(id);
        assert_eq!(board.claim(), Some(id));
        assert!(!own());
        assert!(board.move_state(id, SlotState::Asked, SlotState::Open));
        assert!(matches!(board.view(id, 1), BoardRead::Read(view) if view.created));
        // Its destruction begun: no window for `window.get` nor `window.list`.
        assert!(board.move_state(id, SlotState::Open, SlotState::Closing));
        assert_eq!(board.view(id, 1), BoardRead::Stale);
        assert_eq!(board.view_slot(0, 1), BoardRead::Stale);
    }

    #[test]
    fn a_slot_used_again_shows_nothing_of_the_window_before() {
        let board = board();
        let Some(first) = board.claim() else {
            panic!("a free slot is claimed");
        };
        let described = Described {
            size_px: [640, 480],
            flags: flag::VISIBLE | flag::FOCUSED,
            ..Described::default()
        };
        board.describe(0, &described, Some("first"));
        board.free(first);
        let Some(second) = board.claim() else {
            panic!("the freed slot is claimed again");
        };
        let BoardRead::Read(view) = board.view(second, 1) else {
            panic!("the window asked is read");
        };
        assert_eq!(view.title, "");
        assert_eq!(view.size_px, [0, 0]);
        assert!(!view.visible && !view.focused);
    }

    /// The mode of a window is written by its rank and read back by it: `borderless` is read
    /// `borderless`, on the display it names, and so is each other mode.
    #[test]
    fn each_mode_of_a_window_is_read_back_as_written() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        let display = Some(DisplayKey(7));
        for mode in [
            WindowMode::Borderless { display },
            WindowMode::Exclusive { display },
            WindowMode::Windowed,
        ] {
            let mut described = Described::default();
            described.set_mode(mode);
            board.describe(0, &described, None);
            let BoardRead::Read(view) = board.view(id, 1) else {
                panic!("the window is read");
            };
            assert_eq!(view.mode, mode);
        }
    }

    #[test]
    fn a_title_is_kept_in_its_slot_cut_at_a_character() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        // Eight bytes: the title takes nine, its fourth character two; the cut drops the last one.
        board.describe(0, &Described::default(), Some("fenêtres"));
        let BoardRead::Read(view) = board.view(id, 1) else {
            panic!("the window is read");
        };
        assert_eq!(view.title, "fenêtre");
        assert_eq!(bounded_title("abc", 8), "abc");
        assert_eq!(bounded_title("éé", 3), "é");
    }

    #[test]
    fn a_read_that_crosses_a_write_says_busy_not_stale() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        board.hold_write_for_tests(id);
        assert_eq!(board.view(id, 2), BoardRead::Busy);
    }

    /// A read of a window whose slot was freed and taken again by another window while the read
    /// crossed the writes is no window, never busy; the new window of the slot is busy. Fault
    /// seen failing: the busy read of the slot given to the handle of the window gone.
    #[test]
    fn a_window_whose_slot_was_taken_again_reads_stale_not_busy() {
        let board = board();
        let Some(gone) = board.claim() else {
            panic!("a free slot is claimed");
        };
        board.free(gone);
        let Some(next) = board.claim() else {
            panic!("the freed slot is claimed again");
        };
        board.hold_write_for_tests(next);
        assert_eq!(board.judged(gone, board.view_slot(0, 2)), BoardRead::Stale);
        assert_eq!(board.judged(next, board.view_slot(0, 2)), BoardRead::Busy);
    }

    /// A window that opens while it is read is not read as created: what was read of it may come
    /// before its description. Fault seen failing: the state read last alone (a window said created
    /// with what the slot held before).
    #[test]
    fn a_window_opened_as_it_is_read_is_still_asked() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        let state_read =
            |board: &WindowBoard, during: &dyn Fn()| match board.read_slot(0, 1, |_| during()) {
                BoardRead::Read((read, state, ())) => Some((read, state)),
                BoardRead::Stale | BoardRead::Busy => None,
            };
        let opens = || assert!(board.move_state(id, SlotState::Asked, SlotState::Open));
        assert_eq!(state_read(&board, &opens), Some((id, SlotState::Asked)));
        assert_eq!(state_read(&board, &|| ()), Some((id, SlotState::Open)));
    }

    /// The display of a window reads as its description says it, without its title; busy while
    /// the loop writes it, stale once it goes or its slot is taken again. A slot freed and taken
    /// again in the middle of the read cannot be staged here: its last check is the one of
    /// `a_window_whose_slot_was_taken_again_reads_stale_not_busy`.
    #[test]
    fn the_display_of_a_window_reads_by_the_rules_of_its_description() {
        let board = board();
        let Some(id) = board.claim() else {
            panic!("a free slot is claimed");
        };
        assert_eq!(board.display_of(id, 2), BoardRead::Read(None));
        let described = Described {
            on_display: Some(DisplayKey(7)),
            ..Described::default()
        };
        board.describe(0, &described, None);
        assert_eq!(
            board.display_of(id, 2),
            BoardRead::Read(Some(DisplayKey(7)))
        );
        board.hold_write_for_tests(id);
        assert_eq!(board.display_of(id, 2), BoardRead::Busy);
        board.free(id);
        assert_eq!(board.display_of(id, 2), BoardRead::Stale);
        let Some(next) = board.claim() else {
            panic!("the freed slot is claimed again");
        };
        assert_eq!(board.display_of(id, 2), BoardRead::Stale);
        assert_eq!(board.display_of(next, 2), BoardRead::Busy);
    }

    #[test]
    fn a_full_board_claims_nothing_and_a_claim_given_back_frees_its_slot() {
        let board = board();
        let claimed: Vec<_> = (0..4).filter_map(|_| board.claim()).collect();
        assert_eq!(claimed.len(), 4);
        assert!(board.claim().is_none());
        board.unclaim(claimed[2]);
        assert_eq!(board.claim(), Some(claimed[2]));
    }

    #[test]
    fn the_nearest_turn_follows_the_times_posed_served_and_destroyed() {
        let board = board();
        let mut table = WindowTable::new(sized(4));
        let ids: Vec<_> = (0..2).filter_map(|_| board.claim()).collect();
        for (n, id) in ids.iter().enumerate() {
            table.open(*id, NativeWindowId(n as u64), Described::default());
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
