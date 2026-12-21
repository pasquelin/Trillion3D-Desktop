//! The board of the modules of a host: what the commands read and ask without a lock, made
//! once when the host is built and shared with the registry of the commands and the facade.
//!
//! The state of each module is one atomic byte, and its demand one atomic flag, written by the
//! host alone and read without a lock at each call of a command. What a command asks — switch
//! a module on or off — is a whole request it deposits in the queue of the switches, which the
//! host alone takes and decides (`ModuleBoard::request`). One word of demand for the whole board
//! says what waits — work for node S3, facts, a recipe of graphs, a trim left unfinished, a
//! compilation or values of the scheduler ready — which the facade reads in one atomic load at
//! each cycle of the conductor (`ModuleBoard::demand`). Two generations of the set of modules —
//! the one wanted, the one whose graphs are in force — tell node S3 when a module asked on may
//! be installed.

use core::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering, fence,
};
use std::num::NonZeroUsize;
use std::sync::OnceLock;

use t3dd_base::{EngineError, KnownModule, ModuleName, MonotonicClock, Nanos, TrackId};
use t3dd_collections::{AtomicBitSet, BoundedQueue, NameId, RingReader, WORD_BITS, WordOnes};
use t3dd_command::{ModuleWait, SourceId};
use t3dd_ecs::{AuthorityCheck, STEP_GRAPH_RELOAD};
use t3dd_settings::ReloadTarget;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::{JobHandle, TaskOpener};

use super::history::{ChangeCause, ModuleChange};
use super::module_reload::{ReloadFlags, every_target};
use super::recipe::GraphRecipe;
use super::serve::drop_caught;
use super::switch_outcomes::{
    OutcomeHead, OutcomeRecord, ReasonTable, RingFound, SwitchKind, SwitchRequest, find_outcome,
};
use super::switch_queue::{
    Deposit, HELD_OUTCOME_WORDS, Hardware, PlaceRead, PlaceState, PlaceUse, SwitchQueue,
};
use crate::background::{BackgroundShelf, BackgroundTicket, Ended, look_at_ends_on};
use crate::codes;
use crate::contract::PresentModule;
use crate::declarations::{DeclaredAccount, ModuleDeclarations};
use crate::depot::Depot;
use crate::facts::{FactBoard, FactBox};
use crate::loading::{
    HoldWords, LoadingDepotRow, LoadingHoldRow, LoadingPhase, LoadingReport, LoadingWindow,
    already_open,
};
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

t3dd_base::define_choice_table!(pub(crate) StateByte {
    Off,
    Starting,
    On,
    Stopping,
    Blocked
} read byte);

impl StateByte {
    /// The byte read back; a byte no state writes reads off.
    fn of(byte: u8) -> Self {
        Self::from_byte(byte).unwrap_or(Self::Off)
    }

    /// As a state of a module, blocked by `capability`.
    pub(crate) fn state(self, capability: &'static str) -> ModuleState {
        match self {
            Self::Off => ModuleState::Off,
            Self::Starting => ModuleState::Starting,
            Self::On => ModuleState::On,
            Self::Stopping => ModuleState::Stopping,
            Self::Blocked => ModuleState::Blocked { capability },
        }
    }
}

/// What a module declared, by name, as `module.describe` says it.
#[derive(Debug, Default)]
pub(crate) struct DeclaredNames {
    pub(crate) systems: Vec<&'static str>,
    pub(crate) commands: Vec<&'static str>,
    pub(crate) settings: Vec<&'static str>,
    pub(crate) channels: Vec<&'static str>,
    pub(crate) accounts: Vec<DeclaredAccount>,
    /// Its error codes, list after list: what the commands name a failure of the module by.
    pub(crate) codes: Vec<&'static t3dd_base::ErrorCode>,
    /// The depots of loading it posts in, and those it takes from.
    pub(crate) depots_posted: Vec<&'static str>,
    pub(crate) depots_taken: Vec<&'static str>,
}

impl DeclaredNames {
    /// The names of what `declarations` declares.
    pub(crate) fn of(declarations: &ModuleDeclarations) -> Self {
        Self {
            systems: declarations
                .systems()
                .iter()
                .map(|system| system.name)
                .collect(),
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
            codes: declarations.codes().to_vec(),
            depots_posted: declarations.depots_posted().to_vec(),
            depots_taken: declarations.depots_taken().to_vec(),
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
    /// Its published state and its demand, written by the host alone.
    state: AtomicU8,
    asked_on: AtomicBool,
    /// The generation wanted when its demand last changed: it is installed once the graphs in
    /// force reach it.
    mark: AtomicU64,
    /// The number of its living life, 0 for none: what its handles read.
    alive: AtomicU32,
    /// Whether its service is due: raised by a request of service, or by node S3, without a
    /// request, when the due of the module has passed (`raise_service`); cleared by node S3 just
    /// before it serves the module, or as it posts again the preparation of a module blocked;
    /// and at the end of a life and the beginning of the next, so that no life is served for
    /// the one before.
    service: AtomicBool,
    /// Whether ends of its works of the background wait to be taken: raised by a work that
    /// ended (`ModuleBoard::request_ends`) or by the publication of its state on; cleared by node
    /// S3 just before it takes them, and at the end of a life and the beginning of the next. Apart
    /// from its service: node S3 calls its `serve` after its ends only when one was handed or its
    /// service was asked (`001-socle-du-moteur-et-reglages/amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md` point 8).
    ends: AtomicBool,
    /// What it misses while it waits blocked, a pair kept without a lock: the number of the
    /// interned name of the capability, plus one — 0 for none, or for a name the table of
    /// names refused —, and the head of the hash of that name, which its preparation computed.
    /// Written by node S3 alone, read by the commands.
    blocked: SequencedPair,
    /// The kind of the cause of its last change of state written in the history, plus one — 0
    /// for none —: what `module.describe` says without a walk of the history.
    last_cause: AtomicU8,
    /// The instant it wants to be served again without a request, plus one — 0 for none —, so
    /// that a due at the instant 0 of the clock of the engine never reads « none »: written by
    /// the host where the due it keeps changes, and put back to 0 when its state is published
    /// off; read by `module.status`.
    due: AtomicU64,
    /// The dues of service it gave already passed at the end of their service, each served one
    /// gap later (`module.service_min_gap_us`): written by the host, read by `module.status`.
    dues_in_past: AtomicU64,
    /// The targets its settings take effect at the reload of, and whether it said each reloaded
    /// (`ModuleOpener::say_reloaded`, `001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md`).
    pub(crate) reloads: ReloadFlags,
    /// The shelf of its works of the background (`001-socle-du-moteur-et-reglages/amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md`), made at its
    /// first post and never again: a module that posts none pays an empty cell.
    pub(crate) background: OnceLock<BackgroundShelf>,
    /// Its hold and its watch of the window of loading (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`).
    pub(crate) loading: HoldWords,
}

/// What a module waiting blocked misses, as the commands read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BlockedBy {
    /// The name of the capability; `None` when the table of names refused it.
    pub(crate) capability: Option<&'static str>,
    /// The head of the hash of that name: the second word of `module.blocked`.
    pub(crate) head: u64,
}

impl BoardEntry {
    /// A module off, asked off: `present`, of `rank`, which requires and is required by the
    /// modules at the places given, declares `declared`, gives the facts `gives`, and whose
    /// settings take effect at the reload of the targets of `reloads`.
    pub(crate) fn new(
        present: &'static PresentModule,
        rank: u32,
        links: (Vec<usize>, Vec<usize>),
        declared: DeclaredNames,
        gives: Vec<&'static str>,
        reloads: ReloadFlags,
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
            state: AtomicU8::new(StateByte::Off.byte()),
            asked_on: AtomicBool::new(false),
            mark: AtomicU64::new(0),
            alive: AtomicU32::new(0),
            service: AtomicBool::new(false),
            ends: AtomicBool::new(false),
            blocked: SequencedPair::new(),
            last_cause: AtomicU8::new(0),
            due: AtomicU64::new(0),
            dues_in_past: AtomicU64::new(0),
            reloads,
            background: OnceLock::new(),
            loading: HoldWords::default(),
        }
    }

    /// Writes the due of its service the host keeps, `None` for none: one relaxed store, where
    /// that due changes only. Nothing is ordered by it: `module.status` reads it alone.
    pub(crate) fn set_due(&self, due: Option<Nanos>) {
        let word = due.map_or(0, |due| due.0.saturating_add(1));
        self.due.store(word, Ordering::Relaxed);
    }

    /// One more due of its service given already passed: one relaxed addition.
    pub(crate) fn count_due_in_past(&self) {
        self.dues_in_past.fetch_add(1, Ordering::Relaxed);
    }

    /// The dues of its service given already passed: one relaxed load.
    pub(crate) fn dues_in_past(&self) -> u64 {
        self.dues_in_past.load(Ordering::Relaxed)
    }

    /// The due of its service, as the host last wrote it: one relaxed load.
    pub(crate) fn due(&self) -> Option<Nanos> {
        self.due.load(Ordering::Relaxed).checked_sub(1).map(Nanos)
    }

    /// Notes `cause` as the cause of its last change of state: one atomic store, as the change
    /// is written in the history.
    pub(crate) fn note_cause(&self, cause: ChangeCause) {
        let kind = t3dd_base::saturated_u8_of(cause.kind_number());
        self.last_cause
            .store(kind.saturating_add(1), Ordering::Release);
    }

    /// The cause of its last change of state, as the commands write it; empty before its first
    /// change. One atomic load.
    pub(crate) fn last_cause(&self) -> &'static str {
        match self.last_cause.load(Ordering::Acquire) {
            0 => "",
            kind => ChangeCause::of_number(u64::from(kind - 1), 0).as_str(),
        }
    }

    /// Notes what it misses, blocked by the capability interned as `name` — `None` when the
    /// table of names refused it —, the head of whose hash is `head`: the pair is written before
    /// its state says blocked, so that a reader that sees it blocked sees what it misses.
    pub(crate) fn set_blocked(&self, name: Option<NameId>, head: u64) {
        let word = name.map_or(0, |name| u64::from(name.raw()).saturating_add(1));
        self.blocked.write(word, head);
    }

    /// Tells the gate of the commands of `commands` what it does in the state `byte`: starting,
    /// blocked with the name of what it misses — written before its state says blocked —, or
    /// nothing. The gate refuses its commands with `module.starting`, `module.blocked` and that
    /// name, or `module_off`. A few stores, at a change of its state only.
    pub(crate) fn tell_gate(&self, commands: &t3dd_command::Registry, byte: StateByte) {
        let wait = match byte {
            StateByte::Starting => ModuleWait::Starting,
            StateByte::Blocked => ModuleWait::Blocked(missing_name(self.blocked.read().0)),
            StateByte::Off | StateByte::On | StateByte::Stopping => ModuleWait::Nothing,
        };
        commands.set_module_waiting(self.name.0, wait);
    }

    /// Forgets what it missed: at its unblocking, or at the end of its life, once its state no
    /// longer says blocked.
    pub(crate) fn clear_blocked(&self) {
        self.blocked.write(0, 0);
    }

    /// Its state, read once, with what it misses when it is blocked: the state, the pair, then
    /// the state again, read anew while the state moved between — a reader never mixes the
    /// state of one moment with the capability of another. A few atomic loads, no lock.
    pub(crate) fn snapshot(&self) -> (StateByte, Option<BlockedBy>) {
        loop {
            let byte = self.byte();
            if byte != StateByte::Blocked {
                return (byte, None);
            }
            let (word, head) = self.blocked.read();
            if self.byte() != StateByte::Blocked {
                core::hint::spin_loop();
                continue;
            }
            let capability = missing_name(word).map(NameId::text);
            return (byte, Some(BlockedBy { capability, head }));
        }
    }

    /// What it misses, when its state says blocked.
    pub(crate) fn blocked_by(&self) -> Option<BlockedBy> {
        self.snapshot().1
    }

    /// Its state, with what it misses when it is blocked — empty when the name is unknown —,
    /// read once.
    pub(crate) fn state(&self) -> ModuleState {
        let (byte, blocked) = self.snapshot();
        byte.state(blocked.and_then(|by| by.capability).unwrap_or_default())
    }

    /// Whether its service was asked: one atomic load.
    pub(crate) fn service_asked(&self) -> bool {
        self.service.load(Ordering::Acquire)
    }

    /// Takes the flag of its service: whether it was asked.
    pub(crate) fn take_service(&self) -> bool {
        self.service.swap(false, Ordering::AcqRel)
    }

    /// Raises the flag of its service for its due passed, by node S3, which serves it in the
    /// same pass: neither the word of demand nor a wake of the conductor.
    pub(crate) fn raise_service(&self) {
        self.service.store(true, Ordering::Release);
    }

    /// Whether ends of its works of the background were said to wait: one atomic load.
    pub(crate) fn ends_asked(&self) -> bool {
        self.ends.load(Ordering::Acquire)
    }

    /// Takes the flag of its ends: whether it was up.
    pub(crate) fn take_ends_asked(&self) -> bool {
        self.ends.swap(false, Ordering::AcqRel)
    }

    /// The number of its living life, 0 for none: one atomic load.
    pub(crate) fn living(&self) -> u32 {
        self.alive.load(Ordering::Acquire)
    }

    /// Whether its living life holds the window of loading.
    pub(crate) fn holds_loading(&self) -> bool {
        self.loading.holds(self.living())
    }

    /// Whether the life `instance` is the living one: one atomic load.
    pub(crate) fn lives(&self, instance: u32) -> bool {
        instance != 0 && self.living() == instance
    }

    /// Makes `instance` the living life: its handles open and publish. Its flag of service
    /// starts down: a request of the life before, which crossed its end, serves nothing here.
    pub(crate) fn begin_life(&self, instance: u32) {
        self.service.store(false, Ordering::Release);
        self.ends.store(false, Ordering::Release);
        self.reloads.clear();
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
        self.ends.store(false, Ordering::Release);
        self.reloads.clear();
        self.clear_blocked();
        self.facts.empty();
    }

    /// Its state, one atomic load.
    pub(crate) fn byte(&self) -> StateByte {
        StateByte::of(self.state.load(Ordering::Acquire))
    }

    /// Publishes its state, by the host alone: released, so that a reader that sees the state
    /// sees what the host did before. A state other than blocked forgets what it missed, after
    /// the state is written: a reader never sees it blocked by nothing. A state off forgets the
    /// due of its service too: the board may outlive a host dropped without its stop. A state on
    /// — whatever its cause: an installation, a stop refused, any later way — looks, after a
    /// barrier, at the ends of its works of the background, and raises the flag of its ends when
    /// one waits: facing a work that ends (its end pushed, a barrier, the state read), one of the two
    /// sees the other (`001-socle-du-moteur-et-reglages/amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md` point 5 (c)). Every state on is
    /// published at node S3, whose pass serves the flags raised after it: no wake here.
    pub(crate) fn publish(&self, byte: StateByte) {
        self.state.store(byte.byte(), Ordering::Release);
        if byte != StateByte::Blocked {
            self.clear_blocked();
        }
        if byte == StateByte::Off {
            self.set_due(None);
        }
        if byte == StateByte::On {
            look_at_ends_on(
                || self.background.get(),
                || self.ends.store(true, Ordering::Release),
            );
        }
    }

    /// Whether it is asked on, as the host last published it.
    pub(crate) fn asked_on(&self) -> bool {
        self.asked_on.load(Ordering::Acquire)
    }

    /// Publishes its demand, by the host alone.
    pub(crate) fn ask(&self, on: bool) {
        self.asked_on.store(on, Ordering::Release);
    }

    /// The generation its demand was last marked with.
    pub(crate) fn mark(&self) -> u64 {
        self.mark.load(Ordering::Acquire)
    }

    /// Marks its demand with the generation `generation`.
    pub(crate) fn set_mark(&self, generation: u64) {
        self.mark.store(generation, Ordering::Release);
    }
}

t3dd_base::define_flags! {
    /// What waits on the board, as one word: the facade reads it in one atomic load
    /// (`ModuleBoard::demand`), and clears a bit before it empties what the bit says is ready, so
    /// that nothing is lost.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct ModuleDemand(u8) {
        /// Node S3 has work: a switch asked, a preparation ended, a service asked, graphs in
        /// force.
        WORK,
        /// A module published facts the registry has not taken yet.
        FACTS,
        /// A recipe of graphs waits for the facade (`ModuleBoard::take_recipe`).
        RECIPE_READY,
        /// The trim of the modules stopped between two modules: the next lot goes on from there.
        TRIM_LEFT,
        /// A compilation of the graphs posted its result.
        COMPILED,
        /// Values of the settings of the scheduler wait to be applied.
        TASK_VALUES,
        /// A track was asked to be born or removed (`world.track.open`, `world.track.close`),
        /// or a world being born was prepared: the lot of the main track carries it
        /// (`001-socle-du-moteur-et-reglages/amendements/057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache.md`).
        TRACKS,
    }
}

impl ModuleDemand {
    /// The bits the facade turns into a lot (`ServiceSource::pending`): only they wake the
    /// conductor. `RECIPE_READY` and `TASK_VALUES` are raised in a lot or as it comes back,
    /// and read by that return: they never wake alone, and never keep a wake from coming.
    pub const ASKS_A_LOT: Self = Self::WORK
        .with(Self::FACTS)
        .with(Self::TRIM_LEFT)
        .with(Self::COMPILED)
        .with(Self::TRACKS);
}

/// What `module.status` reads of the host, kept on the board: written at a change only.
#[derive(Debug, Default)]
pub(crate) struct HostCounts {
    /// The lots of the main track that came without the host.
    pub(crate) not_lent: AtomicU64,
    /// Whether sets taken without the host are still to be told, and how many lots took some.
    pub(crate) settings_missed: AtomicBool,
    pub(crate) missed_lots: AtomicU64,
    /// Whether a lot without the host said waits for a new graph of steps, still to be read
    /// again in the registry (`ModuleHost::take_graph_waits`).
    pub(crate) graph_waits_missed: AtomicBool,
    /// Whether a lot without the host said waits for a target of a module, still to be told
    /// from the registry (`ModuleHost::tell_every_wait`).
    pub(crate) module_waits_missed: AtomicBool,
    /// The steps of modules that lasted past the share of their lot.
    pub(crate) overran: AtomicU64,
    /// The drops of values the modules made that panicked as the host dropped them, caught.
    pub(crate) drop_panicked: AtomicU64,
    /// The threads of stopped modules still watched.
    pub(crate) waiting_threads: AtomicU32,
    /// The generation of the last recipe built.
    pub(crate) recipe_generation: AtomicU64,
    /// The last graphs refused: their generation, 0 for none, and the head of the hash of the
    /// code of the refusal, a pair kept without a lock; the one writer is the host, at a
    /// refusal (`write_refusal`, `refusal`).
    refused: SequencedPair,
    /// The mode of authority the main world waits for, as a byte (`authority_byte`); 0: none.
    pub(crate) authority_waited: AtomicU8,
    /// Whether the last compilation the facade made while a mode was waited was refused.
    pub(crate) authority_refused: AtomicBool,
    /// The track whose graphs came back with the mode waited, carried again by the facade, in
    /// the high half, and the lots it carried them over, in the low half: one word, written at
    /// each carry (`ModuleBoard::authority_carried`), so that a reader never mixes two carries.
    authority_carried: AtomicU64,
    /// The works of the background the modules posted (`001-socle-du-moteur-et-reglages/amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md`): those
    /// taken by the scheduler.
    pub(crate) background_posted: AtomicU64,
    /// The posts refused: past `module.background_per_module`, by the scheduler, or by a life
    /// that ended.
    pub(crate) background_refused: AtomicU64,
    /// The works whose end node S3 handed as interrupted.
    pub(crate) background_interrupted: AtomicU64,
    /// The ends of a life that ended, or let go, whose case was given back without a word.
    pub(crate) background_dropped: AtomicU64,
    /// The ends put back for the next lot because the lock of their case was held.
    pub(crate) background_retried: AtomicU64,
}

/// Fixed (structure): the bit of the word of sequence of a pair that says it is being written;
/// the writer adds it as it begins and as it ends.
const WRITING_BIT: u64 = 1;

/// Two words kept together without a lock, for one writer at a time: a word of sequence, odd
/// while the writer writes, that a reader reads around the pair and reads again while it is odd
/// or moved.
#[derive(Debug, Default)]
pub(crate) struct SequencedPair {
    sequence: AtomicU64,
    first: AtomicU64,
    second: AtomicU64,
}

impl SequencedPair {
    /// A pair of two zeros.
    pub(crate) const fn new() -> Self {
        Self {
            sequence: AtomicU64::new(0),
            first: AtomicU64::new(0),
            second: AtomicU64::new(0),
        }
    }

    /// Writes `first` and `second` together: four atomic stores and a fence. One writer at a
    /// time.
    pub(crate) fn write(&self, first: u64, second: u64) {
        let begun = self
            .sequence
            .load(Ordering::Relaxed)
            .wrapping_add(WRITING_BIT);
        self.sequence.store(begun, Ordering::Relaxed);
        // Paired with the fence of `read`: a reader that sees a word of the pair being written
        // sees the sequence odd, or changed, and reads again.
        fence(Ordering::Release);
        self.first.store(first, Ordering::Relaxed);
        self.second.store(second, Ordering::Relaxed);
        self.sequence
            .store(begun.wrapping_add(WRITING_BIT), Ordering::Release);
    }

    /// The two words, always written together. A few atomic loads, read again only while the
    /// writer is between its stores; never a lock.
    pub(crate) fn read(&self) -> (u64, u64) {
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before & WRITING_BIT == 0 {
                let first = self.first.load(Ordering::Relaxed);
                let second = self.second.load(Ordering::Relaxed);
                fence(Ordering::Acquire);
                if self.sequence.load(Ordering::Relaxed) == before {
                    return (first, second);
                }
            }
            core::hint::spin_loop();
        }
    }
}

impl HostCounts {
    /// Writes the last refusal: the graphs of `generation`, refused with the code the head of
    /// whose hash is `head`. At a refusal only; the host is the one writer
    /// (`ModuleHost::graphs_refused`, which takes it mutably).
    pub(crate) fn write_refusal(&self, generation: u64, head: u64) {
        self.refused.write(generation, head);
    }

    /// The last refusal: its generation, 0 for none, and the head of the hash of its code,
    /// always a pair written together.
    pub(crate) fn refusal(&self) -> (u64, u64) {
        self.refused.read()
    }

    /// The track the graphs of the mode of authority waited are carried on, and the lots they
    /// were carried over: 0 and 0 for none. One atomic load.
    pub(crate) fn authority_carried(&self) -> (u32, u32) {
        let word = self.authority_carried.load(Ordering::Acquire);
        // The track carried in the high half, the lots in the low.
        let [track, lots] = t3dd_base::pair_of_word(word);
        (track, lots)
    }
}

/// Fixed (structure): the recipes of graphs a host makes, the one of the launch and the spare
/// (`ModuleHost::launch_recipe`): as many as the facade may give back at once.
const RECIPES_MADE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(1);

/// Fixed (format): no recipe in its place.
const READY_NONE: u64 = 0;
/// Fixed (format): a recipe of the main world in its place.
const READY_MAIN: u64 = 1;
/// Fixed (format): a recipe of the world of a track in its place, the track added.
const READY_TRACK: u64 = 2;
/// Fixed (format): the bits of the world in the word of the recipe in its place, below the fill
/// of the recipe: the world of a track takes at most `READY_TRACK` plus the largest track, a
/// track being a `u16`; two bits more than a track holds.
const READY_WORLD_BITS: u32 = u16::BITS + 2;
const _: () = assert!(
    READY_TRACK + (1 << u16::BITS) <= 1 << READY_WORLD_BITS,
    "the word of the world of every track fits below the fill of the recipe"
);
/// Fixed (format): the mask of the world in that word.
const READY_WORLD_MASK: u64 = (1 << READY_WORLD_BITS) - 1;

/// The word of the world of a recipe.
fn world_word(track: Option<TrackId>) -> u64 {
    track.map_or(READY_MAIN, |track| {
        READY_TRACK.saturating_add(u64::from(track.to_raw()))
    })
}

/// The word of `recipe` in its place: its fill and its world, so that the facade that takes a
/// recipe empties the place only while it names that very recipe.
fn ready_word(recipe: &GraphRecipe) -> u64 {
    (recipe.id.0 << READY_WORLD_BITS) | world_word(recipe.track)
}

/// Fixed (format): the byte of the mode of authority `off`; 0 is no mode.
const AUTHORITY_OFF_BYTE: u8 = 1;
/// Fixed (format): the byte of the mode of authority `remote`.
const AUTHORITY_REMOTE_BYTE: u8 = 2;

/// The name of the mode of authority `mode`, as `module.status` writes it.
pub(crate) const fn authority_name(mode: AuthorityCheck) -> &'static str {
    match mode {
        AuthorityCheck::Off => "off",
        AuthorityCheck::Remote => "remote",
    }
}

/// The byte of a mode of authority, never 0.
const fn authority_byte(mode: AuthorityCheck) -> u8 {
    match mode {
        AuthorityCheck::Off => AUTHORITY_OFF_BYTE,
        AuthorityCheck::Remote => AUTHORITY_REMOTE_BYTE,
    }
}

/// The mode of authority of `byte`; `None` for 0, no mode.
const fn authority_of_byte(byte: u8) -> Option<AuthorityCheck> {
    match byte {
        AUTHORITY_OFF_BYTE => Some(AuthorityCheck::Off),
        AUTHORITY_REMOTE_BYTE => Some(AuthorityCheck::Remote),
        _ => None,
    }
}

/// The board of the modules of a host.
#[derive(Debug)]
pub struct ModuleBoard {
    directory: &'static [KnownModule],
    pub(crate) entries: Vec<BoardEntry>,
    demand: AtomicU8,
    /// Whether the facade lent the host of the modules to a lot (`ModuleBoard::lend`): a lot
    /// out always wakes the conductor as it comes back, which then reads the word.
    lent: AtomicBool,
    history: RingReader<ModuleChange>,
    /// The wake of the conductor.
    pub(crate) facts: FactBoard,
    /// The generation of the set of modules wanted, and that of the graphs in force.
    wanted: AtomicU64,
    in_force: AtomicU64,
    /// The recipe node S3 built for the facade, and those the facade gives back: one place for
    /// the first, one per recipe the host makes for the others, reserved with the board. A
    /// recipe holds the board for the node of the modules it compiles: once the host is
    /// dropped (`recipes_closed`), the board keeps none, so that nothing holds itself alive.
    recipe_ready: BoundedQueue<GraphRecipe>,
    recipe_back: BoundedQueue<GraphRecipe>,
    recipes_closed: AtomicBool,
    /// Whether node S3 waits for a recipe given back, both being out: only then does a recipe
    /// given back wake it.
    recipe_awaited: AtomicBool,
    /// The word of the recipe in its place (`ready_word`: its fill and its world; `READY_NONE`
    /// for none), and whether node S3 waits for that place, holding a recipe of another world
    /// due: the facade that takes it wakes node S3 (`001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md`).
    ready_world: AtomicU64,
    place_awaited: AtomicBool,
    pub(crate) counts: HostCounts,
    /// The distinct targets the settings of the modules take effect at the reload of, which
    /// node S3 reads the waits of, and whether a module said one reloaded since node S3 last
    /// pushed them (`001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md`).
    pub(crate) reload_targets: Box<[ReloadTarget]>,
    reloads_said: AtomicBool,
    /// The queue of the switches asked, which the host alone takes: none without a module
    /// present.
    pub(crate) switches: Option<SwitchQueue<Hardware>>,
    /// The reader of the ring of the outcomes, which the host alone writes at each answer.
    outcomes: RingReader<OutcomeRecord>,
    /// The reasons of the blocks, each kept once, read by their rank.
    pub(crate) reasons: ReasonTable,
    /// The removals of tracks asked (`world.track.close`) and not ended, one bit per number of
    /// a track, made once with the board: a bit stays up until the removal ends, removed or
    /// refused (`track_close_ended`), so that a track asked twice is removed, and answered, once.
    track_closes: AtomicBitSet,
    /// The removals asked that the facade has not taken yet, one bit per number of a track.
    closes_new: AtomicBitSet,
    /// How many numbers of tracks the next take walks: up to the farthest removal handed since the
    /// facade last took them, whatever `frame.tracks.limit`; zero when none was, nothing walked.
    closes_reach: AtomicUsize,
    /// What the shelves of the works of the background are made with.
    pub(crate) background: BackgroundValues,
    /// The opener of the scheduler of the host, given with it: what `module.background.list`
    /// reads the state of a job by, and `module.background.cancel` cancels it.
    pub(crate) tasks: OnceLock<TaskOpener>,
    /// Raised once the host is gone: an end pushed from then on is dropped by its pusher, or by
    /// the close, whichever sees the other (`ModuleBoard::close_background`).
    background_closed: AtomicBool,
    /// The window of loading (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`).
    pub(crate) loading: LoadingWindow,
    /// The depots of loading the modules declared, by name, made once with the board.
    pub(crate) depots: Box<[Depot]>,
}

/// What the shelves of the works of the background of the modules are made with: the cases of a
/// shelf (`module.background_per_module`) and the clock of the engine, which dates each post.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BackgroundValues {
    pub(crate) per_module: NonZeroUsize,
    pub(crate) clock: MonotonicClock,
}

/// What a board is made with besides its modules: the queue of the switches, the reader of the
/// ring of the outcomes, and the table of the reasons of the blocks.
pub(crate) struct SwitchBoard {
    pub(crate) switches: Option<SwitchQueue<Hardware>>,
    pub(crate) outcomes: RingReader<OutcomeRecord>,
    pub(crate) reasons: ReasonTable,
}

impl ModuleBoard {
    /// The board of `entries`, in the order of the start, with the directory of every module of
    /// the engine, the reader of the history and what the switches take.
    pub(crate) fn new(
        directory: &'static [KnownModule],
        entries: Vec<BoardEntry>,
        history: RingReader<ModuleChange>,
        (switch, background): (SwitchBoard, BackgroundValues),
    ) -> Self {
        let reload_targets = every_target(entries.iter().map(|entry| &entry.reloads));
        let depots = depots_of(&entries);
        Self {
            switches: switch.switches,
            outcomes: switch.outcomes,
            reasons: switch.reasons,
            directory,
            reload_targets,
            reloads_said: AtomicBool::new(false),
            entries,
            demand: AtomicU8::new(0),
            lent: AtomicBool::new(false),
            history,
            facts: FactBoard::default(),
            wanted: AtomicU64::new(0),
            in_force: AtomicU64::new(0),
            recipe_ready: BoundedQueue::new(NonZeroUsize::MIN),
            recipe_back: BoundedQueue::new(RECIPES_MADE),
            recipes_closed: AtomicBool::new(false),
            recipe_awaited: AtomicBool::new(false),
            ready_world: AtomicU64::new(READY_NONE),
            place_awaited: AtomicBool::new(false),
            counts: HostCounts::default(),
            track_closes: AtomicBitSet::with_capacity(TrackId::NUMBERS),
            closes_new: AtomicBitSet::with_capacity(TrackId::NUMBERS),
            closes_reach: AtomicUsize::new(0),
            background,
            tasks: OnceLock::new(),
            background_closed: AtomicBool::new(false),
            loading: LoadingWindow::new(),
            depots,
        }
    }

    /// The shelf of the works of the background of the module at `place`, made at its first
    /// post — out of an image: a post allocates its box already.
    pub(crate) fn shelf_made(&self, place: usize) -> Option<&BackgroundShelf> {
        let entry = self.entries.get(place)?;
        Some(
            entry
                .background
                .get_or_init(|| BackgroundShelf::new(self.background.per_module)),
        )
    }

    /// The name of the module at `place`; empty for a place no module holds.
    pub(crate) fn name_at(&self, place: usize) -> ModuleName {
        self.entries
            .get(place)
            .map_or(ModuleName(""), |entry| entry.name)
    }

    /// The entry of the module at `place` and its shelf, once it posted: two loads.
    pub(crate) fn shelf(&self, place: usize) -> Option<(&BoardEntry, &BackgroundShelf)> {
        let entry = self.entries.get(place)?;
        Some((entry, entry.background.get()?))
    }

    /// Cancels the work of the background of `ticket`, posted by the life `instance` of the
    /// module at `place`: its flag raised under the lock of its case, then its job cancelled in
    /// the scheduler by `opener`. Whether the ticket was still held — false once its end was
    /// handed, or for a ticket of another life.
    pub(crate) fn cancel_background(
        &self,
        place: usize,
        ticket: BackgroundTicket,
        instance: u32,
        opener: Option<&TaskOpener>,
    ) -> bool {
        let job = self
            .shelf(place)
            .and_then(|(_, shelf)| shelf.cancel(ticket, instance));
        Self::cancel_found(job, opener)
    }

    /// Cancels the work of the background of `ticket` as `cancel_background` does, only while
    /// it is at rest — no step of it ran nor runs (`001-socle-du-moteur-et-reglages/amendements/098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire.md` point 1):
    /// false once a step passed its gate.
    pub(crate) fn cancel_background_idle(
        &self,
        place: usize,
        ticket: BackgroundTicket,
        instance: u32,
        opener: Option<&TaskOpener>,
    ) -> bool {
        let job = self
            .shelf(place)
            .and_then(|(_, shelf)| shelf.cancel_idle(ticket, instance));
        Self::cancel_found(job, opener)
    }

    /// The job a cancel found, cancelled in the scheduler by `opener`: whether there was one.
    fn cancel_found(job: Option<JobHandle>, opener: Option<&TaskOpener>) -> bool {
        let Some(job) = job else {
            return false;
        };
        if let Some(opener) = opener {
            opener.cancel_job(job);
        }
        true
    }

    /// Ends the works of the background of every life of the module at `place` but its living
    /// one, after the revocation of the life that ended and the emptying of the box of its facts
    /// (`001-socle-du-moteur-et-reglages/amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md` point 6 (c)): each work of such a life cancelled in the
    /// scheduler by `opener`, then their ends waiting dropped caught, their cases given back.
    /// Never a wait: a case a list or a cancel holds is left — whether one was: the host tries
    /// again at its next pass, which covers every life left at once.
    pub(crate) fn end_life_works(&self, place: usize, opener: Option<&TaskOpener>) -> bool {
        let Some((entry, shelf)) = self.shelf(place) else {
            return false;
        };
        shelf.end_lives(
            entry.living(),
            |job| {
                if let Some(opener) = opener {
                    opener.cancel_job(job);
                }
            },
            |ended| self.drop_end(entry.name, ended),
        )
    }

    /// Drops an end of the module `name` without handing it, caught, and counts it.
    pub(crate) fn drop_end(&self, name: ModuleName, ended: Ended) {
        self.counts
            .background_dropped
            .fetch_add(1, Ordering::Relaxed);
        drop_caught(&self.counts, name, ended);
    }

    /// Whether the host is gone, after the push of an end: read after the barrier of that push.
    pub(crate) fn background_closed(&self) -> bool {
        self.background_closed.load(Ordering::SeqCst)
    }

    /// The host is gone: no end is handed any more. The flag raised, then each work still held
    /// cancelled — its flag raised, its job cancelled in the scheduler —, so that a work running
    /// ends soon after rather than run on; then, after a barrier, every end waiting on every
    /// shelf dropped caught; an end pushed after, its pusher reads the flag after its own barrier
    /// and drops it (`BackgroundShelf::push_end_unless_closed`): what a work holds never stays on
    /// the board, even a handle that holds the board itself. The module is handed none of these
    /// ends: no `background_done` after its host is gone (`001-socle-du-moteur-et-reglages/amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md` point 5).
    pub(crate) fn close_background(&self) {
        self.background_closed.store(true, Ordering::SeqCst);
        let tasks = self.tasks.get();
        for place in 0..self.entries.len() {
            if let Some((entry, shelf)) = self.shelf(place) {
                shelf.cancel_all(|job| {
                    if let Some(tasks) = tasks {
                        tasks.cancel_job(job);
                    }
                });
                shelf.drop_ends_after_close(|ended| self.drop_end(entry.name, ended));
            }
        }
    }

    /// Asks the track `track` to be removed (`world.track.close`): whether it was not asked
    /// already, its removal not ended; the conductor woken for a new one. A few atomic writes,
    /// nothing allocated.
    pub fn ask_track_close(&self, track: TrackId) -> bool {
        let number = usize::from(track.to_raw());
        if self.track_closes.raise(number, Ordering::SeqCst) {
            return false;
        }
        self.hand_track_close(number);
        true
    }

    /// The removal of `track`, taken by the facade, came back neither accepted nor refused (a lot
    /// that never reached the conductor's look at it): handed again to the next take, never left
    /// asked for ever. It stays asked meanwhile.
    pub fn track_close_again(&self, track: TrackId) {
        self.hand_track_close(usize::from(track.to_raw()));
    }

    /// Hands the removal of the track `number` to the next take, the conductor woken.
    fn hand_track_close(&self, number: usize) {
        let _ = self.closes_new.raise(number, Ordering::SeqCst);
        // After its bit: a take that reads this reach finds the bit up.
        self.closes_reach.fetch_max(number + 1, Ordering::SeqCst);
        self.raise(ModuleDemand::TRACKS);
    }

    /// Takes each removal of a track asked since the last take, `each` told the track, whatever
    /// its number. Nothing walked when none was asked; otherwise the words up to the farthest
    /// asked only.
    pub fn take_track_closes(&self, each: &mut dyn FnMut(TrackId)) {
        let reach = self.closes_reach.swap(0, Ordering::SeqCst);
        let words = self.closes_new.words();
        let walked = &words[..reach.div_ceil(WORD_BITS).min(words.len())];
        for (at, word) in walked.iter().enumerate() {
            if word.load(Ordering::Relaxed) == 0 {
                continue;
            }
            for number in WordOnes::new(word.take(Ordering::SeqCst), at * WORD_BITS) {
                if let Ok(raw) = u16::try_from(number) {
                    each(TrackId::from_raw(raw));
                }
            }
        }
    }

    /// The removal of `track` ended, the track removed or the removal refused: it may be asked
    /// again.
    pub fn track_close_ended(&self, track: TrackId) {
        let _ = self
            .track_closes
            .lower(usize::from(track.to_raw()), Ordering::SeqCst);
    }

    /// What waits on the board: one atomic load, what the facade reads at each cycle of the
    /// conductor.
    #[inline]
    pub fn demand(&self) -> ModuleDemand {
        ModuleDemand(self.demand.load(Ordering::SeqCst))
    }

    /// Whether node S3 has work: one atomic load of the word of demand.
    #[inline]
    pub fn pending(&self) -> bool {
        self.demand().contains(ModuleDemand::WORK)
    }

    /// Raises the bits `bits` of the word of demand, and wakes the conductor when `bits` ask
    /// for a lot (`ModuleDemand::ASKS_A_LOT`), the word asked for none, and the host is not
    /// lent: a producer pays one atomic or and one load, no wake while the host is lent, at
    /// most one out of it, since the word stays up until the lot that clears it.
    ///
    /// Why no wake is lost: the or, the read of the loan, the write that ends the loan at the
    /// end of the return of the lot (`lend(false)`) and the read of the word that follows that
    /// return are sequentially consistent: either this sees the host given back and wakes, or
    /// that read sees the bit and launches the lot.
    pub fn raise(&self, bits: ModuleDemand) {
        let before = self.demand.fetch_or(bits.0, Ordering::SeqCst);
        let asks = ModuleDemand::ASKS_A_LOT;
        if bits.intersects(asks)
            && !ModuleDemand(before).intersects(asks)
            && !self.lent.load(Ordering::SeqCst)
        {
            self.wake_conductor();
        }
    }

    /// Says whether the facade lent the host of the modules to a lot: raised as the host
    /// leaves, lowered at the very end of the return that takes it back. A bit raised while it
    /// is lent wakes nobody: the lot out wakes the conductor as it comes back. One store.
    pub fn lend(&self, lent: bool) {
        self.lent.store(lent, Ordering::SeqCst);
    }

    /// Clears the bits `bits` of the word of demand: whether any was up. The facade clears a
    /// bit before it empties what the bit says is ready.
    pub fn take(&self, bits: ModuleDemand) -> bool {
        ModuleDemand(self.demand.fetch_and(!bits.0, Ordering::SeqCst)).intersects(bits)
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
    /// is cleared first, so that a newer recipe raises it again. The facade drops a recipe
    /// whose generation is not above `generation_in_force`, and a result of compilation older
    /// than the generation in force; it never has two sets of graphs in flight.
    pub fn take_recipe(&self) -> Option<GraphRecipe> {
        self.take(ModuleDemand::RECIPE_READY);
        let taken = self.recipe_ready.pop()?;
        // Emptied only while it names the recipe taken: a newer recipe node S3 posted meanwhile
        // keeps its place.
        self.place_emptied(ready_word(&taken));
        Some(taken)
    }

    /// The place, which named the recipe of the word `word`, is empty — unless a newer recipe
    /// took it meanwhile —; node S3, which kept a recipe of another world due for it, is woken.
    /// Paired with the fence of `place_takes`: either node S3 sees the place empty, or this sees
    /// it waiting.
    fn place_emptied(&self, word: u64) {
        let _newer = self.ready_world.compare_exchange(
            word,
            READY_NONE,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        fence(Ordering::SeqCst);
        // Read first: the swap only when node S3 waits.
        if self.place_awaited.load(Ordering::Relaxed)
            && self.place_awaited.swap(false, Ordering::AcqRel)
        {
            self.wake();
        }
    }

    /// Gives back a recipe once compiled, for node S3 to fill again; node S3 is woken when it
    /// waits for it (`await_recipe`), so that a recipe due while none was free is built at its
    /// next pass. Once the host is dropped, the recipe drops here. A push, a fence and two
    /// atomic operations, at each compilation, off the frame.
    pub fn give_recipe_back(&self, recipe: GraphRecipe) {
        // One place per recipe the host makes: both may come back before node S3 takes one.
        if self.recipe_back.push(recipe).is_err() {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "a recipe of graphs given back found no place: the host made only {}",
                RECIPES_MADE.get()
            );
        }
        // Paired with the fences of `close_recipes` and `await_recipe`: either the drop of the
        // host, or node S3 waiting, sees this recipe in its place, or this sees the host
        // dropped, or node S3 waiting.
        fence(Ordering::SeqCst);
        if self.recipes_closed.load(Ordering::Relaxed) {
            self.drop_recipes();
            return;
        }
        if self.recipe_awaited.swap(false, Ordering::Relaxed) {
            self.wake();
        }
    }

    /// Node S3 found no recipe home: it waits for the next given back, which wakes it. A recipe
    /// given back meanwhile, seen here, is taken at once.
    pub(crate) fn await_recipe(&self) -> Option<GraphRecipe> {
        self.recipe_awaited.store(true, Ordering::Relaxed);
        fence(Ordering::SeqCst);
        let back = self.recipe_back.pop();
        if back.is_some() {
            self.recipe_awaited.store(false, Ordering::Relaxed);
        }
        back
    }

    /// The host is dropped: the recipes the board holds drop, and those given back from now
    /// on drop as they come.
    pub(crate) fn close_recipes(&self) {
        self.recipes_closed.store(true, Ordering::Relaxed);
        fence(Ordering::SeqCst);
        self.drop_recipes();
    }

    /// Drops every recipe the board holds.
    fn drop_recipes(&self) {
        while let Some(recipe) = self.recipe_ready.pop() {
            drop(recipe);
        }
        while let Some(recipe) = self.recipe_back.pop() {
            drop(recipe);
        }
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
        self.forget_carried();
        self.wake();
    }

    /// The graphs of the main world came back with the mode of authority waited, and the
    /// facade carries them again: on `track`, over `lots` lots so far. What `module.status`
    /// says of the mode waited. One atomic store of the word of both, at each carry.
    pub fn authority_carried(&self, track: TrackId, lots: u32) {
        let word = t3dd_base::word_of_pair([u32::from(track.to_raw()), lots]);
        self.counts.authority_carried.store(word, Ordering::Release);
    }

    /// Forgets the carry of the graphs of a mode of authority: a new mode waited, or the mode
    /// reached.
    fn forget_carried(&self) {
        self.counts.authority_carried.store(0, Ordering::Release);
    }

    /// The main world has the mode of authority it waited for: the graphs built for it are in
    /// force. Four atomic stores, at that change only.
    pub(crate) fn authority_reached(&self) {
        self.counts.authority_waited.store(0, Ordering::Release);
        self.counts
            .authority_refused
            .store(false, Ordering::Release);
        self.forget_carried();
    }

    /// The mode of authority the main world waits for.
    pub(crate) fn authority_waited(&self) -> Option<AuthorityCheck> {
        authority_of_byte(self.counts.authority_waited.load(Ordering::Acquire))
    }

    /// Whether the place of the recipe takes a recipe of the world of `track` (`None`: the main
    /// world): empty, or holding an older recipe of that world, which the newer replaces. When
    /// it holds a recipe of another world, node S3 is woken once the facade takes it.
    pub(crate) fn place_takes(&self, track: Option<TrackId>) -> bool {
        let takes =
            |ready: u64| ready == READY_NONE || ready & READY_WORLD_MASK == world_word(track);
        if takes(self.ready_world.load(Ordering::Acquire)) {
            return true;
        }
        self.place_awaited.store(true, Ordering::Relaxed);
        // Paired with the fence of `place_emptied`: the facade may have taken it meanwhile;
        // looked at again, so that no wake is lost.
        fence(Ordering::SeqCst);
        if takes(self.ready_world.load(Ordering::Relaxed)) {
            self.place_awaited.store(false, Ordering::Relaxed);
            return true;
        }
        false
    }

    /// Puts `recipe` in its place for the facade, and gives back the one of its world the
    /// facade had not taken yet, if any: the newer wins. Node S3 asks `place_takes` first.
    pub(crate) fn post_recipe(&self, recipe: GraphRecipe) -> Option<GraphRecipe> {
        let older = self.recipe_ready.pop();
        self.ready_world
            .store(ready_word(&recipe), Ordering::Release);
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
        self.request_flags(place, instance, (true, false));
    }

    /// Asks the service of whatever life lives at `place`: nothing when none does.
    pub(crate) fn request_living_service(&self, place: usize) {
        if let Some(entry) = self.entries.get(place) {
            self.request_service(place, entry.living());
        }
    }

    /// Says that ends of the works of the background of the life `instance` of the module at
    /// `place` wait: its flag of ends raised and the conductor woken, as a request of service does
    /// (`request_service`); nothing for a life that ended.
    pub(crate) fn request_ends(&self, place: usize, instance: u32) {
        self.request_flags(place, instance, (false, true));
    }

    /// Raises, for the life `instance` of the module at `place`, its flag of service
    /// (`service`) and its flag of ends (`ends`), then wakes the conductor once; nothing for a
    /// life that ended.
    pub(crate) fn request_flags(&self, place: usize, instance: u32, (service, ends): (bool, bool)) {
        let Some(entry) = self.entries.get(place) else {
            return;
        };
        if !entry.lives(instance) {
            return;
        }
        // Released by the or of the word of demand that follows, which node S3 acquires
        // before it takes the flags.
        if service {
            entry.service.store(true, Ordering::Release);
        }
        if ends {
            entry.ends.store(true, Ordering::Release);
        }
        self.wake();
    }

    /// Notes that the life `instance` of the module at `place` made `target` again with the
    /// values that waited for it (`ModuleOpener::say_reloaded`): whether it is noted — the life
    /// living, the target one of the module's. The life is read again once noted: a life that
    /// ended meanwhile takes its word back. Two atomic loads, a walk of the targets of the
    /// module, two atomic stores and a wake only when the word of demand was empty.
    pub(crate) fn say_reloaded(&self, place: usize, instance: u32, target: ReloadTarget) -> bool {
        let Some(entry) = self.entries.get(place) else {
            return false;
        };
        if !entry.lives(instance) || !entry.reloads.say(target, instance) {
            return false;
        }
        if !entry.lives(instance) {
            entry.reloads.unsay(target, instance);
            return false;
        }
        // Released by the or of the word of demand that follows, which node S3 acquires before
        // it takes the flag.
        self.reloads_said.store(true, Ordering::Release);
        self.wake();
        true
    }

    /// Takes the flag of the targets said reloaded: whether one was. At rest, one load.
    pub(crate) fn take_reloads_said(&self) -> bool {
        self.reloads_said.load(Ordering::Relaxed) && self.reloads_said.swap(false, Ordering::AcqRel)
    }

    /// Raises the flag of the targets said again, and wakes the host: a target the queue of the
    /// settings refused waits for the next lot.
    pub(crate) fn reloads_said_again(&self) {
        self.reloads_said.store(true, Ordering::Release);
        self.wake();
    }

    /// Whether a value of a setting of a module began, changed or ended to wait in the lot of
    /// `settings`, for one of the targets of the modules; at rest, the reads of as many empty
    /// lists.
    pub(crate) fn module_waits_moved(&self, settings: &SettingsService) -> bool {
        self.reload_targets
            .iter()
            .any(|&target| !settings.pending_common_reloads(target).is_empty())
    }

    /// What node S3 does in a lot of the main track that came without the host: counted, and
    /// the sets `settings` changed taken, so that no pass piles up, and noted to be told — every
    /// set, every field marked — at the first lot that lends the host; the waits for a new graph
    /// of steps the lot said, of any world or common, are noted apart: that lot compares each
    /// world the host holds to its last graph built (`001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md` point
    /// 4), so that a set changed alone compiles no graph, and a wait of one world no graph of
    /// another. A few atomic writes, off the steady state: a fault of the facade.
    pub(crate) fn take_missed(&self, settings: Option<&mut SettingsService>) {
        let counts = &self.counts;
        // Counts that `module.status` reads alone: nothing is ordered by them.
        counts.not_lent.fetch_add(1, Ordering::Relaxed);
        let Some(settings) = settings else {
            return;
        };
        let changed = !settings.take_changed_sets().is_empty();
        if changed {
            counts.settings_missed.store(true, Ordering::Release);
        }
        let graph_waits = !settings.pending_reloads(STEP_GRAPH_RELOAD).is_empty()
            || !settings
                .pending_common_reloads(STEP_GRAPH_RELOAD)
                .is_empty();
        if graph_waits {
            counts.graph_waits_missed.store(true, Ordering::Release);
        }
        let module_waits = self.module_waits_moved(settings);
        if module_waits {
            counts.module_waits_missed.store(true, Ordering::Release);
        }
        if changed || graph_waits || module_waits {
            counts.missed_lots.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Takes the flag of work: whether node S3 had some.
    pub(crate) fn take_waiting(&self) -> bool {
        self.take(ModuleDemand::WORK)
    }

    /// The directory of every module of the engine.
    pub(crate) fn directory(&self) -> &'static [KnownModule] {
        self.directory
    }

    /// The place of the module present `name` in the order of the start.
    pub fn place_of(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name.0 == name)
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

    /// Deposits the switch `switch` of the module `name` in the queue of the switches, and wakes
    /// node S3: the host takes it at its next pass and decides it there, with the view of every
    /// module. Decides nothing: only what does not depend on the state is refused here. Gives
    /// back the receipt of the request, whose drop says nobody waits for its answer any more;
    /// `module.get_switch_outcome` reads that answer by the invocation. A few atomic operations,
    /// nothing allocated.
    ///
    /// # Errors
    ///
    /// `module.unknown` (no module of the engine has this name), `module.absent` (the program
    /// does not hold it), `command.permission_denied` (the module needs the scope `admin` to be
    /// switched, and the switch does not hold it), `command.unavailable` (a reopening, not
    /// there yet), `module.host_stopped` (the host stopped, or was dropped),
    /// `module.switches_busy` (every place of the reserve is held).
    pub fn request(&self, name: &str, switch: Switch) -> Result<SwitchDeposit<'_>, EngineError> {
        // A direct caller names its invocation by its number alone: a live source.
        let source = SourceId::live(t3dd_base::high_half(switch.invocation));
        self.request_from(name, switch, source)
    }

    /// `request`, for an invocation of the source `source`, whose turn of replay the number of
    /// the invocation does not carry: the event that answers it carries the whole invocation,
    /// so that the wait of a call replayed ends on it, as a live one. What a command deposits.
    ///
    /// # Errors
    ///
    /// Those of `request`.
    pub fn request_from(
        &self,
        name: &str,
        switch: Switch,
        source: SourceId,
    ) -> Result<SwitchDeposit<'_>, EngineError> {
        let place = self.checked_place(name, switch)?;
        let kind = switch.sense.kind();
        let (Some(switches), Ok(module)) = (&self.switches, u32::try_from(place)) else {
            return Err(self.not_present(name));
        };
        if switches.is_closed() {
            return Err(host_stopped(name));
        }
        let Some(taken) = switches.take_place() else {
            return Err(reserve_busy(name, switches.for_commands()));
        };
        let word = SwitchRequest {
            module,
            kind,
            admin: switch.admin,
        }
        .word();
        match switches.deposit(taken, (switch.invocation, source.to_word()), word) {
            Deposit::RefusedClosed => Err(host_stopped(name)),
            Deposit::Queued => {
                self.wake();
                Ok(SwitchDeposit {
                    board: self,
                    used: taken,
                    subject: module,
                    armed: true,
                })
            }
        }
    }

    /// The place of the module `name`, once what does not depend on the state is checked for
    /// `switch`: the module present, a reopening refused until it is there, the module refused
    /// when it needs the scope `admin` and the switch does not hold it.
    fn checked_place(&self, name: &str, switch: Switch) -> Result<usize, EngineError> {
        let place = self.present_place(name)?;
        if switch.sense.kind() == SwitchKind::Reopen {
            return Err(reopen_unavailable(name));
        }
        if !switch.admin
            && self
                .entries
                .get(place)
                .is_some_and(|entry| entry.present.switch_needs_admin)
        {
            return Err(admin_refused(name));
        }
        Ok(place)
    }

    /// The wait of the request whose receipt was handed as `noted` ended: the place is given
    /// back when the host answered it, or by the host when it answers. Once per request; a
    /// word no request holds changes nothing.
    pub fn reader_gone(&self, noted: u64) {
        if let Some(switches) = &self.switches {
            switches.reader_gone(PlaceUse::of_word(noted));
        }
    }

    /// Whether the host answered the request whose receipt was handed as `noted`: its place,
    /// held until its wait ends, says answered at the use of the receipt. One load,
    /// sequentially consistent: the wait reads it after its own fence.
    pub(crate) fn switch_answered(&self, noted: u64) -> bool {
        let used = PlaceUse::of_word(noted);
        self.switches.as_ref().is_some_and(|switches| {
            switches
                .word_of(used)
                .is_some_and(|word| word.is(used.count, PlaceState::Answered))
        })
    }

    /// The outcome of the request whose receipt was handed as `noted`, its bits written into
    /// `named` (⌈N/64⌉ words), once the host answered it; `None` before. Read in its place,
    /// which the wait holds until it ends: never in the ring.
    pub(crate) fn switch_outcome(
        &self,
        noted: u64,
        named: &mut [u64],
    ) -> Option<[u64; HELD_OUTCOME_WORDS]> {
        let switches = self.switches.as_ref()?;
        self.switch_answered(noted)
            .then(|| switches.outcome_of(PlaceUse::of_word(noted), named))
    }

    /// The reader of the ring of the outcomes, which the host alone writes at each answer.
    pub fn outcomes(&self) -> &RingReader<OutcomeRecord> {
        &self.outcomes
    }

    /// What the switch `switch` of the module `name` would do, on the state the host published
    /// last: the modules it would switch, in the order they would be — the order of the start
    /// to switch on, its reverse to switch off —, or the refusal the rules would give. Asks
    /// nothing. A walk of the links, at a command only.
    ///
    /// # Errors
    ///
    /// Those of `request` that do not depend on the state, and `module.blocked` (the module is
    /// asked on and blocked), `module.required` (modules asked on require it, and `cascade`
    /// is not asked: the error names them), `command.permission_denied` (a module whose demand
    /// would change needs the scope `admin`, and the switch does not hold it).
    pub fn plan(&self, name: &str, switch: Switch) -> Result<Vec<ModuleName>, EngineError> {
        let place = self.checked_place(name, switch)?;
        let places = match switch.sense {
            SwitchSense::On | SwitchSense::Reopen => self.plan_on(place, switch.admin)?,
            SwitchSense::Off { cascade } => self.plan_off(place, cascade, switch.admin)?,
        };
        Ok(places
            .iter()
            .filter_map(|&at| self.entries.get(at).map(|entry| entry.name))
            .collect())
    }

    /// The plan of a switch-on of the module at `place`: nothing when it is asked on and runs;
    /// refused when it is asked on and blocked; else the module and its requirements at any
    /// depth whose demand is withdrawn — refused when one needs `admin` without it —, those
    /// not running, in the order of the start.
    fn plan_on(&self, place: usize, admin: bool) -> Result<Vec<usize>, EngineError> {
        let entry = self
            .entries
            .get(place)
            .ok_or_else(|| self.not_present(""))?;
        let (byte, blocked) = entry.snapshot();
        if entry.asked_on() {
            match byte {
                StateByte::On => return Ok(Vec::new()),
                StateByte::Blocked => {
                    let (capability, head) =
                        blocked.map_or((None, 0), |by| (by.capability, by.head));
                    return Err(blocked_refused(entry.name.0, capability, head));
                }
                StateByte::Off | StateByte::Starting | StateByte::Stopping => {}
            }
        }
        let reached = self.reach(
            place,
            |entry| entry.requires.as_slice(),
            |entry| !entry.asked_on(),
        );
        if !admin
            && let Some(needs) = (0..self.entries.len()).find(|&at| {
                reached[at]
                    && self
                        .entries
                        .get(at)
                        .is_some_and(|entry| entry.present.switch_needs_admin)
            })
        {
            let name = self.entries.get(needs).map_or("", |entry| entry.name.0);
            return Err(admin_refused(name));
        }
        Ok((0..self.entries.len())
            .filter(|&at| {
                reached[at]
                    && self
                        .entries
                        .get(at)
                        .is_some_and(|entry| entry.byte() != StateByte::On)
            })
            .collect())
    }

    /// The plan of a switch-off of the module at `place`: nothing when it is not asked on and
    /// off; refused while modules asked on require it, without `cascade` (the error names
    /// them); else the module and, under `cascade`, those dependents — refused when one whose
    /// demand would change needs `admin` without it —, those not off, in the reverse order of
    /// the start.
    fn plan_off(
        &self,
        place: usize,
        cascade: bool,
        admin: bool,
    ) -> Result<Vec<usize>, EngineError> {
        let entry = self
            .entries
            .get(place)
            .ok_or_else(|| self.not_present(""))?;
        if !entry.asked_on() && entry.byte() == StateByte::Off {
            return Ok(Vec::new());
        }
        let mut reached = self.reach(
            place,
            |entry| entry.required_by.as_slice(),
            |entry| entry.asked_on(),
        );
        // The module itself is switched off whatever its demand.
        if let Some(flag) = reached.get_mut(place) {
            *flag = true;
        }
        // In the reverse order of the sort, as the answer names them: the order of a switch-off.
        let dependents: Vec<usize> = (0..self.entries.len())
            .rev()
            .filter(|&at| at != place && reached[at])
            .collect();
        if !cascade && !dependents.is_empty() {
            let names: Vec<&str> = dependents
                .iter()
                .filter_map(|&at| self.entries.get(at).map(|entry| entry.name.0))
                .collect();
            return Err(required_refused(entry.name.0, &names));
        }
        // Past the refusal, a switch-off without `cascade` reached its module alone.
        if !admin
            && let Some(needs) = (0..self.entries.len()).find(|&at| {
                reached[at]
                    && self.entries.get(at).is_some_and(|other| {
                        other.present.switch_needs_admin && (at != place || other.asked_on())
                    })
            })
        {
            let name = self.entries.get(needs).map_or("", |entry| entry.name.0);
            return Err(admin_refused(name));
        }
        Ok((0..self.entries.len())
            .rev()
            .filter(|&at| {
                reached[at]
                    && self
                        .entries
                        .get(at)
                        .is_some_and(|entry| entry.byte() != StateByte::Off)
            })
            .collect())
    }

    /// The places reached from `place` by the links `next` gives, the walk starting from
    /// `place` whatever it is and going on only through the places where `kept` holds, each
    /// marked where `kept` holds — `place` too: one flag per place.
    fn reach(
        &self,
        place: usize,
        next: fn(&BoardEntry) -> &[usize],
        kept: fn(&BoardEntry) -> bool,
    ) -> Vec<bool> {
        let mut seen = vec![false; self.entries.len()];
        let mut reached = vec![false; self.entries.len()];
        let mut stack = vec![place];
        while let Some(at) = stack.pop() {
            if seen.get(at).copied().unwrap_or(true) {
                continue;
            }
            seen[at] = true;
            let Some(entry) = self.entries.get(at) else {
                continue;
            };
            let marked = kept(entry);
            reached[at] = marked;
            if marked || at == place {
                stack.extend(next(entry).iter().copied());
            }
        }
        reached
    }

    /// What `module.get_switch_outcome` finds for the request of `invocation`: in the places
    /// first — each read whole between two reads of its word —, then in the ring of the
    /// outcomes, its bits written into `named` (⌈N/64⌉ words). A walk of the places and of the
    /// ring, at a command only; nothing allocated.
    pub(crate) fn find_switch(&self, invocation: u64, named: &mut [u64]) -> SwitchFound {
        if let Some(switches) = &self.switches {
            let places = t3dd_base::saturated_u32(switches.len());
            for rank in 0..places {
                match switches.read_by_invocation(rank, invocation, named) {
                    PlaceRead::Elsewhere => {}
                    PlaceRead::Moved => break,
                    PlaceRead::Deposited { request } => {
                        return SwitchFound::NotApplied {
                            module: SwitchRequest::of_word(request).module,
                        };
                    }
                    PlaceRead::Taken { request } => {
                        return SwitchFound::Waiting {
                            module: SwitchRequest::of_word(request).module,
                        };
                    }
                    PlaceRead::Answered { request, outcome } => {
                        return SwitchFound::Answered {
                            module: SwitchRequest::of_word(request).module,
                            held: outcome,
                        };
                    }
                }
            }
        }
        match find_outcome(&self.outcomes, invocation, self.entries.len(), named) {
            RingFound::Whole(held) => SwitchFound::Answered {
                module: OutcomeHead::of_held(held).map_or(u32::MAX, |head| head.module),
                held,
            },
            RingFound::NotFound { lost } => SwitchFound::NotFound { lost },
        }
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
    pub(crate) fn present_place(&self, name: &str) -> Result<usize, EngineError> {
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

/// The name a word of what a module blocked misses holds: its raw number plus one, 0 for none.
fn missing_name(word: u64) -> Option<NameId> {
    word.checked_sub(1)
        .and_then(|raw| u32::try_from(raw).ok())
        .and_then(NameId::from_raw)
}

/// What a switch of a module asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Switch {
    /// On, off, or open again.
    pub sense: SwitchSense,
    /// Whether the session that asks holds the scope `admin`.
    pub admin: bool,
    /// The invocation that asks, 0 for none.
    pub invocation: u64,
}

/// The sense of a switch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwitchSense {
    /// Switch the module on, with what it requires.
    On,
    /// Switch the module off; under `cascade`, with the modules asked on that require it.
    Off {
        /// Switch off as well the modules asked on that require it.
        cascade: bool,
    },
    /// Open the module again, with its dependents running: refused until the reopening is
    /// there (`command.unavailable`).
    Reopen,
}

impl SwitchSense {
    /// The kind a request carries.
    const fn kind(self) -> SwitchKind {
        match self {
            Self::On => SwitchKind::Enable,
            Self::Off { cascade: false } => SwitchKind::Disable,
            Self::Off { cascade: true } => SwitchKind::DisableCascade,
            Self::Reopen => SwitchKind::Reopen,
        }
    }
}

/// The receipt of a request deposited: its place, the use of that place, and the module it
/// names. Not to clone: dropped, it says nobody waits for the answer any more, and the place
/// comes back once the host answered; handed to a wait (`hand_to_wait`), the wait takes that
/// duty.
#[derive(Debug)]
pub struct SwitchDeposit<'a> {
    board: &'a ModuleBoard,
    used: PlaceUse,
    subject: u32,
    /// Whether its drop says the reader gone: not once handed to a wait.
    armed: bool,
}

impl SwitchDeposit<'_> {
    /// The module the request names, by its place in the order of the start: the subject of
    /// the events that answer it.
    pub fn subject(&self) -> u32 {
        self.subject
    }

    /// The receipt as one word — the rank of the place on 16 bits, its use count on 48 —,
    /// which the wait of the command keeps and gives back by `ModuleBoard::reader_gone` at its
    /// end, whatever the end.
    pub fn hand_to_wait(mut self) -> u64 {
        self.armed = false;
        self.used.word()
    }
}

impl Drop for SwitchDeposit<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.board.reader_gone(self.used.word());
        }
    }
}

/// What a search of a request by its invocation found (`module.get_switch_outcome`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SwitchFound {
    /// Deposited, not taken by the host yet, naming the module at that place.
    NotApplied { module: u32 },
    /// Applied, waiting on the module at that place.
    Waiting { module: u32 },
    /// Answered: the four words of its outcome, its bits written into the buffer given; the
    /// module it names, read from its place or from the head kept in the ring — `u32::MAX`
    /// when that head does not read back.
    Answered {
        module: u32,
        held: [u64; HELD_OUTCOME_WORDS],
    },
    /// Neither in the places nor in the ring, with the records the ring lost.
    NotFound { lost: u64 },
}

/// The refusal of a reopening, not there yet.
fn reopen_unavailable(name: &str) -> EngineError {
    EngineError::new(
        t3dd_command::codes::UNAVAILABLE,
        t3dd_base::message!(
            "the module {module} cannot be opened again yet: the reopening of a module is not in this engine",
            module = name;
            hint = "switch the module off, then on"
        ),
    )
}

/// The refusal of a switch of the module `name`, which needs the scope `admin`, without it.
pub(crate) fn admin_refused(name: &str) -> EngineError {
    EngineError::new(
        t3dd_command::codes::PERMISSION_DENIED,
        t3dd_base::message!(
            "switching the module {module} needs the scope admin, which this switch does not hold: the switch is refused",
            module = name;
            hint = "switch the module {module} at the launch, by its initial state, or from a session that holds the scope admin"
        ),
    )
}

/// The refusal of a switch of the module `name`, the host of the modules being stopped.
pub(crate) fn host_stopped(name: &str) -> EngineError {
    EngineError::new(
        codes::HOST_STOPPED,
        t3dd_base::message!(
            "the switch of the module {module} is refused: the host of the modules stopped",
            module = name
        ),
    )
}

/// The refusal of a switch of the module `name`, the `places` places of the reserve held.
fn reserve_busy(name: &str, places: usize) -> EngineError {
    EngineError::new(
        codes::SWITCHES_BUSY,
        t3dd_base::message!(
            "the switch of the module {module} is refused: the {places} places the commands take for the switches are all held, by switches not answered yet or whose answer is not read yet",
            module = name,
            places = places;
            hint = "try again once the modules switching have finished"
        ),
    )
}

/// The refusal of a switch of the module `name` — off under `off` —, its list holding already
/// `module.switch_requests_per_module` switches of that sense.
pub(crate) fn list_busy(name: &str, off: bool) -> EngineError {
    EngineError::new(
        codes::SWITCHES_BUSY,
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the switch of the module {module} is refused: as many switches {sense} as ",
                crate::settings::ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE_NAME,
                " allows wait on it already"
            ),
            module = name,
            sense = if off { "off" } else { "on" };
            hint = "try again once the module has finished switching"
        ),
    )
}

/// The refusal of a switch-on of the module `name`, asked on and blocked: it misses
/// `capability`; or, the name not kept, the capability the head of whose hash is `head`, which
/// the journal names.
pub(crate) fn blocked_refused(name: &str, capability: Option<&str>, head: u64) -> EngineError {
    let message = match capability {
        Some(capability) => t3dd_base::message!(
            "the module {module} is asked on already and waits, blocked: it misses {capability}",
            module = name,
            capability = capability;
            hint = "the journal says why; it starts once what it misses comes"
        ),
        None => t3dd_base::message!(
            "the module {module} is asked on already and waits, blocked: it misses a capability whose name was not kept, the head of its hash being {head}; the journal names it",
            module = name,
            head = head;
            hint = "the journal says why; it starts once what it misses comes"
        ),
    };
    EngineError::new(codes::BLOCKED, message)
}

/// The refusal of a switch-off of the module `name`, required by the modules asked on `by`.
pub(crate) fn required_refused(name: &str, by: &[&str]) -> EngineError {
    EngineError::new(
        codes::REQUIRED,
        t3dd_base::message!(
            "the module {module} is required by modules asked on: {modules}",
            module = name,
            modules = by.join(", ");
            hint = "switch them off first, or ask the cascade"
        ),
    )
}

/// The depots the modules of `entries` declared, each name once, in the order of the first
/// module that names it: its taker and its posters by their places. A taker declared twice is
/// refused before the board is made (`check_names`).
fn depots_of(entries: &[BoardEntry]) -> Box<[Depot]> {
    let mut names: Vec<&'static str> = Vec::new();
    for entry in entries {
        for &name in entry
            .declared
            .depots_posted
            .iter()
            .chain(&entry.declared.depots_taken)
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
        .into_iter()
        .map(|name| {
            let taker = entries
                .iter()
                .position(|entry| entry.declared.depots_taken.contains(&name));
            let posters = entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.declared.depots_posted.contains(&name))
                .map(|(place, _)| place)
                .collect();
            Depot::new(name, taker, posters)
        })
        .collect()
}

impl ModuleBoard {
    /// Opens a window of loading of `kind`, for `reason`, which the journal says (core decision
    /// 090, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/088-la-fenetre-de-chargement-de-la-facade-toolruns-et-programs.md`
    /// point 2 (a)): its number. Every module that watches or holds the window is woken, and so is
    /// the service point of the host, which says the window open. From any thread; a few atomic
    /// operations and a walk of the modules present.
    ///
    /// # Errors
    ///
    /// `engine.loading_already_open` while a window is open.
    pub fn open_loading(
        &self,
        reason: &str,
        kind: t3dd_tasks::WindowKind,
    ) -> Result<u64, EngineError> {
        let epoch = self.open_loading_without_service_wake(reason, kind)?;
        self.wake();
        Ok(epoch)
    }

    /// `open_loading` without waking the service point of the host, for the service point
    /// itself, which says the window open in the same pass (`ModuleHost::serve_loading`): every
    /// module that watches or holds the window is woken, never the service point, so that no lot
    /// of service follows for nothing.
    ///
    /// # Errors
    ///
    /// `engine.loading_already_open` while a window is open.
    pub(crate) fn open_loading_without_service_wake(
        &self,
        reason: &str,
        kind: t3dd_tasks::WindowKind,
    ) -> Result<u64, EngineError> {
        let now = self.background.clock.now();
        let epoch = self.loading.open_next(kind, now).map_err(already_open)?;
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "the window of loading {} opens: {}",
            epoch,
            reason
        );
        self.wake_loading_followers();
        Ok(epoch)
    }

    /// Where the window of loading is: one atomic load.
    pub fn loading_phase(&self) -> LoadingPhase {
        self.loading.phase()
    }

    /// The window of loading, each hold and each depot, as `engine.loading.status` says them. Off
    /// every image: it allocates its lists.
    pub fn loading_report(&self) -> LoadingReport {
        let phase = self.loading.phase();
        let since = if self.loading.never_opened() {
            t3dd_base::NanoDuration(0)
        } else {
            self.background
                .clock
                .now()
                .saturating_since(self.loading.changed_at())
        };
        let holds = self
            .entries
            .iter()
            .filter(|entry| entry.holds_loading())
            .map(|entry| LoadingHoldRow {
                module: entry.name,
                done: entry.loading.done_epoch(),
                pending: entry.loading.pending(),
            })
            .collect();
        let depots = self
            .depots
            .iter()
            .map(|depot| LoadingDepotRow {
                name: depot.name,
                posters: depot
                    .posters
                    .iter()
                    .map(|&place| self.name_at(place))
                    .collect(),
                taker: depot.taker.map(|place| self.name_at(place)),
                taken: depot.taker_life() != 0,
                waiting: u64::try_from(depot.waiting()).unwrap_or(u64::MAX),
                full: depot.full_count(),
                foreign: depot.foreign_count(),
            })
            .collect();
        LoadingReport {
            phase,
            kind: self.loading.kind(),
            since,
            holds,
            depots,
        }
    }

    /// Something of the window moved: its flag raised, then the service point of the host asked.
    pub(crate) fn loading_moved(&self) {
        self.loading.raise_moved();
        self.wake();
    }

    /// Asks the service of every module whose living life watches or holds the window: at its
    /// opening and its closing.
    pub(crate) fn wake_loading_followers(&self) {
        for (place, entry) in self.entries.iter().enumerate() {
            let living = entry.living();
            if entry.loading.follows(living) {
                self.request_service(place, living);
            }
        }
    }

    /// Asks the service of the taker of each depot the module at `place` posts in, when it runs:
    /// at each `done` of that module, the takers that waited for it are woken.
    pub(crate) fn wake_takers_of(&self, place: usize) {
        if self
            .entries
            .get(place)
            .is_none_or(|entry| entry.declared.depots_posted.is_empty())
        {
            return;
        }
        for depot in self.depots.iter() {
            if let Some(taker) = depot.taker
                && depot.posters.contains(&place)
            {
                self.request_living_service(taker);
            }
        }
    }

    /// The life `instance` of the module at `place` starts taking from each depot it takes from,
    /// each with `slots` places: the posters post for it from now on. Each poster is woken: it
    /// reads the new life of its taker at its service, and posts again every value it keeps
    /// living, even when nothing else asks it. A depot a take of an earlier life still takes from
    /// owes the start, made by `finish_owed_starts` once that take ended. At its installation, by
    /// the host.
    pub(crate) fn start_taking(&self, place: usize, instance: u32, slots: NonZeroUsize) {
        let name = self.name_at(place);
        for depot in self.depots.iter() {
            if depot.taker == Some(place)
                && depot.start_taker(instance, slots, &mut |value| {
                    drop_caught(&self.counts, name, value);
                })
            {
                self.wake_posters(depot);
            }
        }
    }

    /// Drops, caught, the values that posts left as the life of their taker ended under them, and
    /// makes each start of a taker owed whose takes of an earlier life ended, its posters woken: at
    /// each service point that reads the window. A walk of the depots, nothing allocated.
    pub(crate) fn finish_owed_starts(&self) {
        for depot in self.depots.iter() {
            if let Some(place) = depot.taker
                && depot.drop_late(&mut |value| {
                    drop_caught(&self.counts, self.name_at(place), value);
                })
            {
                self.request_living_service(place);
            }
            let Some(place) = depot.taker.filter(|_| depot.start_is_owed()) else {
                continue;
            };
            let name = self.name_at(place);
            if depot.finish_owed(&mut |value| drop_caught(&self.counts, name, value)) {
                self.wake_posters(depot);
            }
        }
    }

    /// Asks the service of each poster of `depot`.
    fn wake_posters(&self, depot: &Depot) {
        for &poster in &depot.posters {
            self.request_living_service(poster);
        }
    }

    /// The life `instance` of the module at `place` ended: it holds and watches nothing any more,
    /// takes from no depot — the values left in them dropped, the posters of each woken, so that
    /// one that keeps a value the full depot gave back reads that no taker runs and lets it go —,
    /// and the host reads the window again when it held it; nothing is asked otherwise. At the end
    /// of a life only, never on the path of an image.
    pub(crate) fn loading_life_ended(&self, place: usize, instance: u32) {
        let Some(entry) = self.entries.get(place) else {
            return;
        };
        let held = entry.loading.end_life();
        for depot in self.depots.iter() {
            if depot.taker == Some(place) {
                depot.end_taker(instance, &mut |value| {
                    drop_caught(&self.counts, entry.name, value);
                });
                self.wake_posters(depot);
            }
        }
        if held {
            self.loading_moved();
        }
    }

    /// Drops, caught, every value left in the depots of loading: as the host goes.
    pub(crate) fn drop_depot_values(&self) {
        for depot in self.depots.iter() {
            let name = depot
                .taker
                .map_or(ModuleName(""), |place| self.name_at(place));
            depot.drop_every_left(&mut |value| drop_caught(&self.counts, name, value));
        }
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::num::NonZeroUsize;

    use t3dd_base::test_support::{Lift, Outcome, allocations_of};
    use t3dd_base::{HostKind, HostProfile, ModuleName, TrackId};
    use t3dd_collections::SequencedRing;

    use super::{BoardEntry, DeclaredNames, ModuleBoard, ModuleDemand};
    use crate::commands::status_of;
    use crate::contract::{PresentModule, RunningModule};
    use crate::host::test_kit::{
        NeverPrepared, empty_commands, host_values, present_switched, test_world,
    };
    use t3dd_collections::name_head;

    /// A module that is never prepared and declares nothing: the board alone is under test.
    static UNPREPARED: NeverPrepared = NeverPrepared {
        declare: |_declared| {},
    };

    static PRESENT: PresentModule = present_switched("waiting_part", &[], &UNPREPARED, true);

    /// The ranks of the sets the core is told of, shared with the test.
    struct ToldRanks(std::sync::Arc<std::sync::Mutex<Vec<usize>>>);

    impl crate::host::CoreSettingsSink for ToldRanks {
        fn sets_changed(&mut self, sets: &[usize], _registry: &t3dd_settings::SettingsRegistry) {
            if let Ok(mut told) = self.0.lock() {
                told.extend_from_slice(sets);
            }
        }
    }

    static DIAMOND_TOP: PresentModule = PresentModule {
        name: ModuleName("diamond_top"),
        ..PRESENT
    };
    static DIAMOND_LEFT: PresentModule = PresentModule {
        name: ModuleName("diamond_left"),
        requires: &["diamond_top"],
        ..PRESENT
    };
    static DIAMOND_RIGHT: PresentModule = PresentModule {
        name: ModuleName("diamond_right"),
        requires: &["diamond_top"],
        ..PRESENT
    };
    static DIAMOND_BOTTOM: PresentModule = PresentModule {
        name: ModuleName("diamond_bottom"),
        requires: &["diamond_left", "diamond_right"],
        ..PRESENT
    };
    static DIAMOND_ASIDE: PresentModule = PresentModule {
        name: ModuleName("diamond_aside"),
        ..PRESENT
    };

    /// A switch-on that fails fails, once each, every module that requires it and waits — both
    /// sides of a diamond and its bottom, never a module aside — in room the declaration
    /// reserved: nothing allocated, as at a panic.
    #[test]
    fn a_failed_start_fails_its_dependents_without_allocation() -> Outcome {
        let mut host = crate::host::ModuleHost::declare(
            &[
                &DIAMOND_TOP,
                &DIAMOND_LEFT,
                &DIAMOND_RIGHT,
                &DIAMOND_BOTTOM,
                &DIAMOND_ASIDE,
            ],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        for place in 0..host.board.entries.len() {
            host.tell(
                crate::host::switch_rules::HostEvent::AskedByHost(place),
                None,
                None,
                None,
            );
        }
        let top = host
            .board
            .place_of("diamond_top")
            .ok_or("the top is present")?;
        let counted = allocations_of!(|| {
            host.fail_start(top, crate::codes::REQUIREMENT_FAILED, None, None);
            host.want_another_set();
        });
        assert_eq!(counted, 0);
        let mut still_asked: Vec<&str> = host
            .board
            .entries
            .iter()
            .filter(|entry| entry.asked_on())
            .map(|entry| entry.name.0)
            .collect();
        still_asked.sort_unstable();
        assert_eq!(still_asked, ["diamond_aside"]);
        Ok(())
    }

    /// A system of the tests, never built: only its node is under test.
    static IDLE_SYSTEM: t3dd_ecs::SystemDecl =
        t3dd_ecs::test_support::system_by_hand(("systemic.idle", "systemic"), false, None, None);

    /// What a module running of the tests was told of its sets: the calls, and whether each
    /// marked every field.
    struct SetsTold {
        calls: core::sync::atomic::AtomicUsize,
        every_field: AtomicBool,
    }

    impl SetsTold {
        const fn new() -> Self {
            Self {
                calls: core::sync::atomic::AtomicUsize::new(0),
                every_field: AtomicBool::new(true),
            }
        }
    }

    /// A module running of the tests, given to the host by the test: it notes what it is told
    /// of its sets.
    struct Noting {
        told: &'static SetsTold,
    }

    impl RunningModule for Noting {
        crate::trims_nothing!();

        fn settings_changed(
            &mut self,
            set: &'static t3dd_settings::SettingSetDecl,
            changed: &t3dd_settings::FieldBits,
            _values: &dyn t3dd_settings::SettingSetValue,
            _ctx: &mut crate::contract::ServiceContext<'_>,
        ) {
            self.told.calls.fetch_add(1, Ordering::AcqRel);
            if changed.iter().count() != set.settings.len() {
                self.told.every_field.store(false, Ordering::Release);
            }
        }

        crate::stops_nothing!();
    }

    /// Gives the host the module at `place` running `running`, as its installation leaves it:
    /// asked on, its flag present, its state on.
    fn run_as_installed(
        host: &mut crate::host::ModuleHost,
        place: usize,
        running: Box<dyn RunningModule>,
    ) {
        if let Some(module) = host.modules.get_mut(place) {
            module.phase = crate::host::Phase::On(running);
            module.presence.set_present();
        }
        // The decider is told as the launch and the installation tell it.
        host.tell(
            crate::host::switch_rules::HostEvent::AskedByHost(place),
            None,
            None,
            None,
        );
        host.tell(
            crate::host::switch_rules::HostEvent::Installed(place),
            None,
            None,
            None,
        );
    }

    /// The settings of the module of the tests that keeps a set.
    #[derive(Clone, Debug, PartialEq, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    #[reflect(name = "keeper.settings", version = 1, default)]
    #[settings(domain = "keeper", group = none)]
    pub(crate) struct KeeperSettings {
        /// A width of the tests
        #[reflect(range(1..=64), unit = "none")]
        #[setting(default = 8, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author, takes_effect = next_boundary)]
        pub(crate) width: u32,
    }

    /// A module never prepared that declares one set: the test gives the host its running value.
    static KEEPER: NeverPrepared = NeverPrepared {
        declare: |declared| declared.settings(KeeperSettings::DECL),
    };
    static KEEPER_TOLD: SetsTold = SetsTold::new();
    static KEEPER_PRESENT: PresentModule = PresentModule {
        name: ModuleName("keeper"),
        module: &KEEPER,
        ..PRESENT
    };
    /// A module never prepared that declares one system: the test gives the host its running
    /// value.
    static SYSTEMIC: NeverPrepared = NeverPrepared {
        declare: |declared| declared.system(&IDLE_SYSTEM),
    };

    /// The margin of the threads the test writes, in milliseconds: not the default.
    const WRITTEN_GRACE_MS: u64 = 9;

    /// Fixed (structure): the invocation and the source of the write of the test.
    const WRITE_INVOCATION: u64 = 1;

    /// The settings service of the keeper: the sets `module.*` and `keeper.*`.
    fn keeper_service() -> Outcome<t3dd_settings::commands::SettingsService> {
        settings_service(|builder| {
            // The keys of `module.*.initial_state` first: a keyed set is refused before its keys.
            builder.declare_keys("modules", &[]);
            builder.add_set(
                ModuleName("module"),
                crate::settings::ModuleStateSettings::DECL,
            )?;
            builder.add_set(ModuleName("keeper"), KeeperSettings::DECL)?;
            Ok(())
        })
    }

    /// A settings service of the sets `declare` adds, its writes from the source of the saves.
    fn settings_service(
        declare: impl FnOnce(&mut t3dd_settings::SettingsBuilder) -> Outcome,
    ) -> Outcome<t3dd_settings::commands::SettingsService> {
        let mut builder =
            t3dd_settings::SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        declare(&mut builder)?;
        let (registry, _) = builder.freeze()?;
        Ok(t3dd_settings::test_support::test_settings_service(
            registry,
            t3dd_settings::test_support::TEST_SAVES_SOURCE,
        ))
    }

    /// The host of the keeper, its module running and telling `told` of its sets.
    fn keeper_host(told: &'static SetsTold) -> Outcome<crate::host::ModuleHost> {
        let mut host = crate::host::ModuleHost::declare(
            &[&KEEPER_PRESENT],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        run_as_installed(&mut host, 0, Box::new(Noting { told }));
        Ok(host)
    }

    /// A pass of `service` that writes `module.thread_stop_grace_ms` to `grace_ms`, closed, then
    /// taken by a lot of the main track that came without the host of `board`.
    fn missed_pass(
        service: &mut t3dd_settings::commands::SettingsService,
        commands: &t3dd_command::Registry,
        board: &ModuleBoard,
        grace_ms: u64,
    ) {
        if let Err(said) = t3dd_settings::test_support::write_in_session(
            service,
            commands,
            crate::ModuleStateSettings::THREAD_STOP_GRACE_MS_NAME,
            t3dd_settings::SettingValue::Unsigned(grace_ms),
        ) {
            panic!("the write of the pass was refused: {said}");
        }
        board.take_missed(Some(service));
    }

    /// A lot of the main track that came without the host loses no set: the sets changed are
    /// taken, so that no pass piles up, and counted; the first service of the host that is lent
    /// the registry tells the core of every set.
    #[test]
    fn a_lot_without_the_host_loses_no_set() -> Outcome {
        let commands = empty_commands()?;
        let mut service = keeper_service()?;
        let mut host = keeper_host(&KEEPER_TOLD)?;
        let told = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        host.set_core_settings(Box::new(ToldRanks(std::sync::Arc::clone(&told))));
        let board = host.board();
        missed_pass(&mut service, &commands, &board, WRITTEN_GRACE_MS);
        assert!(service.take_changed_sets().is_empty(), "no pass piles up");
        let counts = &board.counts;
        assert!(counts.settings_missed.load(Ordering::Acquire));
        assert_eq!(counts.missed_lots.load(Ordering::Acquire), 1);
        assert_eq!(counts.not_lent.load(Ordering::Acquire), 1);
        let mut world = test_world()?;
        let mut ctx = crate::contract::ServiceContext::main(&mut world);
        let set_count = service.registry().set_count();
        host.serve(
            &mut ctx,
            crate::host::ServeLent {
                settings: Some(&mut service),
                budget: None,
            },
        );
        let told: Vec<usize> = told.lock().map(|told| told.clone()).unwrap_or_default();
        assert_eq!(told, (0..set_count).collect::<Vec<_>>(), "every set told");
        // The module running is told of its one set, every field marked.
        assert_eq!(KEEPER_TOLD.calls.load(Ordering::Acquire), 1);
        assert!(KEEPER_TOLD.every_field.load(Ordering::Acquire));
        // The margin of the threads the lot without the host changed is in force.
        assert_eq!(
            host.grace,
            t3dd_base::NanoDuration::from_millis(WRITTEN_GRACE_MS)
        );
        assert!(!counts.settings_missed.load(Ordering::Acquire));
        Ok(())
    }

    /// A wait for a new graph of steps said by a lot of the main track that came without the
    /// host is noted missed, of the main world or of another: the first lot that lends the host
    /// compares each world it holds to its last graph built, so that only a world whose graph
    /// changes is compiled again (`001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md` point 4).
    #[test]
    fn a_missed_wait_of_any_world_is_noted() -> Outcome {
        use t3dd_ecs::AuthorityCheck;
        use t3dd_ecs::settings::EcsAuthoritySettings;
        use t3dd_settings::{Address, SettingType, TrackName};

        let commands = empty_commands()?;
        let mut service = settings_service(|builder| {
            builder.add_set(t3dd_ecs::MODULE_NAME, EcsAuthoritySettings::DECL)?;
            Ok(())
        })?;
        let (main, other) = (TrackId::MAIN, super::TrackId::from_raw(1));
        for track in [main, other] {
            let _copies = service.registry_mut().track_born(track, None, None);
        }
        let host = crate::host::ModuleHost::declare(
            &[],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        let board = host.board();
        let counts = &board.counts;
        let mut lot = |at: u64, track| {
            service.begin_lot(t3dd_base::Nanos(at), &commands);
            service.apply(
                WRITE_INVOCATION,
                t3dd_settings::test_support::session_write(
                    EcsAuthoritySettings::CHECK,
                    Address::Track(TrackName::Id(track)),
                    AuthorityCheck::Remote.to_value(),
                ),
            );
            service.close_pass(&commands);
            board.take_missed(Some(&mut service));
        };
        for (at, track) in [(1, other), (2, main)] {
            counts.graph_waits_missed.store(false, Ordering::Release);
            lot(at, track);
            assert!(
                counts.graph_waits_missed.load(Ordering::Acquire),
                "the wait of the track {} is noted",
                track.to_raw()
            );
        }
        Ok(())
    }

    /// The settings of the module of the tests whose lanes wait for its pool.
    #[derive(Clone, Debug, PartialEq, t3dd_settings::Settings, t3dd_reflect::Reflect)]
    #[reflect(name = "pooler.settings", version = 1, default)]
    #[settings(domain = "pooler", group = none)]
    pub(crate) struct PoolerSettings {
        /// The lanes of the pool of the tests.
        #[reflect(range(1..=64), unit = "none")]
        #[setting(default = 8, machine = none, origin = "reasoning: a test",
                  sources = "project, session", writer = author,
                  takes_effect = reload(resource("pool"), reason = "the pool is made with them"))]
        pub(crate) lanes: u32,
    }

    /// A module never prepared whose lanes wait for its pool.
    static POOLER: NeverPrepared = NeverPrepared {
        declare: |declared| declared.settings(PoolerSettings::DECL),
    };
    static POOLER_PRESENT: PresentModule = PresentModule {
        name: ModuleName("pooler"),
        module: &POOLER,
        ..PRESENT
    };

    /// A value of a module that begins to wait for one of its targets, said by a lot of the main
    /// track that came without the host, is noted missed, to be told from the registry at the
    /// first lot that lends the host (`001-socle-du-moteur-et-reglages/amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md` point 5 (c)); a lot
    /// that says no such wait notes nothing. Fault seen failing: `take_missed` that reads the
    /// waits for a new graph of steps only.
    #[test]
    fn a_missed_wait_of_a_module_target_is_noted() -> Outcome {
        let commands = empty_commands()?;
        let mut service = settings_service(|builder| {
            builder.add_set(ModuleName("pooler"), PoolerSettings::DECL)?;
            Ok(())
        })?;
        let host = crate::host::ModuleHost::declare(
            &[&POOLER_PRESENT],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        let board = host.board();
        assert_eq!(
            &*board.reload_targets,
            [super::ReloadTarget::Resource("pool")]
        );
        service.begin_lot(t3dd_base::Nanos(1), &commands);
        service.close_pass(&commands);
        board.take_missed(Some(&mut service));
        assert!(!board.counts.module_waits_missed.load(Ordering::Acquire));
        service.begin_lot(t3dd_base::Nanos(2), &commands);
        service.apply(
            WRITE_INVOCATION,
            t3dd_settings::test_support::session_write(
                PoolerSettings::LANES,
                t3dd_settings::Address::Common,
                t3dd_settings::SettingValue::Unsigned(12),
            ),
        );
        service.close_pass(&commands);
        board.take_missed(Some(&mut service));
        assert!(board.counts.module_waits_missed.load(Ordering::Acquire));
        Ok(())
    }

    static MISSED_TOLD: SetsTold = SetsTold::new();

    /// The margin the second missed pass writes, in milliseconds: not the first one.
    const SECOND_GRACE_MS: u64 = WRITTEN_GRACE_MS + 1;

    /// The service that follows a lot without the host tells the module running its set whole
    /// and allocates nothing: the fields it marks were made when the host declared the module.
    /// Measured on the second missed pass, once a first has warmed what the service fills.
    #[test]
    fn a_missed_pass_allocates_no_field_bits() -> Outcome {
        let commands = empty_commands()?;
        let mut service = keeper_service()?;
        let mut host = keeper_host(&MISSED_TOLD)?;
        let board = host.board();
        let mut world = test_world()?;
        let mut ctx = crate::contract::ServiceContext::main(&mut world);
        let mut counts = Vec::new();
        for grace_ms in [WRITTEN_GRACE_MS, SECOND_GRACE_MS] {
            missed_pass(&mut service, &commands, &board, grace_ms);
            let counted = allocations_of!(|| {
                host.serve(
                    &mut ctx,
                    crate::host::ServeLent {
                        settings: Some(&mut service),
                        budget: None,
                    },
                );
            });
            counts.push(counted);
        }
        assert_eq!(counts.get(1), Some(&0), "{counts:?}");
        assert_eq!(MISSED_TOLD.calls.load(Ordering::Acquire), 2);
        assert!(MISSED_TOLD.every_field.load(Ordering::Acquire));
        Ok(())
    }

    static SYSTEMIC_TOLD: SetsTold = SetsTold::new();
    static SYSTEMIC_PRESENT: PresentModule = PresentModule {
        name: ModuleName("systemic"),
        module: &SYSTEMIC,
        ..PRESENT
    };

    /// A module stopped by node S3 plans nothing in the graphs of the recipe: the flag of
    /// presence the recipe gives each node of the module — the one the node of the compiled
    /// graph shares — reads absent once node S3 stopped it, present before.
    #[test]
    fn stopped_module_node_plans_nothing() -> Outcome {
        let mut host = crate::host::ModuleHost::declare(
            &[&SYSTEMIC_PRESENT],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        let mut world = test_world()?;
        let target = t3dd_frame::step::OwnedStepTarget {
            world: world.id(),
            types: std::sync::Arc::new(t3dd_ecs::TypeRegistry::new().freeze()?),
            authority: t3dd_ecs::AuthorityCheck::Off,
            settings: t3dd_frame::step::OwnedStepSettings {
                index: std::sync::Arc::new(t3dd_settings::DeclIndex::default()),
                counts: Vec::new(),
            },
        };
        let recipe = host.launch_recipe(target, 0)?;
        let carried: Vec<t3dd_tasks::ModulePresence> = recipe
            .parts
            .iter()
            .flat_map(|part| part.systems.iter())
            .filter_map(|system| system.presence.clone())
            .collect();
        assert_eq!(carried.len(), 1, "one node of the module");
        run_as_installed(
            &mut host,
            0,
            Box::new(Noting {
                told: &SYSTEMIC_TOLD,
            }),
        );
        assert!(carried.iter().all(t3dd_tasks::ModulePresence::is_present));
        let off = super::Switch {
            sense: super::SwitchSense::Off { cascade: false },
            admin: true,
            invocation: WRITE_INVOCATION,
        };
        drop(host.board.request("systemic", off)?);
        let mut ctx = crate::contract::ServiceContext::main(&mut world);
        let report = host.serve(
            &mut ctx,
            crate::host::ServeLent {
                settings: None,
                budget: None,
            },
        );
        assert_eq!(report.stopped, 1, "{report:?}");
        assert!(carried.iter().all(|presence| !presence.is_present()));
        Ok(())
    }

    /// The reads of the test, each while the writer writes: a bound of the test, not a value
    /// of the engine.
    const READS: u64 = 2_000;

    /// One thread writes, in a loop, what a blocked module misses and the last refusal of the
    /// graphs, without a lock or an allocation, until the reader has read `module.status`
    /// `READS` times, or is done: no read gives a capability whose name and head are
    /// not of the same one written, nor a code with the generation of another refusal.
    #[test]
    fn blocked_capability_and_last_refusal_read_while_they_change() -> Outcome {
        let history = SequencedRing::new(NonZeroUsize::MIN);
        let entry = BoardEntry::new(
            &PRESENT,
            0,
            (Vec::new(), Vec::new()),
            DeclaredNames::default(),
            Vec::new(),
            super::ReloadFlags::of(&super::ModuleDeclarations::default()),
        );
        let switch = idle_switch_board();
        let board = ModuleBoard::new(&[], vec![entry], history.reader(), (switch, background()));
        let registry = empty_commands()?;
        let capabilities = [
            (
                "capability.first",
                t3dd_collections::intern("capability.first")?,
            ),
            (
                "capability.second",
                t3dd_collections::intern("capability.second")?,
            ),
        ];
        // What it misses written, then its state blocked, as the host does.
        if let Some(entry) = board.entries.first() {
            let (name, id) = capabilities[0];
            entry.set_blocked(Some(id), name_head(name));
            entry.publish(super::StateByte::Blocked);
        }
        let refusals = [
            (3_u64, crate::codes::GRAPHS_REFUSED.as_str()),
            (8_u64, crate::codes::PANICKED.as_str()),
        ];
        let done = AtomicBool::new(false);
        let reads = AtomicU64::new(0);
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let Some(entry) = board.entries.first() else {
                    return 1;
                };
                allocations_of!(|| {
                    let mut turn = 0_u64;
                    while reads.load(Ordering::Acquire) < READS && !done.load(Ordering::Acquire) {
                        let at = usize::from(turn % 2 == 1);
                        let (name, id) = capabilities[at];
                        entry.set_blocked(Some(id), name_head(name));
                        let (generation, code) = refusals[at];
                        board.counts.write_refusal(generation, name_head(code));
                        turn = turn.wrapping_add(1);
                    }
                })
            });
            // Raised as the reader ends, an assertion failed or not: the writer stops.
            let reader_done = Lift::releasing(&done);
            while reads.load(Ordering::Acquire) < READS {
                let status = status_of(&board, &registry);
                for blocked in &status.blocked {
                    let together = capabilities.iter().any(|(name, _)| {
                        blocked.capability == *name && blocked.capability_head == name_head(name)
                    });
                    assert!(together, "a capability never written: {blocked:?}");
                }
                let pair = (
                    status.refused_generation,
                    status.refused_code.as_str(),
                    status.refused_code_head,
                );
                let together = pair == (0, "", 0)
                    || refusals
                        .iter()
                        .any(|&(generation, code)| pair == (generation, code, name_head(code)));
                assert!(together, "a refusal never written together: {pair:?}");
                reads.fetch_add(1, Ordering::AcqRel);
            }
            drop(reader_done);
            assert_eq!(writer.join().ok(), Some(0), "the writer allocates nothing");
        });
        Ok(())
    }

    /// A board with no module: its wakes are counted by the path of the wake itself
    /// (`wake_conductor`), never by a thread that could return from a park without a wake.
    fn counted_board() -> ModuleBoard {
        let history = SequencedRing::new(NonZeroUsize::MIN);
        let switch = idle_switch_board();
        ModuleBoard::new(&[], Vec::new(), history.reader(), (switch, background()))
    }

    /// The switches of a board of the tests: none asked, a ring of one outcome, one reason.
    fn idle_switch_board() -> super::SwitchBoard {
        let ring = super::super::switch_outcomes::OutcomeRing::new(NonZeroUsize::MIN);
        super::SwitchBoard {
            switches: None,
            outcomes: ring.reader(),
            reasons: super::ReasonTable::new(1),
        }
    }

    /// What the shelves of a board of the tests are made with.
    fn background() -> super::BackgroundValues {
        super::BackgroundValues {
            per_module: NonZeroUsize::MIN,
            clock: t3dd_base::MonotonicClock::start(),
        }
    }

    /// The wakes `board` sent.
    fn wakes(board: &ModuleBoard) -> u64 {
        board.facts.wakes_called.load(Ordering::SeqCst)
    }

    /// The facade that took a recipe empties the place only while it still names that recipe:
    /// a newer recipe node S3 posted between the take and the emptying keeps its place, so that
    /// it is compiled (`001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md` point 3). Node S3 waiting for the place
    /// is woken. Before, the place was said empty whatever it held, and the newer recipe was
    /// replaced as if of another world, never compiled.
    #[test]
    fn a_take_empties_only_the_place_of_its_recipe() {
        let board = counted_board();
        let (taken, newer) = (
            (1 << super::READY_WORLD_BITS) | super::READY_MAIN,
            (2 << super::READY_WORLD_BITS) | super::READY_MAIN,
        );
        board.ready_world.store(newer, Ordering::SeqCst);
        board.place_awaited.store(true, Ordering::SeqCst);
        let before = wakes(&board);
        board.place_emptied(taken);
        assert_eq!(
            board.ready_world.load(Ordering::SeqCst),
            newer,
            "the newer recipe keeps its place"
        );
        assert!(wakes(&board) > before, "node S3 waiting is woken");
        board.place_emptied(newer);
        assert_eq!(board.ready_world.load(Ordering::SeqCst), super::READY_NONE);
    }

    /// A bit raised while the host is lent wakes nobody; the same, once the host is back and
    /// the word taken, wakes (`001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md` point 2).
    #[test]
    fn a_raise_while_lent_wakes_nobody() {
        let board = counted_board();
        board.lend(true);
        board.raise(ModuleDemand::WORK);
        assert_eq!(wakes(&board), 0, "a raise while lent woke");
        board.lend(false);
        assert!(board.take(ModuleDemand::WORK));
        board.raise(ModuleDemand::WORK);
        assert_eq!(wakes(&board), 1, "a raise once the host is back");
    }

    /// A window the service point of the host opens itself asks no lot of service, which it
    /// would serve for nothing; a window opened from elsewhere asks one, which says it open.
    #[test]
    fn a_window_opened_by_the_service_point_asks_no_lot() -> Outcome {
        let board = counted_board();
        let first = board
            .open_loading_without_service_wake("a test", t3dd_tasks::WindowKind::LoadingScreen)?;
        assert!(
            !board.take(ModuleDemand::WORK),
            "the service point asked itself"
        );
        assert_eq!(wakes(&board), 0, "the opening by the service point woke");
        assert!(board.loading.close(first, t3dd_base::Nanos(0)));
        let _second = board.open_loading("a test", t3dd_tasks::WindowKind::LoadingScreen)?;
        assert!(
            board.take(ModuleDemand::WORK),
            "the service point not asked"
        );
        assert_eq!(wakes(&board), 1, "the opening from elsewhere woke nobody");
        Ok(())
    }

    /// A deferred bit left up (`RECIPE_READY`) keeps no wake from coming: the compilation that
    /// ends wakes (`001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md` point 3 (b)).
    #[test]
    fn a_deferred_bit_never_swallows_a_wake() {
        let board = counted_board();
        board.raise(ModuleDemand::RECIPE_READY);
        assert_eq!(wakes(&board), 0, "a deferred bit woke alone");
        board.raise(ModuleDemand::COMPILED);
        assert_eq!(wakes(&board), 1, "the compilation ended wakes");
    }

    /// The refusal of a blocked module whose capability name was not kept says so, with the
    /// head of its hash, and sends to the journal — never a capability left empty.
    #[test]
    fn a_block_whose_capability_name_was_not_kept_says_it() {
        let kept = super::blocked_refused("waiting_part", Some("device.gpu"), 7).to_string();
        assert!(kept.contains("it misses device.gpu"), "{kept}");
        let lost = super::blocked_refused("waiting_part", None, 7).to_string();
        assert!(lost.contains("whose name was not kept"), "{lost}");
        assert!(lost.contains("being 7; the journal names it"), "{lost}");
    }

    /// The removals asked are taken once each, whatever their number, one handed again too, and
    /// nothing is walked when none was asked since the last take; a removal stays asked until it
    /// ends. Fault caught: a removal past the reach of the walk, asked and never taken
    /// (`001-socle-du-moteur-et-reglages/amendements/057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache.md`).
    #[test]
    fn removals_asked_are_taken_once_whatever_their_number() {
        let board = counted_board();
        let taken = || {
            let mut tracks = Vec::new();
            board.take_track_closes(&mut |track| tracks.push(track.to_raw()));
            tracks
        };
        assert!(board.ask_track_close(super::TrackId::from_raw(3)));
        assert!(
            !board.ask_track_close(super::TrackId::from_raw(3)),
            "not ended"
        );
        assert_eq!(taken(), vec![3]);
        assert!(taken().is_empty(), "taken once");
        // The two ends of the numbers of tracks, the farthest asked first.
        let last = super::TrackId::from_raw(u16::MAX);
        assert!(board.ask_track_close(last));
        assert!(board.ask_track_close(super::TrackId::from_raw(0)));
        assert_eq!(taken(), vec![0, u16::MAX]);
        board.track_close_again(last);
        assert_eq!(taken(), vec![u16::MAX], "handed again");
        board.track_close_ended(super::TrackId::from_raw(3));
        assert!(
            board.ask_track_close(super::TrackId::from_raw(3)),
            "ended: asked again"
        );
        assert_eq!(taken(), vec![3]);
    }
}
