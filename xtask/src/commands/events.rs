//! The events of the tooling (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.8): the progress of a long command
//! as declared topics, whose records `cargo xtask call` renders as lines on its error stream.
//!
//! A command emits its event to the registry; the call that runs it follows every topic of the
//! tool, sorts what was emitted and writes each record as one line, `<topic> <field>=<value>`,
//! the fields named by the payload of the topic. The words of a record are the fields of its
//! payload, in their order.

use std::cell::RefCell;
use std::io::Write;

use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{
    EVENT_PAYLOAD_WORDS, EventPayload, EventSorter, InvocationId, Registry, SourceId,
    SubscriptionId, TopicDecl,
};

/// The topics of the tooling, with the types of their payloads.
#[t3dd_command::command_set]
pub mod topics {
    use super::{
        BenchEndedPayload, BenchStartedPayload, BenchWaitingPayload, CheckStepPayload,
        CoverageStepPayload, ProjectDonePayload, TestShadersSealedPayload, TrialDonePayload,
    };

    /// A timed build of a build-time measure passed its check.
    #[event_topic(name = "dev.build_time.trial_done")]
    pub type TrialDone = TrialDonePayload;

    /// A series waits for a quiet machine: the load of the other programs is over its limit.
    #[event_topic(name = "dev.bench.waiting")]
    pub type BenchWaiting = BenchWaitingPayload;

    /// A bench run saw the machine free: the bench is built and runs.
    #[event_topic(name = "dev.bench.started")]
    pub type BenchStarted = BenchStartedPayload;

    /// The bench of a run ended.
    #[event_topic(name = "dev.bench.ended")]
    pub type BenchEnded = BenchEndedPayload;

    /// A project of `bench/` was checked.
    #[event_topic(name = "dev.bench.project_done")]
    pub type ProjectDone = ProjectDonePayload;

    /// A step of `tools/check.sh` ended.
    #[event_topic(name = "dev.check.step_done")]
    pub type StepDone = CheckStepPayload;

    /// A point of the coverage of the settings ended.
    ///
    /// The points: the test, the games, the constants of settings, the report.
    #[event_topic(name = "dev.settings_coverage.step_done")]
    pub type CoverageStepDone = CoverageStepPayload;

    /// The test shaders were sealed, or the seal said why it compiled nothing.
    #[event_topic(name = "dev.test_shaders.sealed")]
    pub type TestShadersSealed = TestShadersSealedPayload;
}

/// The payload of `dev.build_time.trial_done`.
#[t3dd_command::command_result]
#[reflect(name = "dev.trial_done_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrialDonePayload {
    /// The number of the trial, from 1.
    pub trial: u64,
    /// The number of timed builds of the measure.
    pub trials: u64,
    /// How long it took, in microseconds.
    #[reflect(unit = "us")]
    pub microseconds: u64,
}

/// The payload of `dev.bench.waiting`.
#[t3dd_command::command_result]
#[reflect(name = "dev.bench_waiting_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchWaitingPayload {
    /// The seconds waited so far.
    #[reflect(unit = "s")]
    pub waited_seconds: u64,
    /// The load the other programs take, in percent of one core.
    pub load_percent: u64,
    /// The load limit, in percent of one core.
    pub limit_percent: u64,
}

/// The payload of `dev.bench.started`.
#[t3dd_command::command_result]
#[reflect(name = "dev.bench_started_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchStartedPayload {
    /// 1 a trial, 0 a measure.
    pub trial: u64,
}

/// The payload of `dev.bench.ended`.
#[t3dd_command::command_result]
#[reflect(name = "dev.bench_ended_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BenchEndedPayload {
    /// The exit status of the bench, on 32 bits read unsigned; 2^64 - 1 when a signal stopped
    /// it; 2^64 - 2 when its end is not known (Cargo did not start, its output could not be read
    /// or passed on, or it could not be waited for).
    pub status: u64,
}

/// The payload of `dev.bench.project_done`.
#[t3dd_command::command_result]
#[reflect(name = "dev.bench_project_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectDonePayload {
    /// The number of the project, from 1.
    pub project: u64,
    /// The number of projects checked.
    pub projects: u64,
    /// 0 verified, 1 not verified, 2 failed.
    pub verdict: u64,
}

/// The payload of `dev.check.step_done`.
#[t3dd_command::command_result]
#[reflect(name = "dev.check_step_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckStepPayload {
    /// The number of the step, from 1.
    pub step: u64,
    /// The number of steps run.
    pub steps: u64,
    /// 1 passed, 0 failed.
    pub passed: u64,
    /// How long it took, in milliseconds.
    #[reflect(unit = "ms")]
    pub milliseconds: u64,
}

/// The payload of `dev.settings_coverage.step_done`.
#[t3dd_command::command_result]
#[reflect(name = "dev.coverage_step_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverageStepPayload {
    /// The point: 1 the test, 2 the games, 3 the constants of settings, 4 the report.
    pub point: u64,
    /// The number of points, 4.
    pub points: u64,
    /// 1 passed, 0 failed, 2 not run (the point of the games, until a game is read: the
    /// result says why; the point of the report, when the call writes none).
    pub passed: u64,
}

/// The payload of `dev.test_shaders.sealed`.
#[t3dd_command::command_result]
#[reflect(name = "dev.test_shaders_sealed_payload", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestShadersSealedPayload {
    /// The artifacts of the package.
    pub artifacts: u64,
    /// 1 the package was made again, 0 it was kept as it was or nothing was compiled.
    pub resealed: u64,
    /// The first number of the version of `slangc` (its year), 0 when it did not run.
    pub slangc_year: u64,
    /// The second number of the version of `slangc` (its release), 0 when it has none.
    pub slangc_release: u64,
    /// The third number of the version of `slangc` (its patch), 0 when it has none.
    pub slangc_patch: u64,
    /// Why nothing was compiled: 0 the package is made, 1 the system has no Metal, 2 `slangc`
    /// was not found.
    pub skipped: u64,
}

/// What a call follows of the events of its registry.
struct Follower {
    source: SourceId,
    subscription: SubscriptionId,
    sorter: EventSorter,
    /// The topics of the registry, by their number: read once, the registry being frozen.
    declared: Vec<&'static TopicDecl>,
    /// Where the lines go: the error stream of the call.
    lines: Box<dyn Write>,
}

thread_local! {
    /// The events followed by the call that runs on this thread, if one does.
    static FOLLOWER: RefCell<Option<Follower>> = const { RefCell::new(None) };
}

/// Follows, for the call of `source`, every topic of `registry`: what is emitted while it runs
/// is rendered on `lines` as it comes ([`announce`]), until [`stop`] gives `lines` back. When
/// the registry gives no sorter or no subscription, `lines` comes back at once: the events are
/// then emitted and not rendered.
pub fn follow(
    registry: &Registry,
    source: SourceId,
    lines: Box<dyn Write>,
) -> Result<(), Box<dyn Write>> {
    let topics: Vec<_> = topics::SET
        .topics
        .iter()
        .filter_map(|topic| registry.topic(topic.name))
        .collect();
    let Some(sorter) = registry.event_sorter() else {
        return Err(lines);
    };
    let Some(subscription) = registry.subscribe(source, &topics) else {
        return Err(lines);
    };
    FOLLOWER.with(|follower| {
        *follower.borrow_mut() = Some(Follower {
            source,
            subscription,
            sorter,
            declared: registry.topic_decls().map(|(topic, _)| topic).collect(),
            lines,
        });
    });
    Ok(())
}

/// Stops following: the subscription ends, and the stream the lines went to comes back. A
/// thread that followed nothing gets a stream that drops what it is given.
pub fn stop(registry: &Registry) -> Box<dyn Write> {
    match FOLLOWER.with(|follower| follower.borrow_mut().take()) {
        Some(follower) => {
            // A subscription of this source, made by `follow`: its end cannot be refused.
            let _ended = registry
                .unsubscribe(follower.source, follower.subscription)
                .is_ok();
            follower.lines
        }
        None => Box::new(std::io::sink()),
    }
}

/// A count as a word of a payload.
pub fn word(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The words of a payload, in the order of its fields, the others zero.
fn words<const N: usize>(fields: [u64; N]) -> EventPayload {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    for (word, field) in words.iter_mut().zip(fields) {
        *word = field;
    }
    words
}

/// Emits the event `topic` of the call `invocation`, its payload `fields` in the order of the
/// fields of its type, then renders what the call follows.
pub fn announce<const N: usize>(
    registry: &Registry,
    invocation: InvocationId,
    topic: &'static TopicDecl,
    fields: [u64; N],
) {
    if let Some(id) = registry.topic(topic.name) {
        registry.emit(id, TrackId::MAIN, TickIndex(0), invocation, words(fields));
    }
    render(registry);
}

/// Sorts what was emitted and writes each record the call follows as a line. An error stream
/// that cannot be written loses the line, and nothing else: the command goes on.
fn render(registry: &Registry) {
    FOLLOWER.with(|follower| {
        let mut follower = follower.borrow_mut();
        let Some(follower) = follower.as_mut() else {
            return;
        };
        registry.sort_events(&mut follower.sorter);
        let Ok(read) =
            registry.read_subscription(follower.source, follower.subscription, usize::MAX)
        else {
            return;
        };
        for record in read.events {
            let Some(topic) = follower.declared.get(usize::from(record.topic)) else {
                continue;
            };
            let mut line = topic.name.to_owned();
            for (field, word) in topic.payload.fields.iter().zip(record.payload) {
                line.push_str(&format!(" {}={word}", field.name));
            }
            let _written = writeln!(follower.lines, "{line}").is_ok();
        }
        for (topic, lost) in read.gaps {
            if let Some(topic) = follower.declared.get(usize::from(topic)) {
                let _written =
                    writeln!(follower.lines, "{}: {lost} events lost", topic.name).is_ok();
            }
        }
    });
}
