//! The commands `task.*` (`docs/design/ordonnanceur.md` §9): global, immediate, read on the
//! caller's thread, off the frame, through the scheduler the facade publishes
//! (`SchedulerHandle`). Two change the state of the session: `task.system.resume` and
//! `task.counter.clear`, each with its plan.

pub use set::{SET, SYSTEM_RESUMED, THROTTLED, UNTHROTTLED};

#[t3dd_command::command_set]
mod set {
    use t3dd_base::HasErrorCode;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    };

    use crate::commands::topics::{TaskEventWords, system_resumed};
    use crate::diagnostics::{
        GraphList, GraphReport, LaneList, StatusReport, SuspendedEntry, ThreadList, TimerList,
        TopologyReport, WorkerList, graph_error, graph_of, graphs_of, lanes_of, parse_slot,
        scheduler_of, status_of, threads_of, timers_of, topology_of, workers_of,
    };
    use crate::graph::codes::{GRAPH_BUSY, SYSTEM_NOT_SUSPENDED, UNKNOWN_GRAPH};
    use crate::participant::Family;
    use crate::participant::codes::STOPPING;
    use crate::probe::{ProbeStatus, probe_status};

    /// State of the scheduler: workers, counters, reserves, jobs, timers, suspended systems.
    ///
    /// Answers the numbers of workers applied, the workers asleep and searching, the counters
    /// summed over the participants (tasks by band, steals, sleeps, wakes, overflows, blocking
    /// waits, probes), whether `task.node_timing` times every batch, the reserves in use, the
    /// session of the performance hint, the background jobs paused for energy and why, the
    /// timers, and the systems suspended after a panic (`task.system.resume` relaunches one).
    #[command(
        name = "task.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<StatusReport, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(status_of(&scheduler))
    }

    /// Topology of the processor: levels, domains, absent facts, rule of workers, speed probe.
    ///
    /// Answers what the process may use, read at the last rereading: the levels and their
    /// cores, the quota, the domains of cache, the facts that are not known with their reason,
    /// the rule of the numbers of workers with its constants and what it gives, the numbers
    /// applied, the speed probe (`cpu.throttled`, its last ratio, its age, why it is blocked,
    /// where the ratio of the levels comes from, whether the class of the main thread is
    /// reread) and the last measure of the ratio of the levels.
    #[command(
        name = "task.topology.get",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_topology_get(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TopologyReport, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(topology_of(&scheduler))
    }

    /// The arguments of `task.worker.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "task.worker_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct WorkerListArgs {
        /// Only the workers of this family: `frame` or `service`; all the participants when
        /// absent.
        #[reflect(length(1..=16))]
        pub family: Option<String>,
    }

    /// Participants of the scheduler: role, state, domain, class, placement, queues, counters.
    ///
    /// One entry per place taken: a worker of either family, an attached thread that takes
    /// part, the main thread; its class asked and read back, its placement and why it was
    /// refused, the memory of its queues and its own counters.
    #[command(
        name = "task.worker.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{\"family\":\"frame\"}"),
    )]
    fn task_worker_list(
        args: &WorkerListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<WorkerList, CommandError> {
        let family = match args.family.as_deref() {
            None => None,
            Some(name) => Some(
                Family::ALL
                    .into_iter()
                    .find(|family| family.name() == name)
                    .ok_or_else(|| {
                        CommandError::new(
                            t3dd_command::codes::INVALID_ARGUMENTS,
                            t3dd_base::message!("a family is `frame` or `service`"),
                        )
                    })?,
            ),
        };
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(workers_of(&scheduler, family))
    }

    /// Threads made or attached by the scheduler: role, class asked and read back, stack.
    ///
    /// A class the system refused leaves its thread in the state `refused`, with the class it
    /// took; a placement refused says why.
    #[command(
        name = "task.thread.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_thread_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<ThreadList, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(threads_of(&scheduler))
    }

    /// Slots of graph that hold one: version, nodes, whether a run is in flight.
    ///
    /// The slot it gives is what `task.graph.get` takes.
    #[command(
        name = "task.graph.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_graph_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<GraphList, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(graphs_of(&scheduler))
    }

    /// The arguments of `task.graph.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "task.graph_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct GraphArgs {
        /// The slot, `<index>v<generation>`, as `task.graph.list` gives it.
        #[reflect(length(3..=32))]
        pub slot: String,
    }

    /// Nodes of one graph: band, accesses, successors, learnt cost, overruns, suspension.
    ///
    /// The durations and the overruns are those of every batch when `task.node_timing` is
    /// on, of one batch in `task.cost_sample_period` otherwise; the answer says which.
    #[command(
        name = "task.graph.get",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING, UNKNOWN_GRAPH, GRAPH_BUSY),
        example(args = "{\"slot\":\"0v0\"}"),
    )]
    fn task_graph_get(args: &GraphArgs, ctx: &ObserveCtx<'_>) -> Result<GraphReport, CommandError> {
        let slot = parse_slot(&args.slot)?;
        let scheduler = scheduler_of(ctx.registry())?;
        graph_of(&scheduler, slot).map_err(|error| graph_error(&error))
    }

    /// The arguments of `task.system.resume`.
    #[t3dd_command::command_args]
    #[reflect(name = "task.system_resume_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SystemResumeArgs {
        /// The name of the system, as `task.status` lists it.
        #[reflect(length(1..=128))]
        pub system: String,
        /// Only in this slot of graph, `<index>v<generation>`; in every graph when absent.
        #[reflect(length(3..=32))]
        pub slot: Option<String>,
    }

    /// The systems a resume relaunched.
    #[t3dd_command::command_result]
    #[reflect(name = "task.system_resume_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ResumeReport {
        /// One per graph where the system was suspended.
        pub resumed: Vec<SuspendedEntry>,
    }

    /// The suspended systems `args` names.
    fn named(
        args: &SystemResumeArgs,
        suspended: Vec<crate::graph::SuspendedSystem>,
    ) -> Result<Vec<crate::graph::SuspendedSystem>, CommandError> {
        let slot = args.slot.as_deref().map(parse_slot).transpose()?;
        let found: Vec<_> = suspended
            .into_iter()
            .filter(|system| {
                system.name == args.system && slot.is_none_or(|slot| slot == system.slot)
            })
            .collect();
        if found.is_empty() {
            return Err(CommandError::new(
                SYSTEM_NOT_SUSPENDED,
                t3dd_base::message!("no system of that name is suspended"; hint_command = "task.status"),
            ));
        }
        Ok(found)
    }

    /// Relaunch a system suspended after a panic: it runs again from the next step.
    ///
    /// The system keeps what it wrote before its panic; it is suspended again at its next
    /// panic. Emits `task.system_resumed` once per graph. Under the scope `admin` in a shipped
    /// game.
    #[command(
        name = "task.system.resume",
        effect = control,
        phase = immediate,
        scope = global,
        errors(STOPPING, SYSTEM_NOT_SUSPENDED, UNKNOWN_GRAPH, GRAPH_BUSY),
        example(args = "{\"system\":\"physics.integrate\"}"),
    )]
    fn task_system_resume(
        args: &SystemResumeArgs,
        out: &mut ResumeReport,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let scheduler = scheduler_of(registry)?;
        let systems = named(args, scheduler.suspended_systems())?;
        out.resumed.clear();
        for system in &systems {
            match scheduler.resume_system(system.slot, system.node) {
                Ok(()) => {
                    system_resumed(registry, system);
                    out.resumed.push(SuspendedEntry::of(system));
                }
                // Resumed by another call meanwhile: nothing to do for it.
                Err(error) if error.code() == SYSTEM_NOT_SUSPENDED => {}
                Err(error) => return Err(graph_error(&error)),
            }
        }
        Ok(if out.resumed.is_empty() {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// What `task.system.resume` would change: the suspended systems it names.
    #[plan]
    fn task_system_resume_plan(
        args: &SystemResumeArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        let systems = named(args, scheduler.suspended_systems())?;
        Ok(Plan {
            summary: "these systems would run again from the next step".to_owned(),
            changes: systems
                .iter()
                .map(|system| {
                    format!(
                        "{} of {} in graph {}",
                        system.name,
                        system.module.0,
                        crate::diagnostics::slot_text(system.slot)
                    )
                })
                .collect(),
            ..Plan::default()
        })
    }

    /// Lanes open: band, places taken, elements waiting, head stopped on a prerequisite.
    #[command(
        name = "task.lane.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_lane_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<LaneList, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(lanes_of(&scheduler))
    }

    /// Timers armed: module, task, next due, period, tolerance.
    #[command(
        name = "task.timer.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_timer_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<TimerList, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(timers_of(&scheduler))
    }

    /// Set the counters of every participant back to zero.
    ///
    /// The participants keep counting from zero; nothing else changes.
    #[command(
        name = "task.counter.clear",
        effect = control,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_counter_clear(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<NoResult, CommandError> {
        scheduler_of(ctx.registry())?.clear_counters();
        Ok(NoResult {})
    }

    /// What `task.counter.clear` would change.
    #[plan]
    fn task_counter_clear_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        scheduler_of(ctx.registry())?;
        Ok(Plan {
            summary: "the counters of every participant would start again from zero".to_owned(),
            ..Plan::default()
        })
    }

    /// Probe of allocation per task: whether it is built in, and the tasks that allocated.
    #[command(
        name = "task.probe.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn task_probe_status(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<ProbeStatus, CommandError> {
        Ok(probe_status())
    }

    /// A system suspended after a panic runs again from the next step.
    ///
    /// Its slot, generation and node, and the heads of the hashes of its name and module.
    #[event_topic(name = "task.system_resumed")]
    pub type SystemResumed = TaskEventWords;

    /// The speed probe sees the process bridled.
    ///
    /// The ratio of the last probe, its age, the factor and the ratio of the levels.
    #[event_topic(name = "task.throttled")]
    pub type Throttled = TaskEventWords;

    /// The speed probe no longer sees the process bridled.
    ///
    /// The words of `task.throttled`.
    #[event_topic(name = "task.unthrottled")]
    pub type Unthrottled = TaskEventWords;
}
