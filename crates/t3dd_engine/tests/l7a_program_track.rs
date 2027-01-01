//! One registry of commands per process (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the program of a
//! host without a conductor inscribes its commands and its codes in the registry of the host, and
//! holds the main track on a thread of its own — its window —, where it plays the boundary; the
//! facade neither opens nor serves that track. The tests run one at a time, each host on a project
//! of its own (`common::Project`).

#[path = "common/calls.rs"]
mod calls;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses a part of them"
)]
mod common;
#[path = "common/program.rs"]
mod program;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_base::TrackId;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
use t3dd_command::test_support::{KeptAnswers, envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket, Registry, Status};
use t3dd_engine::{EngineBuilder, MainTrackHolder, ProgramCommands, start};

use self::calls::{call, json};
use self::common::{Project, alone, look_for, started};
use self::program::{
    ADD_ONE, PROGRAM, Plays, Window, WindowEnd, answer_of, open_window, program_host,
    program_launch, serve_program, serve_program_window, serve_program_window_in,
};
use program::counter_commands::{AddCommand, FillCommand, GetCommand, RunCommand};
use t3dd_command::COMMAND_LIST;
use t3dd_engine::{EngineStopCommand, ErrorListCommand};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::commands::SetCommand;
use t3dd_settings::{SettingSetDecl, Settings};
use t3dd_tasks::TaskThreadListCommand;

/// Calls `name` with `args` as a person, through the outbound queue, and waits for its final
/// answer.
fn answered(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Result<Box<t3dd_command::Envelope>, String> {
    match registry.call(&mut interface_person(), CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(invocation) => {
            answer_of(registry, &mut KeptAnswers::default(), invocation)
        }
    }
}

/// As [`answered`]: the status of the answer and its code of error, if any.
fn called(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Result<(Status, Option<t3dd_base::ErrorCode>), String> {
    answered(registry, name, args).map(|envelope| (envelope.status, envelope.error_code()))
}

/// Waits until `task.thread.list` no longer lists a thread named `name`: its body returned and its
/// place was given back, what the stop counts. What a body says itself comes before its end: its
/// thread may lose its core in between for longer than a stop takes.
fn thread_ended(registry: &Registry, name: &str) -> Result<(), String> {
    let mut last = Ok(());
    let _ended = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        let listed = answered(registry, TaskThreadListCommand::NAME, "{}")
            .map(|envelope| envelope_json(registry, &envelope));
        last = listed.and_then(|listed| {
            let threads = listed["result"]["threads"]
                .as_array()
                .ok_or_else(|| format!("no list of threads: {listed}"))?;
            if threads.iter().any(|thread| thread["name"] == name) {
                return Err(format!("the thread {name} still runs: {listed}"));
            }
            Ok(())
        });
        last.is_ok()
    });
    last
}

/// A call of the program, sent by a source whose answers go to the outbound queue the link reads,
/// is applied on the thread of the window, and its answer reaches the outbound queue. Fault
/// posed: the facade opens the main track itself → the opening of the program refused, or the
/// command played on the world without entities.
#[test]
fn a_program_track_serves_the_commands_of_the_program_on_its_thread() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::OfItself, |served, window| {
        let registry = served.commands();
        let (status, error) = called(&registry, AddCommand::NAME, r#"{"by": 3}"#)?;
        if status != Status::Done {
            return Err(format!("test.counter.add answers {status:?}, {error:?}"));
        }
        let total = look_for(|| {
            let total = window.seen.total.load(std::sync::atomic::Ordering::SeqCst);
            (total == 3).then_some(total)
        });
        if total != Some(3) {
            return Err(String::from("the counter of the window does not read 3"));
        }
        window.end(WindowEnd::Close).map(drop)
    });
}

/// `command.list`, read through the outbound queue, names both a command of the program and a
/// command of the host: one catalogue in one registry. Fault posed: the sets of the program left
/// out → `test.counter.add` unknown.
#[test]
fn one_registry_holds_the_program_and_the_host_commands() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program_host(&project, &[]);
    let names: Vec<String> = ["test", "setting"]
        .iter()
        .flat_map(|domain| {
            let envelope = call(
                &mut host,
                COMMAND_LIST,
                &format!(r#"{{"domain":"{domain}"}}"#),
            );
            let page = json(&host, &envelope);
            page["result"]["commands"]
                .as_array()
                .unwrap_or_else(|| panic!("command.list gives its commands: {page}"))
                .iter()
                .map(|entry| entry["name"].as_str().unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    for name in [AddCommand::NAME, SetCommand::NAME] {
        assert!(names.iter().any(|held| held == name), "{name} in {names:?}");
    }
}

/// The program of the tests with a command that the foundation declares already.
#[t3dd_command::command_set]
mod twice_commands {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

    /// Answer nothing, under the name of a command of the foundation.
    #[command(name = "setting.set", effect = observe, scope = global, example(args = "{}"))]
    fn twice(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }
}

/// A set of the program that declares `setting.set` refuses the start, `engine.freeze_refused`,
/// both sets named. Fault posed: the set of the program that replaces that of the foundation in
/// silence.
#[test]
fn a_program_command_named_like_a_host_command_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    const TWICE: ProgramCommands = ProgramCommands {
        sets: &[&twice_commands::SET],
        ..PROGRAM
    };
    let Err(refused) = start(program_launch(&project, &[], TWICE)) else {
        panic!("a command declared twice is refused");
    };
    assert_eq!(refused.code.as_str(), "engine.freeze_refused");
    let text = t3dd_engine::error_text(&refused);
    for said in [SetCommand::NAME, "the foundation", "the program (editor)"] {
        assert!(text.contains(said), "{said} in {text}");
    }
}

/// In a host whose program holds the main track, a server started before the track is open is
/// refused, `engine.main_track_not_open`; once the track is open with its waker, it starts, and
/// its first call finds the track open. Fault posed: the server started before the track → its
/// first call answered `command.not_found`.
#[test]
fn the_program_track_is_open_before_any_server() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program_host(&project, &[]);
    let boundary = host.service_loop().boundary();
    let (code, _report) = serve_program(host, move |served| {
        match served.spawn_dedicated("t3dd-test-early", Box::new(|| {})) {
            Err(refused) if refused.code.as_str() == "engine.main_track_not_open" => {}
            other => return Err(format!("a server before the track: {other:?}")),
        }
        let window = open_window(&served, boundary, Plays::OfItself)?;
        let registry = served.commands();
        let (said, heard) = std::sync::mpsc::channel();
        served
            .spawn_dedicated(
                "t3dd-test-server",
                Box::new(move || {
                    let _said = said.send(called(&registry, AddCommand::NAME, ADD_ONE));
                }),
            )
            .map_err(|refused| t3dd_engine::error_text(&refused))?;
        let answered = heard
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|_| String::from("the server says nothing"))??;
        if answered != (Status::Done, None) {
            return Err(format!("the first call of the server: {answered:?}"));
        }
        window.end(WindowEnd::Close).map(drop)
    });
    assert_eq!(code, ExitCode::SUCCESS);
}

/// Fixed (test): how soon a global call deposited on the track of the program is answered by
/// node S2, its service asleep before the call: far under any due of the loop, the reading of the
/// pressure off.
const GLOBAL_ANSWER_WITHIN: Duration = Duration::from_secs(1);

/// A `setting.set` deposited on the track of the program crosses its boundary to node S2, which
/// applies it, the loop of the service asleep before the call, answered well before a second.
/// Fault posed: the boundary of the program that does not wake node S2 → the answer only at a due.
#[test]
fn a_setting_call_crosses_the_program_track_to_the_service() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    let state = Arc::clone(host.state());
    serve_program_window(host, Plays::OfItself, move |served, window| {
        let registry = served.commands();
        let _rest = common::counts_at_rest(&state, "the loop asleep before the call");
        let began = Instant::now();
        let (status, error) = called(
            &registry,
            SetCommand::NAME,
            r#"{"name":"name.max_bytes","value":"200"}"#,
        )?;
        let took = began.elapsed();
        if status != Status::Done || took >= GLOBAL_ANSWER_WITHIN {
            return Err(format!(
                "setting.set answers {status:?}, {error:?}, after {took:?}"
            ));
        }
        window.end(WindowEnd::Close).map(drop)
    });
}

/// The window closed — or let go by a panic of its thread —: an `engine.stop` received after
/// stops the host at the next lot, without any boundary. Fault posed: the stop left to the wake of
/// a dead window → never answered.
#[test]
fn a_stop_after_the_program_track_closed_passes() {
    for how in [WindowEnd::Close, WindowEnd::Panic] {
        let _alone = alone();
        let project = Project::new(None);
        let host = program_host(&project, &[]);
        let case = format!("{how:?}");
        serve_program_window_in(&case, host, Plays::OfItself, move |served, window| {
            let panicked = window.end(how)?;
            if panicked != (how == WindowEnd::Panic) {
                return Err(format!("the window ended {how:?}, panicked {panicked}"));
            }
            let registry = served.commands();
            if registry.track_ready(TrackId::MAIN) {
                return Err(format!(
                    "the track is still ready after the window ended {how:?}"
                ));
            }
            let (status, error) = called(&registry, EngineStopCommand::NAME, "{}")?;
            if status != Status::Done {
                return Err(format!("engine.stop answers {status:?}, {error:?}"));
            }
            // Answered: node S2 ran it, the loop takes it.
            Ok(())
        });
    }
}

/// A code of the program is in the table of the host, owned by the kind of its host; a code of
/// the program the foundation holds refuses the start. Fault posed: the lists of the program left
/// out of the table.
#[test]
fn a_program_code_is_in_the_code_table() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program_host(&project, &[]);
    let envelope = call(&mut host, ErrorListCommand::NAME, r#"{"domain":"test"}"#);
    let page = envelope_json(host.commands(), &envelope);
    let owner = page["result"]["codes"]
        .as_array()
        .and_then(|codes| {
            codes
                .iter()
                .find(|entry| entry["code"] == "test.counter_full")
        })
        .map(|entry| entry["owner"].as_str().unwrap_or_default().to_owned());
    assert_eq!(owner.as_deref(), Some("editor"), "{page}");
    drop(host);
    static TAKEN: t3dd_base::CodeList = t3dd_base::CodeList {
        codes: &[&t3dd_command::codes::UNAVAILABLE],
        about: &[" A code of the foundation, again."],
    };
    const TAKEN_BY_THE_PROGRAM: ProgramCommands = ProgramCommands {
        codes: &[&TAKEN],
        ..PROGRAM
    };
    let Err(refused) = start(program_launch(&project, &[], TAKEN_BY_THE_PROGRAM)) else {
        panic!("a code of the foundation declared by the program is refused");
    };
    assert_eq!(refused.code, t3dd_module::codes::DECLARED_TWICE);
    let text = t3dd_engine::error_text(&refused);
    assert!(text.contains("the program editor"), "{text}");
}

/// A host with a conductor given `MainTrackHolder::Program`, which asks for the main track
/// itself, is refused at its start, `engine.main_track_held`, before any thread. Fault posed: the
/// refusal forgotten → two holders of the main track.
#[test]
fn a_program_track_in_a_host_with_a_conductor_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    let refused = EngineBuilder::new(
        t3dd_base::HostKind::Editor,
        t3dd_base::HostProfile::Headless,
    )
    .arguments(project.arguments(&[]))
    .program(PROGRAM)
    .start()
    .err()
    .unwrap_or_else(|| panic!("a conductor and a program that holds the main track"));
    assert_eq!(refused.code.as_str(), "engine.main_track_held");
    // Before any thread: a host starts in the process right after.
    drop(started(start(program_launch(
        &project,
        &[],
        ProgramCommands {
            main_track: MainTrackHolder::Facade,
            ..PROGRAM
        },
    ))));
}

/// A set of settings of the program itself.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "probe.settings", version = 1, default)]
#[settings(domain = "probe", group = none)]
pub struct ProbeSettings {
    /// A count.
    #[reflect(range(0..=64), unit = "count(probes)")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub count: u32,
}

/// The sets of the program beside a conductor.
static PROBE_SETS: [&SettingSetDecl; 1] = [ProbeSettings::DECL];

/// The program of the tests beside a conductor: its commands on a track of its own.
const BESIDE: ProgramCommands = ProgramCommands {
    main_track: MainTrackHolder::Beside,
    ..PROGRAM
};

/// An engine with a conductor whose program holds a track beside the main one, and the window that
/// holds that track, which plays as `plays` says; with what the program serves with.
fn beside_a_conductor(
    project: &Project,
    plays: Plays,
) -> (t3dd_engine::Engine, Window, t3dd_engine::ServedBy) {
    let mut engine = EngineBuilder::new(
        t3dd_base::HostKind::Editor,
        t3dd_base::HostProfile::Headless,
    )
    .arguments(project.arguments(&[]))
    .program(BESIDE)
    .sets(&PROBE_SETS)
    .start()
    .unwrap_or_else(|error| panic!("the engine starts: {}", t3dd_engine::error_text(&error)));
    let served = engine
        .served()
        .unwrap_or_else(|| panic!("a program beside the conductor is served"));
    assert!(engine.served().is_none(), "given once");
    let opener = served
        .program_track_opener()
        .unwrap_or_else(|error| panic!("the opener: {}", t3dd_engine::error_text(&error)));
    let again = served.program_track_opener().err();
    assert!(
        again.is_some_and(|refused| refused.code.as_str() == "engine.main_track_held"),
        "the opener is given once"
    );
    let registry = served.commands();
    let boundary = (
        t3dd_command::BoundaryBudget::with_defaults(
            t3dd_base::NS_PER_SECOND / u64::from(WINDOW_HZ.get()),
        ),
        t3dd_command::PlayLimits::with_rules(WINDOW_HZ),
    );
    let window = Window::open(registry, opener, boundary, plays)
        .unwrap_or_else(|error| panic!("the window opens: {error}"));
    (engine, window, served)
}

/// Fixed (test): the steps per second the bounds of the window are counted at.
const WINDOW_HZ: core::num::NonZeroU32 = match core::num::NonZeroU32::new(60) {
    Some(rate) => rate,
    None => panic!("a rate of steps is at least one a second"),
};

/// A conductor and a program in one host: the conductor plays the main track, and the commands of
/// the program, alone or in a batch, are applied on the thread of the window, on the track beside
/// it; a command of the engine is answered by the conductor meanwhile. Fault posed: the commands of
/// the program sent to the main track → refused by a world without the counter.
#[test]
fn a_program_holds_a_track_beside_a_conductor() {
    let _alone = alone();
    let project = Project::new(None);
    let (mut engine, window, served) = beside_a_conductor(&project, Plays::OfItself);
    let registry = served.commands();
    let caller = std::thread::spawn(move || {
        let said = (|| {
            let added = called(&registry, AddCommand::NAME, r#"{"by": 3}"#)?;
            let batch = format!(
                r#"{{"steps":[{{"name":"{0}","args":{ADD_ONE}}},{{"name":"{0}","args":{ADD_ONE}}}]}}"#,
                AddCommand::NAME
            );
            let batched = called(&registry, t3dd_command::RUN_BATCH, &batch)?;
            let listed = called(&registry, "setting.list", r#"{"limit":1}"#)?;
            Ok::<_, String>([added, batched, listed])
        })();
        let total = window.seen.total.load(std::sync::atomic::Ordering::SeqCst);
        // Whatever the calls gave, the run ends.
        let _stop = registry.call(
            &mut interface_person(),
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        );
        (said, total, window)
    });
    let run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", t3dd_engine::error_text(&error)));
    assert_eq!(run.cause, t3dd_engine::ExitCause::Asked);
    let (said, total, window) = caller
        .join()
        .unwrap_or_else(|_| panic!("the thread that calls ends"));
    assert_eq!(said, Ok([(Status::Done, None); 3]));
    assert_eq!(total, 5, "applied by the window");
    let _report = engine.stop();
    drop(window);
}

/// Fixed (test): the name of the thread a program asks, which ends by itself before the stop.
const ENDING_THREAD: &str = "t3dd-test-server";

/// A program beside a conductor reads the values of its own set as the start resolved them, and
/// hears a change of it while the conductor runs; the thread it asked of the host, ended before the
/// stop, is not counted as left by it. Faults posed: the pass of the settings of the conductor tells
/// no program → the change never heard; the stop asked without waiting for the end of the thread,
/// its body held after what it says → one thread left.
#[test]
fn a_program_beside_a_conductor_follows_its_settings() {
    let _alone = alone();
    let project = Project::new(None);
    let (mut engine, window, served) = beside_a_conductor(&project, Plays::OfItself);
    let count_of = |values: &dyn Reflect| {
        t3dd_reflect::value_as::<ProbeSettings>(values).map(|probe| probe.count)
    };
    assert_eq!(
        served.resolved(ProbeSettings::DECL).and_then(count_of),
        Some(3)
    );
    let (tell, heard) = std::sync::mpsc::channel();
    assert!(served.follow(
        ProbeSettings::DECL,
        Box::new(move |values| {
            let _told = tell.send(count_of(values));
        }),
    ));
    let caller = std::thread::spawn(move || {
        let registry = served.commands();
        let (ran, runs) = std::sync::mpsc::channel();
        let started = served.spawn_dedicated(
            ENDING_THREAD,
            Box::new(move || {
                let _ran = ran.send(());
            }),
        );
        let ran = started.is_ok() && runs.recv_timeout(TEST_WAIT_LIMIT).is_ok();
        let ended = thread_ended(&registry, ENDING_THREAD);
        let set = called(
            &registry,
            SetCommand::NAME,
            r#"{"name":"probe.count","value":"7"}"#,
        );
        let count = heard.recv_timeout(TEST_WAIT_LIMIT);
        let _stop = registry.call(
            &mut interface_person(),
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        );
        (ran, ended, set, count)
    });
    let _run = engine
        .run()
        .unwrap_or_else(|error| panic!("the run ends: {}", t3dd_engine::error_text(&error)));
    let (ran, ended, set, count) = caller
        .join()
        .unwrap_or_else(|_| panic!("the thread that calls ends"));
    assert!(ran, "a dedicated thread of the program runs");
    assert_eq!(ended, Ok(()));
    assert_eq!(set, Ok((Status::Done, None)));
    assert_eq!(count, Ok(Some(7)));
    let report = engine.stop();
    assert_eq!(report.stop.map(|stop| stop.threads_left), Some(0));
    drop(window);
}

/// A program that no longer plays its track holds back neither the conductor nor its stop, and its
/// calls are answered as the host stops. Fault posed: the track of the program left open by the
/// stop → its call never answered.
#[test]
fn the_stop_of_a_conductor_answers_the_calls_of_the_program() {
    let _alone = alone();
    let project = Project::new(None);
    let (engine, window, served) = beside_a_conductor(&project, Plays::WhenTold);
    let registry = served.commands();
    let CallTicket::Queued(waiting) = registry.call(
        &mut interface_person(),
        CallRequest::json(AddCommand::NAME, ADD_ONE),
    ) else {
        panic!("a call of the program is queued on its track");
    };
    let _report = engine.stop();
    let answer = answer_of(&registry, &mut KeptAnswers::default(), waiting)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        answer.error_code(),
        Some(t3dd_command::codes::UNAVAILABLE),
        "{answer:?}"
    );
    drop(window);
}

/// The window deposits calls and lets its boundary cut some by its budget, then panics: every
/// call it held, in the queue and in its tables, is answered; the track is no longer ready; an
/// `engine.stop` held before is released at the next lot, and the host stops. Fault posed: no
/// `Drop` that closes → the stop held, the calls without an answer.
#[test]
fn a_program_track_whose_thread_panicked_is_closed_and_answered() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program_host(&project, &[]);
    let (mut budget, limits) = host.service_loop().boundary();
    // The least budget a boundary has: its first call applied, the others cut.
    budget.budget_permille = 1;
    let (code, _report) = serve_program(host, move |served| {
        let window = open_window(&served, (budget, limits), Plays::WhenTold)?;
        let registry = served.commands();
        let mut source = interface_person();
        let mut calls = Vec::new();
        // The queue of the track filled: every call it takes.
        let mut fill = |calls: &mut Vec<_>| {
            while let CallTicket::Queued(invocation) =
                registry.call(&mut source, CallRequest::json(AddCommand::NAME, ADD_ONE))
            {
                calls.push(invocation);
            }
        };
        // Calls in its tables: a boundary applies its first, the budget cuts the others, kept for
        // the next.
        let mut cut = false;
        for _ in 0..CUT_ROUNDS_MOST {
            fill(&mut calls);
            if window.play()?.goes_on {
                cut = true;
                break;
            }
        }
        if !cut {
            return Err(String::from("no boundary kept a call for the next"));
        }
        // Calls in its queue, then the stop behind them, held: no boundary reads them.
        fill(&mut calls);
        let CallTicket::Queued(stop) = registry.call(
            &mut source,
            CallRequest::json(EngineStopCommand::NAME, "{}"),
        ) else {
            return Err(String::from("the stop is refused"));
        };
        if !window.end(WindowEnd::Panic)? {
            return Err(String::from("the window did not panic"));
        }
        if registry.track_ready(TrackId::MAIN) {
            return Err(String::from("the track is still ready"));
        }
        let mut answers = KeptAnswers::default();
        // Those of the queue answer that the track closed, those of its tables that no track is
        // open; those applied before, done.
        let (mut of_the_queue, mut of_the_tables) = (0, 0);
        for invocation in calls {
            let answer = answer_of(&registry, &mut answers, invocation)?;
            match (answer.status, answer.error_code()) {
                (Status::Done, None) => {}
                (Status::Failed, Some(code)) if code == t3dd_command::codes::UNAVAILABLE => {
                    of_the_queue += 1;
                }
                (Status::Failed, Some(code)) if code == t3dd_command::codes::NOT_FOUND => {
                    of_the_tables += 1;
                }
                other => return Err(format!("a call held answers {other:?}")),
            }
        }
        if of_the_queue == 0 || of_the_tables == 0 {
            return Err(format!(
                "{of_the_queue} calls of the queue and {of_the_tables} of the tables answered"
            ));
        }
        let stopped = answer_of(&registry, &mut answers, stop)?;
        if stopped.status != Status::Done {
            return Err(format!("the stop answers {stopped:?}"));
        }
        Ok(())
    });
    assert_eq!(code, ExitCode::SUCCESS);
}

/// Fixed (test): the rounds of a full queue and a boundary of the least budget a test plays until
/// one cuts its calls: a full queue takes far longer than the budget, the first round does.
const CUT_ROUNDS_MOST: usize = 8;

/// A deposit made by the thread that holds the track calls nothing; a deposit from another thread
/// calls the wake of the track once. Fault posed: the wake called for each deposit of the holder.
#[test]
fn the_window_s_own_deposit_wakes_nothing() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        let registry = served.commands();
        let wakes = || window.seen.wakes.load(std::sync::atomic::Ordering::SeqCst);
        let before = wakes();
        let own = window.deposit()?;
        if wakes() != before {
            return Err(String::from("the deposit of the holder woke its track"));
        }
        window.play()?;
        let mut answers = KeptAnswers::default();
        answer_of(&registry, &mut answers, own)?;
        let other = queued_add(&registry)?;
        if wakes() != before + 1 {
            return Err(format!(
                "a deposit from another thread wakes the track once: {}",
                wakes() - before
            ));
        }
        window.play()?;
        answer_of(&registry, &mut answers, other)?;
        window.end(WindowEnd::Close).map(drop)
    });
}

/// A program that returns from its serve without closing its track — its window lives on, and
/// plays no more —: at the stop, the calls left in its queue are answered `command.unavailable`,
/// and the stop does not hang. Fault posed: the stop that waits for a boundary nobody plays.
#[test]
fn a_program_track_left_open_is_closed_at_the_stop() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    let registry = Arc::clone(host.commands());
    let (kept, left) = std::sync::mpsc::channel();
    serve_program_window(host, Plays::WhenTold, move |served, window| {
        let invocation = queued_add(&served.commands())?;
        // The window is kept past the serve: it lives on, holding its track.
        kept.send((window, invocation))
            .map_err(|_| String::from("the window is kept"))
    });
    let (window, invocation) = left
        .recv()
        .unwrap_or_else(|_| panic!("the window is kept past the serve"));
    let answer = answer_of(&registry, &mut KeptAnswers::default(), invocation)
        .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    assert_eq!(
        answer.error_code(),
        Some(t3dd_command::codes::UNAVAILABLE),
        "{answer:?}"
    );
    drop(window);
}

/// Fixed (test): the boundaries the window plays before it counts: what the first ones keep.
const SETTLE_PLAYS: usize = 4;

/// A boundary of the track of the program where nothing comes allocates nothing on the thread of
/// the window, after its first boundaries and a call played: the boundary of each image of the
/// program costs no allocation at rest (D4). Fault posed: a table made again at each boundary →
/// counted.
#[test]
fn a_program_boundary_allocates_nothing_when_nothing_comes() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        let registry = served.commands();
        let invocation = queued_add(&registry)?;
        for _ in 0..SETTLE_PLAYS {
            window.play()?;
        }
        answer_of(&registry, &mut KeptAnswers::default(), invocation)?;
        let counted = window.play_counted()?;
        if counted != 0 {
            return Err(format!(
                "a boundary where nothing comes allocated {counted} times"
            ));
        }
        window.end(WindowEnd::Close).map(drop)
    });
}

/// A second set of the program, with a command of the first.
#[t3dd_command::command_set(module = "test")]
mod counter_again_commands {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

    /// Answer nothing, under the name of a command of the first set of the program.
    #[command(name = "test.counter.add", effect = observe, scope = global, example(args = "{}"))]
    fn again(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }
}

/// The refusal a start of the program `program` on `project` gives, as text.
fn refusal_of(project: &Project, program: ProgramCommands) -> String {
    let Err(refused) = start(program_launch(project, &[], program)) else {
        panic!("the start is refused");
    };
    assert_eq!(refused.code.as_str(), "engine.freeze_refused");
    t3dd_engine::error_text(&refused)
}

/// A command two sets of the program declare refuses the start, both sets named; the same set
/// passed twice, « declared twice » by it. Fault posed: the refusal of the registry alone → no set
/// named; the sets compared by what they are named → the same set named as two.
#[test]
fn a_command_two_sets_of_the_program_declare_names_both() {
    let _alone = alone();
    let project = Project::new(None);
    const TWO_SETS: ProgramCommands = ProgramCommands {
        sets: &[
            &program::counter_commands::SET,
            &counter_again_commands::SET,
        ],
        ..PROGRAM
    };
    let text = refusal_of(&project, TWO_SETS);
    assert!(
        text.contains(
            "test.counter.add is declared by the set of the program (editor) and by the set of the program (editor)"
        ),
        "{text}"
    );
    const ONE_SET_TWICE: ProgramCommands = ProgramCommands {
        sets: &[
            &program::counter_commands::SET,
            &program::counter_commands::SET,
        ],
        ..PROGRAM
    };
    let text = refusal_of(&project, ONE_SET_TWICE);
    assert!(
        text.contains("test.counter.add is declared twice by the set of the program (editor)"),
        "{text}"
    );
}

/// A set of the program with a command out of the domains it may declare.
#[t3dd_command::command_set]
mod misplaced_commands {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

    /// Answer nothing, in a domain the foundation does not hold.
    #[command(name = "probe.state.get", effect = observe, scope = global, example(args = "{}"))]
    fn misplaced(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }
}

/// A set of the program the registry refuses for another cause than a name declared twice says it
/// is the program's. Fault posed: the refusal of the registry alone → the set never named.
#[test]
fn a_set_of_the_program_refused_otherwise_is_named() {
    let _alone = alone();
    let project = Project::new(None);
    const MISPLACED: ProgramCommands = ProgramCommands {
        sets: &[&misplaced_commands::SET],
        ..PROGRAM
    };
    let text = refusal_of(&project, MISPLACED);
    assert!(text.contains(": the set of the program (editor)"), "{text}");
}

/// The program of the tests with a command of the loop of the conductor.
#[t3dd_command::command_set]
mod frame_twice_commands {
    use t3dd_command::{CommandError, NoArgs, NoResult, ObserveCtx};

    /// Answer nothing, under the name of a command of the loop of the conductor.
    #[command(name = "frame.output.activity.list", effect = observe, scope = global,
              example(args = "{}"))]
    fn twice(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }
}

/// A set of the conductor, inscribed after the program, that declares a command of the program
/// refuses the start, both sets named. Fault posed: only the sets of the program judged → the
/// refusal of the registry alone.
#[test]
fn a_command_of_the_program_a_set_after_it_declares_names_both() {
    let _alone = alone();
    let project = Project::new(None);
    const FRAME_TWICE: ProgramCommands = ProgramCommands {
        sets: &[&frame_twice_commands::SET],
        codes: &[],
        main_track: MainTrackHolder::Facade,
    };
    let refused = EngineBuilder::new(
        t3dd_base::HostKind::Editor,
        t3dd_base::HostProfile::Headless,
    )
    .arguments(project.arguments(&[]))
    .program(FRAME_TWICE)
    .start()
    .err()
    .unwrap_or_else(|| panic!("a command of the program the conductor declares too"));
    assert_eq!(refused.code.as_str(), "engine.freeze_refused");
    let text = t3dd_engine::error_text(&refused);
    assert!(
        text.contains(
            "frame.output.activity.list is declared by the set of the program (editor) and by the set of the conductor"
        ),
        "{text}"
    );
}

/// A wake of a test that wakes nothing.
struct NoWake;

impl t3dd_command::ServiceWaker for NoWake {
    fn wake(&self) {}
}

/// An opening of the track refused gives the opener back, and the program opens again with other
/// bounds. Fault posed: the opener consumed by the refusal → nothing to open with.
#[test]
fn an_opening_refused_gives_the_opener_back() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program_host(&project, &[]);
    let (_budget, limits) = host.service_loop().boundary();
    let (code, _report) = serve_program(host, move |served| {
        let opener = served
            .program_track_opener()
            .map_err(|refused| t3dd_engine::error_text(&refused))?;
        let wrong = t3dd_command::PlayLimits {
            max_players: 0,
            ..limits
        };
        let Err(refused) = opener.open(&wrong, Box::new(NoWake)) else {
            return Err(String::from("bounds out of their range are refused"));
        };
        if refused.error.code.as_str() != "engine.part_refused" {
            return Err(t3dd_engine::error_text(&refused.error));
        }
        let track = refused
            .opener
            .open(&limits, Box::new(NoWake))
            .map_err(|again| t3dd_engine::error_text(&again.error))?;
        if !served.commands().track_ready(TrackId::MAIN) {
            return Err(String::from("the track opened again is ready"));
        }
        track.close();
        Ok(())
    });
    assert_eq!(code, ExitCode::SUCCESS);
}

/// A server started once the program closed its track is refused, the message saying the track
/// is closed, not that it was never opened. Fault posed: one message for both → « has not opened
/// it ».
#[test]
fn a_server_after_the_track_closed_is_told_it_is_closed() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        window.end(WindowEnd::Close)?;
        match served.spawn_dedicated("t3dd-test-late", Box::new(|| {})) {
            Err(refused) if t3dd_engine::error_text(&refused).contains("has closed it") => Ok(()),
            other => Err(format!("a server after the track closed: {other:?}")),
        }
    });
}

/// `ProgramTrack` stays on the thread of its holder: it is not `Send`. Two blanket answers to one
/// question, the second only for a `Send` type: asked of the guard, the question is ambiguous,
/// and this does not compile, as soon as the guard can be sent. Fault posed: the guard without
/// its marker → it compiles no more.
trait AmbiguousIfSend<Marker> {
    /// The question.
    fn asked() {}
}
impl<T: ?Sized> AmbiguousIfSend<()> for T {}
impl<T: ?Sized + Send> AmbiguousIfSend<u8> for T {}
const _: fn() = || {
    <t3dd_engine::ProgramTrack as AmbiguousIfSend<_>>::asked();
};

/// Calls as a person what `request` asks, queued: its invocation.
fn deposited(
    registry: &Registry,
    request: CallRequest<'_>,
) -> Result<t3dd_command::InvocationId, String> {
    let name = request.name;
    match registry.call(&mut interface_person(), request) {
        CallTicket::Queued(invocation) => Ok(invocation),
        CallTicket::Ready(answer) => Err(format!("{name} is not queued: {answer:?}")),
    }
}

/// Calls `test.counter.add` as a person, adding one, queued: its invocation.
fn queued_add(registry: &Registry) -> Result<t3dd_command::InvocationId, String> {
    deposited(registry, CallRequest::json(AddCommand::NAME, ADD_ONE))
}

/// Fixed (test): the boundaries a call run again in slices takes, one unit each.
const SLICES: u32 = 3;

/// A call run again at the next boundary (`EditCtx::again`) is answered by the boundaries the
/// holder plays while their report says it goes on, without any wake from elsewhere: the holder
/// never wakes itself. Fault posed: `goes_on` blind to the calls run again → the holder stops
/// after the first slice, the call never answered.
#[test]
fn a_call_run_again_is_answered_by_the_holder_alone() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        let registry = served.commands();
        let args = format!(r#"{{"by": {SLICES}}}"#);
        let invocation = deposited(&registry, CallRequest::json(FillCommand::NAME, &args))?;
        let mut plays = 1;
        while window.play()?.goes_on {
            plays += 1;
            if plays > SLICES {
                return Err(format!("{plays} boundaries for {SLICES} slices"));
            }
        }
        if plays != SLICES {
            return Err(format!("{plays} boundaries played for {SLICES} slices"));
        }
        let answer = answer_of(&registry, &mut KeptAnswers::default(), invocation)?;
        if answer.status != Status::Done {
            return Err(format!("the call run again answers {answer:?}"));
        }
        window.end(WindowEnd::Close).map(drop)
    });
}

/// Fixed (test): the wait of the stop behind stuck calls, far past every wait of the test: a stop
/// answered in time passes by the boundaries alone, never by its due.
const STOP_WAIT_NEVER_REACHED: &str = "--set=command.stop_wait_max_ms=600000";

/// A stop that waits for a read before it, which node 2 plays in the same boundary, is released by
/// the next boundary, which the report asks for: it passes without its due. Fault posed:
/// `goes_on` blind to the stop that waits for reads → the holder stops, the stop waits its due.
#[test]
fn a_stop_that_waits_for_reads_passes_without_its_due() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[STOP_WAIT_NEVER_REACHED]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        let registry = served.commands();
        let read = deposited(&registry, CallRequest::json(GetCommand::NAME, "{}"))?;
        let stop = deposited(&registry, CallRequest::json(EngineStopCommand::NAME, "{}"))?;
        if !window.play()?.goes_on {
            return Err(String::from(
                "the boundary that holds the stop behind a read does not ask for the next",
            ));
        }
        window.play()?;
        let mut answers = KeptAnswers::default();
        answer_of(&registry, &mut answers, read)?;
        let stopped = answer_of(&registry, &mut answers, stop)?;
        if stopped.status != Status::Done {
            return Err(format!("the stop answers {stopped:?}"));
        }
        Ok(())
    });
}

/// Fixed (test): the step a dated game action aims at: past the one boundary the test plays, within
/// the lead a game action may have.
const LATER_STEP: u64 = 3;

/// A game action dated for a later step, held in the tables of the track, is answered that no
/// track is open when the program closes its track. Fault posed: the dated calls left out of the
/// closing → no answer.
#[test]
fn a_dated_call_held_is_answered_at_the_closing() {
    let _alone = alone();
    let project = Project::new(None);
    let host = program_host(&project, &[]);
    serve_program_window(host, Plays::WhenTold, |served, window| {
        let registry = served.commands();
        let dated = deposited(
            &registry,
            CallRequest::json(RunCommand::NAME, ADD_ONE).at(t3dd_command::DateTarget::Tick(
                t3dd_base::TickIndex(LATER_STEP),
            )),
        )?;
        window.play()?;
        let mut answers = KeptAnswers::default();
        if let Some(early) = answers.take(&registry, dated) {
            return Err(format!(
                "the dated call answered before its step: {early:?}"
            ));
        }
        window.end(WindowEnd::Close)?;
        let answer = answer_of(&registry, &mut answers, dated)?;
        if answer.error_code() != Some(t3dd_command::codes::NOT_FOUND) {
            return Err(format!("the dated call answers {answer:?}"));
        }
        Ok(())
    });
}
