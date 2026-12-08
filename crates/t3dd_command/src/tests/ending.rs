//! A command whose end is an event (docs/design/commandes.md, amendment 44 point 2): its handler
//! notes the end of the request it deposits, and the gate waits for the outcome its module
//! writes, without a thread. A module of test, `ender`, holds a ring of outcomes: each request
//! takes a place, which the test writes as the module would, then says by an event.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;

use super::*;
use crate::codes;
use crate::decl::{Ending, EndingAnswer, EndingDecl, TopicDecl};
use crate::envelope::Status;
use crate::events::{EventRecord, TopicId};
use crate::gate::{CallRequest, CallTicket};
use crate::ids::InvocationId;

/// Fixed (structure): the places of the ring of outcomes of the module of test.
const PLACES: usize = 8;

/// A wait no test outlives.
const LONG_WAIT_MS: u32 = crate::settings::defaults::JOB_WAIT_MAX_MS;

/// A wait whose deadline a test meets.
const SHORT_WAIT_MS: u32 = 1;

/// How long a test looks for a fact before it fails: wide, it never decides a success.
const FACT_WAIT: Duration = Duration::from_secs(30);

/// Fixed (format): what the outcome of a place says, in its word.
const NOT_WRITTEN: u64 = 0;
const DONE: u64 = 1;
const FAILED: u64 = 2;
const UNCHANGED: u64 = 3;
/// An outcome the module of test answers `pending` again, which no final answer may be.
const PENDING_AGAIN: u64 = 4;

/// One place of the ring of outcomes.
#[derive(Default)]
struct Place {
    /// The outcome, `NOT_WRITTEN` until the module writes it.
    outcome: AtomicU64,
    /// Whether the ring went past it: its outcome cannot be read any more.
    overwritten: AtomicBool,
    /// How many times the module was told the wait of its request ended.
    ended: AtomicU32,
    /// The number of the call whose request took it (`InvocationId::number`).
    invocation: AtomicU64,
}

/// The state the module of test publishes: its ring of outcomes.
#[derive(Default)]
struct Outcomes {
    places: [Place; PLACES],
}

impl Outcomes {
    fn of(registry: &Registry) -> Result<&Self, CommandError> {
        crate::context::published::<Self>(registry).ok_or_else(crate::gate::internal)
    }

    fn place(&self, noted: u64) -> Option<&Place> {
        usize::try_from(noted)
            .ok()
            .and_then(|at| self.places.get(at))
    }
}

/// The arguments of `ender.run`.
#[crate::command_args]
#[reflect(name = "ender.run_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartArgs {
    /// The place of the ring its request takes.
    #[reflect(range(0..=7))]
    pub place: u64,
    /// The subject the events of its end carry.
    #[reflect(range(0..=7))]
    pub subject: u64,
}

/// The arguments of `ender.get_outcome`.
#[crate::command_args]
#[reflect(name = "ender.outcome_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutcomeArgs {
    /// The number of the invocation.
    pub invocation: u64,
}

/// What a request of `ender.run` answers.
#[crate::command_result]
#[reflect(name = "ender.runed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Started {
    /// The requesters the outcome names.
    #[reflect(trusted)]
    pub requesters: Vec<String>,
    /// Whether the answer was built from the event, the outcome overwritten.
    pub from_event: bool,
}

/// How the module of test reads its outcomes.
struct RingAnswer;

impl EndingAnswer for RingAnswer {
    fn answered(&self, registry: &Registry, ending: &Ending) -> bool {
        Outcomes::of(registry)
            .ok()
            .and_then(|outcomes| outcomes.place(ending.noted))
            .is_some_and(|place| {
                !place.overwritten.load(Ordering::Acquire)
                    && place.outcome.load(Ordering::Acquire) != NOT_WRITTEN
            })
    }

    fn answer(
        &self,
        registry: &Registry,
        ending: &Ending,
        event: Option<&EventRecord>,
        result: &mut dyn Reflect,
    ) -> HandlerResult {
        let place = Outcomes::of(registry)?
            .place(ending.noted)
            .ok_or_else(crate::gate::internal)?;
        let started = value_as_mut::<Started>(result).ok_or_else(crate::gate::internal)?;
        let done = registry.topic("ender.done");
        let outcome = if place.overwritten.load(Ordering::Acquire) {
            started.from_event = true;
            match event {
                Some(event) if Some(TopicId(event.topic)) == done => DONE,
                Some(_) => FAILED,
                None => return Err(crate::gate::internal()),
            }
        } else {
            started.requesters = vec!["first".to_owned(), "second".to_owned()];
            place.outcome.load(Ordering::Acquire)
        };
        match outcome {
            DONE => Ok(Applied::Done),
            UNCHANGED => Ok(Applied::Unchanged),
            PENDING_AGAIN => Ok(Applied::Pending),
            _ => Err(CommandError::new(
                codes::UNAVAILABLE,
                t3dd_base::message!("the request of test failed"),
            )),
        }
    }

    fn ended(&self, registry: &Registry, ending: &Ending) {
        if let Some(place) = Outcomes::of(registry)
            .ok()
            .and_then(|outcomes| outcomes.place(ending.noted))
        {
            place.ended.fetch_add(1, Ordering::AcqRel);
        }
    }
}

static RING_ANSWER: RingAnswer = RingAnswer;

static ENDER_ENDING: EndingDecl = EndingDecl {
    done: "ender.done",
    failed: Some("ender.failed"),
    answer: &RING_ANSWER,
    after_pending: "ender.get_outcome",
};

/// Deposits a request of test: notes its end, at its place, with its subject.
fn ender_start(
    raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let args = value_as::<StartArgs>(raw).ok_or_else(crate::gate::internal)?;
    Outcomes::of(ctx.registry())?
        .place(args.place)
        .ok_or_else(crate::gate::internal)?
        .invocation
        .store(ctx.site().invocation().number(), Ordering::Release);
    ctx.end_on_event(args.subject, args.place)
}

/// Reads the outcome of a request again, by the number of its call: the answer its wait would
/// have given.
fn ender_get_outcome(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    let invocation = value_as::<OutcomeArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .invocation;
    let registry = ctx.registry();
    let noted = Outcomes::of(registry)?
        .places
        .iter()
        .position(|place| place.invocation.load(Ordering::Acquire) == invocation)
        .and_then(|at| u64::try_from(at).ok())
        .ok_or_else(|| {
            CommandError::new(
                codes::NOT_FOUND,
                t3dd_base::message!("no request of test of that invocation"),
            )
        })?;
    let ending = Ending {
        invocation: InvocationId::NONE,
        subject: 0,
        noted,
    };
    RING_ANSWER.answer(registry, &ending, None, out)
}

static ENDER_START: CommandDecl = CommandDecl::new(
    "ender.run",
    "Deposit a request whose end is an event.",
    desc!(StartArgs),
    desc!(Started),
    Entry::Control(ender_start),
)
.phase(Phase::Immediate)
.global()
.examples(&[Example {
    args: "{\"place\":0,\"subject\":1}",
    result: None,
}])
.plan(plan)
.ending(&ENDER_ENDING);

/// A command that notes an end it does not declare.
static ENDER_UNDECLARED: CommandDecl = CommandDecl::new(
    "ender.run_undeclared",
    "Note an end without declaring one.",
    desc!(StartArgs),
    desc!(Started),
    Entry::Control(ender_start),
)
.phase(Phase::Immediate)
.global()
.examples(&[Example {
    args: "{\"place\":0,\"subject\":1}",
    result: None,
}])
.plan(plan);

static ENDER_GET_OUTCOME: CommandDecl = CommandDecl::new(
    "ender.get_outcome",
    "Read the outcome of a request again.",
    desc!(OutcomeArgs),
    desc!(Started),
    Entry::Observe(ender_get_outcome),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"invocation\":\"1\"}",
    result: None,
}]);

static ENDER_DONE: TopicDecl = TopicDecl {
    name: "ender.done",
    summary: "A request of test is applied.",
    payload: desc!(ValueResult),
};
static ENDER_FAILED: TopicDecl = TopicDecl {
    name: "ender.failed",
    summary: "A request of test failed.",
    payload: desc!(ValueResult),
};

static ENDER_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_START, &ENDER_UNDECLARED, &ENDER_GET_OUTCOME],
    topics: &[&ENDER_DONE, &ENDER_FAILED],
};

static ENDER_DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("ender"),
    extra_domains: &[],
    hosts: HostSet::of(&HostKind::ALL),
}];

/// A registry of the foundation and the module of test, its ring published, of `values`, for a
/// host whose caller may wait or not.
fn ender_registry_of(
    values: &CommandSettingsValues,
    caller_may_wait: bool,
) -> Result<Registry, Box<dyn std::error::Error>> {
    let mut builder = RegistryBuilder::new(ENDER_DIRECTORY, values, host(caller_may_wait));
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&ENDER_SET)?;
    builder.publish(Box::new(Outcomes::default()))?;
    Ok(builder.freeze()?)
}

/// A registry of the module of test, at the settings of the tests.
fn ender_registry() -> Result<Registry, Box<dyn std::error::Error>> {
    ender_registry_of(&settings(), true)
}

/// What a call of `ender.run` at `place`, of `subject`, waiting `wait_ms`, answers now.
fn start(
    registry: &Registry,
    source: &mut CallSource,
    (place, subject): (u64, u64),
    wait_ms: u32,
) -> Result<Box<Envelope>, Box<dyn std::error::Error>> {
    start_on(registry, source, (place, subject), (MAIN, wait_ms))
}

/// The same, called on `track`.
fn start_on(
    registry: &Registry,
    source: &mut CallSource,
    (place, subject): (u64, u64),
    (track, wait_ms): (TrackId, u32),
) -> Result<Box<Envelope>, Box<dyn std::error::Error>> {
    let args = format!("{{\"place\":{place},\"subject\":{subject}}}");
    let request = CallRequest::json("ender.run", &args)
        .on(track)
        .wait(wait_ms);
    match registry.call(source, request) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(_) => Err("a request of test answers at once".into()),
    }
}

/// The module writes the outcome of `place`, then says it by the event of `topic` for the
/// call `invocation` and `subject`, as a module whose command declares an end does.
fn apply(
    registry: &Registry,
    topic: &str,
    (place, outcome): (u64, u64),
    (invocation, subject): (InvocationId, u64),
) -> Result<bool, Box<dyn std::error::Error>> {
    write(registry, place, outcome)?;
    let topic = registry.topic(topic).ok_or("the topic")?;
    Ok(registry.emit_after_outcome(
        topic,
        MAIN,
        TickIndex(0),
        invocation,
        [subject, 0, 0, 0, 0, 0],
    ))
}

/// The module writes the outcome of `place`, without an event.
fn write(registry: &Registry, place: u64, outcome: u64) -> Result<(), Box<dyn std::error::Error>> {
    Outcomes::of(registry)?
        .place(place)
        .ok_or("a place")?
        .outcome
        .store(outcome, Ordering::Release);
    Ok(())
}

/// How many times the module was told the end of the request of `place`.
fn ended(registry: &Registry, place: u64) -> Result<u32, Box<dyn std::error::Error>> {
    Ok(Outcomes::of(registry)?
        .place(place)
        .ok_or("a place")?
        .ended
        .load(Ordering::Acquire))
}

/// Waits until the deadline of a wait of `SHORT_WAIT_MS` begun now has passed on the clock of
/// `registry`.
fn past_a_short_wait(registry: &Registry) -> Result<(), Box<dyn std::error::Error>> {
    let until = registry.clock().now().0 + u64::from(SHORT_WAIT_MS) * t3dd_base::NS_PER_MS;
    let given_up = std::time::Instant::now() + FACT_WAIT;
    while registry.clock().now().0 <= until {
        if std::time::Instant::now() > given_up {
            return Err("the clock of the registry never moved".into());
        }
        std::thread::yield_now();
    }
    Ok(())
}

#[test]
fn an_ending_wait_finds_an_outcome_written_before_it() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    // Written before anyone waits: no event reaches anyone, the outcome is there.
    write(&registry, 0, DONE)?;
    let answer = start(&registry, &mut source, (0, 1), LONG_WAIT_MS)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert!(!answer.answer_follows && !source.answers_later(answer.invocation));
    assert_eq!(ended(&registry, 0)?, 1);
    Ok(())
}

#[test]
fn an_ending_wait_answers_on_its_event() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    // Called on a track of its own: its answer of end is of that track.
    let track = TrackId::from_raw(3);
    let waiting = start_on(&registry, &mut source, (1, 3), (track, LONG_WAIT_MS))?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(waiting.answer_follows && source.answers_later(waiting.invocation));
    // Nothing yet: the wait sleeps.
    assert!(registry.service_waits(&mut source).is_empty());
    assert_eq!(ended(&registry, 1)?, 0);
    assert!(apply(
        &registry,
        "ender.done",
        (1, DONE),
        (waiting.invocation, 3)
    )?);
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].invocation, waiting.invocation);
    assert_eq!(answered[0].status, Status::Done, "{:?}", answered[0]);
    assert_eq!(answered[0].track, track);
    assert_eq!(ended(&registry, 1)?, 1);
    // The readers it counted are given back: nobody reads the topic any more.
    let done = registry.topic("ender.done").ok_or("the topic")?;
    assert_eq!(registry.subscribers(done), 0);
    Ok(())
}

#[test]
fn an_ending_answer_is_built_from_the_outcome() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (2, 0), LONG_WAIT_MS)?;
    // The event says done; the outcome names two requesters, which the answer names.
    apply(&registry, "ender.done", (2, DONE), (waiting.invocation, 0))?;
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    let started = answered
        .first()
        .and_then(|envelope| envelope.result_as::<Started>())
        .ok_or("the answer of the request")?;
    assert_eq!(started.requesters, ["first", "second"]);
    assert!(!started.from_event);
    // A failure is the module's error, with its code.
    let failing = start(&registry, &mut source, (3, 0), LONG_WAIT_MS)?;
    apply(
        &registry,
        "ender.failed",
        (3, FAILED),
        (failing.invocation, 0),
    )?;
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    assert_eq!(
        answered.first().and_then(|envelope| envelope.error_code()),
        Some(codes::UNAVAILABLE)
    );
    Ok(())
}

#[test]
fn an_overwritten_outcome_answers_from_the_event() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (4, 0), LONG_WAIT_MS)?;
    apply(&registry, "ender.done", (4, DONE), (waiting.invocation, 0))?;
    // The ring went past the place before the wait read it.
    Outcomes::of(&registry)?
        .place(4)
        .ok_or("a place")?
        .overwritten
        .store(true, Ordering::Release);
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    let envelope = answered.first().ok_or("the answer")?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(
        envelope
            .result_as::<Started>()
            .is_some_and(|started| started.from_event)
    );
    Ok(())
}

#[test]
fn an_ending_wait_takes_no_subscription_place() -> Outcome {
    let mut values = settings();
    values.event_max_subscriptions = 1;
    let registry = ender_registry_of(&values, true)?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    // The one subscription of each topic taken.
    let done = registry.topic("ender.done").ok_or("the topic")?;
    let failed = registry.topic("ender.failed").ok_or("the topic")?;
    let mut other = linked_agent(3);
    registry
        .subscribe(other.id(), &[done, failed])
        .ok_or("a subscription")?;
    assert!(registry.subscribe(other.id(), &[done]).is_none(), "full");
    // The table full, the wait waits all the same, and answers at its event.
    let waiting = start(&registry, &mut source, (5, 0), LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(waiting.answer_follows);
    assert_eq!(
        registry
            .topic_decls()
            .find(|(decl, _)| decl.name == "ender.done")
            .map(|(_, subscriptions)| subscriptions),
        Some(1)
    );
    apply(&registry, "ender.done", (5, DONE), (waiting.invocation, 0))?;
    registry.sort_events(&mut sorter);
    assert_eq!(registry.service_waits(&mut source).len(), 1);
    registry.end_source(&mut other);
    Ok(())
}

#[test]
fn an_ending_wait_says_pending_at_its_deadline() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (6, 0), SHORT_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    past_a_short_wait(&registry)?;
    let answered = registry.service_waits(&mut source);
    let envelope = answered.first().ok_or("the answer at the deadline")?;
    assert_eq!(envelope.status, Status::Pending, "{envelope:?}");
    assert!(!envelope.answer_follows);
    assert_eq!(envelope.after_pending, Some("ender.get_outcome"));
    assert!(!source.answers_later(waiting.invocation));
    assert_eq!(ended(&registry, 6)?, 1);
    Ok(())
}

#[test]
fn an_ending_pending_names_its_reader() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    // No wait asked: `pending` at once, which names the command that reads the outcome, with
    // the number of the call.
    let answer = start(&registry, &mut source, (7, 0), 0)?;
    assert_eq!(answer.status, Status::Pending, "{answer:?}");
    let json: serde_json::Value = serde_json::from_str(&answer.to_json(&registry))?;
    assert_eq!(json["hint_command"], "ender.get_outcome", "{json}");
    let number = answer.invocation.number().to_string();
    assert_eq!(json["hint_args"]["invocation"], number.as_str(), "{json}");
    assert!(
        json["hint"]
            .as_str()
            .is_some_and(|hint| hint.contains("ender.get_outcome") && hint.contains(&number)),
        "{json}"
    );
    // The envelope keeps to its schema, which declares the help, its text never trusted.
    let schema = crate::schema::envelope_schema(serde_json::json!({"type": "object"}));
    assert_eq!(
        schema["properties"]["hint"][crate::schema::UNTRUSTED_MARK],
        true
    );
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    assert!(validator.is_valid(&json), "{json}");
    assert_eq!(ended(&registry, 7)?, 1);
    // An answer of any other command says nothing of it.
    let other = registry
        .call(&mut source, CallRequest::json("command.status", "{}"))
        .ready()
        .ok_or("at once")?;
    let json: serde_json::Value = serde_json::from_str(&other.to_json(&registry))?;
    assert!(json.get("hint_command").is_none(), "{json}");
    Ok(())
}

#[test]
fn the_help_of_pending_called_as_it_is_reads_the_outcome() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    let answer = start(&registry, &mut source, (6, 0), 0)?;
    assert_eq!(answer.status, Status::Pending, "{answer:?}");
    // The module decides meanwhile.
    write(&registry, 6, DONE)?;
    // The help sent back as it is: its command, its arguments, the number of 64 bits as text.
    let json: serde_json::Value = serde_json::from_str(&answer.to_json(&registry))?;
    let command = json["hint_command"]
        .as_str()
        .ok_or("the command of the help")?;
    let args = json["hint_args"].to_string();
    assert!(
        json["hint_args"][crate::registry::AFTER_PENDING_ARGUMENT].is_string(),
        "{json}"
    );
    let read = registry
        .call(&mut source, CallRequest::json(command, &args))
        .ready()
        .ok_or("at once")?;
    assert_eq!(read.status, Status::Done, "{read:?}");
    assert_eq!(
        read.result_as::<Started>()
            .map(|started| started.requesters.clone()),
        Some(vec!["first".to_owned(), "second".to_owned()])
    );
    Ok(())
}

#[test]
fn an_ending_wait_ignores_another_subject() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (0, 2), LONG_WAIT_MS)?;
    // The same call, another subject: not its end. The place is not written meanwhile, so
    // that only the event could answer.
    let done = registry.topic("ender.done").ok_or("the topic")?;
    registry.emit_after_outcome(
        done,
        MAIN,
        TickIndex(0),
        waiting.invocation,
        [5, 0, 0, 0, 0, 0],
    );
    // Another call, its subject.
    registry.emit_after_outcome(
        done,
        MAIN,
        TickIndex(0),
        InvocationId::NONE,
        [2, 0, 0, 0, 0, 0],
    );
    registry.sort_events(&mut sorter);
    assert!(registry.service_waits(&mut source).is_empty());
    apply(&registry, "ender.done", (0, DONE), (waiting.invocation, 2))?;
    registry.sort_events(&mut sorter);
    assert_eq!(registry.service_waits(&mut source).len(), 1);
    Ok(())
}

#[test]
fn an_undeclared_ending_is_refused() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    let answer = registry
        .call(
            &mut source,
            CallRequest::json("ender.run_undeclared", "{\"place\":0,\"subject\":0}"),
        )
        .ready()
        .ok_or("at once")?;
    assert_eq!(answer.error_code(), Some(codes::ENDING_UNDECLARED));
    assert_eq!(ended(&registry, 0)?, 0);
    Ok(())
}

/// A command whose end is an event played at a boundary: the gate would not see its answer.
static ENDER_AT_BOUNDARY: CommandDecl = CommandDecl::new(
    "ender.run_late",
    "Deposit at a boundary a request whose end is an event.",
    desc!(StartArgs),
    desc!(Started),
    Entry::Control(ender_start),
)
.examples(&[Example {
    args: "{\"place\":0,\"subject\":1}",
    result: None,
}])
.plan(plan)
.ending(&ENDER_ENDING);

static ENDER_LATE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_AT_BOUNDARY, &ENDER_GET_OUTCOME],
    topics: &[&ENDER_DONE, &ENDER_FAILED],
};

/// An end read again by a command the registry does not hold.
static ENDER_UNREAD: EndingDecl = EndingDecl {
    done: "ender.done",
    failed: None,
    answer: &RING_ANSWER,
    after_pending: "ender.read_nowhere",
};

static ENDER_UNREAD_START: CommandDecl = CommandDecl::new(
    "ender.run",
    "Deposit a request whose end is read again by no command.",
    desc!(StartArgs),
    desc!(Started),
    Entry::Control(ender_start),
)
.phase(Phase::Immediate)
.global()
.examples(&[Example {
    args: "{\"place\":0,\"subject\":1}",
    result: None,
}])
.plan(plan)
.ending(&ENDER_UNREAD);

static ENDER_UNREAD_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_UNREAD_START],
    topics: &[&ENDER_DONE],
};

/// An end on a topic no module declares.
static ENDER_NO_TOPIC_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_START, &ENDER_GET_OUTCOME],
    topics: &[&ENDER_DONE],
};

/// The arguments of a command that would read an outcome again by a text.
#[crate::command_args]
#[reflect(name = "ender.outcome_by_text_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutcomeByTextArgs {
    /// The invocation, as a text.
    pub invocation: String,
}

/// It reads the outcome again by a text, not the number of the call.
static ENDER_GET_OUTCOME_BY_TEXT: CommandDecl = CommandDecl::new(
    "ender.get_outcome",
    "Read the outcome of a request again, by a text.",
    desc!(OutcomeByTextArgs),
    desc!(crate::commands::NoResult),
    Entry::Observe(ender_get_outcome),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"invocation\":\"1\"}",
    result: None,
}]);

static ENDER_READ_BY_TEXT_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_START, &ENDER_GET_OUTCOME_BY_TEXT],
    topics: &[&ENDER_DONE, &ENDER_FAILED],
};

/// A command whose end is an event, of the scope of a track: a request its module applies
/// later is the host's, of no track.
static ENDER_ON_A_TRACK: CommandDecl = CommandDecl::new(
    "ender.run",
    "Deposit, for a track, a request whose end is an event.",
    desc!(StartArgs),
    desc!(Started),
    Entry::Control(ender_start),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"place\":0,\"subject\":1}",
    result: None,
}])
.plan(plan)
.ending(&ENDER_ENDING);

static ENDER_ON_A_TRACK_SET: CommandSet = CommandSet {
    module: Some(ModuleName("ender")),
    commands: &[&ENDER_ON_A_TRACK, &ENDER_GET_OUTCOME],
    topics: &[&ENDER_DONE, &ENDER_FAILED],
};

#[test]
fn an_ending_declared_out_of_its_rules_is_refused_at_the_registration() -> Outcome {
    let refused = |set: &'static CommandSet| {
        let mut builder = RegistryBuilder::new(ENDER_DIRECTORY, &settings(), host(true));
        builder
            .add_set(set)
            .and_then(|()| builder.freeze().map(drop))
            .err()
            .map(|error| (error.code(), error.to_string()))
    };
    // Played at a boundary; of the scope of a track; read again by no command; on a topic
    // nobody declares.
    for (set, why) in [
        (&ENDER_LATE_SET, "played at once"),
        (&ENDER_ON_A_TRACK_SET, "scope = global"),
        (&ENDER_READ_BY_TEXT_SET, "a number of 64 bits"),
        (&ENDER_UNREAD_SET, "ender.read_nowhere"),
        (&ENDER_NO_TOPIC_SET, "ender.failed"),
    ] {
        let (code, text) = refused(set).ok_or("refused")?;
        assert_eq!(code, codes::DECLARATION_INVALID, "{text}");
        assert!(text.contains(why), "{text}");
    }
    Ok(())
}

#[test]
fn an_ending_wait_sees_an_event_nobody_else_listens_to() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let done = registry.topic("ender.done").ok_or("the topic")?;
    // Nobody reads the topic: its event is not even built.
    assert_eq!(registry.subscribers(done), 0);
    assert!(!apply(
        &registry,
        "ender.done",
        (1, NOT_WRITTEN),
        (InvocationId::NONE, 0)
    )?);
    let waiting = start(&registry, &mut source, (1, 4), LONG_WAIT_MS)?;
    // The wait reads it, without a subscription.
    assert_eq!(registry.subscribers(done), 1);
    assert!(apply(
        &registry,
        "ender.done",
        (1, DONE),
        (waiting.invocation, 4)
    )?);
    registry.sort_events(&mut sorter);
    assert_eq!(registry.service_waits(&mut source).len(), 1);
    Ok(())
}

#[test]
fn an_ending_wait_ends_once_whatever_its_end() -> Outcome {
    let registry = ender_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    // 1. Answered at its registration.
    write(&registry, 0, DONE)?;
    start(&registry, &mut source, (0, 0), LONG_WAIT_MS)?;
    // 2. Answered at its event.
    let waiting = start(&registry, &mut source, (1, 0), LONG_WAIT_MS)?;
    apply(&registry, "ender.done", (1, DONE), (waiting.invocation, 0))?;
    registry.sort_events(&mut sorter);
    assert_eq!(registry.service_waits(&mut source).len(), 1);
    // 3. Answered at its deadline, the outcome written without an event; and 4, `pending` at
    // its deadline.
    start(&registry, &mut source, (2, 0), SHORT_WAIT_MS)?;
    start(&registry, &mut source, (3, 0), SHORT_WAIT_MS)?;
    write(&registry, 2, UNCHANGED)?;
    past_a_short_wait(&registry)?;
    let answered = registry.service_waits(&mut source);
    let statuses: Vec<Status> = answered.iter().map(|envelope| envelope.status).collect();
    assert_eq!(statuses, [Status::Unchanged, Status::Pending]);
    // 5. Its call cancelled by its client: the wait goes without its source at hand, and its
    // module is told at the next turn of the registry.
    let cancelled = start(&registry, &mut source, (4, 0), LONG_WAIT_MS)?;
    source.drop_wait(cancelled.invocation);
    assert!(registry.service_waits(&mut source).is_empty());
    // 6. Its connection lost.
    let mut lost = linked_agent(3);
    start(&registry, &mut lost, (5, 0), LONG_WAIT_MS)?;
    registry.end_source(&mut lost);
    // 7. A wait of no length; and a caller that cannot wait.
    start(&registry, &mut source, (6, 0), 0)?;
    let cannot = ender_registry_of(&settings(), false)?;
    let mut caller = linked_agent(4);
    start(&cannot, &mut caller, (7, 0), LONG_WAIT_MS)?;
    assert_eq!(ended(&cannot, 7)?, 1);
    for place in 0..=6 {
        assert_eq!(ended(&registry, place)?, 1, "the request at {place}");
    }
    // A source dropped with its wait: its module is told at the next turn, never twice.
    {
        let mut dropped = linked_agent(5);
        write(&registry, 0, NOT_WRITTEN)?;
        start(&registry, &mut dropped, (0, 0), LONG_WAIT_MS)?;
    }
    registry.service_waits(&mut source);
    assert_eq!(ended(&registry, 0)?, 2);
    Ok(())
}

/// The atomics of the model checker.
struct Model;

impl crate::events::ReaderCount for loom::sync::atomic::AtomicU32 {
    fn add_reader(&self, order: Ordering) -> u32 {
        self.fetch_add(1, order)
    }

    fn readers(&self, order: Ordering) -> u32 {
        self.load(order)
    }
}

impl crate::events::EndingAtomics for Model {
    type Count = loom::sync::atomic::AtomicU32;

    fn fence(order: Ordering) {
        loom::sync::atomic::fence(order);
    }
}

/// The fault posed: the atomics of the model checker without their fence.
struct ModelWithoutFence;

impl crate::events::EndingAtomics for ModelWithoutFence {
    type Count = loom::sync::atomic::AtomicU32;

    fn fence(_order: Ordering) {}
}

/// One run of the protocol: the module writes the outcome then emits by the side `M`, the wait
/// counts itself then reads the outcome by the side `W`; whether the wait answered, by the
/// outcome it read or by the event it was sent.
fn protocol_run<M, W>()
where
    M: crate::events::EndingAtomics<Count = loom::sync::atomic::AtomicU32>,
    W: crate::events::EndingAtomics<Count = loom::sync::atomic::AtomicU32>,
{
    use loom::sync::Arc;
    use loom::sync::atomic::AtomicBool as ModelBool;
    let readers = Arc::new(loom::sync::atomic::AtomicU32::new(0));
    let outcome = Arc::new(ModelBool::new(false));
    let sent = Arc::new(ModelBool::new(false));
    let module = {
        let (readers, outcome, sent) = (
            Arc::clone(&readers),
            Arc::clone(&outcome),
            Arc::clone(&sent),
        );
        loom::thread::spawn(move || {
            outcome.store(true, Ordering::Release);
            if crate::events::listened_after_outcome::<M>(&readers) {
                sent.store(true, Ordering::Release);
            }
        })
    };
    crate::events::count_ending_reader::<W>([&*readers]);
    let read = outcome.load(Ordering::Acquire);
    let joined = module.join();
    assert!(joined.is_ok(), "the module ran");
    assert!(
        read || sent.load(Ordering::Acquire),
        "the wait read no outcome and was sent no event: its answer is lost"
    );
}

#[test]
fn ending_wait_never_loses_an_answer() {
    loom::model(protocol_run::<Model, Model>);
    // Either fence taken away, the model finds the answer lost.
    for faulty in [
        protocol_run::<ModelWithoutFence, Model> as fn(),
        protocol_run::<Model, ModelWithoutFence> as fn(),
    ] {
        let found = std::panic::catch_unwind(|| loom::model(faulty));
        assert!(found.is_err(), "the model finds the answer lost");
    }
}

/// A waker of the service that counts its wakes.
struct CountingWaker(std::sync::Arc<AtomicU32>);

impl crate::registry::ServiceWaker for CountingWaker {
    fn wake(&self) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}

#[test]
fn a_cancelled_ending_wait_is_told_at_the_next_pass_of_the_service() -> Outcome {
    let registry = ender_registry()?;
    let woken = std::sync::Arc::new(AtomicU32::new(0));
    assert!(registry.set_service_waker(Box::new(CountingWaker(std::sync::Arc::clone(&woken)))));
    let mut lot = crate::test_support::TestServiceLot::open(&registry)?;
    let mut lent = crate::test_support::ResourceList::default();
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (3, 0), LONG_WAIT_MS)?;
    assert!(waiting.answer_follows);
    // The call cancelled as the gate of MCP does: the wait leaves its source, the registry not
    // at hand. The service is woken for it, as for any work of node S2.
    let before = woken.load(Ordering::Acquire);
    // A wait the registry lets go itself tells its module at once and wakes nothing: one
    // answered at its registration, one whose source ends.
    write(&registry, 4, DONE)?;
    start(&registry, &mut source, (4, 0), LONG_WAIT_MS)?;
    let mut ended_source = linked_agent(3);
    start(&registry, &mut ended_source, (5, 0), LONG_WAIT_MS)?;
    registry.end_source(&mut ended_source);
    assert_eq!((ended(&registry, 4)?, ended(&registry, 5)?), (1, 1));
    assert_eq!(woken.load(Ordering::Acquire), before);
    source.drop_wait(waiting.invocation);
    assert_eq!(woken.load(Ordering::Acquire), before + 1);
    assert!(registry.global_wake_taken());
    assert_eq!(ended(&registry, 3)?, 0);
    // The pass the wake brings tells the module, with no other call nor service of the waits.
    lot.run(&registry, &mut lent);
    assert_eq!(ended(&registry, 3)?, 1);
    assert!(!registry.global_work());
    Ok(())
}

#[test]
fn an_ending_wait_reads_past_a_page_that_holds_a_mark_of_losses() -> Outcome {
    // Rings and queues of one page of reading (`event.read_limit`): a loss on the topic of
    // failure puts a mark in a full page.
    let page = crate::settings::bounds::EVENT_RING_CAPACITY_LEAST;
    let mut values = settings();
    values.event_ring_capacity = page;
    values.event_read_limit = page;
    let registry = ender_registry_of(&values, true)?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = start(&registry, &mut source, (2, 6), LONG_WAIT_MS)?;
    // The outcome is not readable: only the event of its end answers the wait.
    Outcomes::of(&registry)?
        .place(2)
        .ok_or("a place")?
        .overwritten
        .store(true, Ordering::Release);
    let failed = registry.topic("ender.failed").ok_or("the topic")?;
    // One more than a queue holds: one is lost, and its mark ends the page.
    for _ in 0..=page {
        registry.emit(failed, MAIN, TickIndex(0), InvocationId::NONE, [0; 6]);
    }
    registry.sort_events(&mut sorter);
    let done = registry.topic("ender.done").ok_or("the topic")?;
    registry.emit_after_outcome(
        done,
        MAIN,
        TickIndex(0),
        waiting.invocation,
        [6, 0, 0, 0, 0, 0],
    );
    registry.sort_events(&mut sorter);
    let answered = registry.service_waits(&mut source);
    let envelope = answered.first().ok_or("the wait read past the full page")?;
    assert_eq!(envelope.status, Status::Done, "{envelope:?}");
    assert!(
        envelope
            .result_as::<Started>()
            .is_some_and(|started| started.from_event)
    );
    Ok(())
}

#[test]
fn a_final_answer_pending_again_is_a_fault_of_the_engine() -> Outcome {
    let registry = ender_registry()?;
    let mut source = linked_agent(2);
    write(&registry, 5, PENDING_AGAIN)?;
    let answer = start(&registry, &mut source, (5, 0), LONG_WAIT_MS)?;
    assert_eq!(answer.error_code(), Some(codes::INTERNAL), "{answer:?}");
    assert!(!answer.answer_follows);
    assert_eq!(ended(&registry, 5)?, 1);
    Ok(())
}
