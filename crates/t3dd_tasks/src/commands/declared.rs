//! The commands `task.*` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md` §9): global, immediate, read on the
//! caller's thread, off the frame, through the scheduler the facade publishes
//! (`SchedulerHandle`). Three change the state of the session, each with its plan:
//! `task.system.resume`, `task.counter.clear` and `task.topology.reread`.

pub(crate) use set::{
    BATCH_OVERRAN, CLASS_REFUSED, GRAPH_INSTALLED, OVERFLOWED, PRIMING_FAILED, PRIMING_PLAYED,
    RUN_FAILED, STEP_OVERRAN, SYSTEM_SUSPENDED, TOPOLOGY_CHANGED, WORKER_PANICKED, WORKERS_CHANGED,
};
pub use set::{SET, SYSTEM_RESUMED, SimulateArgs, SimulatedLevel, THROTTLED, UNTHROTTLED, markers};

#[t3dd_command::command_set(markers)]
mod set {
    use t3dd_base::HasErrorCode;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    };

    use crate::commands::topics::system_resumed;
    use t3dd_topology::codes::TOPOLOGY_INVALID;
    use t3dd_topology::{
        CpuTopology, LevelDescription, TopologyDescription, WorkerRules, plan_workers,
    };

    use crate::diagnostics::{
        GraphList, GraphReport, LaneList, StatusReport, SuspendedEntry, ThreadList, TimerList,
        TopologyReport, WorkerList, WorkerRuleEntry, ask_reread, graph_error, graph_of, graphs_of,
        lanes_of, parse_slot, reread_preview, rereads_closed, rule_entry, scheduler_of, status_of,
        threads_of, timers_of, topology_of, workers_of,
    };
    use crate::graph::codes::{GRAPH_BUSY, SYSTEM_NOT_SUSPENDED, UNKNOWN_GRAPH};
    use crate::participant::Family;
    use crate::participant::codes::STOPPING;
    use crate::priming::{PrimingList, primings_of};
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
    /// cores, the numbers of the units it may use (`permitted_unit_numbers`), the quota, the
    /// domains of cache, the facts that are not known with their reason, the rule of the
    /// numbers of workers with its constants and what it gives, the numbers applied, the speed
    /// probe (`cpu.throttled`, its last ratio, its age, why it is blocked, where the ratio of
    /// the levels comes from, whether the class of the main thread is reread) and the last
    /// measure of the ratio of the levels.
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

    /// A level of cores of a machine to simulate.
    #[t3dd_command::command_args]
    #[reflect(name = "task.simulated_level", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SimulatedLevel {
        /// Its name.
        #[reflect(length(1..=32))]
        pub label: String,
        /// The cores the process may use on it.
        #[reflect(range(0..=4096), unit = "count(cores)")]
        pub cores: u32,
        /// The most cores it may ever have; its cores when 0.
        #[reflect(range(0..=4096), unit = "count(cores)")]
        pub cores_max: u32,
        /// The hardware threads of each core; 1 when 0.
        #[reflect(range(0..=8), unit = "count(threads)")]
        pub threads_per_core: u32,
        /// Its capacity, in any positive unit shared by the levels; unknown when absent.
        #[reflect(range(0.0..=1000000.0), unit = "none")]
        pub capacity: Option<f32>,
    }

    /// The arguments of `task.topology.simulate`.
    #[t3dd_command::command_args]
    #[reflect(name = "task.topology_simulate_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SimulateArgs {
        /// The levels, from the fastest.
        #[reflect(length(1..=16))]
        pub levels: Vec<SimulatedLevel>,
        /// A count of units the system bounds the process to; none when absent.
        #[reflect(range(1..=65536), unit = "count(units)")]
        pub units_bound: Option<u32>,
        /// The share of processor time given to the process, in processors; none when absent.
        #[reflect(range(0.01..=65536.0), unit = "none")]
        pub quota_processors: Option<f64>,
        /// The units engine threads occupy during the frame.
        #[reflect(range(0..=4096), unit = "count(units)")]
        pub occupying: u32,
    }

    /// What the rule of the workers gives on a machine described, without reading this one.
    ///
    /// For an author or an agent who wants to see in advance how the game behaves on another
    /// machine: the numbers of workers of the frame and of the service, the blocking tasks,
    /// the units counted. A pure function: it changes nothing.
    #[command(
        name = "task.topology.simulate",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(TOPOLOGY_INVALID),
        example(
            args = "{\"levels\":[{\"label\":\"performance\",\"cores\":8},{\"label\":\"efficiency\",\"cores\":4}]}"
        ),
    )]
    fn task_topology_simulate(
        args: &SimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<WorkerRuleEntry, CommandError> {
        let levels = args
            .levels
            .iter()
            .map(|level| {
                let cores = t3dd_base::saturated_u16_of_u32(level.cores);
                let mut described = LevelDescription::cores(&level.label, cores);
                if level.cores_max > 0 {
                    described.cores_max = t3dd_base::saturated_u16_of_u32(level.cores_max);
                }
                described.threads_per_core =
                    t3dd_base::saturated_u8_of_u32(level.threads_per_core.max(1));
                described.capacity = level.capacity;
                described
            })
            .collect();
        // The line and the page are not read by the rule: zero says « not given ».
        let mut description = TopologyDescription::of_levels(levels, 0, 0);
        description.units_bound = args.units_bound;
        description.quota = args.quota_processors.map(super::super::quota_of);
        let topology = CpuTopology::from_description(&description).map_err(|error| {
            CommandError::new(
                error.code(),
                t3dd_base::message!(
                    "this machine cannot be: {reason}",
                    reason = error.to_string()
                ),
            )
        })?;
        // The values of the rule the scheduler published applies; without one, those the
        // registry of the settings resolved (`task.rule.*`), and its declared defaults where
        // no registry is lent.
        let rules: WorkerRules = scheduler_of(ctx.registry()).map_or_else(
            |_| {
                ctx.with_module_state::<t3dd_settings::commands::SettingsService, _>(|service| {
                    crate::commands::rules_in(service.registry())
                })
                .unwrap_or_else(|_| crate::commands::TaskRuleSettings::default().rules())
            },
            |scheduler| scheduler.shared.worker_rules,
        );
        Ok(rule_entry(
            &rules,
            &plan_workers(&topology, args.occupying, &rules),
        ))
    }

    /// What `task.topology.reread` asked.
    #[t3dd_command::command_result]
    #[reflect(name = "task.topology_reread_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct RereadReport {
        /// Whether the rereading is asked: the facade serves it at its next service point. False
        /// when the host closed the rereadings: the levels of the cores were given (`--fact
        /// cpu.levels=…`, a file of facts), and the topology stays the one given.
        pub asked: bool,
    }

    /// Ask the topology to be read again now: the numbers of workers may change.
    ///
    /// The facade, which holds the reader of the topology, rereads at its next service point,
    /// pushes the facts that changed to the settings and applies them; `task.topology.changed`
    /// and `task.workers.changed` tell what changed. A dry run reads the machine on the
    /// caller's thread and says what would change, changing nothing. When the levels of the
    /// cores were given (`--fact cpu.levels=…`), the topology given is never read again: the
    /// call asks nothing and answers `asked: false`, and its dry run reads nothing.
    #[command(
        name = "task.topology.reread",
        effect = control,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING, TOPOLOGY_INVALID),
        example(args = "{}"),
    )]
    fn task_topology_reread(
        _args: &NoArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RereadReport, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(RereadReport {
            asked: ask_reread(&scheduler),
        })
    }

    /// What `task.topology.reread` would change: the machine read now against the topology
    /// the scheduler follows, and the numbers the rule would give.
    #[plan]
    fn task_topology_reread_plan(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        if rereads_closed(&scheduler) {
            return Ok(Plan {
                summary: "the levels of the cores were given: the topology given is never read again, nothing would be read".to_owned(),
                ..Plan::default()
            });
        }
        let preview = reread_preview(&scheduler).map_err(|error| {
            CommandError::new(
                error.code(),
                t3dd_base::message!(
                    "the machine could not be read: {reason}",
                    reason = error.to_string()
                ),
            )
        })?;
        Ok(Plan {
            summary: if preview.changed {
                "the topology changed: the numbers of workers would follow".to_owned()
            } else {
                "the topology is unchanged: nothing would change".to_owned()
            },
            changes: preview.changes,
            ..Plan::default()
        })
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

    /// Window of preparation: its kind, width, helpers, bound of memory and guard of the image.
    ///
    /// Answers whether a window of preparation is open, its kind and since when, whether a track
    /// plays, `min(s + H, M)` and its terms, the estimate of memory of a creation and its source,
    /// the mode of play and the priority its helpers took — what the system refused —, the state
    /// of the guard of the image, the helpers born, allowed and busy per set, and the steps of
    /// preparation taken by the helpers and by the others (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).
    #[command(
        name = "task.preparation.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_preparation_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<crate::commands::PreparationStatus, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(crate::commands::preparation_of(&scheduler))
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
    // Not named after its command, as the others are: the vocabulary check refuses that root
    // (`CONTAINED_ROOTS`, `tools/conformity/src/vocabulary_patterns.rs`).
    fn graph_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<GraphList, CommandError> {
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

    /// Nodes of one graph: band, accesses, successors, last plan and time, cost, overruns.
    ///
    /// Each node also says whether it is suspended, whether it is switched off, and since its
    /// graph was compiled, over the runs ended, the steps it ran (`runs`), those it skipped
    /// (`skips`: held, its module absent, its plan nothing, its bound thread gone, its task
    /// refused or its input taken before it ran, its run failed or ended before it) and its time
    /// summed over the runs it ran timed
    /// (`total_ns`, absent until one). A reading made while a run ends may count its steps as
    /// skips until its runs are counted. The batches it ran are those of the last run ended.
    /// Each parallel node gives the work plan it last kept (blocks, rows, blocks per batch), or
    /// none. A plan is cleared when its step planned nothing and, at the end of a
    /// run, when the node ran no batch in it. Read while a run is under way, the plan may come
    /// from that run and the batches from the run before. The time of a node is that of its
    /// batches, or of its exclusive run, summed over the last run ended (0 for a node that did
    /// not run in it): given only when `task.node_timing` was on at the start of that run
    /// (`last_run_timed`), absent otherwise. The overruns and the learnt cost come from every
    /// batch when `task.node_timing` was on at the start of their run, from one batch in
    /// `task.cost_sample_period` otherwise. `node_timing` is the setting now: only
    /// `last_run_timed` says whether the last run was timed.
    #[command(
        name = "task.graph.get",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING, UNKNOWN_GRAPH, GRAPH_BUSY),
        example(args = "{\"slot\":\"0v0\"}"),
    )]
    // Not named after its command, as the others are: the vocabulary check refuses that root
    // (`CONTAINED_ROOTS`, `tools/conformity/src/vocabulary_patterns.rs`).
    fn graph_get(args: &GraphArgs, ctx: &ObserveCtx<'_>) -> Result<GraphReport, CommandError> {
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

    /// The suspended systems `args` names, each once per graph: a system of several passes is
    /// resumed whole (`Scheduler::resume_system`).
    fn named(
        args: &SystemResumeArgs,
        suspended: Vec<crate::graph::SuspendedSystem>,
    ) -> Result<Vec<crate::graph::SuspendedSystem>, CommandError> {
        let slot = args.slot.as_deref().map(parse_slot).transpose()?;
        let mut found: Vec<crate::graph::SuspendedSystem> = Vec::new();
        for system in suspended {
            let is_named =
                system.name == args.system && slot.is_none_or(|slot| slot == system.slot);
            let pass_of = |first: &crate::graph::SuspendedSystem| {
                first.slot == system.slot && first.module == system.module
            };
            if is_named && !found.iter().any(pass_of) {
                found.push(system);
            }
        }
        if found.is_empty() {
            return Err(CommandError::new(
                SYSTEM_NOT_SUSPENDED,
                t3dd_base::message!("no system of that name is suspended"; hint_command = TaskStatusCommand::NAME),
            ));
        }
        Ok(found)
    }

    /// Relaunch a system suspended after a panic, unless it is switched off.
    ///
    /// It runs again from the next step, every pass of it at once; a resume never switches a
    /// system on. The system keeps what it wrote before its panic; it is suspended again at its
    /// next panic. Emits `task.system_resumed` once per graph. Under the scope `admin`
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/010-ordonnanceur-surface-de-commande.md`
    /// §9, "Réglages").
    #[command(
        name = "task.system.resume",
        effect = control,
        phase = immediate,
        scope = global,
        admin,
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

    /// Priming tasks enlisted: module, task, number, state, threads that played, fault, longest.
    ///
    /// Answers, by enlistment in the order of their numbers, the module and the task, whether
    /// it is `pending`, `played` by every thread counted, or `failed` and withdrawn, the threads
    /// that played it and those awaited, its fault with its participant and whether it was a
    /// panic, and its longest play with its participant. An enlistment is made and withdrawn by
    /// the code of a module only: turning the module on or off stands for it (`module.*`).
    #[command(
        name = "task.priming.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(STOPPING),
        example(args = "{}"),
    )]
    fn task_priming_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PrimingList, CommandError> {
        let scheduler = scheduler_of(ctx.registry())?;
        Ok(primings_of(&scheduler))
    }

    /// Set the counters of every participant back to zero.
    ///
    /// The participants keep counting from zero; nothing else changes.
    #[command(
        name = "task.counter.clear",
        effect = control,
        no_way_back(reason = "what every participant counted"),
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
    /// Its slot, generation and node, and the heads of the hashes of its name and module:
    /// `{slot, generation, node, name, module}`, the name and the module by the first eight
    /// bytes of the hash of their text.
    #[event_topic(name = "task.system_resumed")]
    pub type SystemResumed;

    /// The speed probe sees the process bridled.
    ///
    /// The ratio of the last probe, its age, the factor and the ratio of the levels: `{ratio,
    /// age_ns, factor, level_ratio, main_thread}`, each real by its bits, 0 when absent,
    /// `main_thread` 0 unknown, 1 says no, 2 says yes.
    #[event_topic(name = "task.throttled")]
    pub type Throttled;

    /// The speed probe no longer sees the process bridled.
    ///
    /// The words of `task.throttled`.
    #[event_topic(name = "task.unthrottled")]
    pub type Unthrottled;

    /// A system was suspended after a panic: it plans nothing from the next step.
    ///
    /// Its slot, generation and node, the heads of the hashes of its name and module, and the
    /// mark of its step; `task.status` lists it, `task.system.resume` relaunches it.
    #[event_topic(name = "task.system_suspended")]
    pub type SystemSuspended;

    /// The system did not take the class asked for a thread of the scheduler.
    ///
    /// The place of the thread in `task.thread.list`, the rank of the class asked, and the
    /// refusals so far.
    #[event_topic(name = "task.thread.class_refused")]
    pub type ClassRefused;

    /// A reading of the topology changed what the process may use.
    ///
    /// The changes so far; `task.topology.get` reads the new topology.
    #[event_topic(name = "task.topology.changed")]
    pub type TopologyChanged;

    /// The numbers of workers applied changed.
    ///
    /// The workers of the frame and of the service, the blocking tasks allowed, the changes, the
    /// waited workers.
    #[event_topic(name = "task.workers.changed")]
    pub type WorkersChanged;

    /// A batch of a node passed its budget.
    ///
    /// Its slot, generation and node, the heads of its name and module, its longest batch in
    /// nanoseconds; at most one per `task.overflow_report_interval_ms`.
    #[event_topic(name = "task.batch_overran")]
    pub type BatchOverran;

    /// A run of a graph ended in failure.
    ///
    /// Its slot, generation and failing node, the heads of its name and module.
    #[event_topic(name = "task.run.failed")]
    pub type RunFailed;

    /// A graph was installed in its slot.
    ///
    /// Its slot, generation and version.
    #[event_topic(name = "task.graph.installed")]
    pub type GraphInstalled;

    /// A full shelf refused a token of a job, of a lane or of the retirement of graphs, kept for later.
    ///
    /// The tokens refused so far; at most one per `task.overflow_report_interval_ms`.
    #[event_topic(name = "task.overflowed")]
    pub type Overflowed;

    /// A priming task was played by every thread counted.
    ///
    /// The heads of the hashes of its module and of its task, its number, and the threads that
    /// played it.
    #[event_topic(name = "task.priming.played")]
    pub type PrimingPlayed;

    /// A priming task gave a fault or panicked, and was withdrawn.
    ///
    /// The heads of the hashes of its module, of its task and of its fault, its number, its
    /// participant, and 1 for a panic.
    #[event_topic(name = "task.priming.failed")]
    pub type PrimingFailed;

    /// A step of a job passed its budget.
    ///
    /// The overruns so far and the head of the hash of the last job's name; at most one per
    /// `task.overflow_report_interval_ms`.
    #[event_topic(name = "task.step_overran")]
    pub type StepOverran;

    /// The frontier of a worker caught a panic.
    ///
    /// A panic of the application is taken up and the worker goes on; one of the engine or of a
    /// site no guard covers — or any under `task.panic.on_system = stop` — is not, and the worker
    /// leaves. Its place, its family (0 frame, 1 service), the origin (0 the application, 1 the
    /// engine), the head of the hash of the message of the last panic of that place, and the
    /// panics the frontiers caught so far; changes that come together are told once, with the
    /// last one's words.
    #[event_topic(name = "task.worker_panicked")]
    pub type WorkerPanicked;
}

/// The public names of the commands `task.*`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 15] = [
        "task.counter.clear",
        "task.graph.get",
        "task.graph.list",
        "task.lane.list",
        "task.preparation.status",
        "task.priming.list",
        "task.probe.status",
        "task.status",
        "task.system.resume",
        "task.thread.list",
        "task.timer.list",
        "task.topology.get",
        "task.topology.reread",
        "task.topology.simulate",
        "task.worker.list",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
