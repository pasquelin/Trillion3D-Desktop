//! The board of the modules of a host: what the commands read and ask without a lock, made
//! once when the host is built and shared with the registry of the commands and the facade.
//!
//! The state of each module is one atomic byte, read without a lock at each call of a command;
//! what a command asks (switch a module on or off) is one atomic flag per module; one word of
//! demand for the whole board says what waits — work for node S3, facts, a recipe of graphs,
//! a trim left unfinished, a compilation or values of the scheduler ready — which the facade
//! reads in one atomic load at each cycle of the conductor (`ModuleBoard::demand`). Two
//! generations of the set of modules — the one wanted, the one whose graphs are in force —
//! tell node S3 when a module asked on may be installed.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::num::NonZeroUsize;
use std::sync::{Mutex, PoisonError};

use t3dd_base::{EngineError, ErrorCode, KnownModule, ModuleName};
use t3dd_collections::{BoundedQueue, RingReader};
use t3dd_ecs::AuthorityCheck;

use super::history::ModuleChange;
use super::recipe::GraphRecipe;
use crate::codes;
use crate::contract::PresentModule;
use crate::declarations::{DeclaredAccount, ModuleDeclarations};
use crate::facts::{FactBoard, FactBox};
use crate::state::ModuleState;

/// The state of a module, as one byte: its place in `StateByte::ALL`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum StateByte {
    Off,
    Starting,
    On,
    Stopping,
    Blocked,
}

impl StateByte {
    /// Fixed (structure): every state, at the place of its byte.
    const ALL: [Self; 5] = [
        Self::Off,
        Self::Starting,
        Self::On,
        Self::Stopping,
        Self::Blocked,
    ];

    /// The byte read back; a byte no state writes reads off.
    fn of(byte: u8) -> Self {
        Self::ALL
            .get(usize::from(byte))
            .copied()
            .unwrap_or(Self::Off)
    }

    /// As a state of a module, blocked by `capability`.
    fn state(self, capability: &'static str) -> ModuleState {
        match self {
            Self::Off => ModuleState::Off,
            Self::Starting => ModuleState::Starting,
            Self::On => ModuleState::On,
            Self::Stopping => ModuleState::Stopping,
            Self::Blocked => ModuleState::Blocked { capability },
        }
    }

    /// Whether the module is on, switching on, or waiting blocked.
    pub(crate) fn is_on_or_starting(self) -> bool {
        matches!(self, Self::On | Self::Starting | Self::Blocked)
    }
}

/// What a module declared, by name, as `module.describe` says it.
#[derive(Debug, Default)]
pub(crate) struct DeclaredNames {
    pub(crate) commands: Vec<&'static str>,
    pub(crate) settings: Vec<&'static str>,
    pub(crate) channels: Vec<&'static str>,
    pub(crate) accounts: Vec<DeclaredAccount>,
}

impl DeclaredNames {
    /// The names of what `declarations` declares.
    pub(crate) fn of(declarations: &ModuleDeclarations) -> Self {
        Self {
            commands: declarations
                .command_sets()
                .iter()
                .flat_map(|set| set.commands.iter().map(|command| command.name))
                .collect(),
            settings: declarations
                .setting_sets()
                .iter()
                .flat_map(|set| set.settings.iter().map(|setting| setting.name))
                .collect(),
            channels: declarations
                .channels()
                .iter()
                .map(|channel| channel.name)
                .collect(),
            accounts: declarations.accounts().to_vec(),
        }
    }
}

/// One module present, on the board.
#[derive(Debug)]
pub(crate) struct BoardEntry {
    pub(crate) name: ModuleName,
    pub(crate) present: &'static PresentModule,
    pub(crate) rank: u32,
    pub(crate) requires: Vec<usize>,
    pub(crate) required_by: Vec<usize>,
    pub(crate) declared: DeclaredNames,
    /// The box of the facts it published and that wait.
    pub(crate) facts: FactBox,
    state: AtomicU8,
    asked_on: AtomicBool,
    /// A switch-on asked and not yet done or undone, and by which invocation.
    start_asked: AtomicBool,
    start_by: AtomicU64,
    /// A switch-off asked and not yet done or undone, and by which invocation.
    stop_asked: AtomicBool,
    stop_by: AtomicU64,
    /// The generation wanted when its last switch was accepted: it is installed once the
    /// graphs in force reach it.
    mark: AtomicU64,
    /// The number of its living life, 0 for none: what its handles read.
    alive: AtomicU32,
    /// Whether its service was asked: cleared by node S3 just before it serves the module, or
    /// as it posts again the preparation of a module blocked; and at the end of a life and the
    /// beginning of the next, so that no life is served for the one before.
    service: AtomicBool,
    /// What it misses while it waits blocked: read by the commands only when its state says
    /// blocked, off the frame.
    blocked_by: Mutex<&'static str>,
}

impl BoardEntry {
    /// A module off, asked off: `present`, of `rank`, which requires and is required by the
    /// modules at the places given, declares `declared` and gives the facts `gives`.
    pub(crate) fn new(
        present: &'static PresentModule,
        rank: u32,
        links: (Vec<usize>, Vec<usize>),
        declared: DeclaredNames,
        gives: Vec<&'static str>,
    ) -> Self {
        let (requires, required_by) = links;
        Self {
            name: present.name,
            present,
            rank,
            requires,
            required_by,
            declared,
            facts: FactBox::new(gives),
            state: AtomicU8::new(StateByte::Off as u8),
            asked_on: AtomicBool::new(false),
            start_asked: AtomicBool::new(false),
            start_by: AtomicU64::new(0),
            stop_asked: AtomicBool::new(false),
            stop_by: AtomicU64::new(0),
            mark: AtomicU64::new(0),
            alive: AtomicU32::new(0),
            service: AtomicBool::new(false),
            blocked_by: Mutex::new(""),
        }
    }

    /// Sets it blocked by `capability`.
    pub(crate) fn set_blocked(&self, capability: &'static str) {
        *self
            .blocked_by
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = capability;
        self.set_byte(StateByte::Blocked);
    }

    /// Its state, with what it misses when it is blocked.
    fn state(&self) -> ModuleState {
        let byte = self.byte();
        let capability = if byte == StateByte::Blocked {
            *self
                .blocked_by
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        } else {
            ""
        };
        byte.state(capability)
    }

    /// Whether its service was asked: one atomic load.
    pub(crate) fn service_asked(&self) -> bool {
        self.service.load(Ordering::Acquire)
    }

    /// Takes the flag of its service: whether it was asked.
    pub(crate) fn take_service(&self) -> bool {
        self.service.swap(false, Ordering::AcqRel)
    }

    /// Whether the life `instance` is the living one: one atomic load.
    pub(crate) fn lives(&self, instance: u32) -> bool {
        instance != 0 && self.alive.load(Ordering::Acquire) == instance
    }

    /// Makes `instance` the living life: its handles open and publish. Its flag of service
    /// starts down: a request of the life before, which crossed its end, serves nothing here.
    pub(crate) fn begin_life(&self, instance: u32) {
        self.service.store(false, Ordering::Release);
        self.alive.store(instance, Ordering::Release);
    }

    /// Ends the living life: its handles refuse from now on. The box of its facts is emptied
    /// under its lock, so that a publication that read the life living before is either in
    /// the box emptied here or refused. A fence follows the revocation, paired with the one a
    /// handle poses between arming a timer and reading the life again: the walk of the timers
    /// that follows sees that timer, or the handle sees the life ended and disarms it.
    /// Its flag of service goes down after the revocation: a request of the life that ended
    /// serves nothing to the next.
    pub(crate) fn end_life(&self) {
        self.alive.store(0, Ordering::Release);
        fence(Ordering::SeqCst);
        self.service.store(false, Ordering::Release);
        self.facts.empty();
    }

    /// Its state, one atomic load.
    pub(crate) fn byte(&self) -> StateByte {
        StateByte::of(self.state.load(Ordering::Acquire))
    }

    /// Sets its state.
    pub(crate) fn set_byte(&self, byte: StateByte) {
        self.state.store(byte as u8, Ordering::Release);
    }

    /// Whether it is asked on.
    pub(crate) fn asked_on(&self) -> bool {
        self.asked_on.load(Ordering::Acquire)
    }

    /// Asks it on or off, as the host does itself, at the launch or after a failure.
    pub(crate) fn ask(&self, on: bool) {
        self.asked_on.store(on, Ordering::Release);
    }

    /// Whether a command asked a switch-on not done yet.
    pub(crate) fn start_pending(&self) -> bool {
        self.start_asked.load(Ordering::Acquire)
    }

    /// Whether a command asked a switch-off not done yet.
    pub(crate) fn stop_pending(&self) -> bool {
        self.stop_asked.load(Ordering::Acquire)
    }

    /// The invocation of the switch-on asked, kept until it is done: 0 for one of the launch.
    pub(crate) fn start_invocation(&self) -> u64 {
        if self.start_pending() {
            self.start_by.load(Ordering::Acquire)
        } else {
            0
        }
    }

    /// Takes the switch-on asked: its invocation, 0 for a switch-on of the launch.
    pub(crate) fn take_start(&self) -> u64 {
        take_switch(&self.start_asked, &self.start_by)
    }

    /// Takes the switch-off asked: its invocation, 0 for none.
    pub(crate) fn take_stop(&self) -> u64 {
        take_switch(&self.stop_asked, &self.stop_by)
    }

    /// The generation its last switch was marked with.
    pub(crate) fn mark(&self) -> u64 {
        self.mark.load(Ordering::Acquire)
    }

    /// Marks its switch with the generation `generation`.
    pub(crate) fn set_mark(&self, generation: u64) {
        self.mark.store(generation, Ordering::Release);
    }

    /// Whether the graphs in force are those of a module on: on, stopping, or blocked.
    fn runs(&self) -> bool {
        matches!(
            self.byte(),
            StateByte::On | StateByte::Stopping | StateByte::Blocked
        )
    }
}

/// Takes the switch `asked` says waits: the invocation `by` holds, 0 for none.
fn take_switch(asked: &AtomicBool, by: &AtomicU64) -> u64 {
    if asked.swap(false, Ordering::AcqRel) {
        by.load(Ordering::Acquire)
    } else {
        0
    }
}

/// What waits on the board, as one word: the facade reads it in one atomic load
/// (`ModuleBoard::demand`), and clears a bit before it empties what the bit says is ready, so
/// that nothing is lost.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ModuleDemand(u8);

impl ModuleDemand {
    /// Nothing waits.
    pub const NONE: Self = Self(0);
    /// Node S3 has work: a switch asked, a preparation ended, a service asked, graphs in force.
    pub const WORK: Self = Self(1);
    /// A module published facts the registry has not taken yet.
    pub const FACTS: Self = Self(1 << 1);
    /// A recipe of graphs waits for the facade (`ModuleBoard::take_recipe`).
    pub const RECIPE_READY: Self = Self(1 << 2);
    /// The trim of the modules stopped between two modules: the next lot goes on from there.
    pub const TRIM_LEFT: Self = Self(1 << 3);
    /// A compilation of the graphs posted its result.
    pub const COMPILED: Self = Self(1 << 4);
    /// Values of the settings of the scheduler wait to be applied.
    pub const TASK_VALUES: Self = Self(1 << 5);

    /// Whether nothing waits.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether every bit of `other` is set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Both sets of bits.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// What `module.status` reads of the host, kept on the board: written at a change only.
#[derive(Debug, Default)]
pub(crate) struct HostCounts {
    /// The lots of the main track that came without the host.
    pub(crate) not_lent: AtomicU64,
    /// Whether sets taken without the host are still to be told, and how many lots took some.
    pub(crate) settings_missed: AtomicBool,
    pub(crate) missed_lots: AtomicU64,
    /// The steps of modules that lasted past the share of their lot.
    pub(crate) overran: AtomicU64,
    /// The threads of stopped modules still watched.
    pub(crate) waiting_threads: AtomicU32,
    /// The generation of the last recipe built, and of the last graphs refused, with its code.
    pub(crate) recipe_generation: AtomicU64,
    pub(crate) refused_generation: AtomicU64,
    pub(crate) refused_code: Mutex<Option<ErrorCode>>,
    /// The mode of authority the main world waits for, as a byte (`authority_byte`); 0: none.
    pub(crate) authority_waited: AtomicU8,
    /// Whether the last compilation the facade made while a mode was waited was refused.
    pub(crate) authority_refused: AtomicBool,
}

/// Fixed (structure): the modes of authority, each at the place its byte names, less one.
const AUTHORITY_MODES: [AuthorityCheck; 2] = [AuthorityCheck::Off, AuthorityCheck::Remote];

/// The byte of a mode of authority: one more than its place, 0 being none.
fn authority_byte(mode: AuthorityCheck) -> u8 {
    AUTHORITY_MODES
        .iter()
        .position(|known| *known == mode)
        .and_then(|place| u8::try_from(place).ok())
        .map_or(0, |place| place.saturating_add(1))
}

/// The board of the modules of a host.
#[derive(Debug)]
pub struct ModuleBoard {
    directory: &'static [KnownModule],
    pub(crate) entries: Vec<BoardEntry>,
    demand: AtomicU8,
    history: RingReader<ModuleChange>,
    /// The wake of the conductor.
    pub(crate) facts: FactBoard,
    /// The generation of the set of modules wanted, and that of the graphs in force.
    wanted: AtomicU64,
    in_force: AtomicU64,
    /// The recipe node S3 built for the facade, and the one the facade gives back: one place
    /// each, reserved with the board.
    recipe_ready: BoundedQueue<GraphRecipe>,
    recipe_back: BoundedQueue<GraphRecipe>,
    pub(crate) counts: HostCounts,
}

impl ModuleBoard {
    /// The board of `entries`, in the order of the start, with the directory of every module of
    /// the engine and the reader of the history.
    pub(crate) fn new(
        directory: &'static [KnownModule],
        entries: Vec<BoardEntry>,
        history: RingReader<ModuleChange>,
    ) -> Self {
        Self {
            directory,
            entries,
            demand: AtomicU8::new(0),
            history,
            facts: FactBoard::default(),
            wanted: AtomicU64::new(0),
            in_force: AtomicU64::new(0),
            recipe_ready: BoundedQueue::new(NonZeroUsize::MIN),
            recipe_back: BoundedQueue::new(NonZeroUsize::MIN),
            counts: HostCounts::default(),
        }
    }

    /// What waits on the board: one atomic load, what the facade reads at each cycle of the
    /// conductor.
    #[inline]
    pub fn demand(&self) -> ModuleDemand {
        ModuleDemand(self.demand.load(Ordering::Acquire))
    }

    /// Whether node S3 has work: one atomic load of the word of demand.
    #[inline]
    pub fn pending(&self) -> bool {
        self.demand().contains(ModuleDemand::WORK)
    }

    /// Raises the bits `bits` of the word of demand, and wakes the conductor when the word
    /// was empty: a producer pays one atomic or, and a wake at most once per period of
    /// service, since the word stays up until the lot that clears it.
    pub fn raise(&self, bits: ModuleDemand) {
        if self.demand.fetch_or(bits.0, Ordering::AcqRel) == 0 {
            self.wake_conductor();
        }
    }

    /// Clears the bits `bits` of the word of demand: whether any was up. The facade clears a
    /// bit before it empties what the bit says is ready.
    pub fn take(&self, bits: ModuleDemand) -> bool {
        self.demand.fetch_and(!bits.0, Ordering::AcqRel) & bits.0 != 0
    }

    /// Says node S3 has work; the conductor is woken only when the word was empty.
    pub(crate) fn wake(&self) {
        self.raise(ModuleDemand::WORK);
    }

    /// The generation of the set of modules wanted: raised by each switch accepted that
    /// changes what runs, and by the host when a failure turns modules off.
    pub fn wanted_generation(&self) -> u64 {
        self.wanted.load(Ordering::Acquire)
    }

    /// The generation of the graphs of steps in force on the main track.
    pub fn generation_in_force(&self) -> u64 {
        self.in_force.load(Ordering::Acquire)
    }

    /// Raises the generation wanted by one: its new value.
    pub(crate) fn raise_wanted(&self) -> u64 {
        self.wanted.fetch_add(1, Ordering::AcqRel).saturating_add(1)
    }

    /// Raises the generation in force to `generation`, never lower: its value before.
    pub(crate) fn raise_in_force(&self, generation: u64) -> u64 {
        self.in_force.fetch_max(generation, Ordering::AcqRel)
    }

    /// The recipe of graphs node S3 built, for the facade to compile: the bit `RECIPE_READY`
    /// is cleared first, so that a newer recipe raises it again.
    pub fn take_recipe(&self) -> Option<GraphRecipe> {
        self.take(ModuleDemand::RECIPE_READY);
        self.recipe_ready.pop()
    }

    /// Gives back a recipe once compiled, for node S3 to fill again; node S3 is told, so that a
    /// recipe due while none was free is built at its next pass.
    pub fn give_recipe_back(&self, recipe: GraphRecipe) {
        // The board holds two recipes: one at most comes back while one waits here.
        drop(self.recipe_back.push(recipe));
        self.wake();
    }

    /// The main world waits for the mode of authority `mode`: node S3 builds a recipe for it
    /// at its next pass. What the facade calls when `ServiceSource::authority_waits` is said.
    pub fn authority_waits(&self, mode: AuthorityCheck) {
        self.counts
            .authority_waited
            .store(authority_byte(mode), Ordering::Release);
        self.counts
            .authority_refused
            .store(false, Ordering::Release);
        self.wake();
    }

    /// The mode of authority the main world waits for.
    pub(crate) fn authority_waited(&self) -> Option<AuthorityCheck> {
        let byte = self.counts.authority_waited.load(Ordering::Acquire);
        AUTHORITY_MODES
            .into_iter()
            .find(|&mode| authority_byte(mode) == byte)
    }

    /// Puts `recipe` in its place for the facade, and gives back the one the facade had not
    /// taken yet, if any: the newer wins.
    pub(crate) fn post_recipe(&self, recipe: GraphRecipe) -> Option<GraphRecipe> {
        let older = self.recipe_ready.pop();
        drop(self.recipe_ready.push(recipe));
        self.raise(ModuleDemand::RECIPE_READY);
        older
    }

    /// A recipe the facade gave back.
    pub(crate) fn recipe_back(&self) -> Option<GraphRecipe> {
        self.recipe_back.pop()
    }

    /// Asks the service of the life `instance` of the module at `place`: nothing for a life
    /// that ended. One atomic load (the life), one atomic store (the flag of the module), one
    /// atomic or (the flag of work), and a wake of the conductor only when the word was empty.
    pub(crate) fn request_service(&self, place: usize, instance: u32) {
        let Some(entry) = self.entries.get(place) else {
            return;
        };
        if !entry.lives(instance) {
            return;
        }
        // Released by the or of the word of demand that follows, which node S3 acquires
        // before it takes the flag.
        entry.service.store(true, Ordering::Release);
        self.wake();
    }

    /// Takes the flag of work: whether node S3 had some.
    pub(crate) fn take_waiting(&self) -> bool {
        self.take(ModuleDemand::WORK)
    }

    /// The directory of every module of the engine.
    pub fn directory(&self) -> &'static [KnownModule] {
        self.directory
    }

    /// The place of the module present `name` in the order of the start.
    pub fn place_of(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name.0 == name)
    }

    /// The modules present, in the order of the start.
    pub fn names(&self) -> PresentNames<'_> {
        PresentNames {
            entries: self.entries.iter(),
        }
    }

    /// The state of the module `name`: absent when the directory knows it and the program does
    /// not hold it; `None` when no module of the engine has this name.
    pub fn state_of(&self, name: &str) -> Option<ModuleState> {
        match self.place_of(name) {
            Some(place) => self.entries.get(place).map(BoardEntry::state),
            None => self.knows(name).then_some(ModuleState::Absent),
        }
    }

    /// The reader of the history of the modules.
    pub fn history(&self) -> &RingReader<ModuleChange> {
        &self.history
    }

    /// Asks the module `name` on (with every module it requires that is off) or off (with,
    /// under `cascade`, every module switched on that requires it), for the invocation
    /// `invocation`: node S3 takes it at the next service point. Gives back the modules
    /// switched, in the order they will be: the order of the start to switch on, its reverse to
    /// switch off. Under `dry_run`, nothing is asked.
    ///
    /// # Errors
    ///
    /// `module.unknown` (no module of the engine has this name), `module.absent` (the program
    /// does not hold it), `module.required` (modules switched on require it, and `cascade` is
    /// not asked: the error names them).
    pub fn request(&self, name: &str, switch: Switch) -> Result<Vec<ModuleName>, EngineError> {
        let places = self.to_switch(name, switch)?;
        Ok(self.accept_all(&places, switch))
    }

    /// What `request` does for a command: the same, refused before anything is asked when a
    /// module to switch, by `cascade` too, needs the scope `admin` to be switched. The check of
    /// that scope at the gate is not there yet, and refusing is safe where letting through is
    /// not: the refusal names the module. A test per module to switch, at a command only.
    ///
    /// # Errors
    ///
    /// Those of `request`, and `command.permission_denied`.
    pub(crate) fn request_by_command(
        &self,
        name: &str,
        switch: Switch,
    ) -> Result<Vec<ModuleName>, EngineError> {
        let places = self.to_switch(name, switch)?;
        let needs_admin = places
            .iter()
            .filter_map(|&at| self.entries.get(at))
            .find(|entry| entry.present.switch_needs_admin);
        if let Some(entry) = needs_admin {
            return Err(EngineError::new(
                t3dd_command::codes::PERMISSION_DENIED,
                t3dd_base::message!(
                    "switching the module {module} needs the scope admin, which this engine cannot check yet: the switch is refused",
                    module = entry.name.0;
                    hint = "switch the module {module} at the launch, by its initial state, until the check of the scope admin comes"
                ),
            ));
        }
        Ok(self.accept_all(&places, switch))
    }

    /// The places `switch` of the module `name` switches, in the order they will be.
    fn to_switch(&self, name: &str, switch: Switch) -> Result<Vec<usize>, EngineError> {
        let place = self.present_place(name)?;
        if switch.on {
            Ok(self.to_switch_on(place))
        } else {
            self.to_switch_off(place, switch.cascade)
        }
    }

    /// Accepts `switch` of the modules at `places`, unless it is a dry run: their names, in
    /// order.
    fn accept_all(&self, places: &[usize], switch: Switch) -> Vec<ModuleName> {
        let names = places
            .iter()
            .filter_map(|&at| self.entries.get(at).map(|entry| entry.name))
            .collect();
        if !switch.dry_run && !places.is_empty() {
            for &at in places {
                if let Some(entry) = self.entries.get(at) {
                    self.accept(entry, switch.on, switch.invocation);
                }
            }
            self.wake();
        }
        names
    }

    /// Accepts the switch `on` of `entry` by `invocation`: the generation wanted rises when the
    /// switch changes what runs, and the switch is marked with it; a switch that undoes the one
    /// before raises nothing.
    fn accept(&self, entry: &BoardEntry, on: bool, invocation: u64) {
        let generation = if on == entry.runs() {
            self.wanted_generation()
        } else {
            self.raise_wanted()
        };
        if on {
            entry.start_by.store(invocation, Ordering::Release);
            entry.start_asked.store(true, Ordering::Release);
        } else {
            entry.stop_by.store(invocation, Ordering::Release);
            entry.stop_asked.store(true, Ordering::Release);
        }
        entry.set_mark(generation);
        entry.ask(on);
        entry.set_byte(if on {
            StateByte::Starting
        } else {
            StateByte::Stopping
        });
    }

    /// The module at `place` and every module it requires, off, in the order of the start.
    fn to_switch_on(&self, place: usize) -> Vec<usize> {
        let wanted = self.reach(place, |entry| entry.requires.as_slice());
        (0..self.entries.len())
            .filter(|&at| {
                wanted[at]
                    && self
                        .entries
                        .get(at)
                        .is_some_and(|entry| !entry.byte().is_on_or_starting())
            })
            .collect()
    }

    /// The module at `place` and every module switched on that requires it, in the reverse
    /// order of the start.
    fn to_switch_off(&self, place: usize, cascade: bool) -> Result<Vec<usize>, EngineError> {
        let wanted = self.reach(place, |entry| entry.required_by.as_slice());
        let on = |at: usize| {
            self.entries
                .get(at)
                .is_some_and(|entry| entry.byte().is_on_or_starting())
        };
        let dependents: Vec<usize> = (0..self.entries.len())
            .filter(|&at| at != place && wanted[at] && on(at))
            .collect();
        if !cascade && !dependents.is_empty() {
            let names: Vec<&str> = dependents
                .iter()
                .filter_map(|&at| self.entries.get(at).map(|entry| entry.name.0))
                .collect();
            return Err(EngineError::new(
                codes::REQUIRED,
                t3dd_base::message!(
                    "the module {module} is required by modules switched on: {modules}",
                    module = self.entries.get(place).map_or("", |entry| entry.name.0),
                    modules = names.join(", ");
                    hint = "switch them off first, or ask the cascade"
                ),
            ));
        }
        Ok((0..self.entries.len())
            .rev()
            .filter(|&at| wanted[at] && on(at))
            .collect())
    }

    /// The places reached from `place` by the links `next` gives, `place` included: one flag
    /// per place.
    fn reach(&self, place: usize, next: fn(&BoardEntry) -> &[usize]) -> Vec<bool> {
        let mut reached = vec![false; self.entries.len()];
        let mut stack = vec![place];
        while let Some(at) = stack.pop() {
            if reached.get(at).copied().unwrap_or(true) {
                continue;
            }
            reached[at] = true;
            if let Some(entry) = self.entries.get(at) {
                stack.extend(next(entry).iter().copied());
            }
        }
        reached
    }

    /// Whether a module of the engine is named `name`.
    fn knows(&self, name: &str) -> bool {
        self.directory.iter().any(|known| known.name.0 == name)
    }

    /// The place of the module present `name`.
    ///
    /// # Errors
    ///
    /// `module.absent` or `module.unknown`.
    pub fn present_place(&self, name: &str) -> Result<usize, EngineError> {
        self.place_of(name).ok_or_else(|| self.not_present(name))
    }

    /// The error of a module not present: absent when the directory knows it, unknown
    /// otherwise.
    pub(crate) fn not_present(&self, name: &str) -> EngineError {
        if self.knows(name) {
            EngineError::new(
                codes::ABSENT,
                t3dd_base::message!(
                    "the module {module} is not in this program",
                    module = name;
                    hint = "take the module {module} in the project (project.module.add), then build the game again"
                ),
            )
        } else {
            EngineError::new(
                codes::UNKNOWN,
                t3dd_base::message!(
                    "no module of the engine is named {module}",
                    module = name;
                    hint = "module.list gives the modules of the engine"
                ),
            )
        }
    }
}

/// The names of the modules present, in the order of the start (`ModuleBoard::names`).
#[derive(Clone, Debug)]
pub struct PresentNames<'a> {
    entries: core::slice::Iter<'a, BoardEntry>,
}

impl Iterator for PresentNames<'_> {
    type Item = ModuleName;

    fn next(&mut self) -> Option<ModuleName> {
        self.entries.next().map(|entry| entry.name)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.entries.size_hint()
    }
}

impl ExactSizeIterator for PresentNames<'_> {}

/// What a switch of a module asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Switch {
    /// On, or off.
    pub on: bool,
    /// To switch off: switch off as well the modules switched on that require it.
    pub cascade: bool,
    /// Say what would be switched, ask nothing.
    pub dry_run: bool,
    /// The invocation that asks, 0 for none.
    pub invocation: u64,
}
