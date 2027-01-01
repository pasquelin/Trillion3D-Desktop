//! The systems of a track, read and switched by the commands `system.*`
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.1): the table
//! of the systems of its graphs (`StepSystems`), a resource of its world, then what the commands
//! answer and do. The declarations are those of the set of the loop (`declared.rs`), the one set
//! a host with a conductor registers.
//!
//! - **Made off the frame.** The compiler of the graph gathers the systems (`GraphSystems`); the
//!   binding of the graph moves them into the table, never copied. Nothing here runs at a step.
//! - **Switched by their names.** The table keeps the names switched off, its room reserved when
//!   it is made: switching allocates nothing. A new graph takes the names of the one before it
//!   that it still has, and the conductor switches their nodes off when it installs it, before
//!   its first run. Until then the systems of the graph before stay in the table: a graph the
//!   scheduler refuses leaves them as they were.
//! - **Off, a system costs nothing.** A switch also tells the sleep of the track: neither the
//!   policy of a system switched off nor its deadline keeps the track awake (`crate::idle`).
//! - **Joined by the rank.** The runs, the skips and the times are the scheduler's, read by the
//!   rank of each node when a command asks.

use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, NAME_MAX_BYTES, TickIndex, TrackId, message};
use t3dd_collections::name_head;
use t3dd_command::settings::bounds::LIST_LIMIT_MAX_MOST;
use t3dd_command::{
    CommandError, ControlCtx, InvocationId, ObserveCtx, Plan, Registry, TopicDecl, WorldRead,
    codes, published,
};
use t3dd_ecs::query::AccessMode;
use t3dd_ecs::{
    AccessKey, Activation, EcsError, FrozenTypes, GraphSystems, StorageShare, SystemOrder,
    SystemView, World, conflicts,
};
use t3dd_tasks::{GraphError, GraphSlot, NodeReading, Scheduler, SchedulerHandle};

use super::declared::{SYSTEM_DISABLED, SYSTEM_ENABLED};
use super::{SystemDescribeCommand, SystemListCommand};
use crate::idle::AwakeSystems;
use crate::step::codes::{SYSTEM_SWITCH_DIVERGES, UNKNOWN_SYSTEM};
use crate::step::{PhaseName, STEP_GRAPH};

/// Read from `t3dd_base::NAME_MAX_BYTES`: the longest name of a system or of a module in an
/// argument.
const NAME_TEXT_MAX: u32 = t3dd_base::exact_u32_of_usize(NAME_MAX_BYTES);

/// Read from `t3dd_command::settings::bounds::LIST_LIMIT_MAX_MOST`: the longest page of a list.
const PAGE_MAX: u32 = LIST_LIMIT_MAX_MOST;

/// Fixed (format): the state of a system that runs when its policy says so.
const STATE_ON: &str = "on";
/// Fixed (format): the state of a system switched off.
const STATE_OFF: &str = "off";
/// Fixed (format): the state of a system suspended after a panic, and not switched off.
const STATE_SUSPENDED: &str = "suspended";

/// Fixed (format): the kind of a node that runs alone, as `Scheduler::graph_nodes` says it.
const EXCLUSIVE: &str = "exclusive";

// ----- the table -----------------------------------------------------------------------------

/// The systems of the graphs a world is bound to, and the names of those switched off: placed at
/// the binding of a graph, in a world that declares the resources of the step.
#[derive(Default)]
pub struct StepSystems {
    /// Two of a same graph from the binding of a new one to its installation: the one in force,
    /// then the one that waits.
    graphs: Vec<SystemsOfGraph>,
    /// The names switched off, each of a system of `graphs`: its room holds them all.
    switched_off: Vec<&'static str>,
}

/// The systems of one graph.
struct SystemsOfGraph {
    /// The graph among those the world prepares.
    graph: t3dd_ecs::GraphSlot,
    /// Its place in the scheduler, `None` from its binding to its installation, and once its
    /// place was emptied.
    installed: Option<GraphSlot>,
    systems: GraphSystems,
    /// Those that keep the track awake, shared with the closing node of the graph.
    awake: Arc<AwakeSystems>,
    /// The names of what each system writes, in the order of `GraphSystems::systems`.
    writes: Vec<Vec<&'static str>>,
}

impl SystemsOfGraph {
    /// The names of its systems, those left out of the graph last.
    fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.systems
            .systems()
            .map(|system| system.name())
            .chain(self.systems.left_out())
    }

    /// The system `name`, switched in the scheduler, holds the sleep of the track no more (`on`
    /// false), or as before: its policy and its deadline. Allocates nothing.
    fn switch_sleep(&self, name: &str, on: bool) {
        self.awake.switch(name, on);
        self.systems.switch_deadline(name, on);
    }
}

/// Why a system was not switched.
#[derive(Debug)]
pub enum SwitchRefused {
    /// No system of the track has this name; a node of the template is none.
    Unknown,
    /// The system is predicted, or of the authority, and the world runs with another one that
    /// must play the same steps.
    Diverges,
    /// The graph bound last is not installed, or the place of the graph is emptied.
    NotInstalled,
    /// The scheduler refused; nothing changed.
    Scheduler(GraphError),
}

impl StepSystems {
    /// Places in `world` the systems of the graph `graph` just bound to it, which wait for its
    /// installation, with those that keep the track awake (`awake`): those in force stay until
    /// then, those that waited go. A world that does not
    /// declare the resources of the step takes none. Off the frame.
    pub(crate) fn place(
        world: &mut World,
        graph: t3dd_ecs::GraphSlot,
        systems: GraphSystems,
        awake: Arc<AwakeSystems>,
    ) {
        if world.types().resources().key_of::<Self>().is_none() {
            return;
        }
        let writes = systems
            .systems()
            .map(|system| written_names(&system, world.types()))
            .collect();
        // The resource is declared, the world out of a step: neither access can fail.
        let before = world
            .remove_resource::<Self>()
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut graphs = before.graphs;
        graphs.retain(|of| of.graph != graph || of.installed.is_some());
        graphs.push(SystemsOfGraph {
            graph,
            installed: None,
            systems,
            awake,
            writes,
        });
        let mut table = Self {
            switched_off: Vec::with_capacity(graphs.iter().map(|of| of.names().count()).sum()),
            graphs,
        };
        table.switched_off.extend(before.switched_off);
        table.forget_names_gone();
        let _ = world.insert_resource(table);
    }

    /// The graph `graph` of `world` is installed in `slot`: its systems switched off are so
    /// there too, before its first run. The systems of the graph before come back, for the caller
    /// to let go. Allocates nothing.
    pub(crate) fn installed(
        world: &mut World,
        scheduler: &Scheduler,
        graph: t3dd_ecs::GraphSlot,
        slot: GraphSlot,
    ) -> Option<impl Send + use<>> {
        // A world that does not declare the resources of the step has no table.
        let mut table = world.resource_mut::<Self>().ok()?;
        let table = &mut *table;
        let waits = table.waiting(graph)?;
        table.graphs[waits].installed = Some(slot);
        let before = table
            .graphs
            .iter()
            .enumerate()
            .position(|(at, of)| at != waits && of.graph == graph)
            .map(|before| table.graphs.remove(before));
        table.forget_names_gone();
        let of = table.graphs.iter().find(|of| of.graph == graph)?;
        for system in of.systems.systems() {
            if !table.switched_off.contains(&system.name()) {
                continue;
            }
            if let Err(error) = scheduler.switch_system(slot, system.rank(), false) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the system {} runs again in the new graph: the scheduler refused to switch it off ({})",
                    system.name(),
                    error.code().as_str()
                );
            } else {
                of.switch_sleep(system.name(), false);
            }
        }
        before
    }

    /// Whether the graph of steps installed in `world` holds systems that came in since the last
    /// look (`AwakeSystems::came_in`): after a lot of service that installed the graph, or switched
    /// on a module that has a system in it.
    pub(crate) fn came_in(world: &World) -> bool {
        world.resource::<Self>().is_ok_and(|table| {
            table
                .graphs
                .iter()
                .any(|of| of.graph == STEP_GRAPH && of.installed.is_some() && of.awake.came_in())
        })
    }

    /// The scheduler refused the graph of steps bound last to `world`, and the graph before
    /// stays: its systems are again the only ones.
    pub(crate) fn refused(world: &mut World) {
        if let Ok(mut table) = world.resource_mut::<Self>()
            && let Some(waits) = table.waiting(STEP_GRAPH)
        {
            table.graphs.remove(waits);
            table.forget_names_gone();
        }
    }

    /// The slot of the graph of steps of `world` is emptied, for a graph of another mode of
    /// authority: nothing switches until that one is installed.
    pub(crate) fn emptied(world: &mut World) {
        if let Ok(mut table) = world.resource_mut::<Self>() {
            for of in table.graphs.iter_mut().filter(|of| of.graph == STEP_GRAPH) {
                of.installed = None;
            }
        }
    }

    /// The systems of the graphs that play steps again leave the table: the graphs leave their
    /// places.
    #[cfg(feature = "rollback")]
    pub(crate) fn forget_replay(world: &mut World) {
        if let Ok(mut table) = world.resource_mut::<Self>() {
            table.graphs.retain(|of| of.graph == STEP_GRAPH);
        }
    }

    /// The place of the graph `graph` that waits for its installation: the last bound.
    fn waiting(&self, graph: t3dd_ecs::GraphSlot) -> Option<usize> {
        self.graphs
            .iter()
            .rposition(|of| of.graph == graph && of.installed.is_none())
    }

    /// Takes out of the names switched off those no graph has any more; the others are kept as
    /// the last graph that has them writes them.
    fn forget_names_gone(&mut self) {
        let Self {
            graphs,
            switched_off,
        } = self;
        switched_off.retain_mut(|off| {
            let known = graphs
                .iter()
                .rev()
                .flat_map(SystemsOfGraph::names)
                .find(|known| known == off);
            known.inspect(|known| *off = known).is_some()
        });
    }

    /// The graphs a reading tells of: those installed, and one that waits only when no other of
    /// the same graph is.
    fn read(&self) -> impl Iterator<Item = &SystemsOfGraph> {
        self.graphs.iter().filter(|of| {
            of.installed.is_some()
                || !self
                    .graphs
                    .iter()
                    .any(|other| other.graph == of.graph && other.installed.is_some())
        })
    }

    /// Whether the system `name` is switched off.
    pub fn is_switched_off(&self, name: &str) -> bool {
        self.switched_off.contains(&name)
    }

    /// Whether switching the system `name` is allowed in a world that carries the mark of a
    /// running pair or not (`paired`): its name, as its declaration writes it.
    ///
    /// # Errors
    ///
    /// `SwitchRefused`, but `Scheduler`.
    pub fn check(&self, name: &str, paired: bool) -> Result<&'static str, SwitchRefused> {
        let name = self.name_of(name).ok_or(SwitchRefused::Unknown)?;
        // A graph beside that of the steps replays them: the track predicts.
        let paired = paired || self.graphs.iter().any(|of| of.graph != STEP_GRAPH);
        if paired && self.shared_by_the_pair(name) {
            return Err(SwitchRefused::Diverges);
        }
        if self.graphs.iter().any(|of| of.installed.is_none()) {
            return Err(SwitchRefused::NotInstalled);
        }
        Ok(name)
    }

    /// Switches the system `name` on or off in every graph of its track, from their next run, in a
    /// world that carries the mark of a running pair or not (`paired`); whether its state
    /// changed. Allocates nothing.
    ///
    /// # Errors
    ///
    /// `SwitchRefused`: nothing changed.
    pub fn switch(
        &mut self,
        scheduler: &Scheduler,
        name: &str,
        on: bool,
        paired: bool,
    ) -> Result<bool, SwitchRefused> {
        let name = self.check(name, paired)?;
        let was_off = self.is_switched_off(name);
        let mut changed = was_off == on;
        if let Err(error) = self.switch_nodes(scheduler, name, on, &mut changed) {
            // The nodes already switched go back to what the table says.
            let _ = self.switch_nodes(scheduler, name, !was_off, &mut false);
            return Err(SwitchRefused::Scheduler(error));
        }
        for of in &self.graphs {
            of.switch_sleep(name, on);
        }
        if on {
            self.switched_off.retain(|off| *off != name);
        } else if !was_off {
            self.switched_off.push(name);
        }
        Ok(changed)
    }

    /// Switches every node of the system `name`, `changed` set when one was not so.
    fn switch_nodes(
        &self,
        scheduler: &Scheduler,
        name: &str,
        on: bool,
        changed: &mut bool,
    ) -> Result<(), GraphError> {
        for of in &self.graphs {
            let Some(slot) = of.installed else { continue };
            for system in of.systems.systems().filter(|system| system.name() == name) {
                *changed |= scheduler.switch_system(slot, system.rank(), on)?;
            }
        }
        Ok(())
    }

    /// The name of the system `name`, as its declaration writes it.
    fn name_of(&self, name: &str) -> Option<&'static str> {
        self.graphs
            .iter()
            .flat_map(SystemsOfGraph::names)
            .find(|known| *known == name)
    }

    /// Whether the two worlds of a pair must both run the system `name`: it is predicted, or of
    /// the authority.
    fn shared_by_the_pair(&self, name: &str) -> bool {
        self.graphs.iter().any(|of| {
            of.systems.left_out().any(|left| left == name)
                || of.systems.systems().any(|system| {
                    system.name() == name && (system.classes().predicted || system.authority_only())
                })
        })
    }

    /// The systems of the phase of `name` that a constraint of order places right after it, in
    /// the order of their ranks.
    fn followers(&self, name: &str) -> Vec<&'static str> {
        let mut found = Vec::new();
        for of in self.read() {
            for system in of.systems.systems().filter(|system| system.name() == name) {
                note_new(
                    &mut found,
                    in_phase_of(of, &system).filter(|other| follows(other, &system)),
                );
            }
        }
        found
    }
}

/// The systems of the phase of `system` in its graph, but itself.
fn in_phase_of<'a>(
    of: &'a SystemsOfGraph,
    system: &SystemView<'a>,
) -> impl Iterator<Item = SystemView<'a>> + use<'a> {
    let (name, phase) = (system.name(), PhaseName::of_system(system.phase()));
    of.systems
        .systems()
        .filter(move |other| other.name() != name && PhaseName::of_system(other.phase()) == phase)
}

/// Whether a constraint of `later` or of `earlier` places `later` after `earlier`. A constraint
/// names a system, or a module for each of its systems.
fn follows(later: &SystemView<'_>, earlier: &SystemView<'_>) -> bool {
    let names = |aim: &str, system: &SystemView<'_>| aim == system.name() || aim == system.module();
    later
        .order()
        .iter()
        .any(|order| matches!(order, SystemOrder::After(aim) if names(aim, earlier)))
        || earlier
            .order()
            .iter()
            .any(|order| matches!(order, SystemOrder::Before(aim) if names(aim, later)))
}

/// Adds to `found` the name of each of `systems` it does not have: a system in passes has a node
/// per pass.
fn note_new<'a>(found: &mut Vec<&'static str>, systems: impl Iterator<Item = SystemView<'a>>) {
    for system in systems {
        if !found.contains(&system.name()) {
            found.push(system.name());
        }
    }
}

/// The names of the types and resources `system` writes.
fn written_names(system: &SystemView<'_>, types: &FrozenTypes) -> Vec<&'static str> {
    let mut names = Vec::new();
    for access in system.accesses().iter() {
        if access.mode != AccessMode::Write {
            continue;
        }
        let name = match access.key {
            AccessKey::Component(key) => types.decl(key).ok().map(|decl| decl.desc.stable_name),
            AccessKey::Resource(key) => types
                .resources()
                .decl(key)
                .map(|decl| decl.desc.stable_name),
            _ => None,
        };
        if let Some(name) = name
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

// ----- the forms -----------------------------------------------------------------------------

/// The arguments of `system.list`.
#[t3dd_command::command_args]
#[reflect(name = "system.list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemListArgs {
    /// Only the systems of this module; every module when absent.
    #[reflect(length(1..=NAME_TEXT_MAX))]
    pub module: Option<String>,
    /// Only the systems of this phase of the step; every phase when absent.
    #[reflect(pattern = "^(simulate|react|publish|send)$")]
    pub phase: Option<String>,
    /// The rows of the page at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(systems)")]
    pub limit: u32,
    /// Where the page starts: the `next` of the page before; the first page when absent.
    pub cursor: Option<u64>,
}

/// One system of a track; a system compiled in passes has a row per pass.
#[t3dd_command::command_result]
#[reflect(name = "system.row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemRow {
    /// Its stable name.
    #[reflect(trusted)]
    pub name: String,
    /// The module that owns it.
    #[reflect(trusted)]
    pub module: String,
    /// `on`, `off` (switched off) or `suspended` (after a panic, `task.system.resume` runs it
    /// again).
    #[reflect(trusted)]
    pub state: String,
    /// Whether the graph holds it: false for a system of the authority in a world whose authority
    /// is elsewhere, of which only the name, the module and the state are known.
    pub in_graph: bool,
    /// The place of its graph in the scheduler, the number before the `v` of the slots
    /// `task.graph.list` gives; none while the graph is not installed.
    pub graph: Option<u32>,
    /// Its rank in its graph.
    pub rank: Option<u32>,
    /// The phase of the step it runs in.
    #[reflect(trusted)]
    pub phase: Option<String>,
    /// Its family of systems.
    #[reflect(trusted)]
    pub family: Option<String>,
    /// What wakes it: `on_change`, `every_step`, `at_deadline` or `always`.
    #[reflect(trusted)]
    pub policy: Option<String>,
    /// Whether a client that predicts plays it.
    pub predicted: bool,
    /// Whether it is local to each machine.
    pub cosmetic: bool,
    /// Whether it writes only what is deduced from other types.
    pub derived: bool,
    /// Whether only the world that holds the authority runs it.
    pub authority_only: bool,
    /// The steps it ran in.
    pub runs: Option<u64>,
    /// The steps it had nothing to do in, or was off or suspended.
    pub skips: Option<u64>,
    /// The time of all its runs, when `task.node_timing` is on.
    #[reflect(unit = "ns")]
    pub total_ns: Option<u64>,
    /// The time of its last run, when `task.node_timing` is on.
    #[reflect(unit = "ns")]
    pub last_run_ns: Option<u64>,
    /// The version of the world at its last plan; none before the first.
    pub last_plan_version: Option<u64>,
}

/// A page of the systems of a track.
#[t3dd_command::command_result]
#[reflect(name = "system.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemList {
    /// The systems, in the order of their ranks; those left out of the graph last.
    pub systems: Vec<SystemRow>,
    /// Whether more systems follow the page.
    pub more: bool,
    /// The cursor of the next page; none on the last.
    pub next: Option<u64>,
}

/// The system a command names.
#[t3dd_command::command_args]
#[reflect(name = "system.name_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemArgs {
    /// Its stable name, as `system.list` gives it.
    #[reflect(length(1..=NAME_TEXT_MAX))]
    pub name: String,
}

/// What a system is, what it orders and what it conflicts with.
#[t3dd_command::command_result]
#[reflect(name = "system.describe_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemDescription {
    /// Its nodes: one, or one per pass.
    pub nodes: Vec<SystemRow>,
    /// The types and resources it writes; empty for an exclusive system, which may write all.
    #[reflect(trusted)]
    pub writes: Vec<String>,
    /// The systems or modules its declaration says it runs after.
    #[reflect(trusted)]
    pub after: Vec<String>,
    /// The systems or modules its declaration says it runs before.
    #[reflect(trusted)]
    pub before: Vec<String>,
    /// The systems of its phase that a constraint places after it, its own or theirs.
    #[reflect(trusted)]
    pub followers: Vec<String>,
    /// The systems of its phase that never run at the same time as it: one writes what the other
    /// reads or writes, or runs alone.
    #[reflect(trusted)]
    pub conflicts: Vec<String>,
}

/// What `system.enable` or `system.disable` did.
#[t3dd_command::command_result]
#[reflect(name = "system.switch_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemSwitched {
    /// Its state now: `on`, `off`, or `suspended` for a system switched on that a panic suspended.
    #[reflect(trusted)]
    pub state: String,
    /// Whether the call changed it.
    pub changed: bool,
    /// The systems of its phase that a constraint places after it: they run without it when it
    /// is off.
    #[reflect(trusted)]
    pub followers: Vec<String>,
}

// ----- the commands --------------------------------------------------------------------------

/// `system.list`.
pub(super) fn list(
    args: &SystemListArgs,
    ctx: &ObserveCtx<'_>,
) -> Result<SystemList, CommandError> {
    let limit = usize::try_from(ctx.registry().page_limit(args.limit)).unwrap_or(usize::MAX);
    // A cursor past every row gives an empty page.
    let start = usize::try_from(args.cursor.unwrap_or(0)).unwrap_or(usize::MAX);
    on_table(ctx.world(), |table| {
        let mut result = SystemList::default();
        let mut place = 0_usize;
        for of in table.read() {
            let readings = Readings::of(of, ctx.registry())?;
            let placed = of.systems.systems().map(Listed::Placed);
            for system in placed.chain(of.systems.left_out().map(Listed::LeftOut)) {
                let at = place;
                place += 1;
                if at < start || !system.kept_by(args) {
                    continue;
                }
                if result.systems.len() == limit {
                    result.more = true;
                    result.next = Some(at as u64);
                    return Ok(result);
                }
                result.systems.push(match system {
                    Listed::Placed(system) => row(&system, &readings, table),
                    Listed::LeftOut(name) => left_out_row(name, table),
                });
            }
        }
        Ok(result)
    })?
}

/// A system of a graph, or the name of one left out of it.
enum Listed<'a> {
    Placed(SystemView<'a>),
    LeftOut(&'static str),
}

impl Listed<'_> {
    /// Whether the filters of `args` keep it. The phase of a system left out is not known: a
    /// filter by phase never keeps it.
    fn kept_by(&self, args: &SystemListArgs) -> bool {
        let (module, phase) = match self {
            Self::Placed(system) => (system.module(), phase_name(system)),
            Self::LeftOut(name) => (module_of(name), None),
        };
        args.module.as_deref().is_none_or(|asked| asked == module)
            && args
                .phase
                .as_deref()
                .is_none_or(|asked| Some(asked) == phase)
    }
}

/// `system.describe`.
pub(super) fn describe(
    args: &SystemArgs,
    ctx: &ObserveCtx<'_>,
) -> Result<SystemDescription, CommandError> {
    on_table(ctx.world(), |table| {
        if table.name_of(&args.name).is_none() {
            return Err(refused(&SwitchRefused::Unknown, &args.name));
        }
        let mut result = SystemDescription {
            followers: texts(&table.followers(&args.name)),
            ..SystemDescription::default()
        };
        let mut conflicting = Vec::new();
        for of in table.read() {
            let readings = Readings::of(of, ctx.registry())?;
            for (system, writes) in of.systems.systems().zip(&of.writes) {
                if system.name() != args.name {
                    continue;
                }
                result.nodes.push(row(&system, &readings, table));
                let alone = readings.runs_alone(&system);
                note_new(
                    &mut conflicting,
                    in_phase_of(of, &system).filter(|other| {
                        alone
                            || readings.runs_alone(other)
                            || conflicts(system.accesses(), other.accesses())
                    }),
                );
                // The same for each of its passes and graphs.
                if result.nodes.len() == 1 {
                    result.writes = texts(writes);
                    for order in system.order() {
                        match order {
                            SystemOrder::After(aim) => result.after.push((*aim).to_owned()),
                            SystemOrder::Before(aim) => result.before.push((*aim).to_owned()),
                        }
                    }
                }
            }
            if of.systems.left_out().any(|name| name == args.name) {
                result.nodes.push(left_out_row(&args.name, table));
            }
        }
        result.conflicts = texts(&conflicting);
        Ok(result)
    })?
}

/// `system.enable` (`on`) and `system.disable`.
pub(super) fn switch(
    args: &SystemArgs,
    ctx: &mut ControlCtx<'_>,
    on: bool,
) -> Result<SystemSwitched, CommandError> {
    let registry = ctx.registry();
    let site = ctx.site();
    let (track, tick, by) = (site.track(), site.tick(), site.invocation());
    let world = ctx
        .world()?
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or_else(no_table)?;
    let paired = world.pair_running();
    let scheduler = scheduler_of(registry)?;
    let mut table = world
        .resource_mut::<StepSystems>()
        .map_err(|error| unread(&error))?;
    let changed = table
        .switch(&scheduler, &args.name, on, paired)
        .map_err(|error| refused(&error, &args.name))?;
    if changed {
        emit(registry, (track, tick, by), &table, &args.name, on);
    }
    let state = if on && table.is_suspended(&scheduler, &args.name) {
        STATE_SUSPENDED
    } else if on {
        STATE_ON
    } else {
        STATE_OFF
    };
    Ok(SystemSwitched {
        state: state.to_owned(),
        changed,
        followers: texts(&table.followers(&args.name)),
    })
}

/// The plan of `system.enable` (`on`) and `system.disable`.
pub(super) fn switch_plan(
    args: &SystemArgs,
    ctx: &ObserveCtx<'_>,
    on: bool,
) -> Result<Plan, CommandError> {
    let paired = pair_running(ctx.world());
    on_table(ctx.world(), |table| {
        table
            .check(&args.name, paired)
            .map_err(|error| refused(&error, &args.name))?;
        let word = if on { STATE_ON } else { STATE_OFF };
        let summary = if table.is_switched_off(&args.name) == on {
            format!(
                "the system {} would be {word} from the next step",
                args.name
            )
        } else {
            format!("the system {} is {word} already", args.name)
        };
        Ok(Plan {
            summary,
            ..Plan::default()
        })
    })?
}

impl StepSystems {
    /// Whether a node of the system `name` is suspended after a panic: not said of a graph the
    /// scheduler does not read, the switch being done. It allocates: read for the answer of a
    /// call only.
    fn is_suspended(&self, scheduler: &Scheduler, name: &str) -> bool {
        self.graphs
            .iter()
            .filter_map(|of| scheduler.graph_nodes(of.installed?).ok())
            .flatten()
            .any(|node| node.name == name && node.activity.suspended)
    }
}

/// Tells that the system `name` was switched, for the call `at`.
fn emit(
    registry: &Registry,
    (track, tick, by): (TrackId, TickIndex, InvocationId),
    table: &StepSystems,
    name: &str,
    on: bool,
) {
    let topic: &TopicDecl = if on {
        &SYSTEM_ENABLED
    } else {
        &SYSTEM_DISABLED
    };
    let module = table
        .graphs
        .iter()
        .flat_map(|of| of.systems.systems())
        .find(|system| system.name() == name)
        .map_or(module_of(name), |system| system.module());
    if let Some(topic) = registry.topic(topic.name) {
        registry.emit(
            topic,
            track,
            tick,
            by,
            [name_head(name), name_head(module), 0, 0, 0, 0],
        );
    }
}

/// What the scheduler reads of the nodes of a graph, by their ranks: nothing while the graph is
/// not installed, or in a host that published no scheduler.
struct Readings {
    slot: Option<GraphSlot>,
    nodes: Vec<NodeReading>,
}

impl Readings {
    /// The readings of the nodes of `of`.
    fn of(of: &SystemsOfGraph, registry: &Registry) -> Result<Self, CommandError> {
        let Some(slot) = of.installed else {
            return Ok(Self {
                slot: None,
                nodes: Vec::new(),
            });
        };
        let nodes = scheduler_of(registry)?
            .graph_nodes(slot)
            .map_err(|error| graph_refused(&error))?;
        Ok(Self {
            slot: Some(slot),
            nodes,
        })
    }

    /// The reading of the node of `system`.
    fn node(&self, system: &SystemView<'_>) -> Option<&NodeReading> {
        self.nodes.get(usize::try_from(system.rank().0).ok()?)
    }

    /// Whether `system` runs alone, nothing else at the same time.
    fn runs_alone(&self, system: &SystemView<'_>) -> bool {
        self.node(system).is_some_and(|node| node.kind == EXCLUSIVE)
    }
}

/// The row of `system`, joined with the reading of its node.
fn row(system: &SystemView<'_>, readings: &Readings, table: &StepSystems) -> SystemRow {
    let node = readings.node(system);
    let activity = node.map(|node| node.activity);
    let off = activity.map_or_else(
        || table.is_switched_off(system.name()),
        |activity| activity.switched_off,
    );
    let state = if off {
        STATE_OFF
    } else if activity.is_some_and(|activity| activity.suspended) {
        STATE_SUSPENDED
    } else {
        STATE_ON
    };
    let classes = system.classes();
    SystemRow {
        name: system.name().to_owned(),
        module: system.module().to_owned(),
        state: state.to_owned(),
        in_graph: true,
        graph: readings.slot.map(GraphSlot::index),
        rank: Some(system.rank().0),
        phase: phase_name(system).map(str::to_owned),
        family: system.family().map(str::to_owned),
        policy: Some(policy(system.activation()).to_owned()),
        predicted: classes.predicted,
        cosmetic: classes.cosmetic,
        derived: classes.derived,
        authority_only: system.authority_only(),
        runs: activity.map(|activity| activity.runs),
        skips: activity.map(|activity| activity.skips),
        total_ns: activity.and_then(|activity| activity.total_ns),
        last_run_ns: activity.and_then(|activity| activity.last_run_ns),
        last_plan_version: system.last_plan_version().map(|version| version.0),
    }
}

/// The row of the system `name`, of the authority, left out of the graph.
fn left_out_row(name: &str, table: &StepSystems) -> SystemRow {
    let off = table.is_switched_off(name);
    SystemRow {
        name: name.to_owned(),
        module: module_of(name).to_owned(),
        state: if off { STATE_OFF } else { STATE_ON }.to_owned(),
        authority_only: true,
        ..SystemRow::default()
    }
}

/// The module of the system `name`: a stable name starts with it, then a dot.
fn module_of(name: &str) -> &str {
    name.split_once('.').map_or(name, |(module, _)| module)
}

/// The name of the phase of `system`.
fn phase_name(system: &SystemView<'_>) -> Option<&'static str> {
    PhaseName::of_system(system.phase()).map(PhaseName::name)
}

/// The word of the policy `activation`.
const fn policy(activation: Activation) -> &'static str {
    match activation {
        Activation::OnChange => "on_change",
        Activation::EveryStep => "every_step",
        Activation::AtDeadline => "at_deadline",
        Activation::Always => "always",
    }
}

/// The texts of `names`.
fn texts(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

// ----- the world and the scheduler of a call ---------------------------------------------------

/// Reads the table of the world of a call: the world at node 1, the share of its storage at
/// node 2.
fn on_table<R>(
    world: Option<&dyn WorldRead>,
    read: impl FnOnce(&StepSystems) -> R,
) -> Result<R, CommandError> {
    let any = world.ok_or_else(no_table)?.as_any();
    let table = if let Some(world) = any.downcast_ref::<World>() {
        world.resource::<StepSystems>()
    } else if let Some(share) = any.downcast_ref::<StorageShare>() {
        share.resource_read::<StepSystems>()
    } else {
        return Err(no_table());
    };
    table
        .map(|table| read(&table))
        .map_err(|error| unread(&error))
}

/// Whether the world of a call carries the mark of a running pair.
fn pair_running(world: Option<&dyn WorldRead>) -> bool {
    world.is_some_and(|world| {
        let any = world.as_any();
        any.downcast_ref::<World>().is_some_and(World::pair_running)
            || any
                .downcast_ref::<StorageShare>()
                .is_some_and(StorageShare::pair_running)
    })
}

/// The scheduler the host published with `registry`.
fn scheduler_of(registry: &Registry) -> Result<Arc<Scheduler>, CommandError> {
    published::<SchedulerHandle>(registry)
        .ok_or_else(|| {
            CommandError::new(
                codes::UNAVAILABLE,
                message!(
                    "this host published no scheduler: the systems of its tracks are not read"
                ),
            )
        })?
        .scheduler()
}

/// The refusal of a track without a table of its systems.
fn no_table() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        message!(
            "this track has no table of its systems: its world does not declare the resources of the step"
        ),
    )
}

/// The table refused to be read or written.
fn unread(error: &EcsError) -> CommandError {
    if matches!(error, EcsError::Busy) {
        return CommandError::new(
            codes::BUSY,
            message!("the table of the systems is in use; call again at the next boundary"),
        )
        .worth_retrying();
    }
    no_table()
}

/// The scheduler refused to read the graph of a track.
fn graph_refused(error: &GraphError) -> CommandError {
    said(error.code(), error)
}

/// The refusal of the scheduler, with its own code.
fn said(code: ErrorCode, error: &GraphError) -> CommandError {
    CommandError::new(
        code,
        message!(
            "the scheduler refused: {reason}",
            reason = error.to_string()
        ),
    )
}

/// The refusal of a switch of the system `name`.
fn refused(error: &SwitchRefused, name: &str) -> CommandError {
    match error {
        SwitchRefused::Unknown => CommandError::new(
            UNKNOWN_SYSTEM,
            message!("no system of this track is named {name}", name = name.to_owned();
                     hint = "a node of the engine is not a system: list the systems"; hint_command = SystemListCommand::NAME),
        ),
        SwitchRefused::Diverges => CommandError::new(
            SYSTEM_SWITCH_DIVERGES,
            message!("the system {name} is predicted or of the authority, and another world plays the same steps: switched on one side only, the two worlds would diverge", name = name.to_owned();
                     hint = "switch a cosmetic system, or switch before the pair runs"; hint_command = SystemDescribeCommand::NAME),
        ),
        SwitchRefused::NotInstalled => CommandError::new(
            codes::UNAVAILABLE,
            message!("the next graph of steps of this track is not installed yet"; hint = "call again at the next boundary"),
        )
        .worth_retrying(),
        SwitchRefused::Scheduler(error) => graph_refused(error),
    }
}
