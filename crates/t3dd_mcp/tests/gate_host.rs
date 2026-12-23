//! A host that serves MCP itself (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.2): the plan B on the
//! threads a host gives, and `GateHost`, the gate of a registry in the same process, over a real
//! registry whose main track a boundary of the tests applies.

use std::collections::HashSet;
use std::io::{self, BufRead, Read};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::thread::ThreadId;
use std::time::Duration;

use serde_json::{Value, json};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostProfile, HostSet, KnownModule, ModuleName, TickIndex, TrackId};
use t3dd_command::test_support::{HeldJobs, TestServiceLot, listen};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, CommandSettingsValues, Effect,
    Grants, HostFacts, OpenDocuments, OutboundWaker, Registry, RegistryBuilder, command_args,
    command_result, command_set,
};
use t3dd_mcp::{
    GateHost, HostCall, McpHost, McpServer, McpSettings, ServeThreads, SettingsInbox, StdThreads,
    TextMirror, serve_lines_on,
};

use t3dd_base::test_support::{Outcome, allocations_of};

#[path = "common/channel_input.rs"]
mod channel_input;
#[path = "common/lines.rs"]
mod lines;

use channel_input::ChannelInput;

use lines::{
    ChannelOutput, FACT_WAIT, LONG_WAIT_MS, asleep_at_rest, cancel, catalogue_of, done,
    least_unsigned, meta_latest, request, until,
};

/// A value carried by a call and given back by it.
#[command_args]
#[reflect(name = "relay.value_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueArgs {
    /// The value.
    pub value: u32,
}

/// The value given back.
#[command_result]
#[reflect(name = "relay.value", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relayed {
    /// The value.
    pub value: u32,
}

/// A text given back.
#[command_result]
#[reflect(name = "relay.text", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    /// The text.
    pub text: String,
}

/// A number given back.
#[command_result]
#[reflect(name = "relay.number", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Number {
    /// The number.
    pub number: f64,
}

/// The module `relay`: a value given back at once, and one given back at the boundary.
#[command_set(module = "relay", markers)]
pub mod relay {
    use std::sync::atomic::Ordering;

    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, ObserveCtx, Plan,
    };

    use super::{Number, Relayed, Text, ValueArgs};

    /// Give back a text of `value` bytes, at once.
    #[command(name = "relay.text.get", effect = observe, phase = immediate,
              example(args = r#"{"value": 1}"#))]
    fn text(args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Text, CommandError> {
        super::TEXT_RUNS.fetch_add(1, Ordering::Relaxed);
        let bytes = usize::try_from(args.value).unwrap_or(usize::MAX);
        Ok(Text {
            text: "t".repeat(bytes),
        })
    }

    /// Give back a number that is not finite, at once: an answer without JSON.
    #[command(name = "relay.number.get", effect = observe, phase = immediate,
              example(args = r#"{"value": 1}"#))]
    fn number(_args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Number, CommandError> {
        super::NUMBER_RUNS.fetch_add(1, Ordering::Relaxed);
        Ok(Number { number: f64::NAN })
    }

    /// Give the value back at once.
    #[command(name = "relay.value.get", effect = observe, phase = immediate,
              example(args = r#"{"value": 1}"#))]
    fn now(args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Relayed, CommandError> {
        Ok(Relayed { value: args.value })
    }

    /// Stay in the gate until the test lets the call go.
    ///
    /// The value is given back at once, after the word of the test when it holds the call
    /// (`HELD_IN_THE_GATE`).
    #[command(name = "relay.gate.wait", effect = observe, phase = immediate,
              example(args = r#"{"value": 1}"#))]
    fn held(args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Relayed, CommandError> {
        super::hold_in_the_gate(&super::HELD_IN_THE_GATE);
        Ok(Relayed { value: args.value })
    }

    /// Hold the source in the gate until the test lets the call go.
    ///
    /// The value is given back at once, after the word of the test when it holds the call
    /// (`HELD_FOR_A_KEY`).
    #[command(name = "relay.source.wait", effect = observe, phase = immediate,
              example(args = r#"{"value": 1}"#))]
    fn held_for_a_key(args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Relayed, CommandError> {
        super::hold_in_the_gate(&super::HELD_FOR_A_KEY);
        Ok(Relayed { value: args.value })
    }

    /// Give the value back at the boundary of the main track.
    #[command(name = "relay.value.set", effect = control, example(args = r#"{"value": 1}"#))]
    fn later(args: &ValueArgs, _ctx: &mut ControlCtx<'_>) -> Result<Relayed, CommandError> {
        Ok(Relayed { value: args.value })
    }

    /// What `relay.value.set` would change.
    #[plan]
    fn later_plan(_args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Hold the answer at the boundary of the main track, for the test to give later.
    ///
    /// Its receipt is kept in the cell the boundary lends; the value is left in the result held.
    #[command(name = "relay.answer.wait", effect = control, example(args = r#"{"value": 1}"#))]
    fn held_later(
        args: &ValueArgs,
        result: &mut Relayed,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let held = ctx.site().hold_answer()?;
        result.value = args.value;
        if let Some(cell) = ctx
            .owner_state()
            .and_then(|state| state.downcast_mut::<super::HeldReceipt>())
        {
            cell.0 = Some(held);
        }
        Ok(Applied::Pending)
    }

    /// What `relay.answer.wait` would change.
    #[plan]
    fn held_later_plan(_args: &ValueArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Give the value back in a job, stepped by the test.
    #[command(name = "relay.value.run", effect = observe, phase = background,
              example(args = r#"{"value": 1}"#))]
    fn work(
        args: &ValueArgs,
        result: &mut Relayed,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        result.value = args.value;
        Ok(JobStep::Done)
    }
}

/// The runs of `relay.text.get`: one test only calls it.
static TEXT_RUNS: AtomicU32 = AtomicU32::new(0);

/// The runs of `relay.number.get`: one test only calls it.
static NUMBER_RUNS: AtomicU32 = AtomicU32::new(0);

/// What holds the next call of `relay.gate.wait` in the gate: it says it is inside, then waits
/// for the word of the test. One test only sets it.
static HELD_IN_THE_GATE: Mutex<Option<(Sender<()>, Receiver<()>)>> = Mutex::new(None);

/// What holds the next call of `relay.source.wait` in the gate, as [`HELD_IN_THE_GATE`] does:
/// one other test only sets it.
static HELD_FOR_A_KEY: Mutex<Option<(Sender<()>, Receiver<()>)>> = Mutex::new(None);

/// Holds the call in the gate when `held` holds the words of a test: it says it is inside, then
/// waits for the word of the test.
fn hold_in_the_gate(held: &Mutex<Option<(Sender<()>, Receiver<()>)>>) {
    let held = held.locked().take();
    if let Some((inside, word)) = held {
        let _told = inside.send(());
        let _heard = word.recv();
    }
}

/// The directory of the modules of the tests.
static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("relay"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the foundation and of `relay`, frozen, in its `Arc`; its main track opened.
fn registry() -> Outcome<(Arc<Registry>, Boundary)> {
    registry_with(&command_settings())
}

use relay::markers::*;
use t3dd_command::test_support::test_command_settings as command_settings;
use t3dd_command::{EVENT_READ, EVENT_SUBSCRIBE, JOB_CANCEL, JOB_WAIT, SESSION_INFO};

/// [`registry`] under the settings of the commands `settings`.
fn registry_with(settings: &CommandSettingsValues) -> Outcome<(Arc<Registry>, Boundary)> {
    registry_holding(settings, 0)
}

/// [`registry_with`], its main track opened with `held_places` places for the answers its
/// handlers hold, as the loop opens its tracks.
fn registry_holding(
    settings: &CommandSettingsValues,
    held_places: usize,
) -> Outcome<(Arc<Registry>, Boundary)> {
    let mut builder = RegistryBuilder::new(
        DIRECTORY,
        settings,
        HostFacts {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            ..HostFacts::for_tests()
        },
    );
    builder.add_set(&t3dd_command::CORE_SET)?;
    builder.add_set(&relay::SET)?;
    let registry = Arc::new(builder.freeze()?);
    let boundary = Boundary::open(&registry, held_places)?;
    registry.set_runner(Box::new(Arc::clone(&boundary.jobs)));
    Ok((registry, boundary))
}

/// The boundary of the main track, applied when a test says so: what the frame does, and
/// nothing more. Its world holds the documents open besides what every boundary reads.
struct Boundary {
    lot: TestServiceLot,
    /// The jobs the registry started, for the test to step.
    jobs: Arc<HeldJobs>,
}

impl Boundary {
    /// The main track of `registry`, opened with `held_places` places for answers held.
    fn open(registry: &Registry, held_places: usize) -> Outcome<Self> {
        Ok(Self {
            lot: TestServiceLot::open_holding(
                registry,
                vec![Box::new(OpenDocuments::default())],
                held_places,
            )?,
            jobs: Arc::default(),
        })
    }

    /// Steps every job started until it is over, those their steps start too.
    fn run_jobs(&self, registry: &Registry) {
        while self.jobs.held() > 0 {
            self.jobs.finish(registry);
        }
    }

    /// One boundary: the calls applied.
    fn step(&mut self, registry: &Registry) -> u32 {
        self.lot.run_boundary(registry)
    }

    /// Boundaries until `count` calls were applied: each waits for the calls deposited
    /// meanwhile, a fact, never a time; past [`FACT_WAIT`], the test fails.
    fn apply(&mut self, registry: &Registry, count: u32) -> Result<(), String> {
        let mut applied = 0;
        until(&format!("{count} calls applied at the boundary"), || {
            applied += self.step(registry);
            applied >= count
        })
    }
}

/// What the thread `handle` returned, once it ended; fails, saying `what` was waited for, past
/// [`FACT_WAIT`], or when the thread panicked.
fn joined<T>(handle: std::thread::JoinHandle<T>, what: &str) -> Result<T, String> {
    until(what, || handle.is_finished())?;
    handle
        .join()
        .map_err(|_| format!("{what}: the thread panicked"))
}

/// The number of the agent of the tests, the source of their calls.
const TEST_AGENT: u32 = 7;

/// The source of the connection of the tests: of the origin `link`, made by an agent, with
/// every class granted out of confirmation; `approve` kept when `terminal` says so, which only a
/// terminal keeps.
fn agent_source(number: u32, terminal: bool) -> CallSource {
    agent_source_with(number, Grants::NONE.grant_all().grant_approve(), terminal)
}

/// The source of a connection of the tests, of the origin `link`, made by an agent, with
/// `grants`; `approve` kept when `terminal` says so.
fn agent_source_with(number: u32, grants: Grants, terminal: bool) -> CallSource {
    CallSource::new(
        number,
        CallOrigin::Link,
        grants,
        (AuthorKind::Agent, 2),
        terminal,
    )
}

/// The JSON of an answer of the gate.
fn json_of(answer: &[u8]) -> Result<Value, serde_json::Error> {
    serde_json::from_slice(answer)
}

/// The arguments of a call of `relay` carrying `value`.
fn value_args(value: u32) -> String {
    json!({"value": value}).to_string()
}

/// A gate over `registry`, on the threads of the tool.
fn gate(registry: &Arc<Registry>) -> io::Result<GateHost> {
    agent_gate_on(registry, &StdThreads)
}

/// A gate over `registry` for the agent of the tests, its router started on `threads`.
fn agent_gate_on(registry: &Arc<Registry>, threads: &dyn ServeThreads) -> io::Result<GateHost> {
    gate_on(registry, agent_source(TEST_AGENT, false), threads)
}

/// `token` approved by `person` through `registry`, answered at once; a failure of the test,
/// said, when the approval is refused.
fn approved_by_a_person(registry: &Registry, person: &mut CallSource, token: &str) -> Outcome {
    let approve = json!({"token": token}).to_string();
    let approved = t3dd_command::test_support::answered_now(
        registry,
        person,
        CallRequest::json("confirmation.approve", &approve),
    )?;
    assert_eq!(approved.error_code(), None, "{approved:?}");
    Ok(())
}

/// The settings of a gate whose source reads and changes, out of confirmation.
fn changing_settings() -> McpSettings {
    McpSettings::default().with_grants(&[Effect::Observe, Effect::Control], false, &[])
}

/// The token of the answer `asked` of a call that waits for a person; a failure of the test,
/// said, when the call was answered otherwise or without its token.
#[track_caller]
fn waiting_for_a_person(asked: &Value) -> Outcome<String> {
    assert_eq!(
        asked["error"]["code"], "command.needs_confirmation",
        "{asked}"
    );
    let token = asked["error"]["details"]["token"]
        .as_str()
        .ok_or_else(|| format!("a token in {asked}"))?;
    Ok(token.to_owned())
}

/// A gate over `registry` for `source`, with the settings by default, its router started on
/// `threads`.
fn gate_on(
    registry: &Arc<Registry>,
    source: CallSource,
    threads: &dyn ServeThreads,
) -> io::Result<GateHost> {
    GateHost::new(
        Arc::clone(registry),
        source,
        &McpSettings::default(),
        threads,
    )
}

/// A gate over `registry`, on the threads of the tool, whose source is an agent that reads and
/// whose changes wait for a person: each call of `Control` is answered
/// `command.needs_confirmation`.
fn confirming_gate(registry: &Arc<Registry>) -> io::Result<GateHost> {
    let grants = Grants::NONE
        .grant(Effect::Observe)
        .under_confirmation(Effect::Control);
    gate_on(
        registry,
        agent_source_with(TEST_AGENT, grants, false),
        &StdThreads,
    )
}

/// A call of `relay.value.set` carrying `value` (queued for the boundary) through `gate`, on a
/// thread of its own: what the gate answers it, once the thread ends.
fn set_on_a_thread(gate: &GateHost, value: u32) -> std::thread::JoinHandle<Vec<u8>> {
    let gate = gate.clone();
    std::thread::spawn(move || gate.call(&HostCall::new(LaterCommand::NAME, &value_args(value))))
}

#[test]
fn gate_host_answers_each_call_with_its_own_envelope() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    let calls = McpSettings::default().call_threads();
    let queued = u32::try_from(calls)?;
    // Every place of the table taken at once by a call queued for the boundary, and as many
    // calls answered at once beside them.
    let mut callers = Vec::new();
    for value in 0..queued * 2 {
        let gate = gate.clone();
        callers.push(std::thread::spawn(move || {
            let name = if value < queued {
                LaterCommand::NAME
            } else {
                NowCommand::NAME
            };
            (value, gate.call(&HostCall::new(name, &value_args(value))))
        }));
    }
    boundary.apply(&registry, queued)?;
    let mut invocations = HashSet::new();
    for caller in callers {
        let (value, answer) = joined(caller, "the answer of a call")?;
        let answer = json_of(&answer)?;
        assert_eq!(answer["status"], "done", "{answer}");
        assert_eq!(answer["result"]["value"], value, "{answer}");
        let invocation = answer["invocation"]["id"].as_str().ok_or("an invocation")?;
        assert!(invocations.insert(invocation.to_owned()), "{answer}");
    }
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

/// The calls answered at a boundary before the one counted: what a frame of a host that serves
/// MCP does at rest, its first allocations behind it.
const WARM_ROUNDS: u32 = 8;

#[test]
fn router_wake_allocates_nothing() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    // Steady state: calls answered at a boundary, one after the other, before counting.
    for value in 0..WARM_ROUNDS {
        let caller = set_on_a_thread(&gate, value);
        boundary.apply(&registry, 1)?;
        joined(caller, "the answer of a call of the warm rounds")?;
    }
    // A call queued for the boundary: the boundary that applies it wakes the router, on this
    // thread, as the boundary of a frame does; that boundary counted, every allocation on it.
    let caller = set_on_a_thread(&gate, WARM_ROUNDS);
    let mut woken = None;
    until("the boundary that applies the call", || {
        let mut applied = 0;
        let counted = allocations_of!(|| applied = boundary.step(&registry));
        if applied > 0 {
            woken = Some(counted);
        }
        applied > 0
    })?;
    let answer = json_of(&joined(caller, "the answer of the call counted")?)?;
    assert_eq!(answer["result"]["value"], WARM_ROUNDS, "{answer}");
    assert_eq!(woken, Some(0));
    Ok(())
}

#[test]
fn calls_waiting_for_a_place_each_take_one_given_back() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    let places = McpSettings::default().call_threads();
    // Twice as many calls as places, each queued for the boundary: as many wait for a place
    // as there are places.
    let calls = u32::try_from(2 * places)?;
    let callers: Vec<_> = (0..calls)
        .map(|value| (value, set_on_a_thread(&gate, value)))
        .collect();
    until("as many calls asleep waiting for a place as places", || {
        gate.calls_waiting_for_a_place() == places
    })?;
    // The calls in their places answered at the boundary: their places given back one after
    // the other, each wakes one call that waits, which takes it and is answered at a boundary
    // after (one boundary applies every call queued: counted all together).
    boundary.apply(&registry, calls)?;
    for (value, caller) in callers {
        let answer = json_of(&joined(caller, "the answer of a call")?)?;
        assert_eq!(answer["result"]["value"], value, "{answer}");
    }
    assert_eq!(gate.calls_waiting_for_a_place(), 0);
    Ok(())
}

#[test]
fn gate_host_router_sleeps_at_rest() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    // Its first round, then asleep: nothing woke it.
    let asleep = asleep_at_rest(&gate)?;
    let first = gate.router_rounds();
    // Calls answered at once, a job launched, and a boundary with nothing to apply: nothing
    // wakes the router.
    for value in 0..64 {
        gate.call(&HostCall::new(NowCommand::NAME, &value_args(value)));
    }
    launched(&gate)?;
    assert_eq!(boundary.step(&registry), 0);
    assert_eq!(gate.router_rounds(), first);
    // The end of the job, which no call waits for: one wake of the registry, no call on its
    // way through the gate. The router's round takes the envelope and counts it, the registry
    // keeping the result for `job.status` as it is taken, then serves the waits that end may
    // meet, in the same round: nothing wakes it again. Then it falls asleep, no wake waiting:
    // the fact the test waits for.
    boundary.run_jobs(&registry);
    until("the router asleep again after the end of the job", || {
        gate.router_sleeps() > asleep
    })?;
    assert_eq!(gate.unclaimed_envelopes(), 1);
    assert_eq!(gate.router_rounds(), first + 1);
    assert_eq!(gate.router_sleeps(), asleep + 1);
    let (woken, asleep) = (gate.router_rounds(), gate.router_sleeps());
    // Asleep again: the same calls at once and an empty boundary leave it asleep.
    for value in 0..64 {
        gate.call(&HostCall::new(NowCommand::NAME, &value_args(value)));
    }
    assert_eq!(boundary.step(&registry), 0);
    assert_eq!(gate.router_rounds(), woken);
    assert_eq!(gate.router_sleeps(), asleep);
    Ok(())
}

/// Threads of a host whose router starts only when the test says so: its thread is started,
/// its body waits for the word of the test.
struct HeldRouter {
    go: Mutex<Option<Receiver<()>>>,
}

impl HeldRouter {
    /// The threads, and the word that starts the router.
    fn held() -> (Sender<()>, Self) {
        let (go, held) = mpsc::channel();
        (
            go,
            Self {
                go: Mutex::new(Some(held)),
            },
        )
    }
}

impl ServeThreads for HeldRouter {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        let go = self
            .go
            .locked()
            .take()
            .ok_or_else(|| io::Error::other("one thread only"))?;
        std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // The word of the test, or the test gone (it failed on the way): the router
                // starts either way, and no close waits for it for ever.
                let _word = go.recv();
                body();
            })
            .map(drop)
    }
}

/// Whether `answer` is `link.interrupted`.
fn interrupted(answer: &[u8]) -> Result<bool, serde_json::Error> {
    let answer = json_of(answer)?;
    Ok(answer["status"] == "failed" && answer["error"]["code"] == "link.interrupted")
}

#[test]
fn gate_host_close_answers_waiting_calls() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let (go, threads) = HeldRouter::held();
    let gate = agent_gate_on(&registry, &threads)?;
    let queued = 3;
    let callers: Vec<_> = (0..queued)
        .map(|value| set_on_a_thread(&gate, value))
        .collect();
    // Every call deposited and applied: their envelopes wait for the router, not started.
    boundary.apply(&registry, queued)?;
    let closing = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.close())
    };
    // Each waiting call hears `link.interrupted`: never a silence.
    for caller in callers {
        let answer = joined(caller, "the answer of a waiting call")?;
        assert!(
            interrupted(&answer)?,
            "{}",
            String::from_utf8_lossy(&answer)
        );
    }
    // A call after the close hears it at once.
    assert!(interrupted(
        &gate.call(&HostCall::new(NowCommand::NAME, "{}"))
    )?);
    // The router starts, finds no call waiting for the envelopes, leaves them, and ends: the
    // close returns, and again at once.
    go.send(())?;
    joined(closing, "the end of the close")?;
    gate.close();
    assert_eq!(gate.unclaimed_envelopes(), u64::from(queued));
    Ok(())
}

#[test]
fn gate_host_closes_while_a_call_is_in_the_gate() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    let finished = registry.topic("job.finished").ok_or("job.finished")?;
    let topics = json!({"topics": ["job.finished"]}).to_string();
    let subscribed = json_of(&gate.call(&HostCall::new(EVENT_SUBSCRIBE, &topics)))?;
    assert_eq!(subscribed["status"], "done", "{subscribed}");
    let (inside, inside_told) = mpsc::channel();
    let (word, word_heard) = mpsc::channel();
    *HELD_IN_THE_GATE.locked() = Some((inside, word_heard));
    let held = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.call(&HostCall::new(HeldCommand::NAME, &value_args(5))))
    };
    // The call is in the gate, the source under its lock: the close neither waits for it nor
    // panics, and a call after it hears `link.interrupted` at once.
    inside_told
        .recv_timeout(FACT_WAIT)
        .map_err(|_| "the call in the gate")?;
    gate.close();
    gate.close();
    assert!(interrupted(
        &gate.call(&HostCall::new(NowCommand::NAME, &value_args(6)))
    )?);
    // The call deposited gets its one answer: the gate answered it.
    word.send(())?;
    let answer = json_of(&joined(held, "the answer of the call held in the gate")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["value"], 5, "{answer}");
    // The call held the source while the gate closed: the connection ended as the call left it,
    // its handles still there.
    assert_eq!(registry.subscribers(finished), 0);
    Ok(())
}

#[test]
fn gate_host_wait_answers_when_the_job_ends() -> Outcome {
    let (registry, boundary) = registry()?;
    let gate = gate(&registry)?;
    let job = launched(&gate)?;
    // A wait asked of the gate, the job not stepped: the call is held until its job ends, not
    // answered `pending` at once; it woke the router, which found nothing to answer yet and
    // fell asleep again until the deadline: the fact the test waits for.
    let asleep = asleep_at_rest(&gate)?;
    let waiting = wait_on_a_thread(&gate, &job, LONG_WAIT_MS);
    until("the router asleep again, the wait held", || {
        gate.router_sleeps() > asleep
    })?;
    assert!(!waiting.is_finished(), "a wait held until its job ends");
    // The job ends: the router takes its end (which no call waits for, counted) and, in the same
    // round, serves the wait its result meets; the call held gets the report of the job ended.
    boundary.run_jobs(&registry);
    let answer = json_of(&joined(waiting, "the answer of the wait")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["id"], job, "{answer}");
    assert_eq!(answer["result"]["state"], "finished", "{answer}");
    assert_eq!(gate.unclaimed_envelopes(), 1);
    Ok(())
}

/// A wait whose deadline a test meets: its length decides nothing (the answer is the fact the
/// test waits for), it only leaves the router a round before the deadline on a machine at rest.
const SHORT_WAIT_MS: u64 = 100;

#[test]
fn gate_host_router_sleeps_until_the_nearest_deadline() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    // A job never stepped: nothing but its deadline answers a wait on it.
    let job = launched(&gate)?;
    let asleep = asleep_at_rest(&gate)?;
    let rounds = gate.router_rounds();
    let answer = json_of(&joined(
        wait_on_a_thread(&gate, &job, SHORT_WAIT_MS),
        "the answer of the wait at its deadline",
    )?)?;
    // At its deadline, the report of the job still running.
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["state"], "running", "{answer}");
    // The router woke for the wait its call brought, slept until the deadline, and woke at it,
    // by nothing else: one round each (the first answers it already, on a machine slow enough
    // to let the deadline pass before it), then asleep without a wait, a sleep after each round;
    // no round more for the time it slept. The router asleep after a round, one at least (the
    // answer is handed in a round, counted once it is over), is the fact.
    until("the router asleep after its last round", || {
        let woken = gate.router_rounds() - rounds;
        woken > 0 && gate.router_sleeps() - asleep == woken
    })?;
    let woken = gate.router_rounds() - rounds;
    assert!((1..=2).contains(&woken), "{woken} rounds for one wait");
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn gate_host_close_answers_a_held_wait() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    let job = launched(&gate)?;
    let asleep = asleep_at_rest(&gate)?;
    let waiting = wait_on_a_thread(&gate, &job, LONG_WAIT_MS);
    until("the router asleep again, the wait held", || {
        gate.router_sleeps() > asleep
    })?;
    // The host stops serving its registry: the call held hears `link.interrupted`, with its
    // invocation, never a silence.
    gate.close();
    let answer = joined(waiting, "the answer of the wait held at the close")?;
    assert!(
        interrupted(&answer)?,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    let answer = json_of(&answer)?;
    assert_ne!(
        answer["invocation"]["id"],
        t3dd_command::InvocationId::NONE.to_string(),
        "{answer}"
    );
    Ok(())
}

/// `envelope` without what two calls never share: the number of the call, and of the job it
/// launched.
fn without_numbers(mut envelope: Value) -> Value {
    envelope["invocation"]["id"] = Value::Null;
    envelope["job"] = Value::Null;
    envelope
}

#[test]
fn a_call_in_the_process_is_answered_as_a_value() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    let calls = [
        // A result.
        (NowCommand::NAME, "done"),
        // A refusal.
        ("relay.nothing.get", "failed"),
        // A job launched.
        (WorkCommand::NAME, "pending"),
    ];
    let args = value_args(4);
    let mut answers = Vec::new();
    for (name, status) in calls {
        let call = HostCall::new(name, &args);
        let value = gate.call_value(&call);
        assert_eq!(value["status"], status, "{value}");
        answers.push((value, json_of(&gate.call(&call))?));
    }
    // The gate closed: `link.interrupted`.
    gate.close();
    let call = HostCall::new(NowCommand::NAME, &args);
    let value = gate.call_value(&call);
    assert_eq!(value["error"]["code"], "link.interrupted", "{value}");
    answers.push((value, json_of(&gate.call(&call))?));
    // The same envelope as the text of the tool, read.
    for (value, read) in answers {
        assert_eq!(without_numbers(value), without_numbers(read));
    }
    Ok(())
}

#[test]
fn link_interrupted_reads_as_an_envelope() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    gate.close();
    // A call after the close hears `link.interrupted`, the envelope `t3dd_command` makes (its
    // form is checked there).
    let answer = gate.call(&HostCall::new(NowCommand::NAME, &value_args(1)));
    assert!(
        interrupted(&answer)?,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    // Read by the server as any envelope: the result of a tool that failed.
    let mut server = McpServer::new(Box::new(gate.clone()), McpSettings::default());
    let mut written = Vec::new();
    let line = format!("{}\n", call(1, NowCommand::NAME, json!({"value": 1})));
    serve_lines_on(
        &mut server,
        Box::new(io::Cursor::new(line.into_bytes())),
        &mut written,
        &StdThreads,
    )?;
    let lines: Vec<Value> = written
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(serde_json::from_slice)
        .collect::<Result<_, _>>()?;
    let answer = lines
        .iter()
        .find(|line| line["id"] == 1)
        .ok_or("the answer of the call")?;
    let result = &answer["result"];
    assert_eq!(result["isError"], true, "{result}");
    assert_eq!(
        result["structuredContent"]["error"]["code"],
        "link.interrupted"
    );
    Ok(())
}

/// The job a call of `relay.value.run` through `gate` launched.
fn launched(gate: &GateHost) -> Outcome<String> {
    let answer = json_of(&gate.call(&HostCall::new(WorkCommand::NAME, &value_args(1))))?;
    Ok(answer["job"]
        .as_str()
        .ok_or_else(|| format!("a job: {answer}"))?
        .to_owned())
}

/// One job more than the table of `gate` has `places`, each launched through it: a wait on
/// each holds every place, and leaves one waiting for a place.
fn launched_past_the_places(gate: &GateHost, places: usize) -> Outcome<Vec<String>> {
    (0..=places).map(|_| launched(gate)).collect()
}

/// The arguments of a `job.wait` of `job`, `wait_ms` long.
fn wait_args(job: &str, wait_ms: u64) -> String {
    json!({"id": job, "wait_ms": wait_ms}).to_string()
}

/// What a `job.wait` of `job`, `wait_ms` long, through `gate` answers.
fn waited(gate: &GateHost, job: &str, wait_ms: u64) -> Result<Value, serde_json::Error> {
    json_of(&gate.call(&HostCall::new(JOB_WAIT, &wait_args(job, wait_ms))))
}

/// A `job.wait` of `job`, `wait_ms` long, through `gate`, on a thread of its own: what the gate
/// answers it, once the thread ends.
fn wait_on_a_thread(gate: &GateHost, job: &str, wait_ms: u64) -> std::thread::JoinHandle<Vec<u8>> {
    let (gate, args) = (gate.clone(), wait_args(job, wait_ms));
    std::thread::spawn(move || gate.call(&HostCall::new(JOB_WAIT, &args)))
}

/// A call of `name` with `args` through `gate`, on a thread of its own, as a server makes it:
/// with its flag of cancellation, `cancelled`. What the gate answers it, once the thread ends.
fn cancellable_call(
    gate: &GateHost,
    name: &'static str,
    args: String,
    cancelled: &Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<u8>> {
    let (gate, cancelled) = (gate.clone(), Arc::clone(cancelled));
    std::thread::spawn(move || {
        let mut call = HostCall::new(name, &args);
        call.cancelled = Some(&cancelled);
        gate.call(&call)
    })
}

/// A `job.wait` of `job`, as long as no test lasts, through `gate`, on a thread of its own, as a
/// server makes it: with its flag of cancellation, `cancelled`.
fn cancellable_wait(
    gate: &GateHost,
    job: &str,
    cancelled: &Arc<AtomicBool>,
) -> std::thread::JoinHandle<Vec<u8>> {
    cancellable_call(gate, JOB_WAIT, wait_args(job, LONG_WAIT_MS), cancelled)
}

/// Cancels the call whose flag is `cancelled`, as a server does: the flag set, then the host
/// told.
fn cancel_held(gate: &GateHost, cancelled: &AtomicBool) {
    cancelled.store(true, Ordering::Release);
    gate.call_cancelled(cancelled);
}

#[test]
fn held_waits_keep_their_bound_and_give_their_places_back() -> Outcome {
    // One wait at most for the source: the least `command.max_waiting_calls` admits.
    let mut settings = command_settings();
    settings.max_waiting_calls = t3dd_command::settings::bounds::MAX_WAITING_CALLS_LEAST;
    let (registry, boundary) = registry_with(&settings)?;
    let gate = gate(&registry)?;
    let busy = t3dd_command::codes::BUSY.as_str();
    // The one place taken by a wait held; the next wait refused at once, never held.
    let first = launched(&gate)?;
    let asleep = asleep_at_rest(&gate)?;
    let held = wait_on_a_thread(&gate, &first, LONG_WAIT_MS);
    until("the router asleep again, the first wait held", || {
        gate.router_sleeps() > asleep
    })?;
    let second = launched(&gate)?;
    assert_eq!(waited(&gate, &second, LONG_WAIT_MS)?["error"]["code"], busy);
    // The jobs end: the wait held answers, and gives its place back.
    boundary.run_jobs(&registry);
    let answer = json_of(&joined(held, "the answer of the first wait")?)?;
    assert_eq!(answer["result"]["state"], "finished", "{answer}");
    // A wait whose time passes answers at its deadline, held until then, and gives its place
    // back too.
    let third = launched(&gate)?;
    let answer = json_of(&joined(
        wait_on_a_thread(&gate, &third, SHORT_WAIT_MS),
        "the answer of the third wait, at its deadline",
    )?)?;
    assert_eq!(answer["result"]["state"], "running", "{answer}");
    // Two waits at once, the one place free again: one is held, the other refused. The refusal
    // comes once the one place is taken, so the wait held is registered by then, before any job
    // runs: it is held, not answered at once for a job already over. Were the place of the third
    // still taken, both would be refused.
    let (fourth, fifth) = (launched(&gate)?, launched(&gate)?);
    let mut both = vec![
        (
            fourth.clone(),
            wait_on_a_thread(&gate, &fourth, LONG_WAIT_MS),
        ),
        (fifth.clone(), wait_on_a_thread(&gate, &fifth, LONG_WAIT_MS)),
    ];
    until("one of the two waits answered", || {
        both.iter().any(|(_, waiting)| waiting.is_finished())
    })?;
    let refused = both
        .iter()
        .position(|(_, waiting)| waiting.is_finished())
        .ok_or("a wait answered")?;
    let (_, refused) = both.remove(refused);
    let answer = json_of(&joined(refused, "the answer of the wait refused")?)?;
    assert_eq!(answer["error"]["code"], busy, "{answer}");
    let (job, held) = both.pop().ok_or("the other wait")?;
    boundary.run_jobs(&registry);
    let answer = json_of(&joined(held, "the answer of the wait held")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["id"], job, "{answer}");
    assert_eq!(answer["result"]["state"], "finished", "{answer}");
    Ok(())
}

#[test]
fn a_held_read_answers_when_its_event_is_sorted() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    // Both topics kept by another reader; the sorter of the engine, played by the test.
    let (heard, mut sorter) = listen(
        &registry,
        &["job.finished", "job.progress"],
        t3dd_command::test_support::TEST_LISTENER,
    )?;
    let (finished, progress) = (heard[0], heard[1]);
    let publish = |topic, sorter: &mut t3dd_command::EventSorter| {
        registry.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            t3dd_command::InvocationId::NONE,
            [0; t3dd_command::EVENT_PAYLOAD_WORDS],
        );
        registry.sort_events(sorter);
    };
    // A read of `job.finished` that waits, held: the router asleep again after it.
    let asleep = asleep_at_rest(&gate)?;
    let args = json!({"topics": ["job.finished"], "after": 0, "wait_ms": LONG_WAIT_MS});
    let reading = {
        let (gate, args) = (gate.clone(), args.to_string());
        std::thread::spawn(move || gate.call(&HostCall::new(EVENT_READ, &args)))
    };
    until("the router asleep again, the read held", || {
        gate.router_sleeps() > asleep
    })?;
    // An event of another topic does not answer it. (Read by the subscription of the test, it
    // wakes the endpoint all the same: a topic numbered that a live reader reads wakes it,
    // `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.3; the test of the sorter in `t3dd_command` counts those
    // wakes on the thread that sorts. The router, woken, finds nothing for this read.)
    publish(progress, &mut sorter);
    assert!(!reading.is_finished(), "a read answered by another topic");
    // An event of its topic: the sorter wakes the router, which answers the read with it, long
    // before its deadline.
    publish(finished, &mut sorter);
    let answer = json_of(&joined(reading, "the answer of the read held")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(
        answer["result"]["events"].as_array().map(Vec::len),
        Some(1),
        "{answer}"
    );
    Ok(())
}

#[test]
fn a_cancelled_held_wait_gives_its_place_back() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    let job = launched(&gate)?;
    // A wait held: it brought the nearest deadline from none to its own, and the router fell
    // asleep until it once it read it.
    let asleep = asleep_at_rest(&gate)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let held = cancellable_wait(&gate, &job, &cancelled);
    until("the router asleep again, the wait held", || {
        gate.router_sleeps() > asleep
    })?;
    // Every other place taken by a call queued for a boundary, and one more such call waiting
    // for a place: the wait holds one of them.
    let places = u32::try_from(McpSettings::default().call_threads())?;
    let queued: Vec<_> = (0..places)
        .map(|value| set_on_a_thread(&gate, value))
        .collect();
    until("every place taken, a call waiting for one", || {
        gate.calls_waiting_for_a_place() == 1
    })?;
    // Its client cancels it: it leaves at once with no answer, and the call that waited takes
    // its place.
    cancel_held(&gate, &cancelled);
    let left = joined(held, "the wait cancelled")?;
    assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
    until("the place taken by the call that waited for one", || {
        gate.calls_waiting_for_a_place() == 0
    })?;
    // The queued calls are answered at the boundary; nothing answered the wait gone.
    boundary.apply(&registry, places)?;
    for queued in queued {
        let answer = json_of(&joined(queued, "the answer of a queued call")?)?;
        assert_eq!(answer["status"], "done", "{answer}");
    }
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn a_call_cancelled_before_its_place_never_passes_the_gate() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    let job = launched(&gate)?;
    // Every place taken by a call queued for a boundary, one more waiting for a place.
    let places = u32::try_from(McpSettings::default().call_threads())?;
    let queued: Vec<_> = (0..=places)
        .map(|value| set_on_a_thread(&gate, value))
        .collect();
    until("every place taken, a call waiting for one", || {
        gate.calls_waiting_for_a_place() == 1
    })?;
    // A wait and a change wait for a place too, and are cancelled there: no call of the gate is
    // found for them.
    let flags = [
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    ];
    let cancelled = [
        cancellable_wait(&gate, &job, &flags[0]),
        cancellable_call(&gate, LaterCommand::NAME, value_args(places + 1), &flags[1]),
    ];
    until("the two calls waiting for a place", || {
        gate.calls_waiting_for_a_place() == 3
    })?;
    for flag in &flags {
        cancel_held(&gate, flag);
    }
    // The places come back as the boundary answers the queued calls: each cancelled call, once
    // it takes one, gives it back at once with no answer, and never reaches the boundary.
    boundary.apply(&registry, places + 1)?;
    for call in cancelled {
        let left = joined(call, "a call cancelled before its place")?;
        assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
    }
    for queued in queued {
        let answer = json_of(&joined(queued, "the answer of a queued call")?)?;
        assert_eq!(answer["status"], "done", "{answer}");
    }
    assert_eq!(boundary.step(&registry), 0);
    Ok(())
}

#[test]
fn a_burst_of_cancelled_waits_leaves_nothing() -> Outcome {
    // As many waits for the source as the table has places, and one: when every one is held,
    // the last waits for a place, and the waits of the source are full.
    let places = McpSettings::default().call_threads();
    let mut settings = command_settings();
    settings.max_waiting_calls = u32::try_from(places + 1)?;
    let (registry, _boundary) = registry_with(&settings)?;
    let gate = gate(&registry)?;
    let hold_all = |gate: &GateHost| -> Outcome<_> {
        // Every job launched first: a launch is a call too, which would wait for a place once
        // the waits hold them all.
        let jobs = launched_past_the_places(gate, places)?;
        let waits: Vec<_> = jobs
            .iter()
            .map(|job| {
                let cancelled = Arc::new(AtomicBool::new(false));
                (cancellable_wait(gate, job, &cancelled), cancelled)
            })
            .collect();
        until(
            "every place held by a wait, one more waiting for one",
            || gate.calls_waiting_for_a_place() == 1,
        )?;
        Ok(waits)
    };
    // Every wait cancelled at once: each leaves with no answer, the last once it took the place
    // of another; no answer is left to no one.
    let waits = hold_all(&gate)?;
    for (_, cancelled) in &waits {
        cancel_held(&gate, cancelled);
    }
    for (held, _) in waits {
        let left = joined(held, "a wait cancelled")?;
        assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
    }
    assert_eq!(gate.calls_waiting_for_a_place(), 0);
    assert_eq!(gate.unclaimed_envelopes(), 0);
    // Nothing is left of them: as many waits again are each held, none refused `busy` for a
    // place of the source a wait gone kept, and the close answers every one.
    let waits = hold_all(&gate)?;
    gate.close();
    for (held, _) in waits {
        let answer = joined(held, "a wait at the close")?;
        assert!(
            interrupted(&answer)?,
            "{}",
            String::from_utf8_lossy(&answer)
        );
    }
    Ok(())
}

/// The rounds of [`every_held_wait_is_answered_while_calls_cross_the_router`]: each one a chance
/// for a call to hold the source while the router serves the waits at their deadline.
const CROSSINGS: usize = 100;

/// A wait whose time passes almost at once: its deadline falls while the calls cross.
const CROSSING_WAIT_MS: u64 = 1;

#[test]
fn every_held_wait_is_answered_while_calls_cross_the_router() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    // Calls through the gate, one after the other, as long as the test runs: each takes the
    // source, and may hold it when a deadline brings the router to serve the waits; the router
    // then sleeps until that call gives the source back and wakes it.
    let mut crossing = Crossing::start(&gate);
    let mut rounds = Ok(());
    for round in 0..CROSSINGS {
        // Two waits held, whose time passes at once: each gets its own answer, at its deadline.
        let waits = (0..2)
            .map(|_| {
                launched(&gate).map(|job| (wait_on_a_thread(&gate, &job, CROSSING_WAIT_MS), job))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (waiting, job) in waits {
            rounds = joined(waiting, "the answer of a wait held")
                .map_err(|error| format!("round {round}: {error}"))
                .and_then(|answer| json_of(&answer).map_err(|error| error.to_string()))
                .and_then(|answer| {
                    (answer["status"] == "done" && answer["result"]["id"] == job.as_str())
                        .then_some(())
                        .ok_or_else(|| format!("round {round}: {answer}"))
                });
            if rounds.is_err() {
                break;
            }
        }
        if rounds.is_err() {
            break;
        }
    }
    crossing.stop()?;
    rounds?;
    // Every answer of a wait went to its call: none was left to no one.
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

/// Calls through a gate, one after the other, until stopped, or dropped (a test that failed on
/// the way): never left running.
struct Crossing {
    stop: Arc<AtomicBool>,
    /// The calls answered so far.
    made: Arc<AtomicUsize>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Crossing {
    /// The calls through `gate`, started.
    fn start(gate: &GateHost) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let made = Arc::new(AtomicUsize::new(0));
        let thread = {
            let (gate, stop, made) = (gate.clone(), Arc::clone(&stop), Arc::clone(&made));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    gate.call(&HostCall::new(NowCommand::NAME, &value_args(0)));
                    made.fetch_add(1, Ordering::Relaxed);
                }
            })
        };
        Self {
            stop,
            made,
            thread: Some(thread),
        }
    }

    /// The calls answered so far.
    fn made(&self) -> usize {
        self.made.load(Ordering::Relaxed)
    }

    /// Stops the calls and waits for their thread, once.
    fn stop(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        self.thread.take().map_or(Ok(()), |thread| {
            joined(thread, "the end of the crossing calls")
        })
    }
}

impl Drop for Crossing {
    fn drop(&mut self) {
        // Past its bound, the thread is left: the test has failed already.
        let _ended = self.stop();
    }
}

/// The calls queued for a boundary in [`a_burst_of_calls_wakes_the_router_only_to_serve`], each
/// applied by a boundary of its own.
const BURST_QUEUED: u32 = 16;

/// The calls answered at once that make the burst, at the least, across the queued ones.
const BURST_CALLS: usize = 2_000;

/// The threads that make the burst, each calling one call after the other.
const BURST_THREADS: usize = 4;

#[test]
fn a_burst_of_calls_wakes_the_router_only_to_serve() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    asleep_at_rest(&gate)?;
    let rounds = gate.router_rounds();
    // Calls answered at once, from several threads, all the while: each holds the source in its
    // turn, while the router is woken by the boundaries that answer the queued calls.
    let mut crossings: Vec<Crossing> = (0..BURST_THREADS).map(|_| Crossing::start(&gate)).collect();
    let made = |crossings: &[Crossing]| crossings.iter().map(Crossing::made).sum::<usize>();
    for value in 0..BURST_QUEUED {
        let queued = set_on_a_thread(&gate, value);
        boundary.apply(&registry, 1)?;
        let answer = json_of(&joined(queued, "the answer of a queued call")?)?;
        assert_eq!(answer["result"]["value"], value, "{answer}");
    }
    until("the burst made", || made(&crossings) >= BURST_CALLS)?;
    for crossing in &mut crossings {
        crossing.stop()?;
    }
    // Nothing to serve (no wait, no approved call): a round for each wake that brings an
    // envelope (the boundary of each queued call), and one more at most when its envelope came
    // before its call took its place; never one per call of the burst.
    let woken = gate.router_rounds() - rounds;
    assert!(
        woken <= 2 * u64::from(BURST_QUEUED),
        "{woken} rounds for {} calls, {BURST_QUEUED} of them answered at a boundary",
        made(&crossings)
    );
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn a_burst_of_waits_wakes_the_router_for_the_nearest_deadline_only() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    // One wait more than the table has places, each on a job never stepped: one of them waits
    // for a place, once every other holds its own.
    let places = McpSettings::default().call_threads();
    let jobs = launched_past_the_places(&gate, places)?;
    let (first, others) = jobs.split_first().ok_or("a job")?;
    // The first wait brings the nearest deadline from none to its own: it wakes the router, which
    // reads it and falls asleep until it. Its sleep is counted after its round: the count of the
    // rounds, read once the sleep is seen, is that of a router asleep.
    let asleep = asleep_at_rest(&gate)?;
    let mut waits = vec![wait_on_a_thread(&gate, first, LONG_WAIT_MS)];
    until("the router asleep until the first deadline", || {
        gate.router_sleeps() > asleep
    })?;
    let rounds = gate.router_rounds();
    // Every other wait at once, each later than the nearest: none wakes the router.
    waits.extend(
        others
            .iter()
            .map(|job| wait_on_a_thread(&gate, job, LONG_WAIT_MS)),
    );
    until(
        "every place taken by a wait, one more waiting for a place",
        || gate.calls_waiting_for_a_place() == 1,
    )?;
    // The close answers every wait and ends the router, its last round counted when it returns:
    // the count is whole, and nothing but the close woke the router since the first wait.
    gate.close();
    for waiting in waits {
        let answer = joined(waiting, "the answer of a wait at the close")?;
        assert!(
            interrupted(&answer)?,
            "{}",
            String::from_utf8_lossy(&answer)
        );
    }
    let woken = gate.router_rounds() - rounds;
    assert_eq!(
        woken,
        1,
        "{woken} rounds for {} waits and the close",
        jobs.len()
    );
    Ok(())
}

#[test]
fn gate_host_router_takes_an_approved_call() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = confirming_gate(&registry)?;
    asleep_at_rest(&gate)?;
    let asked = json_of(&gate.call(&HostCall::new(LaterCommand::NAME, &value_args(3))))?;
    let token = waiting_for_a_person(&asked)?;
    // A person approves it, the source holding no wait: the router takes the call again all the
    // same, at the wake of the approval, and its boundary applies it.
    let mut person = t3dd_command::test_support::ordinary_interface_person();
    approved_by_a_person(&registry, &mut person, &token)?;
    boundary.apply(&registry, 1)?;
    assert_eq!(registry.approved_calls_to_take(), 0);
    // Its envelope, which no call waits for (its caller heard the confirmation asked), counted.
    until("the envelope of the approved call, counted", || {
        gate.unclaimed_envelopes() == 1
    })?;
    Ok(())
}

#[test]
fn gate_host_source_is_an_agent_without_approve() -> Outcome {
    let (registry, mut boundary) = registry()?;
    // The same source, held by a terminal, keeps `approve`: an unknown token is not found.
    let mut terminal = agent_source(9, true);
    let approve = json!({"token": "1"}).to_string();
    let kept = registry
        .call(
            &mut terminal,
            CallRequest::json("confirmation.approve", &approve),
        )
        .ready()
        .ok_or("an answer now")?;
    assert_ne!(
        kept.error_code().map(|code| code.as_str()),
        Some("command.permission_denied")
    );
    // Given to the gate, `approve` is taken from it: only a person approves.
    let gate = gate_on(&registry, agent_source(TEST_AGENT, true), &StdThreads)?;
    let refused = json_of(&gate.call(&HostCall::new("confirmation.approve", &approve)))?;
    assert_eq!(
        refused["error"]["code"], "command.permission_denied",
        "{refused}"
    );
    // A call through the gate is of the origin `link`, of the source given, as the record of
    // the boundary keeps it.
    let waiting = set_on_a_thread(&gate, 1);
    boundary.apply(&registry, 1)?;
    joined(waiting, "the answer of the call at the boundary")?;
    let record = registry.calls_page(TrackId::MAIN, 0, 16);
    let applied = record.calls.first().ok_or("the call recorded")?;
    assert_eq!(applied.origin, CallOrigin::Link.byte());
    assert_eq!(
        applied.invocation().source,
        agent_source(TEST_AGENT, false).id(),
        "the call went by the source given"
    );
    Ok(())
}

/// A subscription an agent takes by `tools/call` through the gate is its connection's, and goes
/// with it: the connection lives while one handle of the gate does (the server's, the host's);
/// when the last one goes, the connection ends, and the topic it kept keeps nothing more
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3, §4). Fault posed: the gate never
/// ends its source → the subscription outlives the connection, a place of
/// `event.max_subscriptions` taken for nothing; or it ends it with the first handle that goes →
/// the subscription is lost while the other handle still serves.
#[test]
fn the_end_of_the_gate_gives_its_subscriptions_back() -> Outcome {
    let (registry, _boundary) = registry()?;
    let finished = registry.topic("job.finished").ok_or("job.finished")?;
    let server = gate(&registry)?;
    let host = server.clone();
    let args = json!({"topics": ["job.finished"]}).to_string();
    let subscribed = json_of(&server.call(&HostCall::new(EVENT_SUBSCRIBE, &args)))?;
    assert_eq!(subscribed["status"], "done", "{subscribed}");
    assert_eq!(registry.subscribers(finished), 1);
    // The server's handle goes: the host still holds the connection, and its subscription.
    drop(server);
    assert_eq!(registry.subscribers(finished), 1);
    // The last handle goes: the connection ends, its subscription with it.
    drop(host);
    assert_eq!(registry.subscribers(finished), 0);
    Ok(())
}

/// A gate closed ends its connection at once, whoever keeps another handle of it (a server that
/// outlives the close). Fault posed: the source ends with the last handle → the subscription
/// outlives the close.
#[test]
fn a_gate_closed_gives_its_subscriptions_back_whoever_keeps_a_handle() -> Outcome {
    let (registry, _boundary) = registry()?;
    let finished = registry.topic("job.finished").ok_or("job.finished")?;
    let server = gate(&registry)?;
    let host = server.clone();
    let args = json!({"topics": ["job.finished"]}).to_string();
    let subscribed = json_of(&server.call(&HostCall::new(EVENT_SUBSCRIBE, &args)))?;
    assert_eq!(subscribed["status"], "done", "{subscribed}");
    assert_eq!(registry.subscribers(finished), 1);
    // The host closes the gate, the handle of the server still there: a connection closed keeps
    // nothing in the engine.
    host.close();
    assert_eq!(registry.subscribers(finished), 0);
    host.close();
    // Nor does a call that comes after.
    let refused = json_of(&server.call(&HostCall::new(EVENT_SUBSCRIBE, &args)))?;
    assert_eq!(refused["error"]["code"], "link.interrupted", "{refused}");
    assert_eq!(registry.subscribers(finished), 0);
    Ok(())
}

/// The input of a plan B the test feeds, line by line: closed when the test drops its sender.
/// Its thread is recorded at each read; when `held`, its drop waits for the word of the test.
struct FedInput {
    lines: ChannelInput,
    readers: Arc<Mutex<HashSet<ThreadId>>>,
    /// Said to the test when its drop begins, and the word it waits for then.
    held: Option<(Sender<()>, Receiver<()>)>,
    dropped: Arc<AtomicBool>,
}

impl Read for FedInput {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        channel_input::read_buffered(self, out)
    }
}

impl BufRead for FedInput {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.readers.locked().insert(std::thread::current().id());
        self.lines.fill_buf()
    }

    fn consume(&mut self, taken: usize) {
        self.lines.consume(taken);
    }
}

impl Drop for FedInput {
    fn drop(&mut self) {
        if let Some((dropping, word)) = self.held.take() {
            let _told = dropping.send(());
            let _heard = word.recv();
        }
        self.dropped.store(true, Ordering::SeqCst);
    }
}

/// A plan B served on a thread of the test, fed line by line.
struct Serving {
    feed: Option<Sender<Vec<u8>>>,
    written: Receiver<Vec<u8>>,
    serving: std::thread::JoinHandle<io::Result<bool>>,
    readers: Arc<Mutex<HashSet<ThreadId>>>,
}

impl Serving {
    /// Serves `server` on `threads`; with `held`, the drop of the input waits for the word of
    /// the test. The thread answers, once the server returned, whether the input was dropped.
    fn open(
        mut server: McpServer,
        threads: Arc<dyn ServeThreads>,
        held: Option<(Sender<()>, Receiver<()>)>,
    ) -> Self {
        let (feed, lines) = mpsc::channel();
        let (out, written) = mpsc::channel();
        let readers = Arc::new(Mutex::new(HashSet::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let input = FedInput {
            lines: ChannelInput::new(lines),
            readers: Arc::clone(&readers),
            held,
            dropped: Arc::clone(&dropped),
        };
        let serving = std::thread::spawn(move || {
            let mut output = ChannelOutput {
                lines: out,
                line: Vec::new(),
            };
            serve_lines_on(&mut server, Box::new(input), &mut output, threads.as_ref())?;
            Ok(dropped.load(Ordering::SeqCst))
        });
        Self {
            feed: Some(feed),
            written,
            serving,
            readers,
        }
    }

    /// Writes `message`, one line.
    fn send(&self, message: &Value) -> Outcome {
        self.send_line(message.to_string().into_bytes())
    }

    /// Writes `line` as it is, then its line break.
    fn send_line(&self, mut line: Vec<u8>) -> Outcome {
        line.push(b'\n');
        self.feed
            .as_ref()
            .ok_or("the input is closed")?
            .send(line)?;
        Ok(())
    }

    /// The messages written up to the answer to `id`, that answer included.
    fn until_answer(&self, id: u64) -> Outcome<Vec<Value>> {
        let mut got = Vec::new();
        loop {
            let line = self
                .written
                .recv_timeout(FACT_WAIT)
                .map_err(|_| format!("no answer to {id} in time, after {got:?}"))?;
            let value: Value = serde_json::from_slice(&line)?;
            let done = value["id"] == id;
            got.push(value);
            if done {
                return Ok(got);
            }
        }
    }

    /// Ends the input.
    fn end(&mut self) {
        self.feed = None;
    }

    /// Waits for the server to return: whether the input was dropped by then, and every line
    /// written that the test had not read.
    fn returned(self) -> Outcome<(bool, Vec<Value>)> {
        let (returned, rest) = self.outcome()?;
        Ok((returned?, rest))
    }

    /// Waits for the server to return: what it returned, and every line written that the test
    /// had not read.
    fn outcome(self) -> Outcome<(io::Result<bool>, Vec<Value>)> {
        let returned = joined(self.serving, "the end of the server")?;
        let rest = self
            .written
            .try_iter()
            .map(|line| serde_json::from_slice(&line))
            .collect::<Result<_, _>>()?;
        Ok((returned, rest))
    }
}

/// A call of `name` with `arguments`, of the revision `2026-07-28`.
fn call(id: u64, name: &str, arguments: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments, "_meta": meta()}),
    )
}

/// The `_meta` of a request of the revision `2026-07-28`, of a client that answers
/// elicitations.
fn meta() -> Value {
    let mut meta = meta_latest();
    meta["io.modelcontextprotocol/clientCapabilities"] = json!({"elicitation": {}});
    meta
}

/// The threads of a host of the tests: the tool's, each recorded with its name.
#[derive(Default)]
struct RecordedThreads {
    started: Mutex<Vec<(&'static str, ThreadId)>>,
}

impl RecordedThreads {
    fn ids(&self) -> HashSet<ThreadId> {
        self.started.locked().iter().map(|(_, id)| *id).collect()
    }
}

impl ServeThreads for RecordedThreads {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(body)?;
        self.started.locked().push((name, thread.thread().id()));
        Ok(())
    }
}

/// A host of one command, `session.info`, answered at once; the threads that called it, and a
/// mark that it is still there.
struct Recorded {
    callers: Arc<Mutex<HashSet<ThreadId>>>,
    _alive: Arc<()>,
}

impl McpHost for Recorded {
    fn generation(&self) -> u64 {
        1
    }
    fn catalog(&self) -> Vec<u8> {
        catalogue_of(&[SESSION_INFO])
    }
    fn call(&self, _call: &HostCall<'_>) -> Vec<u8> {
        self.callers.locked().insert(std::thread::current().id());
        done(json!({}))
    }
}

/// A server over [`Recorded`]; what records its callers, and what says the host is gone.
fn recorded_server() -> (McpServer, Arc<Mutex<HashSet<ThreadId>>>, Weak<()>) {
    let callers = Arc::new(Mutex::new(HashSet::new()));
    let alive = Arc::new(());
    let weak = Arc::downgrade(&alive);
    let host = Recorded {
        callers: Arc::clone(&callers),
        _alive: alive,
    };
    (
        McpServer::new(Box::new(host), McpSettings::default()),
        callers,
        weak,
    )
}

#[test]
fn lines_served_on_given_threads() -> Outcome {
    let (server, callers, _alive) = recorded_server();
    let threads = Arc::new(RecordedThreads::default());
    let given: Arc<dyn ServeThreads> = threads.clone();
    let mut serving = Serving::open(server, given, None);
    // Calls sent at once: the group grows to serve them.
    for id in 1..=4 {
        serving.send(&call(id, SESSION_INFO, json!({})))?;
    }
    // Answered in the order the calls end, whatever the order they came in.
    let mut answered = HashSet::new();
    while answered.len() < 4 {
        let line = serving
            .written
            .recv_timeout(FACT_WAIT)
            .map_err(|_| format!("the answers of the four calls; seen {answered:?}"))?;
        let line: Value = serde_json::from_slice(&line)?;
        if let Some(id) = line["id"].as_u64() {
            answered.insert(id);
        }
    }
    serving.end();
    let readers = Arc::clone(&serving.readers);
    serving.returned()?;
    let given = threads.ids();
    let readers = readers.locked().clone();
    let callers = callers.locked().clone();
    // The input is read, and the host called, only on threads the host gave: none other.
    assert!(
        !readers.is_empty() && readers.is_subset(&given),
        "{readers:?} {given:?}"
    );
    assert!(
        !callers.is_empty() && callers.is_subset(&given),
        "{callers:?} {given:?}"
    );
    assert!(readers.is_disjoint(&callers));
    Ok(())
}

/// How long the test gives a server that does not wait for its threads to return on its own,
/// before it lets the input go: only a probe; a server that waits passes however long it is.
const EARLY_RETURN_PROBE: Duration = Duration::from_millis(200);

#[test]
fn server_waits_for_its_threads_before_returning() -> Outcome {
    let (server, _callers, alive) = recorded_server();
    let (dropping, dropping_told) = mpsc::channel();
    let (word, word_heard) = mpsc::channel();
    let mut serving = Serving::open(server, Arc::new(StdThreads), Some((dropping, word_heard)));
    serving.send(&call(1, SESSION_INFO, json!({})))?;
    serving.until_answer(1)?;
    serving.end();
    // The reader read the end and drops its input: its drop waits for the word of the test.
    dropping_told.recv_timeout(FACT_WAIT)?;
    let Serving {
        feed: _,
        written: _written,
        serving,
        readers: _,
    } = serving;
    let (returned, waiting) = mpsc::channel();
    std::thread::spawn(move || {
        let _gone = returned.send(serving.join());
    });
    // A server that returned now would have left its reader running.
    let dropped = match waiting.recv_timeout(EARLY_RETURN_PROBE) {
        Ok(joined) => joined.map_err(|_| "the server panicked")??,
        Err(_) => {
            word.send(())?;
            waiting
                .recv_timeout(FACT_WAIT)?
                .map_err(|_| "the server panicked")??
        }
    };
    assert!(dropped, "the server returned before its reader ended");
    // Its threads of calls are gone too: none holds the host any more.
    assert!(
        alive.upgrade().is_none(),
        "a thread of calls still holds the host"
    );
    Ok(())
}

/// A plan B over a gate of `registry`, served on the threads of the tool.
fn served_gate(registry: &Arc<Registry>, settings: McpSettings) -> Outcome<(Serving, GateHost)> {
    let (serving, gate, _inbox) = served_gate_on(registry, settings, &StdThreads)?;
    Ok((serving, gate))
}

/// A plan B over a gate of `registry` whose router starts on `router`.
fn served_gate_on(
    registry: &Arc<Registry>,
    settings: McpSettings,
    router: &dyn ServeThreads,
) -> Outcome<(Serving, GateHost, SettingsInbox)> {
    // The source of an agent with the scopes of the settings, as the host gives it.
    let source = agent_source_with(TEST_AGENT, settings.grants(), false);
    let gate = GateHost::new(Arc::clone(registry), source, &settings, router)?;
    let server = McpServer::new(Box::new(gate.clone()), settings);
    let inbox = server.settings_inbox();
    Ok((
        Serving::open(server, Arc::new(StdThreads), None),
        gate,
        inbox,
    ))
}

#[test]
fn no_line_written_is_a_request() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let settings =
        McpSettings::default().with_grants(&[Effect::Observe], false, &[Effect::Control]);
    let (mut serving, gate) = served_gate(&registry, settings)?;
    let mut lines = Vec::new();
    serving.send(&request(
        1,
        "initialize",
        json!({"protocolVersion": "2025-11-25"}),
    ))?;
    lines.extend(serving.until_answer(1)?);
    serving.send(&request(2, "server/discover", json!({"_meta": meta()})))?;
    lines.extend(serving.until_answer(2)?);
    serving.send(&request(3, "tools/list", json!({"_meta": meta()})))?;
    lines.extend(serving.until_answer(3)?);
    serving.send(&call(4, NowCommand::NAME, json!({"value": 4})))?;
    lines.extend(serving.until_answer(4)?);
    // A change that waits for a person: asked by a result, never by a request of the server.
    serving.send(&call(5, LaterCommand::NAME, json!({"value": 5})))?;
    lines.extend(serving.until_answer(5)?);
    serving.send(&request(6, "prompts/list", json!({})))?;
    lines.extend(serving.until_answer(6)?);
    serving.send(&request(7, "ping", json!({})))?;
    lines.extend(serving.until_answer(7)?);
    serving.end();
    let (_, rest) = serving.returned()?;
    lines.extend(rest);
    gate.close();
    assert!(
        lines
            .iter()
            .any(|line| line["result"]["resultType"] == "input_required")
    );
    for line in &lines {
        let answer = line.get("id").is_some() && line.get("method").is_none();
        let notification = line.get("id").is_none()
            && line["method"]
                .as_str()
                .is_some_and(|method| method.starts_with("notifications/"));
        assert!(answer || notification, "{line}");
    }
    // Nothing reached the boundary: the change waited for a person.
    assert_eq!(boundary.step(&registry), 0);
    Ok(())
}

/// What the tests of a cancelled call rest on: the least `mcp.concurrent_calls` read is the
/// least admitted, and it is one call served at once.
#[test]
fn the_least_concurrent_calls_read_is_the_least_admitted() -> Outcome {
    let least = u32::try_from(least_unsigned(McpSettings::CONCURRENT_CALLS)?)?;
    assert_eq!(least, 1, "the tests of a cancelled call rest on one place");
    assert!(McpSettings::default().with_concurrent_calls(least).is_ok());
    assert!(
        McpSettings::default()
            .with_concurrent_calls(least - 1)
            .is_err()
    );
    Ok(())
}

/// A plan B over a gate of `registry` serving one call at once, whose router has not started:
/// call 1 deposited and applied by `boundary` (its envelope waits for the router, and the call
/// waits for its envelope), then cancelled, and a `ping` answered after the cancellation was
/// read (the server knows the call is cancelled). The next call is served only from the place
/// of the cancelled one. Gives the word that starts the router, the plan B, the gate, and the
/// lines read up to the answer of the `ping`.
fn cancelled_in_its_place(
    registry: &Arc<Registry>,
    boundary: &mut Boundary,
) -> Outcome<(Sender<()>, Serving, GateHost, Vec<Value>)> {
    let settings = changing_settings().with_concurrent_calls(u32::try_from(least_unsigned(
        McpSettings::CONCURRENT_CALLS,
    )?)?)?;
    let (go, router) = HeldRouter::held();
    let (serving, gate, _inbox) = served_gate_on(registry, settings, &router)?;
    serving.send(&call(1, LaterCommand::NAME, json!({"value": 1})))?;
    boundary.apply(registry, 1)?;
    serving.send(&cancel(1))?;
    serving.send(&request(2, "ping", json!({})))?;
    let before = serving.until_answer(2)?;
    Ok((go, serving, gate, before))
}

#[test]
fn a_cancelled_call_gets_nothing_and_its_place_comes_back_with_its_envelope() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let (go, mut serving, gate, before) = cancelled_in_its_place(&registry, &mut boundary)?;
    // The envelope comes after the cancellation: handed to the call that waits in its place,
    // which gives the place back then; the server drops it, nothing written (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2).
    go.send(())?;
    // The place given back: the next call is served, and answered.
    serving.send(&call(3, LaterCommand::NAME, json!({"value": 3})))?;
    boundary.apply(&registry, 1)?;
    let after = serving.until_answer(3)?;
    serving.end();
    let (_, rest) = serving.returned()?;
    gate.close();
    for line in before.iter().chain(&after).chain(&rest) {
        assert_ne!(line["id"], 1, "an answer to a cancelled call: {line}");
    }
    // Its envelope went to the call that waited for it, not left as no one's.
    assert_eq!(gate.unclaimed_envelopes(), 0);
    assert_eq!(
        after
            .last()
            .map(|answer| answer["result"]["structuredContent"]["result"]["value"].clone()),
        Some(Value::from(3))
    );
    Ok(())
}

#[test]
fn the_end_of_the_input_during_a_call_returns_after_its_answer() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let settings = changing_settings();
    let (mut serving, gate) = served_gate(&registry, settings)?;
    serving.send(&call(1, LaterCommand::NAME, json!({"value": 1})))?;
    serving.end();
    // The call waits for the boundary while the input has ended: the server waits for it.
    boundary.apply(&registry, 1)?;
    let (_, written) = serving.returned()?;
    gate.close();
    let answer = written
        .iter()
        .find(|line| line["id"] == 1)
        .ok_or("the answer of the call in flight")?;
    assert_eq!(
        answer["result"]["structuredContent"]["result"]["value"], 1,
        "{answer}"
    );
    Ok(())
}

/// Threads of a host that start the first threads asked, as many as it was given, and refuse
/// every other one.
struct ThreadsUpTo {
    left: AtomicUsize,
}

impl ThreadsUpTo {
    /// The first `threads` threads asked start.
    fn new(threads: usize) -> Self {
        Self {
            left: AtomicUsize::new(threads),
        }
    }
}

impl ServeThreads for ThreadsUpTo {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        self.left
            .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(1)
            })
            .map_err(|_| io::Error::other("no thread more for this host"))?;
        StdThreads.spawn(name, body)
    }
}

/// Whether `answer` says the server takes no call more: `-32603`, and why.
fn no_call_more(answer: Option<&Value>) -> Result<bool, String> {
    let answer = answer.ok_or("an answer")?;
    Ok(answer["error"]["code"] == -32603
        && answer["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("no call more")))
}

#[test]
fn a_thread_that_does_not_start_leaves_no_request_unanswered() -> Outcome {
    let (server, _callers, _alive) = recorded_server();
    // The reader starts; the thread the first call needs does not.
    let serving = Serving::open(server, Arc::new(ThreadsUpTo::new(1)), None);
    serving.send(&call(1, SESSION_INFO, json!({})))?;
    let refused = serving.until_answer(1)?;
    // The call that needed the thread hears that the server takes no call more, and so does
    // every call read after: never a silence. Any other request is answered as before.
    serving.send(&request(2, "ping", json!({})))?;
    let pinged = serving.until_answer(2)?;
    serving.send(&call(3, SESSION_INFO, json!({})))?;
    let after = serving.until_answer(3)?;
    assert!(no_call_more(refused.last())?, "{refused:?}");
    assert_eq!(
        pinged.last().map(|answer| &answer["result"]),
        Some(&json!({}))
    );
    assert!(no_call_more(after.last())?, "{after:?}");
    // At the end of its input, the server returns the error of the thread, none left behind.
    ended_with_an_error(serving)?;
    Ok(())
}

/// A host whose `bake.run` answers at once a job it launched, numbered as they come (`1v1`,
/// `2v1`…); whose `bake.hold` says it is inside, waits for the word of the test, then answers a
/// job it launched the same way; which tells the test the arguments of each `job.cancel`; and
/// which answers any other command at once.
struct HeldThenJob {
    inside: Sender<()>,
    word: Mutex<Receiver<()>>,
    cancels: Sender<String>,
    launched: AtomicU32,
}

impl HeldThenJob {
    /// The envelope of the next job launched.
    fn launch(&self) -> Vec<u8> {
        let job = self.launched.fetch_add(1, Ordering::AcqRel) + 1;
        json!({"format": "t3dd.result.v1", "status": "pending", "result": null,
               "job": format!("{job}v1")})
        .to_string()
        .into_bytes()
    }
}

impl McpHost for HeldThenJob {
    fn generation(&self) -> u64 {
        1
    }

    fn catalog(&self) -> Vec<u8> {
        catalogue_of(&["bake.hold", "bake.run", JOB_CANCEL, SESSION_INFO])
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        match call.name {
            "bake.hold" => {
                let _told = self.inside.send(());
                // The word of the test, or its bound when the test failed on the way.
                let _heard = self.word.locked().recv_timeout(FACT_WAIT);
                self.launch()
            }
            "bake.run" => self.launch(),
            JOB_CANCEL => {
                let _told = self.cancels.send(call.args.to_owned());
                done(json!({}))
            }
            _ => done(json!({})),
        }
    }
}

/// A plan B over a [`HeldThenJob`] whose reader and one thread of calls start, and no thread
/// more; what the test reads and says to the host: the word that a hold is inside, the word
/// that lets it go, the arguments of each `job.cancel`.
fn served_on_one_thread_of_calls() -> (Serving, Receiver<()>, Sender<()>, Receiver<String>) {
    let (inside, inside_told) = mpsc::channel();
    let (word, word_heard) = mpsc::channel();
    let (cancels, cancelled) = mpsc::channel();
    let host = HeldThenJob {
        inside,
        word: Mutex::new(word_heard),
        cancels,
        launched: AtomicU32::new(0),
    };
    let server = McpServer::new(Box::new(host), McpSettings::default());
    let serving = Serving::open(server, Arc::new(ThreadsUpTo::new(2)), None);
    (serving, inside_told, word, cancelled)
}

/// The end of `serving`, its input ended: the error it returns, and every line written that
/// the test had not read.
fn ended_with_an_error(mut serving: Serving) -> Outcome<Vec<Value>> {
    serving.end();
    let (returned, rest) = serving.outcome()?;
    if returned.is_ok() {
        return Err("the server returned no error".into());
    }
    Ok(rest)
}

#[test]
fn a_server_that_takes_no_call_more_serves_every_other_message() -> Outcome {
    let (serving, inside_told, word, cancelled) = served_on_one_thread_of_calls();
    serving.send(&call(1, "bake.hold", json!({})))?;
    inside_told.recv_timeout(FACT_WAIT)?;
    // A second call needs a thread more: it hears that the server takes no call more.
    serving.send(&call(2, SESSION_INFO, json!({})))?;
    let refused = serving.until_answer(2)?;
    assert!(no_call_more(refused.last())?, "{refused:?}");
    // Then the client cancels the call in flight, and writes a line that is not JSON, a
    // notification and a request: each served as before.
    serving.send(&cancel(1))?;
    serving.send_line(b"not JSON".to_vec())?;
    serving.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
    serving.send(&request(3, "ping", json!({})))?;
    let served = serving.until_answer(3)?;
    assert_eq!(served.len(), 2, "{served:?}");
    assert_eq!(served[0]["id"], Value::Null, "{served:?}");
    assert_eq!(served[0]["error"]["code"], -32700, "{served:?}");
    assert_eq!(served[1]["result"], json!({}), "{served:?}");
    // The call in flight ends: cancelled, it is not answered, and the job it launched is
    // cancelled, on the thread the group has.
    word.send(())?;
    assert_eq!(cancelled.recv_timeout(FACT_WAIT)?, r#"{"id":"1v1"}"#);
    let rest = ended_with_an_error(serving)?;
    for line in refused.iter().chain(&served).chain(&rest) {
        assert_ne!(line["id"], 1, "an answer to a cancelled call: {line}");
    }
    // No other job cancelled.
    assert_eq!(
        cancelled.try_iter().collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn a_cancellation_whose_thread_does_not_start_never_waits_behind_a_call() -> Outcome {
    let (serving, inside_told, word, cancelled) = served_on_one_thread_of_calls();
    // Two jobs launched (`1v1`, `2v1`), their calls answered; then a call held on the one
    // thread of calls, which will launch a third.
    serving.send(&call(1, "bake.run", json!({})))?;
    serving.until_answer(1)?;
    serving.send(&call(2, "bake.run", json!({})))?;
    serving.until_answer(2)?;
    serving.send(&call(3, "bake.hold", json!({})))?;
    inside_told.recv_timeout(FACT_WAIT)?;
    // The client cancels the job of the first call: a thread more would cancel it, which does
    // not start. The server takes no call more.
    serving.send(&cancel(1))?;
    serving.send(&call(4, SESSION_INFO, json!({})))?;
    let after = serving.until_answer(4)?;
    assert!(no_call_more(after.last())?, "{after:?}");
    // The job of the first call is cancelled while the one thread of calls is held: well before
    // the host lets a call forgotten go by itself (`FACT_WAIT`).
    assert_eq!(cancelled.recv_timeout(FACT_WAIT / 2)?, r#"{"id":"1v1"}"#);
    // Let go, the call held is answered, and no other job is cancelled.
    word.send(())?;
    serving.until_answer(3)?;
    ended_with_an_error(serving)?;
    assert_eq!(
        cancelled.try_iter().collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn gate_host_close_answers_the_calls_waiting_for_a_place() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let (go, threads) = HeldRouter::held();
    let gate = agent_gate_on(&registry, &threads)?;
    // Every place of the table taken by a call that waits for its envelope (the router not
    // started), and at least two calls more waiting for a place than the close gives places
    // back: each place given back wakes one of them, which finds the gate closed and wakes no
    // other; the wake of the close itself must reach all the rest, one call would not do.
    let places = u32::try_from(McpSettings::default().call_threads())?;
    let callers: Vec<_> = (0..=2 * places + 1)
        .map(|value| set_on_a_thread(&gate, value))
        .collect();
    boundary.apply(&registry, places)?;
    // Every call more asleep, waiting for a place, before the close: none finds it closed on
    // its way, without needing a wake.
    let more = callers.len() - usize::try_from(places)?;
    until("the calls more, asleep waiting for a place", || {
        gate.calls_waiting_for_a_place() == more
    })?;
    let closing = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.close())
    };
    // Each, waiting for its envelope or for a place, hears `link.interrupted`.
    for caller in callers {
        let answer = joined(
            caller,
            "the answer of a call waiting for an envelope or a place",
        )?;
        assert!(
            interrupted(&answer)?,
            "{}",
            String::from_utf8_lossy(&answer)
        );
    }
    // Each answered: none counted as waiting for a place any more.
    assert_eq!(gate.calls_waiting_for_a_place(), 0);
    go.send(())?;
    joined(closing, "the end of the close")?;
    Ok(())
}

/// A waker of another endpoint.
struct OtherEndpoint;

impl OutboundWaker for OtherEndpoint {
    fn wake(&self) {}
}

#[test]
fn gate_host_refused_by_a_registry_that_wakes_another_endpoint_takes_nothing() -> Outcome {
    let (registry, mut boundary) = registry()?;
    assert!(registry.set_waker(Box::new(OtherEndpoint)));
    // An envelope for the other endpoint, waiting in the registry.
    let mut person = t3dd_command::test_support::ordinary_interface_person();
    let queued = registry.call(
        &mut person,
        CallRequest::json(LaterCommand::NAME, &value_args(4)),
    );
    assert!(
        matches!(queued, CallTicket::Queued(_)),
        "the call is queued for the boundary"
    );
    boundary.apply(&registry, 1)?;
    let refused = gate(&registry);
    assert_eq!(
        refused.err().map(|error| error.kind()),
        Some(io::ErrorKind::AlreadyExists)
    );
    // Its router, started held, ended before the refusal returned (it holds the registry no
    // more), without a round: the envelope is still the other endpoint's.
    assert_eq!(
        Arc::strong_count(&registry),
        1,
        "the router refused is left"
    );
    assert!(registry.take_outbound().is_some());
    Ok(())
}

/// A registry serves one gate after another: the one closed, whoever keeps a handle of it, gives
/// its place back, and the next one, accepted, hears the answers of its calls. Fault posed: the
/// waker of the first left in the registry → the second is refused.
#[test]
fn a_gate_is_accepted_once_the_one_before_is_closed() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let first = gate(&registry)?;
    assert_eq!(
        gate(&registry).err().map(|error| error.kind()),
        Some(io::ErrorKind::AlreadyExists),
        "one at a time"
    );
    first.close();
    let second = gate(&registry)?;
    // The last handle of the first goes late: the waker of the second stays.
    drop(first);
    assert!(gate(&registry).is_err(), "the second still serves");
    let asked = set_on_a_thread(&second, 4);
    boundary.apply(&registry, 1)?;
    let answer = json_of(&asked.join().map_err(|_| "the call panicked")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    drop(second);
    gate(&registry)?;
    Ok(())
}

/// Threads of a host that start none.
struct NoThread;

impl ServeThreads for NoThread {
    fn spawn(&self, _name: &'static str, _body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        Err(io::Error::other("no thread for this host"))
    }
}

#[test]
fn gate_host_whose_router_does_not_start_is_an_error() -> Outcome {
    let (registry, _boundary) = registry()?;
    let refused = agent_gate_on(&registry, &NoThread);
    assert!(refused.is_err());
    // Nothing left behind: no waker installed, a gate made after it serves the registry.
    let gate = gate(&registry)?;
    let answer = json_of(&gate.call(&HostCall::new(NowCommand::NAME, &value_args(6))))?;
    assert_eq!(answer["result"]["value"], 6, "{answer}");
    Ok(())
}

/// Threads of a host that say when the body of their thread has ended.
struct EndsTold {
    ended: Arc<AtomicBool>,
}

impl ServeThreads for EndsTold {
    fn spawn(&self, name: &'static str, body: Box<dyn FnOnce() + Send>) -> io::Result<()> {
        let ended = Arc::clone(&self.ended);
        StdThreads.spawn(
            name,
            Box::new(move || {
                body();
                ended.store(true, Ordering::Release);
            }),
        )
    }
}

#[test]
fn the_last_handle_dropped_closes_the_gate() -> Outcome {
    let (registry, _boundary) = registry()?;
    let ended = Arc::new(AtomicBool::new(false));
    let gate = agent_gate_on(
        &registry,
        &EndsTold {
            ended: Arc::clone(&ended),
        },
    )?;
    let other = gate.clone();
    drop(gate);
    // A handle left: the router serves on.
    assert!(!ended.load(Ordering::Acquire));
    drop(other);
    // The last one gone: the gate closes, and its router ends.
    until("the end of the router", || ended.load(Ordering::Acquire))?;
    Ok(())
}

#[test]
fn a_cancelled_call_whose_envelope_comes_only_at_the_close_gets_nothing() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let (go, mut serving, gate, before) = cancelled_in_its_place(&registry, &mut boundary)?;
    // Its envelope waits for a router that never hands it: the close answers the call waiting
    // in its place; the server drops it, its place back.
    let closing = {
        let gate = gate.clone();
        std::thread::spawn(move || gate.close())
    };
    // The one place given back: the next call is served (and hears the gate closed).
    serving.send(&call(3, NowCommand::NAME, json!({"value": 3})))?;
    let after = serving.until_answer(3)?;
    go.send(())?;
    joined(closing, "the end of the close")?;
    serving.end();
    let (_, rest) = serving.returned()?;
    for line in before.iter().chain(&after).chain(&rest) {
        assert_ne!(line["id"], 1, "an answer to a cancelled call: {line}");
    }
    let third = after.last().ok_or("the answer of the third call")?;
    assert_eq!(
        third["result"]["structuredContent"]["error"]["code"], "link.interrupted",
        "{third}"
    );
    Ok(())
}

#[test]
fn two_closes_at_once_both_return() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    // A call that waits for its envelope, no boundary to answer it.
    let waiting = set_on_a_thread(&gate, 1);
    let closes: Vec<_> = (0..2)
        .map(|_| {
            let gate = gate.clone();
            std::thread::spawn(move || gate.close())
        })
        .collect();
    for close in closes {
        joined(close, "the end of a close")?;
    }
    let answer = joined(waiting, "the answer of the waiting call")?;
    assert!(
        interrupted(&answer)?,
        "{}",
        String::from_utf8_lossy(&answer)
    );
    Ok(())
}

#[test]
fn a_copy_posted_while_a_call_is_in_flight_leaves_that_call_as_it_started() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let settings = changing_settings();
    let (go, router) = HeldRouter::held();
    let (mut serving, _gate, inbox) = served_gate_on(&registry, settings.clone(), &router)?;
    serving.send(&call(1, LaterCommand::NAME, json!({"value": 1})))?;
    // In flight: deposited and applied, its envelope not handed yet.
    boundary.apply(&registry, 1)?;
    // A copy posted by the host while the server serves: taken by the next request.
    inbox.post(&settings.clone().with_text_mirror(TextMirror::Summary));
    serving.send(&call(2, NowCommand::NAME, json!({"value": 2})))?;
    let next = serving.until_answer(2)?;
    let text = |lines: &[Value]| -> Result<Value, String> {
        let answer = lines.last().ok_or("an answer")?;
        Ok(answer["result"]["content"][0]["text"].clone())
    };
    assert_eq!(text(&next)?, "relay.value.get done");
    // The call in flight ends with the settings it started with: its text block is the JSON of
    // its envelope.
    go.send(())?;
    let first = serving.until_answer(1)?;
    let copied = text(&first)?;
    let copied: Value = serde_json::from_str(copied.as_str().ok_or("a text block")?)?;
    assert_eq!(copied["result"]["value"], 1, "{copied}");
    serving.end();
    serving.returned()?;
    Ok(())
}

/// The arguments of `command.call` naming `name` with the value `value`, under the key of
/// request `key`.
fn keyed_args(name: &str, value: u32, key: &str) -> String {
    json!({"name": name, "args": {"value": value}, "request_key": key}).to_string()
}

/// A call of `command.call` with `args` through `gate`: what the gate answers it.
fn called_by_name(gate: &GateHost, args: &str) -> Result<Value, serde_json::Error> {
    json_of(&gate.call(&HostCall::new(t3dd_command::CALL_BY_NAME, args)))
}

#[test]
fn gate_host_call_again_with_its_key_runs_once() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let (go, threads) = HeldRouter::held();
    let gate = agent_gate_on(&registry, &threads)?;
    let args = keyed_args(LaterCommand::NAME, 5, "set-five");
    let first = {
        let (gate, args) = (gate.clone(), args.clone());
        std::thread::spawn(move || called_by_name(&gate, &args))
    };
    // The first call applied at the boundary: its answer waits for the router, not started.
    boundary.apply(&registry, 1)?;
    // Called again while the first waits for its answer: `busy` at once, worth retrying,
    // nothing queued, the key left in flight.
    let again = called_by_name(&gate, &args)?;
    assert_eq!(again["error"]["code"], "command.busy", "{again}");
    let advised = format!(" in {} ms ", registry.retry_after_ms(TrackId::MAIN));
    assert!(
        again["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains(&advised)),
        "{again}"
    );
    assert_eq!(boundary.step(&registry), 0);
    // The router hands the first its answer, which the key keeps.
    go.send(())?;
    let first = joined(first, "the answer of the first call")??;
    assert_eq!(first["status"], "done", "{first}");
    assert_eq!(first["result"]["value"], 5, "{first}");
    // Called again once answered: the answer kept, of the first invocation; nothing applied.
    let kept = called_by_name(&gate, &args)?;
    assert_eq!(kept["status"], "done", "{kept}");
    assert_eq!(kept["invocation"], first["invocation"], "{kept}");
    assert_eq!(kept["result"]["value"], 5, "{kept}");
    assert_eq!(boundary.step(&registry), 0);
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn gate_host_keeps_an_answer_given_at_once_under_its_key() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = gate(&registry)?;
    let first = called_by_name(&gate, &keyed_args(NowCommand::NAME, 3, "get-three"))?;
    assert_eq!(first["result"]["value"], 3, "{first}");
    // The same key, other arguments: the answer kept, the command not run again.
    let kept = called_by_name(&gate, &keyed_args(NowCommand::NAME, 4, "get-three"))?;
    assert_eq!(kept["invocation"], first["invocation"], "{kept}");
    assert_eq!(kept["result"]["value"], 3, "{kept}");
    // Another key runs.
    let other = called_by_name(&gate, &keyed_args(NowCommand::NAME, 4, "get-four"))?;
    assert_ne!(other["invocation"], first["invocation"], "{other}");
    assert_eq!(other["result"]["value"], 4, "{other}");
    Ok(())
}

#[test]
fn gate_host_keeps_the_end_of_a_job_the_router_hands_under_its_key() -> Outcome {
    let (registry, boundary) = registry()?;
    let gate = gate(&registry)?;
    let args = keyed_args(WorkCommand::NAME, 6, "run-six");
    let launched = called_by_name(&gate, &args)?;
    assert_eq!(launched["status"], "pending", "{launched}");
    // The end of the job goes through the router, which no call waits for: given to the source
    // before it is counted.
    boundary.run_jobs(&registry);
    until("the end of the job handed", || {
        gate.unclaimed_envelopes() == 1
    })?;
    let kept = called_by_name(&gate, &args)?;
    assert_eq!(kept["status"], "done", "{kept}");
    assert_eq!(kept["invocation"], launched["invocation"], "{kept}");
    assert_eq!(kept["result"]["value"], 6, "{kept}");
    // No second job.
    assert_eq!(boundary.jobs.held(), 0);
    Ok(())
}

/// The arguments of `command.call` naming `name` with the value `value`, under the key of
/// request `key`, waiting `wait_ms` for a job.
fn keyed_waiting_args(name: &str, value: u32, key: &str, wait_ms: u64) -> String {
    json!({"name": name, "args": {"value": value}, "request_key": key, "wait_ms": wait_ms})
        .to_string()
}

/// The wait the calls again of these tests ask when they must run out, in milliseconds: long
/// enough for nothing, short enough not to slow a test.
const RUNS_OUT_MS: u64 = 20;

#[test]
fn a_call_again_after_a_cancelled_job_wait_waits_its_own_bound_and_cancels_alone() -> Outcome {
    let (registry, boundary) = registry()?;
    let gate = gate(&registry)?;
    let key = "run-seven";
    // A job launched under the key, its call held until the job ends; then cancelled: its wait
    // leaves, the key stays in flight for the job, whose end comes through the router.
    let asleep = asleep_at_rest(&gate)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let first = cancellable_call(
        &gate,
        t3dd_command::CALL_BY_NAME,
        keyed_waiting_args(WorkCommand::NAME, 7, key, LONG_WAIT_MS),
        &cancelled,
    );
    until("the router asleep again, the first call held", || {
        gate.router_sleeps() > asleep
    })?;
    cancel_held(&gate, &cancelled);
    let left = joined(first, "the first call cancelled")?;
    assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
    // Called again: joined to the job in flight, it waits its own wait, then hears that the
    // first call runs still, with the delay `busy` advises; no second job.
    let again = called_by_name(
        &gate,
        &keyed_waiting_args(WorkCommand::NAME, 7, key, RUNS_OUT_MS),
    )?;
    assert_eq!(again["error"]["code"], "command.timeout", "{again}");
    assert_eq!(again["error"]["retryable"], true, "{again}");
    let advised = format!(" in {} ms ", registry.retry_after_ms(TrackId::MAIN));
    assert!(
        again["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains(&advised)),
        "{again}"
    );
    assert_eq!(boundary.jobs.held(), 1);
    // Called again with a long wait: it waits, which a call again without a wait now finds,
    // refused `busy`. Such a probe is answered at once and never takes a place to wait in, so
    // it never meets the call again in one.
    let probe = keyed_args(WorkCommand::NAME, 7, key);
    let cancelled = Arc::new(AtomicBool::new(false));
    let waiting = cancellable_call(
        &gate,
        t3dd_command::CALL_BY_NAME,
        keyed_waiting_args(WorkCommand::NAME, 7, key, LONG_WAIT_MS),
        &cancelled,
    );
    until("the call again waiting in its place", || {
        called_by_name(&gate, &probe).is_ok_and(|answer| answer["error"]["code"] == "command.busy")
    })?;
    assert!(!waiting.is_finished(), "the call again waits");
    // Cancelled while another call holds the source: it leaves at once, its place given back,
    // never the wait nor the key of the first call.
    let (inside, inside_told) = mpsc::channel();
    let (word, word_heard) = mpsc::channel();
    *HELD_FOR_A_KEY.locked() = Some((inside, word_heard));
    let holding = {
        let gate = gate.clone();
        std::thread::spawn(move || {
            gate.call(&HostCall::new(HeldForAKeyCommand::NAME, &value_args(1)))
        })
    };
    inside_told
        .recv_timeout(FACT_WAIT)
        .map_err(|_| "the source held in the gate")?;
    cancel_held(&gate, &cancelled);
    let left = joined(waiting, "the call again cancelled, the source held")?;
    assert!(left.is_empty(), "{}", String::from_utf8_lossy(&left));
    word.send(())?;
    joined(holding, "the call that held the source")?;
    // The key of the first call still in flight: a call again joins it, and runs nothing.
    let still = called_by_name(&gate, &probe)?;
    assert_eq!(still["error"]["code"], "command.timeout", "{still}");
    assert_eq!(boundary.jobs.held(), 1);
    // The job ends: its answer, which no call waits for, is kept under the key.
    boundary.run_jobs(&registry);
    until("the end of the job handed", || {
        gate.unclaimed_envelopes() == 1
    })?;
    let kept = called_by_name(&gate, &keyed_args(WorkCommand::NAME, 7, key))?;
    assert_eq!(kept["status"], "done", "{kept}");
    assert_eq!(kept["result"]["value"], 7, "{kept}");
    assert_eq!(boundary.jobs.held(), 0);
    Ok(())
}

#[test]
fn a_call_again_of_a_call_waiting_for_a_person_waits_its_own_bound() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = confirming_gate(&registry)?;
    let key = "set-eight";
    let asked = called_by_name(&gate, &keyed_args(LaterCommand::NAME, 8, key))?;
    let token = waiting_for_a_person(&asked)?;
    // Called again while it waits for a person: no second question, a wait of its own that
    // runs out.
    let again = called_by_name(
        &gate,
        &keyed_waiting_args(LaterCommand::NAME, 8, key, RUNS_OUT_MS),
    )?;
    assert_eq!(again["error"]["code"], "command.timeout", "{again}");
    // Called again with a long wait, then approved: the call again hears the answer.
    let waiting = {
        let gate = gate.clone();
        let args = keyed_waiting_args(LaterCommand::NAME, 8, key, LONG_WAIT_MS);
        std::thread::spawn(move || called_by_name(&gate, &args))
    };
    let mut person = CallSource::interface(1);
    approved_by_a_person(&registry, &mut person, &token)?;
    boundary.apply(&registry, 1)?;
    let answer = joined(waiting, "the answer of the call again")??;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["value"], 8, "{answer}");
    // Applied once: called again, the answer kept.
    let kept = called_by_name(&gate, &keyed_args(LaterCommand::NAME, 8, key))?;
    assert_eq!(kept["invocation"], answer["invocation"], "{kept}");
    assert_eq!(boundary.step(&registry), 0);
    Ok(())
}

#[test]
fn a_call_again_waits_its_bound_once_no_key_is_kept_any_more() -> Outcome {
    let (registry, _boundary) = registry()?;
    let gate = confirming_gate(&registry)?;
    let key = "set-nine";
    let asked = called_by_name(&gate, &keyed_args(LaterCommand::NAME, 9, key))?;
    waiting_for_a_person(&asked)?;
    // No key kept any more: the key of the call waiting for a person stays in flight, and a call
    // again joins it all the same, waiting the bound it asked.
    let before = command_settings();
    let none_kept = CommandSettingsValues {
        request_keys_kept: 0,
        ..before.clone()
    };
    let refused = registry.apply_settings(
        &none_kept,
        &t3dd_command::CommandSettingsChanged::between(&before, &none_kept),
    );
    assert_eq!(refused, t3dd_command::CommandSettingsChanged::NONE);
    let started = std::time::Instant::now();
    let again = called_by_name(
        &gate,
        &keyed_waiting_args(LaterCommand::NAME, 9, key, RUNS_OUT_MS),
    )?;
    assert!(started.elapsed() >= Duration::from_millis(RUNS_OUT_MS));
    assert_eq!(again["error"]["code"], "command.timeout", "{again}");
    Ok(())
}

/// The least bytes `command.request_keys_bytes` admits.
const LEAST_KEPT_BYTES: u64 = t3dd_command::settings::bounds::REQUEST_KEYS_BYTES_LEAST;

/// A registry whose answers kept under keys take the least bytes `command.request_keys_bytes`
/// admits, its boundary, and a gate over it.
type KeepingTheLeast = (Arc<Registry>, Boundary, GateHost);

/// [`KeepingTheLeast`], made.
fn gate_keeping_the_least_bytes() -> Outcome<KeepingTheLeast> {
    let (registry, boundary) = registry_with(&CommandSettingsValues {
        request_keys_bytes: LEAST_KEPT_BYTES,
        ..command_settings()
    })?;
    let gate = gate(&registry)?;
    Ok((registry, boundary, gate))
}

#[test]
fn an_answer_too_long_for_its_key_is_kept_as_its_refusal() -> Outcome {
    let least = LEAST_KEPT_BYTES;
    let (_registry, _boundary, gate) = gate_keeping_the_least_bytes()?;
    // An answer longer than what a key keeps: written whole, kept as its refusal.
    let args = keyed_args(TextCommand::NAME, u32::try_from(least)?, "long");
    let first = called_by_name(&gate, &args)?;
    assert_eq!(first["status"], "done", "{first}");
    let length = first["result"]["text"].as_str().map_or(0, str::len);
    assert_eq!(u64::try_from(length)?, least);
    let runs = TEXT_RUNS.load(Ordering::Relaxed);
    // Called again by its key: the refusal kept, which says the call was applied; not worth
    // retrying, and nothing run again.
    let again = called_by_name(&gate, &args)?;
    assert_eq!(
        again["error"]["code"], "command.answer_too_large",
        "{again}"
    );
    assert_ne!(again["error"]["retryable"], true, "{again}");
    assert_eq!(again["invocation"], first["invocation"], "{again}");
    assert!(
        again["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("too long to keep under its key")),
        "{again}"
    );
    assert_eq!(TEXT_RUNS.load(Ordering::Relaxed), runs);
    Ok(())
}

#[test]
fn an_answer_without_json_is_kept_as_a_short_refusal() -> Outcome {
    let (_registry, _boundary, gate) = gate_keeping_the_least_bytes()?;
    let args = keyed_args(NumberCommand::NAME, 1, "not-finite");
    // Its answer cannot be written: no text for it.
    let _first = gate.call(&HostCall::new(t3dd_command::CALL_BY_NAME, &args));
    let runs = NUMBER_RUNS.load(Ordering::Relaxed);
    // Called again by its key: the short refusal that says the call ran; nothing run again.
    let again = called_by_name(&gate, &args)?;
    assert_eq!(again["error"]["code"], "command.io_failed", "{again}");
    assert_ne!(again["error"]["retryable"], true, "{again}");
    assert_eq!(NUMBER_RUNS.load(Ordering::Relaxed), runs);
    Ok(())
}

/// Every refusal the keys of request make (`busy` of a call again, the `timeout` of a call again
/// joined, the short refusals kept in the place of an answer) is taken from `t3dd_command`, where
/// each is written once: none is written again in the code of this host.
#[test]
fn each_refusal_of_a_key_is_written_once() -> Outcome {
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let code = t3dd_base::test_support::code_files(&sources)?;
    Ok(t3dd_command::test_support::refusals_written_once(&code)?)
}

/// The command a client calls to add a player: a change of players, which the hook of a group
/// may date for the group.
const PLAYER_ADD: &str = "play.player.add";

/// A hook of the boundary of a group of the main track alone: each change of players dated at
/// `at`, the call answered by the main track, held by its boundary until the change applies.
struct DatingHook<'r> {
    registry: &'r Registry,
    at: TickIndex,
    /// The changes it dated.
    routed: u32,
}

impl<'r> DatingHook<'r> {
    /// A hook that has dated nothing yet; its date set before each boundary.
    fn new(registry: &'r Registry) -> Self {
        Self {
            registry,
            at: TickIndex(0),
            routed: 0,
        }
    }
}

impl t3dd_command::BoundaryHook for DatingHook<'_> {
    fn before_input(
        &mut self,
        _: &t3dd_command::PlayStamp,
        _: t3dd_command::CommandId,
    ) -> Result<(), t3dd_command::CommandError> {
        Ok(())
    }

    fn after_input(
        &mut self,
        _: &t3dd_command::PlayStamp,
        _: t3dd_command::CommandId,
        _: &dyn t3dd_command::PlayArgs,
    ) {
    }

    fn player_change(
        &mut self,
        call: t3dd_command::InvocationId,
        change: &t3dd_command::PlayerChange,
    ) -> Result<t3dd_command::ChangeRoute, t3dd_command::CommandError> {
        let receipt = self.registry.date_player_change(
            TrackId::MAIN,
            &[TrackId::MAIN],
            t3dd_command::DatedPlayerChange {
                call,
                change: *change,
                at: self.at,
                answered_by: TrackId::MAIN,
            },
        )?;
        self.routed += 1;
        Ok(t3dd_command::ChangeRoute::DatedForGroup(receipt))
    }
}

/// The steps past the step of its boundary a change dated by [`DatingHook`] applies at.
const STEPS_AHEAD: u64 = 2;

/// The steps past the step of its boundary a change never applied by a test is dated at.
const STEPS_NEVER: u64 = 1 << 20;

/// Boundaries of the main track with `hook`, each dating at `ahead` steps past its own, until
/// the hook dated a change: the call held by the boundary, its `pending` marked put out.
fn routed_to_the_group(
    boundary: &mut Boundary,
    registry: &Registry,
    hook: &mut DatingHook<'_>,
    ahead: u64,
) -> Result<(), String> {
    let before = hook.routed;
    until("a change of players dated for the group", || {
        hook.at = TickIndex(boundary.lot.tick() + ahead);
        boundary.lot.run_boundary_with(registry, Some(&mut *hook));
        hook.routed > before
    })
}

/// A call of `play.player.add` through `gate`, on a thread of its own, as a server makes it:
/// with its flag of cancellation, `cancelled`.
fn player_added(gate: &GateHost, cancelled: &Arc<AtomicBool>) -> std::thread::JoinHandle<Vec<u8>> {
    cancellable_call(gate, PLAYER_ADD, "{}".to_owned(), cancelled)
}

#[test]
fn a_marked_answer_by_the_boundary_waits_for_its_end() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let gate = gate(&registry)?;
    let caller = player_added(&gate, &Arc::default());
    let mut hook = DatingHook::new(&registry);
    routed_to_the_group(&mut boundary, &registry, &mut hook, STEPS_AHEAD)?;
    // Its `pending`, marked, is never the answer: the call waits for the boundary that ends it.
    until("the end of the change of players", || {
        boundary.step(&registry);
        caller.is_finished()
    })?;
    let answer = json_of(&joined(caller, "the answer of the change of players")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["player"], 1, "{answer}");
    assert!(answer.get("answer_follows").is_none(), "{answer}");
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn a_held_answer_past_its_deadline_answers_pending_without_mark() -> Outcome {
    let mut settings = command_settings();
    settings.job_wait_max_ms = u32::try_from(SHORT_WAIT_MS)?;
    let (registry, mut boundary) = registry_with(&settings)?;
    let gate = gate(&registry)?;
    let caller = player_added(&gate, &Arc::default());
    let mut hook = DatingHook::new(&registry);
    routed_to_the_group(&mut boundary, &registry, &mut hook, STEPS_NEVER)?;
    // No boundary more: only the deadline of the wait that holds it answers it.
    let answer = json_of(&joined(caller, "the answer at the deadline")?)?;
    assert_eq!(answer["status"], "pending", "{answer}");
    assert!(answer.get("answer_follows").is_none(), "{answer}");
    Ok(())
}

/// A registry whose source holds one wait at most, its gate, and a hook that dates for the main
/// track alone: the place a call held takes, given back or not.
fn one_wait() -> Outcome<(Arc<Registry>, Boundary, GateHost)> {
    let mut settings = command_settings();
    settings.max_waiting_calls = t3dd_command::settings::bounds::MAX_WAITING_CALLS_LEAST;
    let (registry, boundary) = registry_with(&settings)?;
    let gate = gate(&registry)?;
    Ok((registry, boundary, gate))
}

/// The next change of players through `gate` is held in the one place of wait of its source
/// until its end: the place was given back.
fn the_next_change_is_held_to_its_end(
    registry: &Registry,
    boundary: &mut Boundary,
    gate: &GateHost,
) -> Outcome {
    let next = player_added(gate, &Arc::default());
    let mut hook = DatingHook::new(registry);
    routed_to_the_group(boundary, registry, &mut hook, STEPS_AHEAD)?;
    until("the end of the next change of players", || {
        boundary.step(registry);
        next.is_finished()
    })?;
    let answer = json_of(&joined(next, "the answer of the next change")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    Ok(())
}

#[test]
fn a_cancelled_held_call_gives_its_place_back_at_once() -> Outcome {
    let (registry, mut boundary, gate) = one_wait()?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let caller = player_added(&gate, &cancelled);
    let mut hook = DatingHook::new(&registry);
    routed_to_the_group(&mut boundary, &registry, &mut hook, STEPS_NEVER)?;
    // Cancelled once its change was dated, before or after its marked answer was handed (each
    // order played step by step in the unit tests of the host): it leaves without a boundary
    // more, and without an answer.
    cancel_held(&gate, &cancelled);
    let answer = joined(caller, "the cancelled call leaves")?;
    assert!(answer.is_empty(), "{}", String::from_utf8_lossy(&answer));
    // Its wait gone from the source, if it held one: the next call is held in its place.
    the_next_change_is_held_to_its_end(&registry, &mut boundary, &gate)
}

#[test]
fn an_end_before_its_deadline_takes_its_wait_out_at_once() -> Outcome {
    let (registry, mut boundary, gate) = one_wait()?;
    // The end of the first call takes its wait out of the source as it is handed: the second
    // call finds the one place of wait free, and is held to its end too.
    the_next_change_is_held_to_its_end(&registry, &mut boundary, &gate)?;
    the_next_change_is_held_to_its_end(&registry, &mut boundary, &gate)?;
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}

#[test]
fn a_call_cancelled_before_its_boundary_leaves_at_its_marked_answer() -> Outcome {
    let (registry, mut boundary, gate) = one_wait()?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let caller = player_added(&gate, &cancelled);
    until("the call queued for the boundary", || {
        registry.calls_waiting(TrackId::MAIN)
    })?;
    // Cancelled while queued: it keeps its place until its envelope comes (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2
    // (c)), then leaves without holding a wait of the source.
    cancel_held(&gate, &cancelled);
    let mut hook = DatingHook::new(&registry);
    routed_to_the_group(&mut boundary, &registry, &mut hook, STEPS_NEVER)?;
    let answer = joined(caller, "the cancelled call leaves")?;
    assert!(answer.is_empty(), "{}", String::from_utf8_lossy(&answer));
    // Its marked answer went to no call, counted.
    assert_eq!(gate.unclaimed_envelopes(), 1);
    the_next_change_is_held_to_its_end(&registry, &mut boundary, &gate)
}

#[test]
fn a_marked_answer_by_the_boundary_waits_for_its_end_through_the_plan_b() -> Outcome {
    let (registry, mut boundary) = registry()?;
    let settings = changing_settings();
    let (mut serving, gate) = served_gate(&registry, settings)?;
    serving.send(&call(1, PLAYER_ADD, json!({})))?;
    serving.end();
    let mut hook = DatingHook::new(&registry);
    routed_to_the_group(&mut boundary, &registry, &mut hook, STEPS_AHEAD)?;
    // The server waits for the end of the call, which the boundary of its step puts out.
    for _ in 0..=STEPS_AHEAD {
        boundary.step(&registry);
    }
    let (_, written) = serving.returned()?;
    gate.close();
    let answer = written
        .iter()
        .find(|line| line["id"] == 1)
        .ok_or("the answer of the change of players")?;
    let envelope = &answer["result"]["structuredContent"];
    assert_eq!(envelope["status"], "done", "{answer}");
    assert_eq!(envelope["result"]["player"], 1, "{answer}");
    assert!(envelope.get("answer_follows").is_none(), "{answer}");
    Ok(())
}

/// The cell the boundary of the tests lends the handlers of the main track, as the loop lends
/// the cell of control of a track: the receipt of the last call `relay.answer.wait` held.
#[derive(Default)]
struct HeldReceipt(Option<t3dd_command::HeldCall>);

/// The places of answers held the loop asks for each of its tracks. Its one source will be the
/// loop's, in `t3dd_frame`, once `frame-L6b` opens its tracks holding answers
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, point 10); until then this number stands for it
/// here and as `LOOP_PLACES` in the tests of `t3dd_command` (`src/tests/held_answers.rs`).
const LOOP_HELD_PLACES: usize = 2;

/// What the end of a call held writes in its result.
const GIVEN_LATER: u32 = 9;

#[test]
fn held_answer_reaches_an_mcp_client() -> Outcome {
    let (registry, mut boundary) = registry_holding(&command_settings(), LOOP_HELD_PLACES)?;
    let gate = gate(&registry)?;
    let caller = cancellable_call(
        &gate,
        HeldLaterCommand::NAME,
        value_args(1),
        &Arc::default(),
    );
    // The boundary that applies the call holds its answer: its `pending`, marked, is never the
    // answer.
    let mut cell = HeldReceipt::default();
    until("the call held at the boundary", || {
        boundary.lot.run_boundary_lending(&registry, &mut cell);
        cell.0.is_some()
    })?;
    let held = cell.0.ok_or("the receipt")?;
    // Two boundaries later, its holder gives it, before the boundary of the step: the client has
    // its end.
    boundary.lot.run_boundary_lending(&registry, &mut cell);
    boundary.lot.run_boundary_lending(&registry, &mut cell);
    assert!(!caller.is_finished(), "answered before its end");
    boundary.lot.answer_held(
        &registry,
        held,
        t3dd_command::HeldEnd {
            outcome: t3dd_command::HeldOutcome::Done,
            write: &mut |result| {
                if let Some(relayed) = t3dd_reflect::value_as_mut::<Relayed>(result) {
                    relayed.value = GIVEN_LATER;
                }
            },
        },
    )?;
    let answer = json_of(&joined(caller, "the answer held")?)?;
    assert_eq!(answer["status"], "done", "{answer}");
    assert_eq!(answer["result"]["value"], GIVEN_LATER, "{answer}");
    assert!(answer.get("answer_follows").is_none(), "{answer}");
    assert_eq!(gate.unclaimed_envelopes(), 0);
    Ok(())
}
