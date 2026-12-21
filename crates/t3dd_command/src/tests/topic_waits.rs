//! A wait on topics with a condition of its module (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1 and §3.7.3): an `observe`, `immediate` command answers when a value of its
//! module reaches what the call asks, without a thread. A module of test, `waiter`, publishes a
//! value its condition reads, emits `waiter.changed` when the value changes, and, asked to
//! publish again, `waiter.published`.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT};

use super::*;
use crate::codes;
use crate::decl::TopicDecl;
use crate::envelope::Status;
use crate::events::{EventRecord, TopicCondition, TopicId, TopicWait, TopicWaitWords};
use crate::gate::{CallRequest, CallTicket};

/// A wait no test outlives.
const LONG_WAIT_MS: u32 = crate::settings::defaults::JOB_WAIT_MAX_MS;

/// A wait whose deadline a test meets.
const SHORT_WAIT_MS: u32 = 1;

/// Fixed (test): the value a test waits for.
const AIMED: u64 = 5;

/// The state the module of test publishes.
#[derive(Default)]
struct Waited {
    /// The value as it is now in the module.
    value: AtomicU64,
    /// The value as the module last published it: what the condition reads on the state.
    published: AtomicU64,
    /// How many times a wait asked the module to publish again.
    nudges: AtomicU32,
}

impl Waited {
    fn of(registry: &Registry) -> Result<&Self, CommandError> {
        crate::context::published::<Self>(registry).ok_or_else(crate::gate::internal)
    }
}

/// The arguments of `waiter.value.wait`.
#[crate::command_args]
#[reflect(name = "waiter.wait_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaitArgs {
    /// The value waited for, at least.
    #[reflect(range(0..=1_000_000))]
    pub at_least: u64,
    /// How long to wait, in milliseconds.
    #[reflect(range(0..=600_000))]
    pub wait_ms: u32,
}

/// What `waiter.value.wait` answers.
#[crate::command_result]
#[reflect(name = "waiter.waited", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaitAnswer {
    /// Whether the value reached what the call asked.
    pub reached: bool,
    /// The value found, or the value published when it was not reached.
    pub value: u64,
    /// The events of its topics lost while it waited.
    pub lost: u64,
}

/// The condition of `waiter.value.wait`: the value at least `args[0]`.
struct AtLeast;

impl AtLeast {
    /// What the condition found at `value`, when it holds.
    fn found(value: u64, args: &TopicWaitWords) -> Option<TopicWaitWords> {
        (value >= args[0]).then_some([value, 0, 0, 0])
    }
}

impl TopicCondition for AtLeast {
    fn holds(&self, registry: &Registry, args: &TopicWaitWords) -> Option<TopicWaitWords> {
        let value = Waited::of(registry).ok()?.published.load(Ordering::Acquire);
        Self::found(value, args)
    }

    fn met(
        &self,
        registry: &Registry,
        event: &EventRecord,
        args: &TopicWaitWords,
    ) -> Option<TopicWaitWords> {
        let topic = Some(TopicId(event.topic));
        if topic == registry.topic("waiter.changed") {
            return Self::found(event.payload[0], args);
        }
        // The state published again: judged on it.
        if topic == registry.topic("waiter.published") {
            return self.holds(registry, args);
        }
        None
    }

    fn answer(
        &self,
        found: Option<TopicWaitWords>,
        lost: u64,
        registry: &Registry,
        _args: &TopicWaitWords,
    ) -> Box<dyn Reflect + Send> {
        let published = Waited::of(registry)
            .map(|waited| waited.published.load(Ordering::Acquire))
            .unwrap_or(0);
        Box::new(WaitAnswer {
            reached: found.is_some(),
            value: found.map_or(published, |words| words[0]),
            lost,
        })
    }

    fn nudge(&self, registry: &Registry) {
        if let Ok(waited) = Waited::of(registry) {
            waited.nudges.fetch_add(1, Ordering::AcqRel);
        }
    }
}

static AT_LEAST: AtLeast = AtLeast;

/// The condition of `waiter.wrong.wait`: judged as `AtLeast`, it answers a value of another type
/// than the result its command declares, a defect of its module.
struct WrongAnswer;

impl TopicCondition for WrongAnswer {
    fn holds(&self, registry: &Registry, args: &TopicWaitWords) -> Option<TopicWaitWords> {
        AT_LEAST.holds(registry, args)
    }

    fn met(
        &self,
        registry: &Registry,
        event: &EventRecord,
        args: &TopicWaitWords,
    ) -> Option<TopicWaitWords> {
        AT_LEAST.met(registry, event, args)
    }

    fn answer(
        &self,
        _found: Option<TopicWaitWords>,
        _lost: u64,
        _registry: &Registry,
        _args: &TopicWaitWords,
    ) -> Box<dyn Reflect + Send> {
        Box::new(ValueResult::default())
    }
}

static WRONG_ANSWER: WrongAnswer = WrongAnswer;

/// Waits until the value reaches `at_least`, or `wait_ms`.
fn waiter_wait(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    wait_under(raw, out, ctx, &AT_LEAST)
}

/// Waits as `waiter.value.wait`, under a condition that answers the wrong type.
fn waiter_wrong_wait(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
) -> HandlerResult {
    wait_under(raw, out, ctx, &WRONG_ANSWER)
}

/// Waits until the value reaches `at_least`, or `wait_ms`, judged by `condition`.
fn wait_under(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut ObserveCtx<'_>,
    condition: &'static dyn TopicCondition,
) -> HandlerResult {
    let args = value_as::<WaitArgs>(raw).ok_or_else(crate::gate::internal)?;
    let registry = ctx.registry();
    let topics = [
        registry
            .topic("waiter.changed")
            .ok_or_else(crate::gate::internal)?,
        registry
            .topic("waiter.published")
            .ok_or_else(crate::gate::internal)?,
    ];
    ctx.wait_on_topics(
        TopicWait {
            topics: &topics,
            wait_ms: args.wait_ms,
            args: [args.at_least, 0, 0, 0],
            condition,
        },
        out,
    )
}

static WAITER_WAIT: CommandDecl = CommandDecl::new(
    "waiter.value.wait",
    "Wait until the value reaches what the call asks.",
    desc!(WaitArgs),
    desc!(WaitAnswer),
    Entry::Observe(waiter_wait),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"at_least\":1,\"wait_ms\":0}",
    result: None,
}]);

static WAITER_WRONG_WAIT: CommandDecl = CommandDecl::new(
    "waiter.wrong.wait",
    "Wait as `waiter.value.wait`, under a condition that answers the wrong type.",
    desc!(WaitArgs),
    desc!(WaitAnswer),
    Entry::Observe(waiter_wrong_wait),
)
.phase(Phase::Immediate)
.examples(&[Example {
    args: "{\"at_least\":1,\"wait_ms\":0}",
    result: None,
}]);

static WAITER_CHANGED: TopicDecl = TopicDecl {
    name: "waiter.changed",
    summary: "The value of the module of test changed.",
    payload: desc!(ValueResult),
};

static WAITER_PUBLISHED: TopicDecl = TopicDecl {
    name: "waiter.published",
    summary: "The module of test published its value again.",
    payload: desc!(ValueResult),
};

static WAITER_SET: CommandSet = CommandSet {
    module: Some(ModuleName("waiter")),
    commands: &[&WAITER_WAIT, &WAITER_WRONG_WAIT],
    topics: &[&WAITER_CHANGED, &WAITER_PUBLISHED],
};

static WAITER_DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("waiter"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// A registry of the foundation and of `waiter`, its state published, of `values`, for a host
/// whose caller may wait or not.
fn waiter_registry_of(values: &CommandSettingsValues, caller_may_wait: bool) -> Outcome<Registry> {
    let mut builder = RegistryBuilder::new(WAITER_DIRECTORY, values, host(caller_may_wait));
    builder.add_set(&crate::commands::CORE_SET)?;
    builder.add_set(&WAITER_SET)?;
    builder.publish(Box::new(Waited::default()))?;
    Ok(builder.freeze()?)
}

/// A registry of `waiter`, at the settings of the tests.
fn waiter_registry() -> Outcome<Registry> {
    waiter_registry_of(&settings(), true)
}

/// What a call waiting for `at_least` for `wait_ms` answers now.
fn wait(
    registry: &Registry,
    source: &mut CallSource,
    at_least: u64,
    wait_ms: u32,
) -> Outcome<Box<Envelope>> {
    wait_named(registry, source, "waiter.value.wait", (at_least, wait_ms))
}

/// What a call of the wait `name`, for `at_least` for `wait_ms`, answers now.
fn wait_named(
    registry: &Registry,
    source: &mut CallSource,
    name: &str,
    (at_least, wait_ms): (u64, u32),
) -> Outcome<Box<Envelope>> {
    let args = format!("{{\"at_least\":{at_least},\"wait_ms\":{wait_ms}}}");
    match registry.call(source, CallRequest::json(name, &args)) {
        CallTicket::Ready(envelope) => Ok(envelope),
        CallTicket::Queued(_) => Err("a wait on topics answers at once".into()),
    }
}

/// The module changes its value to `value` and says it, as a module does: published, then the
/// event, which reaches only who reads the topic.
fn change(registry: &Registry, value: u64) -> Outcome<bool> {
    let waited = Waited::of(registry)?;
    waited.value.store(value, Ordering::Release);
    waited.published.store(value, Ordering::Release);
    emit(registry, "waiter.changed", value)
}

/// The module publishes its value again, as a nudge asks: the event of the publication.
fn publish_again(registry: &Registry) -> Outcome<bool> {
    let waited = Waited::of(registry)?;
    let value = waited.value.load(Ordering::Acquire);
    waited.published.store(value, Ordering::Release);
    emit(registry, "waiter.published", value)
}

/// Emits an event of `topic` carrying `value`.
fn emit(registry: &Registry, topic: &str, value: u64) -> Outcome<bool> {
    let topic = registry.topic(topic).ok_or("the topic")?;
    Ok(registry.emit(
        topic,
        TrackId::MAIN,
        TickIndex(0),
        crate::ids::InvocationId::NONE,
        [value, 0, 0, 0, 0, 0],
    ))
}

/// The answer of a wait.
fn answer_of(envelope: &Envelope) -> Outcome<WaitAnswer> {
    Ok(envelope
        .result_as::<WaitAnswer>()
        .ok_or("the answer of the wait")?
        .clone())
}

/// How many times a wait asked the module to publish again.
fn nudges(registry: &Registry) -> Outcome<u32> {
    Ok(Waited::of(registry)?.nudges.load(Ordering::Acquire))
}

/// The readers of `topic` now: its subscriptions and the waits counted on it.
fn readers(registry: &Registry, topic: &str) -> Outcome<u32> {
    Ok(registry.subscribers(registry.topic(topic).ok_or("the topic")?))
}

/// The one answer the service of the waits of `source` gives now.
fn served(registry: &Registry, source: &mut CallSource) -> Outcome<Box<Envelope>> {
    let mut answered = registry.service_waits(source);
    assert_eq!(answered.len(), 1, "{answered:?}");
    Ok(answered.pop().ok_or("an answer")?)
}

#[test]
fn topic_wait_answers_on_its_event() -> Outcome {
    let registry = waiter_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert!(waiting.answer_follows && source.answers_later(waiting.invocation));
    // Counted among the readers of both topics: the event below is written.
    assert_eq!(readers(&registry, "waiter.changed")?, 1);
    // A value below what it waits for answers nothing.
    assert!(change(&registry, AIMED - 1)?);
    registry.sort_events(&mut sorter);
    assert!(registry.service_waits(&mut source).is_empty());
    assert!(change(&registry, AIMED)?);
    registry.sort_events(&mut sorter);
    let answered = served(&registry, &mut source)?;
    assert_eq!(answered.invocation, waiting.invocation);
    assert_eq!(answered.status, Status::Done, "{answered:?}");
    let found = answer_of(&answered)?;
    assert!(
        found.reached && found.value == AIMED && found.lost == 0,
        "{found:?}"
    );
    // Its readers given back: an event nobody reads is never built.
    assert_eq!(readers(&registry, "waiter.changed")?, 0);
    assert_eq!(readers(&registry, "waiter.published")?, 0);
    assert!(!change(&registry, AIMED + 1)?);
    Ok(())
}

#[test]
fn topic_wait_checks_once_subscribed() -> Outcome {
    let registry = waiter_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    // A state that holds already: the answer at once, the module not asked anything.
    change(&registry, AIMED)?;
    let now = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(now.status, Status::Done, "{now:?}");
    assert!(answer_of(&now)?.reached);
    assert!(!now.answer_follows && !source.answers_later(now.invocation));
    assert_eq!(readers(&registry, "waiter.changed")?, 0);
    // The value changed while nobody read its topic, and the module has not published it yet:
    // the wait finds the state short and asks the module to publish again.
    Waited::of(&registry)?
        .value
        .store(AIMED + 1, Ordering::Release);
    let waiting = wait(&registry, &mut source, AIMED + 1, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert_eq!(nudges(&registry)?, 1);
    // The publication it asked says the change it missed: the wait answers at once.
    assert!(publish_again(&registry)?);
    registry.sort_events(&mut sorter);
    let answered = served(&registry, &mut source)?;
    let found = answer_of(&answered)?;
    assert!(found.reached && found.value == AIMED + 1, "{found:?}");
    Ok(())
}

#[test]
fn topic_wait_nudges_its_module_once() -> Outcome {
    let registry = waiter_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    assert_eq!(nudges(&registry)?, 1);
    // The services that follow, events or none, never ask again.
    assert!(registry.service_waits(&mut source).is_empty());
    change(&registry, AIMED - 1)?;
    registry.sort_events(&mut sorter);
    assert!(registry.service_waits(&mut source).is_empty());
    assert_eq!(nudges(&registry)?, 1);
    // A wait whose condition holds at its inscription asks nothing.
    change(&registry, AIMED)?;
    registry.sort_events(&mut sorter);
    served(&registry, &mut source)?;
    let now = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(now.status, Status::Done, "{now:?}");
    assert_eq!(nudges(&registry)?, 1);
    Ok(())
}

#[test]
fn topic_wait_rechecks_after_a_gap() -> Outcome {
    let registry = waiter_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    let waiting = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    // More changes than the queue of the topic holds before the sorter passes: the last ones,
    // the change that reaches the value among them, are lost.
    let places = settings().event_ring_capacity;
    for _ in 0..places {
        change(&registry, AIMED - 1)?;
    }
    assert!(!change(&registry, AIMED)?, "lost in a full queue");
    registry.sort_events(&mut sorter);
    // The gap makes it judge the state, which holds.
    let answered = served(&registry, &mut source)?;
    let found = answer_of(&answered)?;
    assert!(found.reached && found.value == AIMED, "{found:?}");
    assert!(found.lost > 0, "{found:?}");
    Ok(())
}

#[test]
fn topic_wait_times_out_without_failing() -> Outcome {
    let registry = waiter_registry()?;
    let mut source = linked_agent(2);
    let waiting = wait(&registry, &mut source, AIMED, SHORT_WAIT_MS)?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    let until = registry.clock().now().0 + u64::from(SHORT_WAIT_MS) * t3dd_base::NS_PER_MS;
    assert!(
        t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            registry.clock().now().0 > until
        }),
        "the clock of the registry never moved"
    );
    // At its deadline: done, not reached, the value it reads.
    let answered = served(&registry, &mut source)?;
    assert_eq!(answered.status, Status::Done, "{answered:?}");
    let found = answer_of(&answered)?;
    assert!(!found.reached && found.value == 0, "{found:?}");
    assert_eq!(readers(&registry, "waiter.changed")?, 0);
    // A caller that cannot wait, or a wait of no length: the answer of the state, now.
    let now = wait(&registry, &mut source, AIMED, 0)?;
    assert_eq!(now.status, Status::Done, "{now:?}");
    assert!(!answer_of(&now)?.reached);
    let unwaiting = waiter_registry_of(&settings(), false)?;
    let now = wait(&unwaiting, &mut linked_agent(3), AIMED, LONG_WAIT_MS)?;
    assert_eq!(now.status, Status::Done, "{now:?}");
    Ok(())
}

#[test]
fn topic_waits_take_no_subscription_place() -> Outcome {
    let mut values = settings();
    values.event_max_subscriptions = 1;
    let registry = waiter_registry_of(&values, true)?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let changed = registry.topic("waiter.changed").ok_or("the topic")?;
    // The one subscription of the topic taken.
    let mut other = linked_agent(3);
    registry
        .subscribe(other.id(), &[changed])
        .ok_or("a subscription")?;
    assert!(registry.subscribe(other.id(), &[changed]).is_none(), "full");
    // Two waits wait all the same, and take no place of subscription.
    let mut source = linked_agent(2);
    let first = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    let second = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(first.status, Status::Pending, "{first:?}");
    assert_eq!(second.status, Status::Pending, "{second:?}");
    let subscriptions = || {
        registry
            .topic_decls()
            .find(|(decl, _)| decl.name == "waiter.changed")
            .map(|(_, subscriptions)| subscriptions)
    };
    assert_eq!(subscriptions(), Some(1));
    assert_eq!(registry.subscribers(changed), 3);
    change(&registry, AIMED)?;
    registry.sort_events(&mut sorter);
    assert_eq!(registry.service_waits(&mut source).len(), 2);
    assert_eq!(subscriptions(), Some(1));
    assert_eq!(registry.subscribers(changed), 1);
    registry.end_source(&mut other);
    Ok(())
}

#[test]
fn topic_waits_are_bounded_per_source() -> Outcome {
    let mut values = settings();
    values.max_waiting_calls = crate::settings::bounds::MAX_WAITING_CALLS_LEAST;
    let registry = waiter_registry_of(&values, true)?;
    let mut source = linked_agent(2);
    let first = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(first.status, Status::Pending, "{first:?}");
    // Its table of waits full: busy, worth retrying, and nothing counted.
    let refused = wait(&registry, &mut source, AIMED, LONG_WAIT_MS)?;
    assert_eq!(refused.error_code(), Some(codes::BUSY), "{refused:?}");
    assert_eq!(readers(&registry, "waiter.changed")?, 1);
    // The end of the source gives the readers of its wait back.
    registry.end_source(&mut source);
    assert_eq!(readers(&registry, "waiter.changed")?, 0);
    Ok(())
}

#[test]
fn topic_wait_of_the_wrong_type_fails_both_ways() -> Outcome {
    let registry = waiter_registry()?;
    let mut sorter = registry.event_sorter().ok_or("a sorter")?;
    let mut source = linked_agent(2);
    // Deferred: the answer at its event goes through the same check as one given at once.
    let waiting = wait_named(
        &registry,
        &mut source,
        "waiter.wrong.wait",
        (AIMED, LONG_WAIT_MS),
    )?;
    assert_eq!(waiting.status, Status::Pending, "{waiting:?}");
    change(&registry, AIMED)?;
    registry.sort_events(&mut sorter);
    let deferred = served(&registry, &mut source)?;
    assert_eq!(deferred.error_code(), Some(codes::INTERNAL), "{deferred:?}");
    // At once: the state holds already.
    let now = wait_named(
        &registry,
        &mut source,
        "waiter.wrong.wait",
        (AIMED, LONG_WAIT_MS),
    )?;
    assert_eq!(now.error_code(), Some(codes::INTERNAL), "{now:?}");
    Ok(())
}
