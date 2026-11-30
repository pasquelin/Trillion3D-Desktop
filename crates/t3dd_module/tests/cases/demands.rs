//! The demands of the commands as they end (docs/design/core.md §3.7, §9): a switch-on that
//! fails says it with its invocation; a switch-off during the preparation says both; a second
//! switch-on posts no second preparation; a requirement that fails fails its dependents with
//! their own code; and the recipe of the launch, generation 1, compiles without the host.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use super::common::{
    DIRECTORY, Fault, Heard, Inert, Log, Outcome, TRACK, Witness, ask, commands, head_of, history,
    launch_target, prepared_host, present, said_host, scheduler, scheduler_refusing_preparations,
    serve, until, values, witness, world,
};
use t3dd_base::{EngineError, ModuleName, MonotonicClock};
use t3dd_command::{JobPriority, JobStep};
use t3dd_frame::service::{CompiledService, ServicePlace, ServiceTemplate};
use t3dd_frame::step::StepTemplate;
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext,
    PrepareInputs, PreparedModule, PresentModule, ServeLent, ServiceContext, codes,
};
use t3dd_settings::FactSet;
use t3dd_tasks::{
    ExclusiveOutcome, ExclusiveTask, JobTraits, RunInput, Scheduler, SteppedJob, TaskContext,
    TaskFault,
};

static FAILING_LOG: Log = Log::new();
static FAILING: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("failing", &FAILING_LOG)
};
static P_FAILING: PresentModule = present("failing", &[], &FAILING);

/// The invocation that asks the failing module on.
const FAILING_INVOCATION: u64 = 31;

/// A switch-on whose preparation fails says `module.start_failed` with the invocation that
/// asked it and the code of the failure.
#[test]
fn start_failure_is_said_with_its_invocation() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FAILING], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "failing", true, FAILING_INVOCATION)?;
    let mut failed = 0;
    assert!(until(|| {
        failed += serve(&mut host, &mut ctx).failed;
        failed > 0
    }));
    let said: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .map(|(_, said)| [said[0], said[1], said[2], said[3]])
        .collect();
    assert_eq!(
        said,
        [[
            0,
            head_of("failing"),
            FAILING_INVOCATION,
            head_of("witness.failed")
        ]]
    );
    assert_eq!(host.board().state_of("failing"), Some(ModuleState::Off));
    scheduler.stop();
    Ok(())
}

/// What a gated module of the tests counts, and the gate its preparation waits for.
struct Gate {
    open: AtomicBool,
    prepared: AtomicUsize,
}

impl Gate {
    const fn new() -> Self {
        Self {
            open: AtomicBool::new(false),
            prepared: AtomicUsize::new(0),
        }
    }

    fn open(&self) {
        self.open.store(true, Ordering::Release);
    }

    fn prepared(&self) -> usize {
        self.prepared.load(Ordering::Relaxed)
    }
}

/// A module whose preparation waits until its gate opens: while it waits, its preparation is
/// in flight, whatever the speed of the machine.
struct Gated {
    gate: &'static Gate,
}

impl ModuleDefinition for Gated {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        self.gate.prepared.fetch_add(1, Ordering::Relaxed);
        // Bounded: a test that fails before it opens the gate ends, its worker freed.
        if !until(|| self.gate.open.load(Ordering::Acquire)) {
            t3dd_base::error_code!(SHUT = "witness.gate_shut");
            return Err(EngineError::new(
                SHUT,
                t3dd_base::message!("the gate of the test never opened"),
            ));
        }
        Ok(Box::new(Inert))
    }
}

static CROSSED_GATE: Gate = Gate::new();
static CROSSED: Gated = Gated {
    gate: &CROSSED_GATE,
};
static P_CROSSED: PresentModule = present("crossed", &[], &CROSSED);

/// The kind of the cause « command » in the fifth word of an event of a change, and the bit
/// that says the state did not change.
const CAUSE_COMMAND: u64 = 1;
const UNCHANGED: u64 = 1 << 8;

/// The invocations that ask the crossed module on, then off.
const CROSSED_ON: u64 = 32;
const CROSSED_OFF: u64 = 33;

/// A switch-off asked while the preparation runs ends both demands, each said once: the
/// switch-on said cancelled with its invocation, the switch-off said done with its own; the
/// module stays off.
#[test]
fn disable_during_preparation_says_both() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_CROSSED], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "crossed", true, CROSSED_ON)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| CROSSED_GATE.prepared() == 1));
    ask(&host, "crossed", false, CROSSED_OFF)?;
    serve(&mut host, &mut ctx);
    CROSSED_GATE.open();
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        heard.said(&commands).len() >= 2
    }));
    // Nothing more is said once node S3 has nothing left to do.
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        !host.board().pending()
    }));
    assert_eq!(heard.said(&commands).len(), 2);
    assert_eq!(host.board().state_of("crossed"), Some(ModuleState::Off));
    let head = head_of("crossed");
    // Two topics: the sorter of the events does not order them between each other.
    let mut said: Vec<(usize, [u64; 4])> = heard
        .said(&commands)
        .iter()
        .map(|(topic, said)| (*topic, [said[0], said[1], said[2], said[3]]))
        .collect();
    said.sort_unstable_by_key(|(topic, _)| *topic);
    let [(0, failed), (1, stopped)] = said.as_slice() else {
        return Err(format!("a failure and a stop: {said:?}").into());
    };
    assert_eq!(
        failed,
        &[
            0,
            head,
            CROSSED_ON,
            head_of(codes::START_CANCELLED.as_str())
        ]
    );
    assert_eq!(stopped[..3], [0, head, CROSSED_OFF]);
    let words = heard
        .said(&commands)
        .iter()
        .find(|(topic, _)| *topic == 1)
        .map(|(_, words)| [words[4], words[5]])
        .ok_or("the stop")?;
    // A command, the state unchanged: it had not run; the code of the switch-on cancelled.
    assert_eq!(
        words,
        [
            CAUSE_COMMAND | UNCHANGED,
            head_of(codes::START_CANCELLED.as_str())
        ]
    );
    assert_eq!(CROSSED_GATE.prepared(), 1);
    scheduler.stop();
    Ok(())
}

/// A job of the background that says it ran.
struct Behind {
    ran: Arc<AtomicBool>,
}

impl SteppedJob for Behind {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.ran.store(true, Ordering::Release);
        JobStep::Done
    }
}

/// Posts a job of the background where a preparation goes, after anything posted before, and
/// waits until it ran: on the one worker of service of the tests, any preparation posted before
/// it ran first. Whether it ran.
fn behind(scheduler: &Scheduler) -> Outcome<bool> {
    let ran = Arc::new(AtomicBool::new(false));
    scheduler.job_spawner().spawn_job(
        Box::new(Behind {
            ran: Arc::clone(&ran),
        }),
        JobTraits {
            priority: JobPriority::Normal,
            blocking: true,
        },
    )?;
    Ok(until(|| ran.load(Ordering::Acquire)))
}

static NEXT_GATE: Gate = Gate::new();
static NEXT: Gated = Gated { gate: &NEXT_GATE };
static P_NEXT: PresentModule = present("next_service", &[], &NEXT);

/// A switch-on accepted by a command is prepared at the next service point, never before: no
/// preparation runs until node S3 posts it, then it runs.
#[test]
fn preparation_is_posted_at_the_next_service() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_NEXT], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "next_service", true, 37)?;
    assert!(behind(&scheduler)?);
    assert_eq!(NEXT_GATE.prepared(), 0, "prepared before node S3");
    serve(&mut host, &mut ctx);
    assert!(until(|| NEXT_GATE.prepared() == 1));
    NEXT_GATE.open();
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("next_service") == Some(ModuleState::On)
    }));
    scheduler.stop();
    Ok(())
}

static TWICE_GATE: Gate = Gate::new();
static TWICE: Gated = Gated { gate: &TWICE_GATE };
static P_TWICE: PresentModule = present("twice", &[], &TWICE);

/// A module asked off then on again while its preparation runs posts no second preparation:
/// the one in flight installs it, once, the demand of the moment it ends deciding. (A second
/// switch-on with nothing between is not even taken: the board plans nothing for a module
/// starting.)
#[test]
fn a_second_enable_posts_no_second_preparation() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_TWICE], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "twice", true, 34)?;
    serve(&mut host, &mut ctx);
    assert!(until(|| TWICE_GATE.prepared() == 1));
    // Off, then on again, while the preparation runs: the board takes the switch-on again.
    ask(&host, "twice", false, 35)?;
    ask(&host, "twice", true, 36)?;
    serve(&mut host, &mut ctx);
    TWICE_GATE.open();
    // A job posted after anything this pass posted, as a preparation is: once it ran, any
    // second preparation would have run before it.
    assert!(behind(&scheduler)?);
    let mut installed = 0;
    assert!(until(|| {
        installed += serve(&mut host, &mut ctx).installed;
        host.board().state_of("twice") == Some(ModuleState::On)
    }));
    // Nor posted by the pass that installed it.
    assert!(behind(&scheduler)?);
    assert_eq!((TWICE_GATE.prepared(), installed), (1, 1));
    scheduler.stop();
    Ok(())
}

static REFUSED_LAUNCH_LOG: Log = Log::new();
static REFUSED_LAUNCH: Witness = witness("refused_launch", &REFUSED_LAUNCH_LOG);
static P_REFUSED_LAUNCH: PresentModule = present("refused_launch", &[], &REFUSED_LAUNCH);

/// A preparation the scheduler refuses at the launch fails the launch and leaves its module
/// off, never starting.
#[test]
fn a_preparation_refused_at_the_launch_leaves_its_module_off() -> Outcome {
    let scheduler = scheduler_refusing_preparations()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_REFUSED_LAUNCH], DIRECTORY, values(), clock)?;
    let launched = host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    );
    assert!(launched.is_err());
    assert_eq!(
        host.board().state_of("refused_launch"),
        Some(ModuleState::Off)
    );
    assert!(
        REFUSED_LAUNCH_LOG
            .of(super::common::Step::Prepare)
            .is_empty()
    );
    scheduler.stop();
    Ok(())
}

static PARENT_LOG: Log = Log::new();
static PARENT: Witness = Witness {
    fault: Fault::Prepare,
    ..witness("parent", &PARENT_LOG)
};
static KID_GATE: Gate = Gate::new();
static KID: Gated = Gated { gate: &KID_GATE };
static P_PARENT: PresentModule = present("parent", &[], &PARENT);
static P_KID: PresentModule = present("kid", &["parent"], &KID);

/// The invocation that asks the kid, and with it its parent, on.
const KID_INVOCATION: u64 = 36;

/// A requirement whose preparation fails fails the switch-on of the module that requires it:
/// each says `module.start_failed` with the invocation — the requirement its own code, the
/// dependent `module.requirement_failed` —, once, the dependent while its own preparation still
/// runs; that preparation ending later says nothing more, and records the dependent off for a
/// failure.
#[test]
fn a_failed_requirement_fails_its_dependents() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_PARENT, &P_KID], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "kid", true, KID_INVOCATION)?;
    let off = |host: &ModuleHost, name| host.board().state_of(name) == Some(ModuleState::Off);
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        off(&host, "parent") && !host.board().pending()
    }));
    // The preparation of the kid runs behind its gate: once open, its outcome comes and one
    // pass takes it.
    assert!(until(|| KID_GATE.prepared() == 1));
    KID_GATE.open();
    assert!(until(|| host.board().pending()));
    serve(&mut host, &mut ctx);
    assert!(off(&host, "kid"));
    let kid = u32::try_from(host.board().place_of("kid").ok_or("the kid")?)?;
    let causes: Vec<ChangeCause> = history(&host)
        .into_iter()
        .filter(|(place, _)| *place == kid)
        .map(|(_, cause)| cause)
        .collect();
    assert_eq!(causes, [ChangeCause::Failure]);
    let mut said: Vec<[u64; 3]> = heard
        .said(&commands)
        .iter()
        .map(|(_, said)| [said[1], said[2], said[3]])
        .collect();
    said.sort_unstable();
    let mut expected = [
        [head_of("parent"), KID_INVOCATION, head_of("witness.failed")],
        [
            head_of("kid"),
            KID_INVOCATION,
            head_of(codes::REQUIREMENT_FAILED.as_str()),
        ],
    ];
    expected.sort_unstable();
    assert_eq!(said, expected);
    scheduler.stop();
    Ok(())
}

static LAUNCH_LOG: Log = Log::new();
static LAUNCHED: Witness = witness("launched", &LAUNCH_LOG);
static P_LAUNCHED: PresentModule = present("launched", &[], &LAUNCHED);

/// The modules on at the launch are generation 1, the generation of the recipe of the launch;
/// they are installed once it is in force; the recipe of the launch is refused once the host
/// was lent to a lot.
#[test]
fn the_launch_recipe_is_generation_one() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LAUNCHED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let target = launch_target(&world)?;
    let launch = host.launch_recipe(target.clone(), 0)?;
    assert_eq!(launch.generation(), 1);
    assert_eq!(host.board().wanted_generation(), 1);
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    // Prepared, its graphs not in force yet: not installed.
    let early = host.serve(
        &mut ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    );
    assert_eq!(early.installed, 0, "{early:?}");
    assert_eq!(serve(&mut host, &mut ctx).installed, 1);
    assert_eq!(host.board().generation_in_force(), 1);
    let late = host.launch_recipe(target, 0).err().map(|error| error.code);
    assert_eq!(late, Some(codes::LAUNCH_RECIPE_LATE));
    scheduler.stop();
    Ok(())
}

static ALONE_LOG: Log = Log::new();
static ALONE: Witness = Witness {
    shapes_graphs: false,
    ..witness("alone", &ALONE_LOG)
};
static P_ALONE: PresentModule = present("alone", &[], &ALONE);

/// The recipe of the launch is compiled on another thread, the host gone: the graph of steps,
/// and the graph of service of the main track with node S3 and the trim of the modules added.
#[test]
fn graph_recipe_compiles_without_the_host() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = prepared_host(&[&P_ALONE], true, &scheduler, &commands)?;
    let world = world()?;
    let recipe = host.launch_recipe(launch_target(&world)?, 0)?;
    drop(host);
    let compiler = scheduler.graph_compiler();
    let alone = ServiceTemplate::main(Arc::clone(&commands), clock)
        .compile_with(&compiler)?
        .bind()
        .map_err(|refused| refused.error)?
        .graph
        .node_count();
    let compiled = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                recipe.compile(
                    &compiler,
                    StepTemplate::ordinary(),
                    ServiceTemplate::main(Arc::clone(&commands), clock),
                    None,
                )
            })
            .join()
    })
    .map_err(|_| "the compilation panicked")??;
    assert!(compiled.step.is_some());
    let service = compiled.service.ok_or("the graph of service")?;
    let nodes = service
        .bind()
        .map_err(|refused| refused.error)?
        .graph
        .node_count();
    assert_eq!(nodes, alone + 2, "node S3 and the trim of the modules");
    scheduler.stop();
    Ok(())
}

static UNDONE_LOG: Log = Log::new();
static UNDONE_ON: Witness = witness("undone_on", &UNDONE_LOG);
static UNDONE_OFF: Witness = witness("undone_off", &UNDONE_LOG);
static P_UNDONE_ON: PresentModule = present("undone_on", &[], &UNDONE_ON);
static P_UNDONE_OFF: PresentModule = present("undone_off", &[], &UNDONE_OFF);

/// A request undone before node S3 ends the waits of both: a module running, asked off then on,
/// is said started, its state unchanged — it was running —; a module off, asked on then off, is
/// said stopped, its state unchanged — it had not run —, with the code of the switch-on
/// cancelled.
#[test]
fn an_undone_request_ends_its_waits() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_UNDONE_ON, &P_UNDONE_OFF], false, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    ask(&host, "undone_on", true, 71)?;
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.board().state_of("undone_on") == Some(ModuleState::On)
    }));
    let mut heard = Heard::of(&commands, &["module.started", "module.stopped"])?;
    ask(&host, "undone_on", false, 72)?;
    ask(&host, "undone_on", true, 73)?;
    ask(&host, "undone_off", true, 74)?;
    ask(&host, "undone_off", false, 75)?;
    serve(&mut host, &mut ctx);
    let mut said: Vec<(usize, [u64; 3])> = heard
        .said(&commands)
        .iter()
        .map(|(topic, words)| (*topic, [words[2], words[4], words[5]]))
        .collect();
    said.sort_unstable_by_key(|(topic, _)| *topic);
    assert_eq!(
        said,
        [
            (0, [73, CAUSE_COMMAND | UNCHANGED, 0]),
            (
                1,
                [
                    75,
                    CAUSE_COMMAND | UNCHANGED,
                    head_of(codes::START_CANCELLED.as_str())
                ]
            ),
        ]
    );
    assert_eq!(host.board().state_of("undone_on"), Some(ModuleState::On));
    assert_eq!(host.board().state_of("undone_off"), Some(ModuleState::Off));
    scheduler.stop();
    Ok(())
}

static MAIN_ONLY_LOG: Log = Log::new();
static MAIN_ONLY: Witness = Witness {
    shapes_graphs: false,
    ..witness("main_only", &MAIN_ONLY_LOG)
};
static P_MAIN_ONLY: PresentModule = present("main_only", &[], &MAIN_ONLY);

/// A node of the tests that the template of service carries before the trim, at a later rank
/// than node S3.
struct Later;

impl ExclusiveTask for Later {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Continue)
    }
}

/// Fixed (format): the name of the node of the tests before the trim, and the names of the
/// nodes of the modules and of the trim of the frame, as the graphs of service carry them.
const LATER_NODE: &str = "test.later";
const SERVICE_NODE: &str = "module.service";
const MODULE_TRIM_NODE: &str = "module.trim";
const FRAME_TRIM_NODE: &str = "frame.service.trim";
/// The rank of the node of the tests before the trim: past the first.
const LATER_RANK: u8 = 1;

/// The template of service of the main track, with the node of the tests before the trim.
fn main_with_later(
    commands: &Arc<t3dd_command::Registry>,
    clock: MonotonicClock,
) -> ServiceTemplate {
    ServiceTemplate::main(Arc::clone(commands), clock).with_node(
        ServicePlace::BeforeTrim(LATER_RANK),
        LATER_NODE,
        ModuleName("test"),
        Box::new(Later),
    )
}

/// The names of the nodes of the graph of service `compiled`, in their ranks, as the scheduler
/// installs it.
fn installed_names(scheduler: &Scheduler, compiled: CompiledService) -> Outcome<Vec<&'static str>> {
    let bound = compiled.bind().map_err(|refused| refused.error)?.graph;
    let slot = scheduler.reserve_graph_slot()?;
    scheduler
        .install_graph(slot, bound)
        .map_err(|refused| refused.error)?;
    let names = scheduler
        .graph_nodes(slot)?
        .iter()
        .map(|node| node.name)
        .collect();
    scheduler.release_graph_slot(slot)?;
    Ok(names)
}

/// The nodes of the modules live in the graph of service of the main track only: the recipe
/// compiles on its template — node S3 the first of the nodes before the trim, ahead of a node
/// of a later rank, and the trim of the modules right after the trim of the frame, the nodes of
/// the template in their order — and refuses the template of another track.
#[test]
fn module_nodes_only_in_the_main_service_graph() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = prepared_host(&[&P_MAIN_ONLY], true, &scheduler, &commands)?;
    let world = world()?;
    let recipe = host.launch_recipe(launch_target(&world)?, 0)?;
    let compiler = scheduler.graph_compiler();
    let alone = installed_names(
        &scheduler,
        main_with_later(&commands, clock).compile_with(&compiler)?,
    )?;
    let main = recipe
        .compile(
            &compiler,
            StepTemplate::ordinary(),
            main_with_later(&commands, clock),
            None,
        )?
        .service
        .ok_or("the graph of service")?;
    let names = installed_names(&scheduler, main)?;
    let at = |name| names.iter().position(|held| *held == name);
    let (service, later) = (at(SERVICE_NODE), at(LATER_NODE));
    assert!(service.is_some() && later.is_some(), "{names:?}");
    assert_eq!(service.map(|at| at + 1), later, "{names:?}");
    assert_eq!(
        at(FRAME_TRIM_NODE).map(|at| at + 1),
        at(MODULE_TRIM_NODE),
        "{names:?}"
    );
    let frame: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| ![SERVICE_NODE, MODULE_TRIM_NODE].contains(name))
        .collect();
    assert_eq!(frame, alone);
    let other = recipe
        .compile(
            &compiler,
            StepTemplate::ordinary(),
            ServiceTemplate::track(),
            None,
        )
        .err()
        .map(|error| error.code);
    assert_eq!(other, Some(codes::RECIPE_NOT_MAIN));
    scheduler.stop();
    Ok(())
}
