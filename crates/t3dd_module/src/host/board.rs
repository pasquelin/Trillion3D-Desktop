//! The board of the modules of a host: what the commands read and ask without a lock, made
//! once when the host is built and shared with the registry of the commands.
//!
//! The state of each module is one atomic byte, read without a lock at each call of a command;
//! what a command asks (switch a module on or off) is one atomic flag per module and one flag
//! for the whole board, which the service point reads (`ModuleBoard::pending`) to know whether
//! node S3 has work: one atomic load while nothing is asked.

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Mutex, PoisonError};

use t3dd_base::{EngineError, KnownModule, ModuleName};
use t3dd_collections::RingReader;

use super::history::ModuleChange;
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
    asked_by: AtomicU64,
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
            asked_by: AtomicU64::new(0),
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

    /// Whether it is asked on, and by which invocation (0 for none).
    pub(crate) fn asked(&self) -> (bool, u64) {
        (
            self.asked_on.load(Ordering::Acquire),
            self.asked_by.load(Ordering::Acquire),
        )
    }

    /// Asks it on or off, by `invocation`.
    pub(crate) fn ask(&self, on: bool, invocation: u64) {
        self.asked_by.store(invocation, Ordering::Release);
        self.asked_on.store(on, Ordering::Release);
    }
}

/// The board of the modules of a host.
#[derive(Debug)]
pub struct ModuleBoard {
    directory: &'static [KnownModule],
    pub(crate) entries: Vec<BoardEntry>,
    waiting: AtomicBool,
    history: RingReader<ModuleChange>,
    /// Whether a box of facts waits, and the wake of the conductor.
    pub(crate) facts: FactBoard,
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
            waiting: AtomicBool::new(false),
            history,
            facts: FactBoard::default(),
        }
    }

    /// Whether node S3 has work: a module asked on or off, or a preparation that ended. One
    /// atomic load: what the service point of the facade reads.
    #[inline]
    pub fn pending(&self) -> bool {
        self.waiting.load(Ordering::Acquire)
    }

    /// Says node S3 has work.
    pub(crate) fn wake(&self) {
        self.waiting.store(true, Ordering::Release);
    }

    /// Asks the service of the life `instance` of the module at `place`: nothing for a life
    /// that ended. One atomic load (the life), one atomic or (the flag of the module), one more
    /// (the flag of work), and a wake of the conductor only when the flag of work was down.
    pub(crate) fn request_service(&self, place: usize, instance: u32) {
        let Some(entry) = self.entries.get(place) else {
            return;
        };
        if !entry.lives(instance) {
            return;
        }
        entry.service.fetch_or(true, Ordering::AcqRel);
        if !self.waiting.fetch_or(true, Ordering::AcqRel) {
            self.wake_conductor();
        }
    }

    /// Takes the flag of work: whether node S3 had some.
    pub(crate) fn take_waiting(&self) -> bool {
        self.waiting.swap(false, Ordering::AcqRel)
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
        let place = self.present_place(name)?;
        let places = if switch.on {
            self.to_switch_on(place)
        } else {
            self.to_switch_off(place, switch.cascade)?
        };
        let names = places
            .iter()
            .filter_map(|&at| self.entries.get(at).map(|entry| entry.name))
            .collect();
        if !switch.dry_run && !places.is_empty() {
            for &at in &places {
                if let Some(entry) = self.entries.get(at) {
                    entry.ask(switch.on, switch.invocation);
                    entry.set_byte(if switch.on {
                        StateByte::Starting
                    } else {
                        StateByte::Stopping
                    });
                }
            }
            self.wake();
        }
        Ok(names)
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
