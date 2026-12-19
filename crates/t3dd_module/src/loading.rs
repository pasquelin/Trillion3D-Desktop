//! The window of loading of the host of the modules (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, part A):
//! a loading ends only once every module that has work to finish before its end said it done,
//! and a command says, meanwhile, who holds it and why.
//!
//! - **The window** has a number (`epoch`, counted from 1) and two states, open and closed. The
//!   facade opens the first once every module asked on at the start is installed
//!   (`ModuleHost::open_first_loading`); a later one opens by `ModuleOpener::open_loading` or by
//!   the command `engine.loading.open`. One window at a time: a second opening is refused
//!   (`engine.loading_already_open`).
//! - **A hold** ([`LoadingHold`]): a module with work to finish takes one, one per life. The
//!   window `e` closes at the service point of the host once every living hold said `done(e)`,
//!   and once, for each depot declared, its taker said `done(e)` after every poster of it.
//! - **A watch** ([`LoadingWatch`]) registers its module to the wakes of the window: at each
//!   opening and each closing, the host asks the service of every module that watches or holds.
//! - **The relay** ([`LoadingRelay`]): what the facade says of the window — its topics, its
//!   journal, the delay past which a window is said late. The window never closes on a timer.
//!
//! The words of a hold are atomic and written by its module from any thread: no lock. Each
//! `done` draws a rank from one counter of the board, between two readings of the window: a rank
//! drawn while the window `e` is open lies above the rank the opening of `e` drew and below the
//! one the next opening draws, so the host tells a `done(e)` from an earlier one by one
//! comparison, and the order of two `done(e)` by their ranks. The sequentially consistent
//! operations give these readings one order between threads (the pattern of a store that must be
//! seen before a later load). A module at rest, a window open or not, costs nothing per image:
//! the host reads the holds at its service points only, when something moved.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{EngineError, ModuleName, NanoDuration, Nanos};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::WindowKind;

use crate::codes;
use crate::host::ModuleBoard;

/// The names of the settings of the window this crate cites under their declaration by the
/// facade, which checks each against it (`t3dd_base::named_below!`).
pub mod names {
    /// `module.loading_depot_slots`.
    pub const LOADING_DEPOT_SLOTS: &str = "module.loading_depot_slots";
}

/// Where the window of loading is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoadingPhase {
    /// The window `epoch` is open.
    Open {
        /// Its number.
        epoch: u64,
    },
    /// The last window, `epoch`, is closed; 0 before the first opens.
    Closed {
        /// The number of the last window.
        epoch: u64,
    },
}

/// Fixed (format): the bits of the state in the word of the phase, under the number.
const STATE_BITS: u32 = 2;
/// Fixed (format): the mask of the state in the word of the phase.
const STATE_MASK: u64 = (1 << STATE_BITS) - 1;
/// Fixed (format): the state of a window closed.
const CLOSED: u64 = 0;
/// Fixed (format): the state of a window open.
const OPEN: u64 = 1;
/// Fixed (format): the state of a window that opens: its rank drawn, not yet published.
const OPENING: u64 = 2;

/// The word of the window `epoch` in `state`.
const fn word(epoch: u64, state: u64) -> u64 {
    (epoch << STATE_BITS) | state
}

/// The window of loading, on the board of the host: its phase, its kind, the rank its opening
/// drew, the counter of the ranks, the instant of its last change, and whether something moved
/// that the host has not read yet.
#[derive(Debug)]
pub(crate) struct LoadingWindow {
    /// The number of the window and its state (`word`).
    phase: AtomicU64,
    /// The kind of the window open, or of the last one.
    kind: AtomicU8,
    /// The rank the opening of the window open drew, stored before the window is published
    /// open.
    open_rank: AtomicU64,
    /// The counter every opening and every `done` draws its rank from.
    ranks: AtomicU64,
    /// The instant of its last opening or closing on the clock of the engine.
    changed_at: AtomicU64,
    /// Raised by whatever may close the window or that the host says: an opening, a `done`, a
    /// count, a hold taken or let go, a life ended. Taken by the host at its service point.
    moved: AtomicBool,
}

impl LoadingWindow {
    /// A window never opened.
    pub(crate) const fn new() -> Self {
        Self {
            phase: AtomicU64::new(word(0, CLOSED)),
            kind: AtomicU8::new(WindowKind::LoadingScreen.byte()),
            open_rank: AtomicU64::new(0),
            ranks: AtomicU64::new(0),
            changed_at: AtomicU64::new(0),
            moved: AtomicBool::new(false),
        }
    }

    /// Where the window is: one atomic load. A window that opens reads as the last one closed.
    pub(crate) fn phase(&self) -> LoadingPhase {
        let phase = self.phase.load(Ordering::SeqCst);
        let epoch = phase >> STATE_BITS;
        match phase & STATE_MASK {
            OPEN => LoadingPhase::Open { epoch },
            OPENING => LoadingPhase::Closed {
                epoch: epoch.saturating_sub(1),
            },
            _ => LoadingPhase::Closed { epoch },
        }
    }

    /// Whether the window `epoch` is open: one atomic load.
    pub(crate) fn is_open(&self, epoch: u64) -> bool {
        self.phase.load(Ordering::SeqCst) == word(epoch, OPEN)
    }

    /// The window open and the rank its opening drew; `None` while none is open. The rank is
    /// read after the window: stored before the window was published open, it is that of this
    /// window, since only the host closes a window.
    pub(crate) fn open(&self) -> Option<(u64, u64)> {
        let phase = self.phase.load(Ordering::SeqCst);
        (phase & STATE_MASK == OPEN)
            .then(|| (phase >> STATE_BITS, self.open_rank.load(Ordering::SeqCst)))
    }

    /// Whether no window ever opened.
    pub(crate) fn never_opened(&self) -> bool {
        self.phase.load(Ordering::SeqCst) == word(0, CLOSED)
    }

    /// Opens the next window, of `kind`, at `now`: its number; the number of the window open (or
    /// opening) when one is. The state goes to « opening » by one exchange, which only one
    /// opener wins; the rank is drawn and stored, then the window published open.
    pub(crate) fn open_next(&self, kind: WindowKind, now: Nanos) -> Result<u64, u64> {
        let mut phase = self.phase.load(Ordering::SeqCst);
        let epoch = loop {
            if phase & STATE_MASK != CLOSED {
                return Err(phase >> STATE_BITS);
            }
            let next = (phase >> STATE_BITS).saturating_add(1);
            match self.phase.compare_exchange(
                phase,
                word(next, OPENING),
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break next,
                Err(now_phase) => phase = now_phase,
            }
        };
        let rank = self.draw_rank();
        self.open_rank.store(rank, Ordering::SeqCst);
        self.kind.store(kind.byte(), Ordering::SeqCst);
        self.changed_at.store(now.0, Ordering::SeqCst);
        self.phase.store(word(epoch, OPEN), Ordering::SeqCst);
        self.raise_moved();
        Ok(epoch)
    }

    /// Closes the window `epoch` at `now`, by the host alone: whether it was open.
    pub(crate) fn close(&self, epoch: u64, now: Nanos) -> bool {
        let closed = self
            .phase
            .compare_exchange(
                word(epoch, OPEN),
                word(epoch, CLOSED),
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok();
        if closed {
            self.changed_at.store(now.0, Ordering::SeqCst);
        }
        closed
    }

    /// Draws the next rank: one atomic addition.
    pub(crate) fn draw_rank(&self) -> u64 {
        self.ranks.fetch_add(1, Ordering::SeqCst).saturating_add(1)
    }

    /// The kind of the window open, or of the last one.
    pub(crate) fn kind(&self) -> WindowKind {
        WindowKind::from_byte(self.kind.load(Ordering::SeqCst)).unwrap_or_default()
    }

    /// The instant of its last opening or closing.
    pub(crate) fn changed_at(&self) -> Nanos {
        Nanos(self.changed_at.load(Ordering::SeqCst))
    }

    /// Something moved that the host reads at its service point.
    pub(crate) fn raise_moved(&self) {
        self.moved.store(true, Ordering::SeqCst);
    }

    /// Takes the flag of what moved: whether it was raised. At rest, one load.
    pub(crate) fn take_moved(&self) -> bool {
        self.moved.load(Ordering::SeqCst) && self.moved.swap(false, Ordering::SeqCst)
    }
}

/// Fixed (format): the life of a hold being taken, which no life ever carries (`next_life` stops
/// before it): the host reads it as no hold.
const TAKING: u32 = u32::MAX;

/// The words of the window of one module, on its entry of the board: its hold and its watch,
/// each the life that took it (0 for none), and the words of its hold — the rank drawn when it
/// was taken, the rank of its last `done`, the last window it said done, and the count it waits
/// for. The host reads the life and the two ranks; the commands read the rest.
#[derive(Debug, Default)]
pub(crate) struct HoldWords {
    hold_life: AtomicU32,
    watch_life: AtomicU32,
    base: AtomicU64,
    rank: AtomicU64,
    done_epoch: AtomicU64,
    pending: AtomicU32,
}

impl HoldWords {
    /// Takes the hold for the life `instance`, its base `base` drawn now: false when that life
    /// holds it already. The words start again before the life is published: the host never
    /// reads the rank of an earlier hold under this life.
    pub(crate) fn take(&self, instance: u32, base: u64) -> bool {
        let mut held = self.hold_life.load(Ordering::SeqCst);
        loop {
            if held == instance || held == TAKING {
                return false;
            }
            match self
                .hold_life
                .compare_exchange(held, TAKING, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => break,
                Err(now) => held = now,
            }
        }
        self.base.store(base, Ordering::SeqCst);
        self.rank.store(0, Ordering::SeqCst);
        self.done_epoch.store(0, Ordering::SeqCst);
        self.pending.store(0, Ordering::SeqCst);
        self.hold_life.store(instance, Ordering::SeqCst);
        true
    }

    /// Lets go of the hold of the life `instance`: whether it held it.
    pub(crate) fn let_go(&self, instance: u32) -> bool {
        self.hold_life
            .compare_exchange(instance, 0, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    /// Whether the life `living` holds the window: one atomic load.
    pub(crate) fn holds(&self, living: u32) -> bool {
        living != 0 && self.hold_life.load(Ordering::SeqCst) == living
    }

    /// The rank of the `done` of the window whose opening drew `open_rank`, when the hold said
    /// it: a rank above that of the opening and above the base of the hold.
    pub(crate) fn done_rank(&self, open_rank: u64) -> Option<u64> {
        let base = self.base.load(Ordering::SeqCst);
        let rank = self.rank.load(Ordering::SeqCst);
        (rank > open_rank.max(base)).then_some(rank)
    }

    /// Notes a `done` of rank `rank` for the window `epoch`: the ranks and the windows only grow.
    fn note_done(&self, rank: u64, epoch: u64) {
        self.rank.fetch_max(rank, Ordering::SeqCst);
        self.done_epoch.fetch_max(epoch, Ordering::SeqCst);
    }

    /// The last window the hold said done, `None` for none: as `done_rank`, a rank not above the
    /// base of the hold belongs to an earlier hold, and says none, so that the commands never
    /// say done a hold that is not.
    pub(crate) fn done_epoch(&self) -> Option<u64> {
        let base = self.base.load(Ordering::SeqCst);
        if self.rank.load(Ordering::SeqCst) <= base {
            return None;
        }
        Some(self.done_epoch.load(Ordering::SeqCst)).filter(|&epoch| epoch != 0)
    }

    /// The count the hold says it waits for.
    pub(crate) fn pending(&self) -> u32 {
        self.pending.load(Ordering::Relaxed)
    }

    /// Registers the life `instance` to the wakes of the window.
    pub(crate) fn watch(&self, instance: u32) {
        self.watch_life.store(instance, Ordering::SeqCst);
    }

    /// Whether the life `living` watches or holds the window: what the opening and the closing
    /// wake.
    pub(crate) fn follows(&self, living: u32) -> bool {
        living != 0
            && (self.watch_life.load(Ordering::SeqCst) == living
                || self.hold_life.load(Ordering::SeqCst) == living)
    }

    /// The life ended: it holds nothing and watches nothing any more. Whether it held the
    /// window: only then may the window move.
    pub(crate) fn end_life(&self) -> bool {
        self.watch_life.store(0, Ordering::SeqCst);
        self.hold_life.swap(0, Ordering::SeqCst) != 0
    }
}

/// The hold of the window of loading by one life of a module (`ModuleOpener::loading_hold`): the
/// window closes only once it says the window done. Its words are atomic: `Send` and `Sync`, used
/// from any thread of the module. Dropped, it holds nothing; the life ended, it holds nothing.
pub struct LoadingHold {
    board: Arc<ModuleBoard>,
    place: usize,
    instance: u32,
}

impl LoadingHold {
    /// The hold of the life `instance` of the module at `place`, taken on its words.
    pub(crate) fn new(board: Arc<ModuleBoard>, place: usize, instance: u32) -> Self {
        Self {
            board,
            place,
            instance,
        }
    }

    /// Whether the life of the hold still lives.
    fn lives(&self) -> bool {
        self.board
            .entries
            .get(self.place)
            .is_some_and(|entry| entry.lives(self.instance))
    }

    /// Says the window `epoch` done for this module: nothing when it is not the window open, or
    /// once the life ended. The rank is drawn between two readings of the window and of the life:
    /// a `done` that crosses the end of the window, or of the life, counts for none. Then the
    /// service point of the host is asked, and so is the service of the takers of the depots it
    /// posts in, which may wait for this `done`. A few atomic operations, nothing allocated.
    pub fn done(&self, epoch: u64) {
        let window = &self.board.loading;
        if !self.lives() || !window.is_open(epoch) {
            return;
        }
        let rank = window.draw_rank();
        if !self.lives() || !window.is_open(epoch) {
            return;
        }
        let Some(entry) = self.board.entries.get(self.place) else {
            return;
        };
        entry.loading.note_done(rank, epoch);
        self.board.loading_moved();
        self.board.wake_takers_of(self.place);
    }

    /// Says how many things this module still waits for, for the commands (the bar of the
    /// loading): one exchange, then the service point of the host asked when the count changed —
    /// a module that says the same count at each of its services asks nothing, and never keeps
    /// the host at work; nothing once the life ended.
    pub fn set_pending(&self, pending: u32) {
        if !self.lives() {
            return;
        }
        let changed =
            self.board.entries.get(self.place).is_some_and(|entry| {
                entry.loading.pending.swap(pending, Ordering::Relaxed) != pending
            });
        if changed {
            self.board.loading_moved();
        }
    }
}

impl Drop for LoadingHold {
    /// A hold let go holds nothing: the host reads the window again.
    fn drop(&mut self) {
        if let Some(entry) = self.board.entries.get(self.place)
            && entry.loading.let_go(self.instance)
        {
            self.board.loading_moved();
        }
    }
}

impl core::fmt::Debug for LoadingHold {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoadingHold")
            .field("place", &self.place)
            .field("instance", &self.instance)
            .finish_non_exhaustive()
    }
}

/// What a module reads of the window of loading (`ModuleOpener::loading_watch`); taking it
/// registers its life to the wakes of the window, at each opening and each closing. `Send` and
/// `Sync`.
#[derive(Clone)]
pub struct LoadingWatch {
    board: Arc<ModuleBoard>,
}

impl LoadingWatch {
    /// The watch of a module on `board`.
    pub(crate) fn new(board: Arc<ModuleBoard>) -> Self {
        Self { board }
    }

    /// Where the window is: one atomic load.
    pub fn phase(&self) -> LoadingPhase {
        self.board.loading.phase()
    }

    /// The last window the module `module` said done; `None` when it holds nothing, or said no
    /// window done yet.
    pub fn hold_done(&self, module: ModuleName) -> Option<u64> {
        let entry = self.board.entries.get(self.board.place_of(module.0)?)?;
        entry
            .holds_loading()
            .then(|| entry.loading.done_epoch())
            .flatten()
    }
}

impl core::fmt::Debug for LoadingWatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LoadingWatch").finish_non_exhaustive()
    }
}

/// A module that holds a window past its delay, and the count it says it waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LoadingHeld {
    /// The module.
    pub module: ModuleName,
    /// The count it waits for (`LoadingHold::set_pending`).
    pub pending: u32,
}

/// What the facade says of the window of loading, called by the host at its service point: the
/// topics, the journal, the delay past which a window is said late. The window never closes on a
/// timer: the relay only says.
pub trait LoadingRelay: Send {
    /// The window `epoch`, of `kind`, opened: the relay says it; the delay past which it is said
    /// late, read in `registry` when the host is lent it.
    fn opened(
        &mut self,
        epoch: u64,
        kind: WindowKind,
        registry: Option<&SettingsRegistry>,
    ) -> NanoDuration;

    /// The window `epoch` lasts past its delay, held by `held`: said once.
    fn late(&mut self, epoch: u64, held: &[LoadingHeld]);

    /// The delay past which a window is said late, as last read: what the first window, armed
    /// before it opens, is waited for at most before the modules that keep it shut are named.
    fn late_after(&self) -> NanoDuration;

    /// The window `epoch`, of `kind`, closed after `lasted`.
    fn closed(&mut self, epoch: u64, kind: WindowKind, lasted: NanoDuration);
}

/// The window as `engine.loading.status` says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LoadingReport {
    /// Where the window is.
    pub phase: LoadingPhase,
    /// The kind of the window open, or of the last one.
    pub kind: WindowKind,
    /// How long since its last opening or closing; zero before the first opens.
    pub since: NanoDuration,
    /// Each module that holds the window.
    pub holds: Vec<LoadingHoldRow>,
    /// Each depot declared.
    pub depots: Vec<LoadingDepotRow>,
}

/// A hold, as `engine.loading.status` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LoadingHoldRow {
    /// The module.
    pub module: ModuleName,
    /// The last window it said done; `None` for none.
    pub done: Option<u64>,
    /// The count it says it waits for.
    pub pending: u32,
}

/// A depot, as `engine.loading.status` says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LoadingDepotRow {
    /// Its name.
    pub name: &'static str,
    /// The modules that declared posting in it.
    pub posters: Vec<ModuleName>,
    /// The module that declared taking from it, if any.
    pub taker: Option<ModuleName>,
    /// Whether its taker runs and takes.
    pub taken: bool,
    /// The values posted and not taken yet.
    pub waiting: u64,
    /// The posts given back, the depot full or without a taker.
    pub full: u64,
    /// The values of a foreign type its taker refused.
    pub foreign: u64,
}

/// The state of the window the host keeps for itself, at its service points: the relay, whether
/// the first window waits for the modules of the start, the last window it said open, the
/// instant past which the window open is said late, and the two lists that saying fills.
#[derive(Default)]
pub(crate) struct HostLoading {
    pub(crate) relay: Option<Box<dyn LoadingRelay>>,
    pub(crate) first_armed: bool,
    pub(crate) said_open: u64,
    pub(crate) late_due: Option<Nanos>,
    /// The key of `module.loading_depot_slots` in the registry, once looked up.
    pub(crate) slots_key: Option<t3dd_settings::SettingKey>,
    /// For each module present, whether it took and said the window done before a poster, and
    /// the modules that hold it: the lists of a window said late, reserved at the birth of the
    /// host for every module present, so that saying it allocates nothing in the lot.
    pub(crate) early: Vec<bool>,
    pub(crate) held: Vec<LoadingHeld>,
}

impl HostLoading {
    /// The state of a host of `modules` modules, its lists reserved for all of them.
    pub(crate) fn for_modules(modules: usize) -> Self {
        Self {
            early: Vec::with_capacity(modules),
            held: Vec::with_capacity(modules),
            ..Self::default()
        }
    }
}

/// The refusal of an opening while the window `open` is open: `engine.loading_already_open`.
pub fn already_open(open: u64) -> EngineError {
    EngineError::new(
        codes::loading::LOADING_ALREADY_OPEN,
        t3dd_base::message!(
            "the window of loading {open} is open: one window at a time",
            open = open;
            hint = "read who holds it";
            hint_command = t3dd_command::grammar::cited_below::ENGINE_LOADING_STATUS
        ),
    )
}

/// The refusal of a second hold by the life of `module`: `module.loading_hold_twice`.
pub(crate) fn hold_twice(module: ModuleName) -> EngineError {
    EngineError::new(
        codes::LOADING_HOLD_TWICE,
        t3dd_base::message!(
            "the module {module} holds the window of loading already: one hold per module",
            module = module.0;
            hint = "keep the first hold, or let it go before taking another"
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::HoldWords;

    /// A `done` whose rank lies under the base of the hold — a `done` of an earlier hold that
    /// crossed the taking of this one — says no window: the commands never say done a hold that
    /// is not (fault planted: the window said whatever the rank).
    #[test]
    fn a_done_under_the_base_says_no_window() {
        let words = HoldWords::default();
        assert!(words.take(2, 10));
        words.note_done(5, 3);
        assert_eq!(words.done_epoch(), None);
        assert_eq!(words.done_rank(0), None);
        words.note_done(11, 3);
        assert_eq!(words.done_epoch(), Some(3));
        assert_eq!(words.done_rank(0), Some(11));
    }
}
