//! What the closing node of a step decides of the sleep of its track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
//! §3.7 node 10, §3.10).

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use t3dd_base::{SimInstant, TickIndex};
use t3dd_ecs::{Activation, BuiltSystem, GraphSlot, World};
use t3dd_settings::SettingValue;
use t3dd_tasks::{ModulePresence, NodeRank, TaskContext};

use crate::commands::IdleWriter;
use crate::conductor::{SleepRequest, TrackLot};
use crate::settings::FrameIdleSettings;

/// The systems of a graph of steps that keep its track awake: those that run at each step
/// (they read the clock, or are declared `always`). One that asks to be called back at a step
/// (`WakeAt`) keeps nothing awake: the closing node reads its deadline, and the track sleeps
/// until it. Gathered when the graph is assembled, off the frame, with their names: a system of
/// the core keeps the track awake while it runs, neither switched off nor suspended after a panic,
/// one of a module only while its module is present too. A switch or a suspension keeps the count
/// of those that run, per module: the end of a lot reads one count and one flag per module, never
/// the systems. Shared by the closing node, which reads it and follows the suspensions
/// (`suspend`), and the table of the systems of the track, which switches them (`switch`).
#[derive(Debug)]
pub(crate) struct AwakeSystems {
    /// The number of its graph, never given to another of the process: the graph `AwakeBy` was
    /// filled at.
    graph: u64,
    /// How many of the core run.
    core_on: AtomicU32,
    modules: Vec<AwakeModule>,
    /// Each of them, in the order they were placed.
    systems: Vec<AwakeSystem>,
    /// Who brings the systems placed in its graph, whatever wakes them: the core, then each module.
    bringers: Vec<Bringer>,
    /// The systems stopped or started since the assembly: what `AwakeBy` was filled at.
    changes: AtomicU32,
}

/// The number of the next graph assembled (`AwakeSystems::graph`).
static NEXT_GRAPH: AtomicU64 = AtomicU64::new(0);

impl Default for AwakeSystems {
    /// None yet, under a number of its own.
    fn default() -> Self {
        Self {
            graph: NEXT_GRAPH.fetch_add(1, Ordering::Relaxed),
            core_on: AtomicU32::new(0),
            modules: Vec::new(),
            systems: Vec::new(),
            bringers: Vec::new(),
            changes: AtomicU32::new(0),
        }
    }
}

/// The core, or a module, with a system in a graph of steps.
#[derive(Debug)]
struct Bringer {
    /// The name of the module, none for the core.
    module: Option<&'static str>,
    /// The flag of presence of the module, none for the core, always there.
    presence: Option<ModulePresence>,
    /// Whether it was there at the last look (`AwakeSystems::came_in`).
    seen: AtomicBool,
}

/// A module of systems that keep their track awake.
#[derive(Debug)]
struct AwakeModule {
    name: &'static str,
    presence: ModulePresence,
    /// How many of its systems run.
    on: AtomicU32,
}

/// A system that keeps its track awake. `frame.status` says them
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (a)).
#[derive(Debug)]
struct AwakeSystem {
    name: &'static str,
    /// The number of its name, interned at the assembly; none when the table of names had no
    /// room for it.
    number: Option<u32>,
    /// The rank of its module in `AwakeSystems::modules`; none for a system of the core.
    module: Option<usize>,
    /// The ranks of its nodes, one per pass.
    nodes: Vec<NodeRank>,
    /// Whether it is switched off (`system.disable`): it keeps nothing awake.
    off: AtomicBool,
    /// Whether every node of it is suspended after a panic: it keeps nothing awake either.
    suspended: AtomicBool,
}

impl AwakeSystem {
    /// Whether it does not run, for either reason.
    fn is_stopped(&self) -> bool {
        self.off.load(Ordering::Relaxed) || self.suspended.load(Ordering::Relaxed)
    }
}

/// Fixed (format): the most systems keeping a track awake whose names the record of the track
/// holds for `frame.status`, two to a word; the others are counted.
pub(crate) const AWAKE_NAMES_SAID: usize = 16;

/// The systems present that run and kept a track awake at the last decision of its node 10, as the lot
/// carries them back to the conductor
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (a)):
/// the numbers of their names, at most `AWAKE_NAMES_SAID`, and how many there were. Filled again
/// only when the graph of steps or the presence of a module changes, or one of them stops or runs
/// again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct AwakeBy {
    /// The number of the graph of steps (`AwakeSystems::graph`), the presence of the modules and
    /// the count of the systems stopped or started it was taken at.
    seen: Option<(u64, u64, u32)>,
    /// The systems present that run and keep the track awake.
    pub(crate) count: u32,
    /// The numbers of the names of the first `AWAKE_NAMES_SAID` of them that have one.
    pub(crate) names: [Option<u32>; AWAKE_NAMES_SAID],
}

impl AwakeSystems {
    /// Notes `built`, placed in the graph at `rank` with the flag of presence of its module,
    /// `presence` (`None` for a system of the core). A system the graph leaves out, woken only by
    /// a change, or called back at its deadline, keeps nothing awake. A system placed in several
    /// passes, or a module of several such systems, is noted once, with the rank of each pass.
    pub(crate) fn note(
        &mut self,
        built: &BuiltSystem,
        rank: NodeRank,
        presence: Option<&ModulePresence>,
    ) {
        if built.left_out() {
            return;
        }
        let brings = presence.map(|_| built.module);
        if !self.bringers.iter().any(|by| by.module == brings) {
            self.bringers.push(Bringer {
                module: brings,
                presence: presence.cloned(),
                seen: AtomicBool::new(false),
            });
        }
        if matches!(
            built.activation,
            Activation::OnChange | Activation::AtDeadline
        ) {
            return;
        }
        if let Some(placed) = self
            .systems
            .iter_mut()
            .find(|system| system.name == built.name)
        {
            placed.nodes.push(rank);
            return;
        }
        let module = presence.map(|flag| {
            self.modules
                .iter()
                .position(|module| module.name == built.module)
                .unwrap_or_else(|| {
                    self.modules.push(AwakeModule {
                        name: built.module,
                        presence: flag.clone(),
                        on: AtomicU32::new(0),
                    });
                    self.modules.len() - 1
                })
        });
        self.systems.push(AwakeSystem {
            name: built.name,
            number: t3dd_collections::intern(built.name)
                .ok()
                .map(t3dd_collections::NameId::raw),
            module,
            nodes: vec![rank],
            off: AtomicBool::new(false),
            suspended: AtomicBool::new(false),
        });
        if let Some(on) = self.count_on(module) {
            on.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The count of the systems that run of the module at `module`, or of the core.
    fn count_on(&self, module: Option<usize>) -> Option<&AtomicU32> {
        match module {
            None => Some(&self.core_on),
            Some(at) => self.modules.get(at).map(|module| &module.on),
        }
    }

    /// The system `name` is switched off (`on` false) or on again: off, it keeps nothing awake.
    /// Nothing for a system that keeps nothing awake, or that is so already. Called where the
    /// system is switched: out of a step or at its first node, before the closing node reads.
    /// One walk of the systems that keep the track awake; no allocation, no lock.
    pub(crate) fn switch(&self, name: &str, on: bool) {
        let Some(system) = self.systems.iter().find(|system| system.name == name) else {
            return;
        };
        self.stop(system, &system.off, !on);
    }

    /// The systems suspended after a panic, as `suspended` says it of a node, or resumed: one
    /// whose every node is keeps nothing awake. Called by the closing node, when no task of a
    /// system runs. One walk of the systems that keep the track awake; no allocation, no lock.
    fn suspend(&self, suspended: &dyn Fn(NodeRank) -> bool) {
        for system in &self.systems {
            let all = system.nodes.iter().all(|rank| suspended(*rank));
            self.stop(system, &system.suspended, all);
        }
    }

    /// Sets `reason`, one of the two reasons `system` does not run for, to `holds`: the count of
    /// those that run follows, when that stops the system or starts it again.
    fn stop(&self, system: &AwakeSystem, reason: &AtomicBool, holds: bool) {
        let was_stopped = system.is_stopped();
        reason.store(holds, Ordering::Relaxed);
        let stopped = system.is_stopped();
        if stopped == was_stopped {
            return;
        }
        if let Some(count) = self.count_on(system.module) {
            if stopped {
                count.fetch_sub(1, Ordering::Relaxed);
            } else {
                count.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    /// The names of the systems that keep the track awake, in the order they were placed.
    pub(crate) fn names(&self) -> Vec<&'static str> {
        self.systems.iter().map(|system| system.name).collect()
    }

    /// Which of them are present and run now, as bits: the first for the core, then one
    /// per module, the modules past the bits sharing the last. Zero when none is: at most two
    /// atomic reads per module.
    fn present(&self) -> u64 {
        let mut bits = u64::from(self.core_on.load(Ordering::Relaxed) != 0);
        for (at, module) in self.modules.iter().enumerate() {
            if module.on.load(Ordering::Relaxed) != 0 && module.presence.is_present() {
                bits |= 1 << (at + 1).min(PRESENCE_BITS - 1);
            }
        }
        bits
    }

    /// Whether the graph is new, or a module with a system in it came in, since the last look: a
    /// system that never ran runs at the next step, whatever wakes it after. Looked at when the
    /// track is to sleep, and at the return of each lot of service. At most two atomic
    /// reads and one write per module; no allocation.
    pub(crate) fn came_in(&self) -> bool {
        let mut came = false;
        for bringer in &self.bringers {
            let here = bringer
                .presence
                .as_ref()
                .is_none_or(ModulePresence::is_present);
            came |= here && !bringer.seen.load(Ordering::Relaxed);
            bringer.seen.store(here, Ordering::Relaxed);
        }
        came
    }

    /// Fills `by`, taken under this graph with the modules present as `present` says, unless it
    /// was already: off the steady state of a game, whose modules come and go and whose systems
    /// stop rarely; no allocation.
    fn fill(&self, by: &mut AwakeBy, present: u64) {
        let seen = Some((self.graph, present, self.changes.load(Ordering::Relaxed)));
        if by.seen == seen {
            return;
        }
        *by = AwakeBy {
            seen,
            ..AwakeBy::default()
        };
        if present == 0 {
            return;
        }
        let mut place = 0;
        for system in &self.systems {
            let here = system.module.is_none_or(|at| {
                self.modules
                    .get(at)
                    .is_some_and(|module| module.presence.is_present())
            });
            if !here || system.is_stopped() {
                continue;
            }
            by.count = by.count.saturating_add(1);
            if let (Some(number), Some(slot)) = (system.number, by.names.get_mut(place)) {
                *slot = Some(number);
                place += 1;
            }
        }
    }
}

/// Fixed (format): the bits of the presence of the modules of `AwakeSystems::present`, one word.
const PRESENCE_BITS: usize = 64;

/// What a track at a variable step needs of the images of the phase master, read at the end of
/// its last step: only those images play its steps, and a master that draws on demand makes
/// none while nothing changes. A deadline counted in steps (`WakeAt::at`, `after`, a dated
/// entry, a deadline a shut gate holds) is reached only by playing the steps before it: every
/// image of the master, at its cadence. A deadline in simulated time alone
/// (`after_duration`) is reached, in real time, by the steps that cover the time up to it, each
/// of at most `frame.sim.variable.max_step_ticks` nominal steps: an image each time the next
/// step covers its longest, then one at the instant the time reaches it. Under a source, each
/// step lasts the nominal step: every image. Asleep or awake, sleep on or off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ImagesWanted {
    /// No deadline: the images follow what changes.
    None,
    /// A deadline in steps: each image of the master.
    Each,
    /// A deadline in simulated time alone: an image once the time reaches it.
    At(SimInstant),
}

/// Fixed (structure): the version of settings of a rule that never read the copy of its
/// world: a version a world never reaches.
const NOT_READ: u64 = u64::MAX;

/// Fixed (structure): the bit of `frame.idle.sleep` among the switches a rule keeps.
const SLEEP: u8 = 1;
/// Fixed (structure): the bit of `frame.idle.verify` among the switches a rule keeps.
const VERIFY: u8 = 1 << 1;

/// Fixed (structure): no step would have been skipped: no sleep ends at the step 0, since a
/// sleep is decided after a step.
const NONE_SKIPPED: u64 = 0;
/// Fixed (structure): every step on would have been skipped, the sleep having no deadline.
const ALL_SKIPPED: u64 = u64::MAX;

/// What the closing node of a graph of steps decides of the sleep of its track: chosen when
/// the graph is assembled — whether its variant decides the sleep, the systems that keep the
/// track awake, the name of each node by its rank — and the values of `frame.idle.*` read from
/// the copy of the world when a version of its settings was applied. The node runs through
/// `&self`, alone in its graph: the values are kept in atomics, which it alone writes and
/// reads.
#[derive(Debug)]
pub(crate) struct SleepRule {
    decides: bool,
    awake: Arc<AwakeSystems>,
    /// The name of each node of the graph, by its rank, kept at the assembly: what
    /// `frame.idle.verify` says of a system that wrote.
    names: Box<[&'static str]>,
    /// The version of the settings of the world the switches were read at.
    seen: AtomicU64,
    /// `frame.idle.sleep` and `frame.idle.verify`, as bits.
    switches: AtomicU8,
    /// Whether a refused read of the copy was said: once.
    refusal_said: AtomicBool,
    /// Under `frame.idle.verify`: the step the sleep would have played first, the steps from
    /// the one after the decision up to it having been skipped; `NONE_SKIPPED` when the track
    /// would not sleep, `ALL_SKIPPED` for a sleep without a deadline.
    skipped_until: AtomicU64,
    /// Under `frame.idle.verify`: the entries of the dated queue at that decision. Until the
    /// step the sleep would have played, none leaves it: one more is an entry its mailbox
    /// received, which would have woken the track.
    queued: AtomicUsize,
}

impl SleepRule {
    /// The rule of a graph whose variant decides the sleep or not (`decides`), with the
    /// systems that keep its track awake and the names of its nodes by rank; the switches at
    /// their defaults until the world's copy is read.
    pub(crate) fn new(decides: bool, awake: Arc<AwakeSystems>, names: Box<[&'static str]>) -> Self {
        let defaults = FrameIdleSettings::default();
        Self {
            decides,
            awake,
            names,
            seen: AtomicU64::new(NOT_READ),
            switches: AtomicU8::new(switch_bits(defaults.sleep, defaults.verify)),
            refusal_said: AtomicBool::new(false),
            skipped_until: AtomicU64::new(NONE_SKIPPED),
            queued: AtomicUsize::new(0),
        }
    }

    /// Whether the steps the sleep would skip are watched (`frame.idle.verify`, after a step
    /// the track would have slept at): node 10 then reads the systems that write in the step
    /// before it closes it. One relaxed load.
    #[inline]
    pub(crate) fn watching(&self) -> bool {
        self.decides && self.skipped_until.load(Ordering::Relaxed) != NONE_SKIPPED
    }

    /// Follows the systems of `graph`, the graph of the closing node `ctx` runs, that a panic
    /// suspended or that were resumed since the last step of the track: neither their policy nor
    /// their deadlines keep it awake while they are suspended. What was read goes with `lot`, for
    /// the conductor, which wakes the track asleep when it changed since
    /// (`Scheduler::suspensions_moved`). A change ends the steps `frame.idle.verify` watches: it
    /// would have woken the track. Four atomic loads per step while nothing changes; no allocation.
    pub(crate) fn follow_suspensions(
        &self,
        ctx: &TaskContext<'_>,
        lot: &mut TrackLot,
        graph: GraphSlot,
    ) {
        // A burst leaves them to the next step the track plays.
        if !self.decides {
            return;
        }
        let now = ctx.suspensions();
        if lot.suspensions == now {
            return;
        }
        lot.suspensions = now;
        let suspended = |rank| ctx.is_suspended(rank);
        self.awake.suspend(&suspended);
        lot.world.suspend_deadlines(graph, &suspended);
        self.skipped_until.store(NONE_SKIPPED, Ordering::Relaxed);
    }

    /// After the step of `lot` closed, `wrote` saying whether it wrote: at the last step of
    /// the lot, what the track does next — asleep when `frame.idle.sleep` is on, the step
    /// wrote nothing, its mailbox is empty, no command keeps it awake and no system that keeps
    /// it awake is present and runs; until the earliest of the step of its next dated entry, the
    /// deadline a system of `graph` that runs asked for (`World::next_deadline`) and the step of its
    /// nearest game action dated by a step (`next_dated_step`), or awake when that
    /// step is the next one or before, at a fixed step (at a variable step, the image that
    /// wakes it plays that step). `None` at an earlier step, and for a variant that does not
    /// decide the sleep. Under `frame.idle.verify`, the track stays awake, and each step
    /// the sleep would have skipped that wrote is said with the systems that wrote there
    /// (`lot.writers`); a step where its mailbox received an entry or a version of its settings
    /// arrived, either of which wakes an asleep track, a step after a resume from a pause or a
    /// wake, or one from the deadline on, is one the sleep plays. At each step, one atomic read
    /// and a comparison; at the last, one read of the due step of each system called back; no
    /// allocation.
    ///
    /// Under a `frame.idle.check` (`ControlView::idle_check`), each step is watched as under
    /// `frame.idle.verify`, the sleep on, the sleep decided at each step rather than at the last
    /// of the lot: the first step it would skip and each writer of such a step are noted in the
    /// cell (`IdleRecord`), in the room reserved for them, not said in the journal unless
    /// `frame.idle.verify` is on.
    pub(crate) fn after_step(
        &self,
        lot: &mut TrackLot,
        wrote: bool,
        last: bool,
        graph: GraphSlot,
    ) -> Option<SleepRequest> {
        if !self.decides {
            return None;
        }
        let (asked, applied) = self.switches_of(&lot.world);
        let checking = lot.control.view().idle_check;
        let switches = if checking { SLEEP | VERIFY } else { asked };
        let tick = lot.plan.first;
        if switches & VERIFY != 0 {
            if self.verify(lot, tick, wrote, applied) {
                if asked & VERIFY != 0 {
                    self.say_writers(lot, tick);
                }
                if checking {
                    self.note_writers(lot, tick);
                }
            }
        } else if self.skipped_until.load(Ordering::Relaxed) != NONE_SKIPPED {
            // `frame.idle.verify` turned off: nothing is watched any more, and node 10 no
            // longer reads the systems that write.
            self.skipped_until.store(NONE_SKIPPED, Ordering::Relaxed);
        }
        if !last && !checking {
            return None;
        }
        let variable = lot.plan.variable_ns.is_some();
        let present = self.awake.present();
        self.awake.fill(&mut lot.awake_by, present);
        let request = if switches & SLEEP == 0
            || wrote
            || !lot.mailbox.is_empty()
            || present != 0
            || lot.boundary.commands_keep_awake(&lot.world, lot.track())
        {
            SleepRequest::Awake
        } else {
            let next = TickIndex(tick.0.saturating_add(1));
            // The earliest of the next dated entry, the deadline a system asked for and the
            // nearest game action dated by a step.
            let earliest = [
                lot.queue.next_at(),
                lot.world.next_deadline(graph),
                lot.boundary.next_dated_step(),
            ]
            .into_iter()
            .flatten()
            .min();
            // At a variable step, the next image of the master wakes an asleep track for its
            // next step, and its deadlines ask the master for that image
            // (`images_wanted`): a deadline there still lets it sleep.
            match earliest {
                Some(at) if at <= next && !variable => SleepRequest::Awake,
                Some(at) => SleepRequest::Until(at),
                None => SleepRequest::Indefinitely,
            }
        };
        if request != SleepRequest::Awake {
            // Every system here had its step: only one that comes in later wakes the track.
            let _ = self.awake.came_in();
        }
        if switches & VERIFY == 0 {
            return Some(request);
        }
        if checking && request != SleepRequest::Awake {
            lot.control
                .idle
                .would_sleep_at(TickIndex(tick.0.saturating_add(1)));
        }
        let skipped_until = match request {
            SleepRequest::Awake => NONE_SKIPPED,
            // At a variable step, the next image of the master wakes an asleep track, where
            // an awake one plays its next step: the sleep skips none.
            _ if variable => NONE_SKIPPED,
            SleepRequest::Until(at) => first_played(lot, tick, at).0,
            SleepRequest::Indefinitely => ALL_SKIPPED,
        };
        self.skipped_until.store(skipped_until, Ordering::Relaxed);
        self.queued.store(lot.queue.len(), Ordering::Relaxed);
        Some(SleepRequest::Awake)
    }

    /// At the end of the last step of `lot`: what the deadlines of the systems of `graph`, its
    /// dated queue and its game actions dated by a step need of the images of the master, at a
    /// variable step;
    /// `ImagesWanted::None` at a fixed step. Nothing for a variant that does not decide the
    /// sleep: what the lot before said holds. One read of the queue and five per system
    /// called back; no allocation.
    pub(crate) fn images_wanted(&self, lot: &TrackLot, graph: GraphSlot) -> Option<ImagesWanted> {
        if !self.decides {
            return None;
        }
        if lot.plan.variable_ns.is_none() {
            return Some(ImagesWanted::None);
        }
        let (step, instant) = lot.world.next_deadlines(graph);
        if step.is_some()
            || lot.queue.next_at().is_some()
            || lot.boundary.next_dated_step().is_some()
        {
            return Some(ImagesWanted::Each);
        }
        Some(instant.map_or(ImagesWanted::None, ImagesWanted::At))
    }

    /// Under `frame.idle.verify`, at the step `tick` of `lot`: a step the sleep would have
    /// skipped and that wrote is said, once, with each system that wrote there; a step it
    /// would have played ends the skip — its mailbox received an entry, whether node 1 moved
    /// it into the dated queue or left it there, a version of settings arrived (`applied`),
    /// the track was resumed from a pause, or the deadline is reached. Whether the step was one
    /// the sleep would have skipped and wrote.
    fn verify(&self, lot: &TrackLot, tick: TickIndex, wrote: bool, applied: bool) -> bool {
        let until = self.skipped_until.load(Ordering::Relaxed);
        if until == NONE_SKIPPED {
            return false;
        }
        let received =
            !lot.mailbox.is_empty() || lot.queue.len() > self.queued.load(Ordering::Relaxed);
        if received || applied || lot.resumed || tick.0 >= until {
            self.skipped_until.store(NONE_SKIPPED, Ordering::Relaxed);
            return false;
        }
        if wrote {
            self.skipped_until.store(NONE_SKIPPED, Ordering::Relaxed);
        }
        wrote
    }

    /// Under a `frame.idle.check`, notes the writers of the step `tick` of `lot`, which the
    /// sleep would have skipped and which wrote, as `say_writers` says them: each system, or
    /// each cause without one. No allocation: the room of the record was reserved.
    fn note_writers(&self, lot: &mut TrackLot, tick: TickIndex) {
        let mut named = false;
        for (rank, name) in (0..).zip(self.names.iter()) {
            if lot.writers.contains(NodeRank(rank)) {
                named = true;
                lot.control.idle.wrote(IdleWriter::System(name), tick);
            }
        }
        if named {
            return;
        }
        let unnamed = lot.unnamed;
        for (cause, writer) in [
            (unnamed.structure, IdleWriter::Structure),
            (unnamed.event, IdleWriter::Event),
            (unnamed.exclusive_resource, IdleWriter::ExclusiveResource),
        ] {
            if cause {
                lot.control.idle.wrote(writer, tick);
            }
        }
    }

    /// Says the step `tick` of `lot`, which the sleep would have skipped and which wrote: one
    /// record per system that wrote there (`lot.writers`, filled by node 10 before it closed
    /// the step); when the write is of no system, one record per cause node 10 read
    /// (`lot.unnamed`): the structure, an event, a resource of an exclusive node. No allocation
    /// once the ring of the thread is made.
    fn say_writers(&self, lot: &TrackLot, tick: TickIndex) {
        let track = lot.track();
        let mut named = false;
        for (rank, name) in (0..).zip(self.names.iter()) {
            if lot.writers.contains(NodeRank(rank)) {
                named = true;
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    t3dd_base::joined_text!(
                        FrameIdleSettings::VERIFY_NAME,
                        ": the step {} of the track {} wrote, which the sleep would have skipped: the system {} wrote there and is not declared to run at each step"
                    ),
                    tick.0,
                    track,
                    *name
                );
            }
        }
        if named {
            return;
        }
        let unnamed = lot.unnamed;
        if unnamed.structure {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    FrameIdleSettings::VERIFY_NAME,
                    ": the step {} of the track {} wrote, which the sleep would have skipped: no system wrote there, the structure changed (an entity made or removed, a component added or taken away)"
                ),
                tick.0,
                track
            );
        }
        if unnamed.event {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    FrameIdleSettings::VERIFY_NAME,
                    ": the step {} of the track {} wrote, which the sleep would have skipped: no system wrote there, an event was ranged"
                ),
                tick.0,
                track
            );
        }
        if unnamed.exclusive_resource {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    FrameIdleSettings::VERIFY_NAME,
                    ": the step {} of the track {} wrote, which the sleep would have skipped: no system wrote there, a resource of an exclusive node was written"
                ),
                tick.0,
                track
            );
        }
    }

    /// The switches, read again from the copy of `world` when a version of its settings was
    /// applied since the last comparison, and whether one was: one atomic read and a
    /// comparison otherwise. A world without the copy keeps the defaults; a refused read keeps
    /// the switches, is said once, and is tried again at the next step.
    fn switches_of(&self, world: &World) -> (u8, bool) {
        let applied = world.settings_changed_at().0;
        let seen = self.seen.load(Ordering::Relaxed);
        if seen != NOT_READ && applied <= seen {
            return (self.switches.load(Ordering::Relaxed), false);
        }
        let mut read = None;
        match world.with_settings(FrameIdleSettings::DECL, &mut |copy, _| {
            let sleep = copy.read(FrameIdleSettings::SLEEP.field);
            let verify = copy.read(FrameIdleSettings::VERIFY.field);
            if let (SettingValue::Bool(sleep), SettingValue::Bool(verify)) = (sleep, verify) {
                read = Some(switch_bits(sleep, verify));
            }
        }) {
            Ok(_) => {
                if let Some(switches) = read {
                    self.switches.store(switches, Ordering::Relaxed);
                }
                self.seen.store(applied, Ordering::Relaxed);
            }
            Err(error) => {
                if !self.refusal_said.swap(true, Ordering::Relaxed) {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the closing node could not read frame.idle.* in the copy of its world ({}): the switches read before stay, read again at the next step",
                        t3dd_base::HasErrorCode::code(&error).as_str()
                    );
                }
            }
        }
        (self.switches.load(Ordering::Relaxed), seen != NOT_READ)
    }
}

/// The step a track that sleeps after the step `tick` of `lot` until `at` plays first: `at`; in
/// lockstep, the first step of the turn that holds it, which the track plays whole.
#[inline]
fn first_played(lot: &TrackLot, tick: TickIndex, at: TickIndex) -> TickIndex {
    let turn = u64::from(lot.turn_steps);
    let next = tick.0.saturating_add(1);
    if turn == 0 || at.0 <= next {
        return at;
    }
    TickIndex(next.saturating_add((at.0 - next) / turn * turn))
}

/// The bits of `frame.idle.sleep` and `frame.idle.verify`.
#[inline]
const fn switch_bits(sleep: bool, verify: bool) -> u8 {
    (if sleep { SLEEP } else { 0 }) | (if verify { VERIFY } else { 0 })
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;
    use t3dd_base::test_support::Outcome;

    use t3dd_base::{Rate, TickIndex, TrackId};

    use std::sync::Arc;

    use t3dd_command::{CallRequest, CallSource};
    use t3dd_ecs::change::{NodeSet, UnnamedWrites};
    use t3dd_ecs::{SystemId, SystemSetup, system};
    use t3dd_tasks::{ModulePresence, NodeRank};

    use super::{AwakeBy, AwakeSystems, SLEEP, SleepRule, VERIFY};
    use crate::clock::{RateAnchor, SimStep};
    use crate::conductor::{SleepRequest, TrackLot};
    use crate::step::tests::{step_lot, tally, world};
    use crate::step::{BoundaryCommands, STEP_GRAPH};

    /// What the rule of the closing node, sleep on, decides at the last step of `lot`, a step
    /// that wrote nothing.
    fn decided(lot: &mut TrackLot) -> Option<SleepRequest> {
        let rule = SleepRule::new(true, Arc::default(), Box::default());
        rule.switches.store(SLEEP, Ordering::Relaxed);
        rule.after_step(lot, false, true, STEP_GRAPH)
    }

    #[test]
    fn sent_command_keeps_awake() -> Outcome {
        let mut lot = step_lot(world(0)?);
        assert_eq!(decided(&mut lot), Some(SleepRequest::Indefinitely));
        // A system of the step sends a command: the boundary of the next step plays it.
        lot.world.set_lanes(1)?;
        let writer = lot.world.add_writer(SystemId(NodeRank(1)))?;
        lot.world.begin_writes(writer, 1)?;
        lot.world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.send::<tally::calls::AddDigitCommand>(tally::DigitArgs { digit: 1 });
        })?;
        assert_eq!(decided(&mut lot), Some(SleepRequest::Awake));
        Ok(())
    }

    #[test]
    fn a_call_left_in_the_table_keeps_awake() -> Outcome {
        let mut lot = step_lot(world(0)?);
        let track = lot.track();
        let registry = Arc::new(tally::tally_commands());
        // The commands a graph of steps would place at its binding.
        lot.world.insert_resource(BoundaryCommands {
            registry: Arc::clone(&registry),
            reader: tally::TALLY_READER,
        })?;
        lot.boundary.open(track, &mut lot.world, Rate::whole(120))?;
        assert_eq!(decided(&mut lot), Some(SleepRequest::Indefinitely));
        // A call comes to the table of the track after its boundary: the next one plays it.
        let request = CallRequest {
            track: Some(track),
            ..CallRequest::json("tally.digit.add", r#"{"digit": 1}"#)
        };
        let _ = registry.call(&mut CallSource::interface(9), request);
        assert_eq!(decided(&mut lot), Some(SleepRequest::Awake));
        Ok(())
    }

    /// `frame.idle.verify` turned off while the sleep would skip steps: nothing is watched any
    /// more, so that node 10 stops reading the systems that write.
    #[test]
    fn verify_off_stops_the_watch() -> Outcome {
        let mut lot = step_lot(world(0)?);
        let rule = SleepRule::new(true, Arc::default(), Box::default());
        rule.switches.store(SLEEP | VERIFY, Ordering::Relaxed);
        assert_eq!(
            rule.after_step(&mut lot, false, true, STEP_GRAPH),
            Some(SleepRequest::Awake)
        );
        assert!(rule.watching(), "the sleep would skip the steps after");
        rule.switches.store(SLEEP, Ordering::Relaxed);
        assert_eq!(
            rule.after_step(&mut lot, false, true, STEP_GRAPH),
            Some(SleepRequest::Indefinitely)
        );
        assert!(!rule.watching(), "still watched with verify off");
        Ok(())
    }

    /// The step the tests of the causes say: far past the steps of the other tests, so that
    /// their records are found apart.
    const CAUSE_STEP: u64 = 7_000;

    /// Under `frame.idle.verify`, a step the sleep would have skipped that wrote by `unnamed`
    /// alone, at the step `tick`: the records said for it, read from the journal.
    fn said_for(unnamed: UnnamedWrites, tick: u64) -> Outcome<Vec<String>> {
        let mut lot = step_lot(world(0)?);
        lot.unnamed = unnamed;
        let rule = SleepRule::new(true, Arc::default(), Box::default());
        rule.switches.store(SLEEP | VERIFY, Ordering::Relaxed);
        rule.skipped_until.store(tick + 1, Ordering::Relaxed);
        if rule.verify(&lot, TickIndex(tick), true, false) {
            rule.say_writers(&lot, TickIndex(tick));
        }
        t3dd_journal::test_support::settle();
        let step = format!("the step {tick} of the track");
        Ok(
            t3dd_journal::test_support::messages_after(0, Some(crate::CHANNEL))
                .0
                .into_iter()
                .filter(|message| message.contains(&step))
                .collect(),
        )
    }

    /// A step that wrote by a change of the structure alone is said as such, and nothing else.
    #[test]
    fn verify_says_a_change_of_the_structure() -> Outcome {
        let said = said_for(
            UnnamedWrites {
                structure: true,
                ..UnnamedWrites::default()
            },
            CAUSE_STEP,
        )?;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("the structure changed"), "{said:?}");
        Ok(())
    }

    /// A step that wrote by an event ranged alone is said as such, and nothing else.
    #[test]
    fn verify_says_an_event() -> Outcome {
        let said = said_for(
            UnnamedWrites {
                event: true,
                ..UnnamedWrites::default()
            },
            CAUSE_STEP + 1,
        )?;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("an event was ranged"), "{said:?}");
        Ok(())
    }

    /// A step that wrote by a resource of an exclusive node alone is said as such, and nothing
    /// else.
    #[test]
    fn verify_says_a_resource_of_an_exclusive_node() -> Outcome {
        let said = said_for(
            UnnamedWrites {
                exclusive_resource: true,
                ..UnnamedWrites::default()
            },
            CAUSE_STEP + 2,
        )?;
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].contains("a resource of an exclusive node was written"),
            "{said:?}"
        );
        Ok(())
    }

    /// In lockstep, the steps the sleep would skip end at the first step of the turn that holds
    /// the deadline, which an asleep track plays whole.
    #[test]
    fn a_turn_ends_the_skip_at_its_first_step() -> Outcome {
        let mut lot = step_lot(world(0)?);
        lot.turn_steps = 4;
        // After the step 3, the last of a turn: the turns start at 4, 8, 12.
        let tick = TickIndex(3);
        assert_eq!(super::first_played(&lot, tick, TickIndex(10)), TickIndex(8));
        assert_eq!(super::first_played(&lot, tick, TickIndex(8)), TickIndex(8));
        assert_eq!(super::first_played(&lot, tick, TickIndex(4)), TickIndex(4));
        lot.turn_steps = 0;
        assert_eq!(
            super::first_played(&lot, tick, TickIndex(10)),
            TickIndex(10)
        );
        Ok(())
    }

    #[system(module = "one", always)]
    fn first() {}

    #[system(module = "one", always)]
    fn second() {}

    #[system(module = "two", always)]
    fn alone() {}

    /// The switches and the suspensions of the systems that keep a track awake: a module holds it
    /// while one of its systems runs, what `frame.status` says follows each change, a switch that
    /// changes nothing counts once, and neither a change nor the reading of the end of a lot
    /// allocates.
    #[test]
    fn a_switch_takes_a_system_out_of_what_keeps_awake() -> Outcome {
        let world = world(0)?;
        let mut awake = AwakeSystems::default();
        let presence = ModulePresence::new_absent();
        presence.set_present();
        let decls = [
            (&FIRST, Some(&presence)),
            (&SECOND, Some(&presence)),
            (&ALONE, None),
        ];
        for (rank, (decl, presence)) in (0..).zip(decls) {
            let setup = SystemSetup::new(world.id(), world.types(), NodeRank(rank));
            awake.note(&decl.build_for(&setup)?, NodeRank(rank), presence);
        }
        // A second pass of the system of the core.
        let setup = SystemSetup::new(world.id(), world.types(), NodeRank(3));
        awake.note(&ALONE.build_for(&setup)?, NodeRank(3), None);
        let mut by = AwakeBy::default();
        let mut read = || {
            let present = awake.present();
            awake.fill(&mut by, present);
            (present, by.count)
        };
        let mut seen = [(0, 0); 10];
        let counted = t3dd_base::test_support::allocations_of!(|| {
            seen[0] = read();
            awake.switch("one.first", false);
            awake.switch("one.first", false);
            seen[1] = read();
            awake.switch("two.alone", false);
            seen[2] = read();
            awake.switch("one.second", false);
            seen[3] = read();
            awake.switch("one.first", true);
            awake.switch("one.first", true);
            seen[4] = read();
            awake.switch("one.first", false);
            seen[5] = read();
            awake.switch("one.unknown", true);
            seen[6] = read();
            // Suspended while it is off, then on: it runs again once neither holds.
            awake.suspend(&|rank| rank == NodeRank(0));
            awake.switch("one.first", true);
            seen[7] = read();
            awake.suspend(&|_| false);
            seen[8] = read();
            // One pass of two suspended: the other runs still.
            awake.suspend(&|rank| rank == NodeRank(2));
            awake.switch("two.alone", true);
            seen[9] = read();
        });
        assert_eq!(counted, 0);
        assert_eq!(
            seen,
            [
                (3, 3),
                (3, 2),
                (2, 1),
                (0, 0),
                (2, 1),
                (0, 0),
                (0, 0),
                (0, 0),
                (2, 1),
                (3, 2)
            ]
        );
        Ok(())
    }

    #[system(module = "one")]
    fn on_change() {}

    /// What came in since the last look: a graph just assembled, then a module each time it comes,
    /// never one that stays or goes; a system woken by a change alone counts, and the reading
    /// allocates nothing.
    #[test]
    fn a_look_says_once_what_came_in() -> Outcome {
        let world = world(0)?;
        let presence = ModulePresence::new_absent();
        let module = assembled(&world, &presence, &[&ON_CHANGE])?;
        assert_eq!(module.present(), 0, "it keeps nothing awake");
        let mut seen = [true; 6];
        let counted = t3dd_base::test_support::allocations_of!(|| {
            seen[0] = module.came_in();
            presence.set_present();
            seen[1] = module.came_in();
            seen[2] = module.came_in();
            presence.set_absent();
            seen[3] = module.came_in();
            presence.set_present();
            seen[4] = module.came_in();
            seen[5] = module.came_in();
        });
        assert_eq!(counted, 0);
        assert_eq!(seen, [false, true, false, false, true, false]);
        let mut core = AwakeSystems::default();
        let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0));
        core.note(&ON_CHANGE.build_for(&setup)?, NodeRank(0), None);
        assert_eq!([core.came_in(), core.came_in()], [true, false]);
        Ok(())
    }

    /// The systems `decls` of a graph just assembled for `world`, of the module `presence` tells
    /// of.
    fn assembled(
        world: &t3dd_ecs::World,
        presence: &ModulePresence,
        decls: &[&'static t3dd_ecs::SystemDecl],
    ) -> Outcome<AwakeSystems> {
        let mut awake = AwakeSystems::default();
        for (rank, decl) in (0..).zip(decls) {
            let setup = SystemSetup::new(world.id(), world.types(), NodeRank(rank));
            awake.note(&decl.build_for(&setup)?, NodeRank(rank), Some(presence));
        }
        Ok(awake)
    }

    /// What `frame.status` says keeps a track awake, taken again under a new graph of other
    /// systems of the same modules, each graph switched off and on `switched` times before its
    /// first step: the names are those of the new graph.
    fn a_new_graph_names_its_own_systems(switched: u32) -> Outcome {
        let world = world(0)?;
        let presence = ModulePresence::new_absent();
        presence.set_present();
        let before = assembled(&world, &presence, &[&FIRST])?;
        let after = assembled(&world, &presence, &[&SECOND])?;
        for _ in 0..switched {
            for on in [false, true] {
                before.switch("one.first", on);
                after.switch("one.second", on);
            }
        }
        let names = |awake: &AwakeSystems, by: &mut AwakeBy| {
            awake.fill(by, awake.present());
            (by.count, by.names[0])
        };
        let mut by = AwakeBy::default();
        let first = names(&before, &mut by);
        let expected = names(&after, &mut AwakeBy::default());
        assert_ne!(first, expected);
        assert_eq!(names(&after, &mut by), expected);
        Ok(())
    }

    /// Fault caught: the names of the graph before, kept.
    #[test]
    fn a_new_graph_of_the_same_modules_names_its_own_systems() -> Outcome {
        a_new_graph_names_its_own_systems(0)
    }

    /// Fault caught: the names of the graph before, kept when the count of the changes, which
    /// starts again at each graph, comes back to what it was: switches made in pause.
    #[test]
    fn a_new_graph_switched_as_the_one_before_names_its_own_systems() -> Outcome {
        a_new_graph_names_its_own_systems(1)
    }

    /// The steps the rule decides in the window counted.
    const ROUNDS: u64 = 1_000;

    /// The rule of the closing node allocates nothing in a steady state, `frame.idle.verify`
    /// on: the comparison of the version of the settings at each step, the decision at the
    /// last step of a lot, the steps the sleep would skip watched, and the one that wrote said
    /// with the system that wrote there, by its name.
    #[test]
    fn the_closing_rule_allocates_nothing() -> Outcome {
        let rate = Rate::whole(120);
        let mut lot = TrackLot::new(
            TrackId::MAIN,
            world(0)?,
            crate::step::TrackBoundary::new(crate::conductor::FrameSettings::default().track_clock),
            RateAnchor::at_birth(rate),
            SimStep::of_rate(rate),
            1,
        );
        let names: Box<[&'static str]> = Box::new(["node.one", "node.two", "node.three"]);
        let rule = SleepRule::new(true, Arc::default(), names);
        rule.switches.store(SLEEP | VERIFY, Ordering::Relaxed);
        lot.writers = NodeSet::for_graph(STEP_GRAPH, 3);
        let _ = lot.writers.insert(NodeRank(1));
        // Off the count: the first reading of the copy, and the first step said, whose record
        // makes the ring of this thread.
        let _ = rule.after_step(&mut lot, false, true, STEP_GRAPH);
        lot.plan.first = TickIndex(1);
        let _ = rule.after_step(&mut lot, true, true, STEP_GRAPH);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for tick in 2..ROUNDS {
                lot.plan.first = TickIndex(tick);
                // An earlier step of a lot, then its last: one in two writes, and is said.
                let _ = rule.after_step(&mut lot, false, false, STEP_GRAPH);
                let _ = rule.after_step(&mut lot, tick % 2 == 1, true, STEP_GRAPH);
            }
        });
        assert_eq!(counted, 0);
        Ok(())
    }
}
