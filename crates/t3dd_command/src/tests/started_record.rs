//! The record keeps the jobs started at the gate, and replays them in their place
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3): one ring of starts per source, each start dated by
//! the cut it saw of the record of its track and of the global record; the export ranks each
//! start after what it saw, the end of a job as a line of end; the replay waits for that end.

use std::sync::Arc;

use super::*;
use crate::codes;
use crate::decl::{Effect, Prepared};
use crate::envelope::Status;
use crate::gate::{CallRequest, CallTicket};
use crate::record::{Script, ScriptLine, ScriptRun};
use crate::test_support::KeptAnswers;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Outcome, allocations_of};

// --- The commands of these tests -------------------------------------------------------------

/// An example of a value.
const VALUE: &[Example] = &[Example {
    args: "{\"value\":1}",
    result: None,
}];

/// The job of the commands of these tests: its result is the value asked.
fn made_run(
    raw: &dyn Reflect,
    out: &mut dyn Reflect,
    _ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let value = value_as::<ValueArgs>(raw)
        .ok_or_else(crate::gate::internal)?
        .value;
    value_as_mut::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value = value;
    Ok(JobStep::Done)
}

/// The end of a job applied at a boundary: adds the value made to the world, so that an end
/// applied twice shows.
fn added_apply(
    _raw: &dyn Reflect,
    out: &mut dyn Reflect,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let made = value_as::<ValueResult>(out)
        .ok_or_else(crate::gate::internal)?
        .value;
    world_of(ctx.world())?.value += made;
    Ok(JobStep::Done)
}

/// A handler that reaches its files: on the thread of a call or of a frame, the call goes on as
/// a job.
fn files_first(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    ctx.site.files()?;
    Ok(Applied::Done)
}

/// The preparation of `gi.save`: always a job, with nothing handed.
fn keep_prepare(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    Ok(Prepared::Job(Box::new(())))
}

/// A job of the class `edit` whose end is applied at the boundary of its track.
static GI_BAKE: CommandDecl = CommandDecl::new(
    "gi.generate",
    "Make a value in a job, added to the world at a boundary.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Edit,
        run: made_run,
    },
)
.examples(VALUE)
.plan(plan)
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(added_apply);

/// The same job, global: its end is applied at node S2.
static GI_BAKE_ALL: CommandDecl = CommandDecl::new(
    "gi.generate_all",
    "Make a value in a job, added to what every track shares.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Edit,
        run: made_run,
    },
)
.examples(VALUE)
.plan(plan)
.global()
.job(JobPriority::Background, Resumable::None)
.applied_at_boundary(added_apply);

/// A job that ends on its thread: it touches no world.
static GI_SCAN: CommandDecl = CommandDecl::new(
    "gi.check",
    "Make a value in a job.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Control,
        run: made_run,
    },
)
.examples(VALUE)
.plan(plan)
.job(JobPriority::Background, Resumable::None);

/// A job of a class the interface asks a person for.
static GI_PURGE: CommandDecl = CommandDecl::new(
    "gi.destroy",
    "Make a value in a job a person confirms.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Destroy,
        run: made_run,
    },
)
.examples(VALUE)
.plan(plan)
.destructive(VALUE_LOST)
.job(JobPriority::Background, Resumable::None);

/// A command run on the caller's thread that reaches its files: it goes on as a job.
static GI_LOAD: CommandDecl = CommandDecl::new(
    "gi.load",
    "Read a file, on the caller's thread.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(files_first),
)
.phase(Phase::Immediate)
.examples(ONE)
.plan(plan);

/// A command applied at a boundary that reaches its files: it goes on as a job there.
static GI_FETCH: CommandDecl = CommandDecl::new(
    "gi.import",
    "Read a file, at a boundary.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(files_first),
)
.examples(ONE)
.plan(plan);

/// A global command prepared at node S2, its end applied there.
static GI_KEEP: CommandDecl = CommandDecl::new(
    "gi.save",
    "Keep a value, prepared and applied in the service lot.",
    desc!(ValueArgs),
    desc!(ValueResult),
    Entry::Background {
        effect: Effect::Persist,
        run: made_run,
    },
)
.examples(VALUE)
.plan(plan)
.global()
.job(JobPriority::Normal, Resumable::None)
.prepared_at_boundary(keep_prepare)
.applied_at_boundary(added_apply);

/// The module `gi` of these tests, beside the module `demo`.
static GI_JOBS: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[
        &GI_SET,
        &GI_BAKE,
        &GI_BAKE_ALL,
        &GI_SCAN,
        &GI_PURGE,
        &GI_LOAD,
        &GI_FETCH,
        &GI_KEEP,
    ],
    topics: &[],
};

// --- The host of these tests -----------------------------------------------------------------

/// A runner that holds the jobs for the test, or refuses them while `refuses` is up: as the
/// scheduler does when the engine stops (`unavailable`, while `stops` is up), or when its table
/// is full (`busy`).
#[derive(Default)]
struct RefusingJobs {
    inner: Arc<crate::test_support::HeldJobs>,
    refuses: core::sync::atomic::AtomicBool,
    stops: core::sync::atomic::AtomicBool,
}

impl BackgroundRunner for RefusingJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        if !self.refuses.load(core::sync::atomic::Ordering::Relaxed) {
            return self.inner.spawn(job);
        }
        let code = if self.stops.load(core::sync::atomic::Ordering::Relaxed) {
            codes::UNAVAILABLE
        } else {
            codes::BUSY
        };
        Err(Box::new(crate::jobs::SpawnRefused {
            task: job,
            error: CommandError::new(code, t3dd_base::message!("the scheduler refuses")),
        }))
    }

    fn refused_for_stop(&self, error: &CommandError) -> bool {
        error.code() == codes::UNAVAILABLE
    }
}

/// A session on the main track, its global commands applied by node S2 on `lent`, the record of
/// the global commands kept across the lots, its jobs held for the test.
struct Session {
    registry: Registry,
    jobs: Arc<crate::test_support::HeldJobs>,
    main: Track,
    lent: TestWorld,
    waiting: VecDeque<Box<Envelope>>,
    record: Option<t3dd_collections::SequencedRing<crate::record::CallRecordEntry>>,
    answers: KeptAnswers,
}

impl Session {
    fn new() -> Outcome<Self> {
        Self::with(&settings())
    }

    /// A session of these settings.
    fn with(values: &CommandSettingsValues) -> Outcome<Self> {
        Self::of(values, &[&GI_JOBS])
    }

    /// A session of these settings and of the module `demo` and `sets`.
    fn of(values: &CommandSettingsValues, sets: &[&'static CommandSet]) -> Outcome<Self> {
        let registry = Self::registry_of(values, sets)?;
        let jobs = held_jobs(&registry);
        Self::on(registry, jobs)
    }

    /// A session of these settings whose runner refuses the jobs once asked
    /// (`RefusingJobs::refuses`), and that runner.
    fn refusing(values: &CommandSettingsValues) -> Outcome<(Self, Arc<RefusingJobs>)> {
        let registry = Self::registry_of(values, &[&GI_JOBS])?;
        let runner = Arc::new(RefusingJobs::default());
        registry.set_runner(Box::new(Arc::clone(&runner)));
        let session = Self::on(registry, Arc::clone(&runner.inner))?;
        Ok((session, runner))
    }

    /// The registry of these settings and of the module `demo` and `sets`.
    fn registry_of(
        values: &CommandSettingsValues,
        sets: &[&'static CommandSet],
    ) -> Outcome<Registry> {
        Ok(registry_with(values, host(true), |builder| {
            for set in sets {
                builder.add_set(set)?;
            }
            Ok(())
        })?)
    }

    /// A session on `registry`, its jobs held by `jobs`.
    fn on(registry: Registry, jobs: Arc<crate::test_support::HeldJobs>) -> Outcome<Self> {
        let main = Track::open(&registry, TrackId::MAIN)?;
        let lent = TestWorld::lent(&main.limits);
        let record = registry.open_global_record();
        Ok(Self {
            registry,
            jobs,
            main,
            lent,
            waiting: VecDeque::new(),
            record,
            answers: KeptAnswers::default(),
        })
    }

    /// Node S2 for the step the boundary played last.
    fn service(&mut self, tick: TickIndex) {
        crate::boundary::apply_global_writes(
            &self.registry,
            crate::boundary::GlobalInput {
                lent: &mut self.lent,
                steps: &mut self.main.history,
                tick,
                waiting: &mut self.waiting,
                ids: &mut self.main.commands.ids,
                record: self.record.as_mut(),
                budget: None,
            },
        );
    }

    /// A lot that opens a step: the boundary of the main track, then node S2 for that step.
    fn step(&mut self) {
        let played = TickIndex(self.main.tick);
        self.main.step(&self.registry);
        self.service(played);
    }

    /// A lot at rest: the boundary of the main track without a step, then node S2 at the same
    /// step.
    fn rest_lot(&mut self) {
        self.main.lot_without_step(&self.registry);
        self.service(TickIndex(self.main.tick));
    }

    /// Calls `name` with `args`, queued for a boundary.
    fn queue(&self, source: &mut CallSource, name: &str, args: &str) -> Outcome {
        super::global_service::queued(self.registry.call(source, CallRequest::json(name, args)))
            .map(drop)
    }

    /// Calls `request`, a job started at once: its `pending`.
    fn start(&self, source: &mut CallSource, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
        let pending = request_at_once(&self.registry, source, request)?;
        assert_eq!(pending.status, Status::Pending, "{pending:?}");
        assert!(pending.job.is_some(), "{pending:?}");
        Ok(pending)
    }

    /// The final answer to `invocation`, once out.
    fn final_answer(&mut self, invocation: crate::ids::InvocationId) -> Outcome<Box<Envelope>> {
        Ok(self
            .answers
            .take_final(&self.registry, invocation)
            .ok_or("no final answer")?)
    }

    /// The track 1 opened, a `gi.check` started on it by `source`, a step of it, then the track
    /// closed: the track.
    fn closed_second_track_with_a_start(&self, source: &mut CallSource) -> Outcome<TrackId> {
        let second = TrackId::from_raw(1);
        let mut track = Track::open(&self.registry, second)?;
        self.start(source, CallRequest::json("gi.check", &value(1)).on(second))?;
        track.step(&self.registry);
        assert!(self.registry.close_track(second));
        Ok(second)
    }

    /// The script `source` exports with `args`, the calls lost and the global calls left aside.
    fn export_with(&self, source: &mut CallSource, args: &str) -> Outcome<(Script, u64, u64)> {
        let result = exported_with(&self.registry, source, args)?;
        Ok((
            Script::parse(&result.script)?,
            result.lost_calls,
            result.global_calls_left,
        ))
    }

    /// The script `source` exports of the main track.
    fn export(&self, source: &mut CallSource) -> Outcome<Script> {
        Ok(self.export_with(source, "{}")?.0)
    }

    /// The page `session.list_calls` gives `source` for `args`.
    fn list(&self, source: &mut CallSource, args: &str) -> Outcome<crate::commands::CallList> {
        let envelope = called_at_once(&self.registry, source, "session.list_calls", args)?;
        Ok(envelope
            .result_as::<crate::commands::CallList>()
            .cloned()
            .ok_or_else(|| format!("no page: {envelope:?}"))?)
    }
}

/// The lines of `script`: the name of each call, `end of <line>` for the end of a job.
fn lines_of(script: &Script) -> Vec<String> {
    script
        .lines
        .iter()
        .map(|line| match line {
            ScriptLine::Call(call) => call.name.clone(),
            ScriptLine::Checkpoint(_) => "checkpoint".to_owned(),
            ScriptLine::JobEnd(end) => format!("end of {}", end.of),
        })
        .collect()
}

/// The calls of `script`, by name and arguments.
fn calls_of(script: &Script) -> Vec<(String, String)> {
    script
        .lines
        .iter()
        .filter_map(|line| match line {
            ScriptLine::Call(call) => Some((call.name.clone(), call.args.clone())),
            _ => None,
        })
        .collect()
}

/// The steps of the lines of `script`.
fn steps_of(script: &Script) -> Vec<u64> {
    script
        .lines
        .iter()
        .filter_map(|line| match line {
            ScriptLine::Call(call) => call.tick,
            ScriptLine::Checkpoint(checkpoint) => Some(checkpoint.at),
            ScriptLine::JobEnd(end) => Some(end.at),
        })
        .collect()
}

/// A call of `name` with the value `number`, as an export writes it.
fn call(name: &str, number: i64) -> (String, String) {
    (name.to_owned(), value(number))
}

/// The arguments of the value `value`.
fn value(value: i64) -> String {
    format!("{{\"value\":{value}}}")
}

/// A script of `lines`, after its header.
fn script_of(lines: &[&str]) -> Outcome<Script> {
    Ok(Script::parse(&script_text(lines))?)
}

// --- The writing of a start --------------------------------------------------------------------

#[test]
fn a_job_started_at_the_gate_enters_the_record_of_its_source() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.check", &value(3)))?;
    let started = session.list(&mut source, "{\"scope\":\"started\"}")?;
    let entries: Vec<_> = started
        .calls
        .iter()
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.status.as_str(),
                entry.job.clone(),
            )
        })
        .collect();
    let job = pending.job.ok_or("a job")?.to_string();
    assert_eq!(entries, [("gi.check", "pending", job)]);
    assert_eq!(started.calls[0].invocation, pending.invocation.to_string());
    // The record of another source holds none of it.
    let mut other = interface();
    assert!(
        session
            .list(&mut other, "{\"scope\":\"started\"}")?
            .calls
            .is_empty()
    );
    Ok(())
}

#[test]
fn a_job_start_allocates_nothing_after_the_first() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    // The first start makes the ring of the source; the thread is served once by the readers.
    let mut pending = session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    let registry = &session.registry;
    for round in 0..64 {
        let counted = allocations_of!(|| {
            registry.start_recorded(&mut pending, &GI_SCAN, Some(&mut source), |_, _, _| {});
        });
        assert_eq!(counted, 0, "round {round}");
    }
    let started = session.list(&mut source, "{\"scope\":\"started\",\"limit\":100}")?;
    assert_eq!(started.calls.len(), 65);
    Ok(())
}

#[test]
fn a_reserved_local_source_allocates_nothing_at_its_first_start() -> Outcome {
    let session = Session::new()?;
    let registry = &session.registry;
    let (mut local, _) = super::local_source::open_local(registry)?;
    local.reserve_envelopes(registry)?;
    // A pending of a job, made by another source: what the first start of the local one writes.
    let mut pending = session.start(&mut interface(), CallRequest::json("gi.check", &value(1)))?;
    // A thread already served: one load of each reader before the count.
    let mut served = crate::record::JobStart::default();
    registry.date_start(TrackId::MAIN, &mut served);
    let counted = allocations_of!(|| {
        registry.start_recorded(
            &mut pending,
            &GI_SCAN,
            Some(&mut local.source),
            |_, _, _| {},
        );
    });
    assert_eq!(counted, 0);
    let started = session.list(&mut local.source, "{\"scope\":\"started\"}")?;
    assert_eq!(started.calls.len(), 1);
    local.close(registry)?;
    Ok(())
}

#[test]
fn a_dry_run_or_a_refused_job_is_not_recorded() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    // A dry run writes nothing.
    let planned = request_at_once(
        &session.registry,
        &mut source,
        CallRequest::json("gi.check", &value(1)).dry_run(),
    )?;
    assert!(planned.job.is_none(), "{planned:?}");
    // No runner of jobs: refused, nothing left.
    let alone = registry_with(&settings(), host(true), |builder| builder.add_set(&GI_JOBS))?;
    let refused = called_at_once(&alone, &mut source, "gi.check", &value(1))?;
    assert_eq!(refused.status, Status::Failed, "{refused:?}");
    // Every place of job taken: `busy`, nothing left.
    let mut values = settings();
    values.job_max_running = 1;
    values.job_finished_kept = 0;
    let full = Session::with(&values)?;
    let mut caller = interface();
    full.start(&mut caller, CallRequest::json("gi.check", &value(1)))?;
    let busy = called_at_once(&full.registry, &mut caller, "gi.check", &value(2))?;
    assert_eq!(busy.error_code(), Some(codes::BUSY), "{busy:?}");
    for (session, source, kept) in [(&session, &mut source, 0), (&full, &mut caller, 1)] {
        let page = session.list(source, "{\"scope\":\"started\"}")?;
        assert_eq!(page.calls.len(), kept, "{page:?}");
    }
    Ok(())
}

#[test]
fn a_job_approved_by_a_person_is_recorded_at_its_approval() -> Outcome {
    let session = Session::new()?;
    let registry = &session.registry;
    let mut source = interface();
    let asked = called_at_once(registry, &mut source, "gi.destroy", &value(1))?;
    assert_eq!(
        asked.error_code(),
        Some(codes::NEEDS_CONFIRMATION),
        "{asked:?}"
    );
    // Asked, not started: nothing in the record.
    assert!(
        session
            .list(&mut source, "{\"scope\":\"started\"}")?
            .calls
            .is_empty()
    );
    registry.approve(token_of(registry, &asked)?)?;
    let mut answered = Vec::new();
    assert!(registry.service_confirmations(&mut source, &mut answered));
    let started = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!(started.calls.len(), 1, "{started:?}");
    // Its own invocation, the one of its request.
    assert_eq!(started.calls[0].invocation, asked.invocation.to_string());
    Ok(())
}

#[test]
fn a_call_made_while_a_person_decides_stays_before_the_approved_job() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    let asked = called_at_once(&session.registry, &mut source, "gi.destroy", &value(1))?;
    // Meanwhile, a call of a greater number applies.
    session.queue(&mut source, "demo.set", &value(5))?;
    session.step();
    let token = token_of(&session.registry, &asked)?;
    session.registry.approve(token)?;
    let mut answered = Vec::new();
    session
        .registry
        .service_confirmations(&mut source, &mut answered);
    session.step();
    let script = session.export(&mut source)?;
    assert_eq!(lines_of(&script), ["demo.set", "gi.destroy"]);
    Ok(())
}

#[test]
fn an_immediate_call_gone_on_as_a_job_is_recorded_at_the_gate() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.load", "{}"))?;
    let started = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!(started.calls.len(), 1, "{started:?}");
    assert_eq!(started.calls[0].name, "gi.load");
    assert_eq!(
        started.calls[0].job,
        pending.job.ok_or("a job")?.to_string()
    );
    Ok(())
}

#[test]
fn session_list_calls_started_filters_by_track() -> Outcome {
    let session = Session::new()?;
    let _second = Track::open(&session.registry, TrackId::from_raw(1))?;
    let mut source = interface();
    session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    session.start(
        &mut source,
        CallRequest::json("gi.check", &value(2)).on(TrackId::from_raw(1)),
    )?;
    session.start(&mut source, CallRequest::json("gi.check", &value(3)))?;
    let all = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!(all.calls.len(), 3);
    let second = session.list(&mut source, "{\"scope\":\"started\",\"track\":1}")?;
    assert_eq!(second.calls.len(), 1, "{second:?}");
    // A page of one, then the next from where it stopped.
    let first = session.list(&mut source, "{\"scope\":\"started\",\"limit\":1}")?;
    assert_eq!(first.calls.len(), 1);
    let rest = session.list(
        &mut source,
        &format!("{{\"scope\":\"started\",\"from\":{}}}", first.next),
    )?;
    assert_eq!(rest.calls.len(), 2);
    Ok(())
}

#[test]
fn the_record_readers_take_no_lock() -> Outcome {
    let registry = Arc::new(registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_JOBS)
    })?);
    let _jobs = held_jobs(&registry);
    let _main = Track::open(&registry, TrackId::MAIN)?;
    let stop = Arc::new(core::sync::atomic::AtomicBool::new(false));
    // An opening publishes a new reader again and again while the gate, `session.list_calls`
    // and the export read theirs.
    let opener = {
        let registry = Arc::clone(&registry);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut opened = 0_u32;
            while !stop.load(core::sync::atomic::Ordering::Relaxed) {
                drop(registry.open_global_record());
                opened += 1;
            }
            opened
        })
    };
    let mut source = interface();
    for round in 0..200 {
        let started = called_at_once(&registry, &mut source, "gi.check", &value(round))?;
        assert!(started.job.is_some(), "{started:?}");
        for args in ["{\"scope\":\"global\"}", "{\"scope\":\"started\"}"] {
            let page = called_at_once(&registry, &mut source, "session.list_calls", args)?;
            assert_eq!(page.status, Status::Done, "{page:?}");
        }
        exported_with(&registry, &mut source, "{}")?;
    }
    stop.store(true, core::sync::atomic::Ordering::Relaxed);
    let opened = opener.join().map_err(|_| "the opener panicked")?;
    assert!(opened > 0);
    Ok(())
}

// --- The order of an export -----------------------------------------------------------------

#[test]
fn a_rest_start_sorts_after_a_global_command_and_before_the_next_boundary() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.queue(&mut source, "gi.set", &value(2))?;
    session.rest_lot();
    session.start(&mut source, CallRequest::json("gi.check", &value(3)))?;
    session.queue(&mut source, "demo.set", &value(4))?;
    session.rest_lot();
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [
            call("demo.set", 1),
            call("gi.set", 2),
            call("gi.check", 3),
            call("demo.set", 4)
        ]
    );
    Ok(())
}

#[test]
fn export_places_a_job_start_between_the_calls_it_came_between() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.step();
    session.step();
    session.start(&mut source, CallRequest::json("gi.check", &value(2)))?;
    session.step();
    session.queue(&mut source, "demo.set", &value(3))?;
    session.step();
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [
            call("demo.set", 1),
            call("gi.check", 2),
            call("demo.set", 3)
        ]
    );
    let steps = steps_of(&script);
    assert!(steps.is_sorted(), "{steps:?}");
    assert_eq!(steps.first(), Some(&0));
    Ok(())
}

#[test]
fn a_job_started_at_rest_sorts_between_two_rest_boundaries() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.rest_lot();
    session.start(&mut source, CallRequest::json("gi.check", &value(2)))?;
    session.queue(&mut source, "demo.set", &value(3))?;
    session.rest_lot();
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [
            call("demo.set", 1),
            call("gi.check", 2),
            call("demo.set", 3)
        ]
    );
    // One step for all: at rest.
    assert_eq!(steps_of(&script), [0, 0, 0]);
    Ok(())
}

/// The source a global command of test uses, while a pass of node S2 runs it.
static DURING_THE_PASS: std::sync::Mutex<Option<CallSource>> = std::sync::Mutex::new(None);

/// A global command that, while its pass runs, starts a job and queues a global command, both of
/// the source the test lent (`DURING_THE_PASS`).
fn start_during_the_pass(
    _raw: &dyn Reflect,
    _out: &mut dyn Reflect,
    ctx: &mut ControlCtx<'_>,
) -> HandlerResult {
    let registry = ctx.site().registry();
    let mut lent = DURING_THE_PASS.locked();
    let source = lent.as_mut().ok_or_else(crate::gate::internal)?;
    let started = registry.call(source, CallRequest::json("gi.check", &value(8)));
    let queued = registry.call(source, CallRequest::json("gi.set", &value(9)));
    match (started, queued) {
        (CallTicket::Ready(started), CallTicket::Queued(_)) if started.job.is_some() => {
            Ok(Applied::Done)
        }
        _ => Err(crate::gate::internal()),
    }
}

/// The command `start_during_the_pass` declares.
static GI_DURING: CommandDecl = CommandDecl::new(
    "gi.simulate",
    "Start a job and queue a global command while the pass runs.",
    desc!(crate::commands::NoArgs),
    desc!(crate::commands::NoResult),
    Entry::Control(start_during_the_pass),
)
.examples(ONE)
.plan(plan)
.global();

/// The module `gi` with the command that calls during its pass.
static GI_DURING_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gi")),
    commands: &[&GI_SET, &GI_SCAN, &GI_DURING],
    topics: &[],
};

#[test]
fn a_job_started_during_an_open_pass_stays_before_a_later_global_call_of_its_source() -> Outcome {
    let mut session = Session::of(&settings(), &[&GI_DURING_SET])?;
    session.queue(&mut CallSource::interface(9), "gi.simulate", "{}")?;
    *DURING_THE_PASS.locked() = Some(interface());
    // The pass that runs `gi.simulate` is open when the job starts and the global call is queued.
    session.step();
    session.step();
    let mut source = DURING_THE_PASS.locked().take().ok_or("the source lent")?;
    let script = session.export(&mut source)?;
    assert_eq!(calls_of(&script), [call("gi.check", 8), call("gi.set", 9)]);
    Ok(())
}

#[test]
fn a_start_cut_overwritten_or_not_yet_is_placed_by_its_rule() -> Outcome {
    // Not yet: started before any record, it is placed before all.
    let mut session = Session::new()?;
    let mut source = interface();
    session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    session.queue(&mut source, "demo.set", &value(2))?;
    session.step();
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [call("gi.check", 1), call("demo.set", 2)]
    );
    // Overwritten: the record it saw last left the ring, older than all it keeps; placed
    // before the oldest kept.
    let mut values = settings();
    values.session_calls_capacity = 2;
    let mut small = Session::with(&values)?;
    let mut source = interface();
    for round in 1..=2 {
        small.queue(&mut source, "demo.set", &value(round))?;
        small.step();
    }
    small.start(&mut source, CallRequest::json("gi.check", &value(3)))?;
    for round in 4..=6 {
        small.queue(&mut source, "demo.set", &value(round))?;
        small.step();
    }
    let (script, lost, _) = small.export_with(&mut source, "{}")?;
    assert_eq!(
        calls_of(&script),
        [
            call("gi.check", 3),
            call("demo.set", 5),
            call("demo.set", 6)
        ]
    );
    assert_eq!(lost, 3);
    Ok(())
}

#[test]
fn a_start_of_a_track_life_gone_is_left_aside_and_counted() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    let second = session.closed_second_track_with_a_start(&mut source)?;
    let mut track = Track::open(&session.registry, second)?;
    track.step(&session.registry);
    let (script, lost, _) = session.export_with(&mut source, "{\"track\":1}")?;
    assert!(script.lines.is_empty(), "{script:?}");
    assert_eq!(lost, 1);
    Ok(())
}

#[test]
fn a_start_whose_global_ring_was_remade_is_placed_by_its_track_cut() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.step();
    session.start(&mut source, CallRequest::json("gi.check", &value(2)))?;
    // The frame starts again: a new global record.
    session.record = session.registry.open_global_record();
    session.queue(&mut source, "demo.set", &value(3))?;
    session.step();
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [
            call("demo.set", 1),
            call("gi.check", 2),
            call("demo.set", 3)
        ]
    );
    Ok(())
}

#[test]
fn a_global_job_start_is_left_aside_on_another_track() -> Outcome {
    let session = Session::new()?;
    let _second = Track::open(&session.registry, TrackId::from_raw(1))?;
    let mut source = interface();
    session.start(&mut source, CallRequest::json("gi.generate_all", &value(1)))?;
    let (script, _, left) = session.export_with(&mut source, "{\"track\":1}")?;
    assert!(script.lines.is_empty(), "{script:?}");
    assert_eq!(left, 1);
    // The main track takes it.
    let script = session.export(&mut source)?;
    assert_eq!(lines_of(&script), ["gi.generate_all"]);
    Ok(())
}

#[test]
fn two_starts_at_one_position_keep_their_start_ring_order() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.step();
    for round in 2..=4 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    let script = session.export(&mut source)?;
    assert_eq!(
        calls_of(&script),
        [
            call("demo.set", 1),
            call("gi.check", 2),
            call("gi.check", 3),
            call("gi.check", 4)
        ]
    );
    Ok(())
}

// --- The ends of jobs ------------------------------------------------------------------------

#[test]
fn a_job_ending_at_a_boundary_is_exported_once_with_its_end_line() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.generate", &value(4)))?;
    session.step();
    session.queue(&mut source, "demo.set", &value(1))?;
    session.step();
    session.jobs.run_once(&session.registry);
    session.step();
    assert_eq!(
        session.final_answer(pending.invocation)?.status,
        Status::Done
    );
    let script = session.export(&mut source)?;
    // A call at its start, a line of end at its end; never two calls.
    assert_eq!(lines_of(&script), ["gi.generate", "demo.set", "end of 2"]);
    let steps = steps_of(&script);
    assert!(steps.is_sorted(), "{steps:?}");
    Ok(())
}

#[test]
fn a_call_gone_on_as_a_job_at_a_boundary_is_one_call_line() -> Outcome {
    // A call applied at a boundary that goes on as a job there is recorded at that boundary,
    // once; its job touches no world (no end applied at a boundary), so it has no line of end:
    // never two calls. A job ending at a boundary is ranked by the line of its call, whichever
    // ring wrote it (`a_job_ending_at_a_boundary_is_exported_once_with_its_end_line`,
    // `a_prepared_global_command_is_recorded_once_and_its_end_once`).
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "gi.import", "{}")?;
    session.step();
    session.jobs.finish(&session.registry);
    session.step();
    let script = session.export(&mut source)?;
    assert_eq!(lines_of(&script), ["gi.import"]);
    Ok(())
}

#[test]
fn session_list_calls_marks_a_job_end() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.generate", &value(4)))?;
    session.jobs.run_once(&session.registry);
    session.step();
    let page = session.list(&mut source, "{}")?;
    let marks: Vec<_> = page
        .calls
        .iter()
        .map(|entry| (entry.invocation.clone(), entry.job_end))
        .collect();
    assert_eq!(marks, [(pending.invocation.to_string(), true)]);
    Ok(())
}

#[test]
fn a_prepared_global_command_is_recorded_once_and_its_end_once() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.queue(&mut source, "gi.save", &value(2))?;
    session.step();
    session.jobs.run_once(&session.registry);
    session.step();
    session.step();
    let page = session.list(&mut source, "{\"scope\":\"global\"}")?;
    let marks: Vec<_> = page.calls.iter().map(|entry| entry.job_end).collect();
    assert_eq!(marks, [false, true]);
    let script = session.export(&mut source)?;
    assert_eq!(lines_of(&script), ["gi.save", "end of 2"]);
    assert_eq!(session.lent.value, 2);
    Ok(())
}

#[test]
fn a_start_whose_arguments_left_the_journal_is_refused() -> Outcome {
    let mut values = settings();
    values.session_args_log_bytes = 64;
    let session = Session::with(&values)?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    for round in 2..40 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    let refused = called_at_once(
        &session.registry,
        &mut source,
        "session.export_script",
        "{}",
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::LIMIT_EXCEEDED),
        "{refused:?}"
    );
    let text = format!("{:?}", refused.error);
    assert!(
        text.contains(&format!(
            "arguments lost before the invocation {}",
            pending.invocation
        )),
        "{text}"
    );
    Ok(())
}

// --- The replay ------------------------------------------------------------------------------

/// A replay of `script` driven by its host, its results not stopped by a failure.
fn replay_of(script: Script) -> ScriptRun {
    ScriptRun::new(script, 7, crate::endpoint::Grants::interface(), false)
}

/// One step of `run` on `session`: its calls due given, the lot, its answers collected.
fn replay_step(session: &mut Session, run: &mut ScriptRun) {
    let _checkpoint = run.submit_due(&session.registry, TickIndex(session.main.tick));
    session.step();
    for envelope in drain(&session.registry) {
        run.collect(&session.registry, &envelope);
    }
}

#[test]
fn a_replayed_job_line_answers_with_its_end() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.check\",\"args\":{\"value\":6},\"track\":0,\"tick\":0,\"expect\":{\"value\":6}}",
    ])?;
    let mut run = replay_of(script);
    replay_step(&mut session, &mut run);
    // Its `pending` is not its result: the line waits for the end of its job.
    assert!(run.results().is_empty());
    assert!(!run.is_done());
    session.jobs.run_once(&session.registry);
    replay_step(&mut session, &mut run);
    assert!(run.is_done());
    let [line] = run.results() else {
        return Err(format!("{:?}", run.results()).into());
    };
    assert_eq!(line.status, Status::Done);
    assert!(!line.differs);
    assert_eq!(run.differs(), 0);
    Ok(())
}

#[test]
fn the_lines_after_a_job_end_wait_for_that_end() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.generate\",\"args\":{\"value\":5},\"track\":0,\"tick\":0}",
        "{\"job_end\":{\"of\":2,\"at\":1}}",
        "{\"call\":\"demo.set\",\"args\":{\"value\":1},\"track\":0,\"tick\":3}",
    ])?;
    let mut run = replay_of(script);
    // The job held for six steps: nothing after its line of end is given.
    for _ in 0..6 {
        replay_step(&mut session, &mut run);
        assert_eq!(session.main.world.value, 0);
    }
    session.jobs.run_once(&session.registry);
    // Its end applied, then the line after it at its recorded spacing: two steps later.
    replay_step(&mut session, &mut run);
    assert_eq!(session.main.world.value, 5);
    let resumed = session.main.tick;
    while !run.is_done() && session.main.tick < resumed + 8 {
        replay_step(&mut session, &mut run);
    }
    assert!(run.is_done());
    assert_eq!(session.main.world.value, 1);
    assert_eq!(run.ends_early(), 0);
    Ok(())
}

#[test]
fn asap_waits_for_the_end_of_a_job() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.generate\",\"args\":{\"value\":5},\"track\":0}",
        "{\"job_end\":{\"of\":2,\"at\":0}}",
        "{\"call\":\"demo.set\",\"args\":{\"value\":1},\"track\":0}",
    ])?;
    let mut run = replay_of(script).asap();
    for _ in 0..4 {
        replay_step(&mut session, &mut run);
        assert_eq!(session.main.world.value, 0);
    }
    session.jobs.run_once(&session.registry);
    for _ in 0..4 {
        replay_step(&mut session, &mut run);
    }
    assert!(run.is_done());
    assert_eq!(session.main.world.value, 1);
    Ok(())
}

#[test]
fn a_replayed_end_earlier_than_recorded_is_counted() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.generate\",\"args\":{\"value\":5},\"track\":0,\"tick\":0}",
        "{\"job_end\":{\"of\":2,\"at\":6}}",
    ])?;
    let mut run = replay_of(script);
    replay_step(&mut session, &mut run);
    session.jobs.run_once(&session.registry);
    while !run.is_done() && session.main.tick < 12 {
        replay_step(&mut session, &mut run);
    }
    assert!(run.is_done());
    assert_eq!(run.ends_early(), 1);
    Ok(())
}

#[test]
fn a_replay_ended_cancels_the_jobs_it_still_awaits() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&["{\"call\":\"gi.check\",\"args\":{\"value\":5},\"track\":0}"])?;
    let mut run = replay_of(script);
    let tick = TickIndex(session.main.tick);
    run.submit_due(&session.registry, tick);
    let job = session.jobs.first().ok_or("a job held")?;
    run.end(&session.registry);
    session.jobs.finish(&session.registry);
    assert_eq!(state_of(&session, job)?, "cancelled");
    session.step();
    Ok(())
}

#[test]
fn an_exported_session_replays_each_call_once() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    // A replay of a script of its own, then a job whose end is applied (it adds: applied twice,
    // it shows), and a call gone on as a job at a boundary.
    let inner = script_text(&[r#"{"call":"demo.set","args":{"value":2},"track":0}"#]);
    let args = serde_json::json!({"script": inner}).to_string();
    let nested = session.start(&mut source, CallRequest::json("script.run", &args))?;
    // Its answers go to its inbox as the outbound queue is read.
    let mut report = None;
    for _ in 0..8 {
        session.jobs.finish(&session.registry);
        session.step();
        report = session
            .answers
            .take_final(&session.registry, nested.invocation);
        if report.is_some() {
            break;
        }
    }
    assert_eq!(report.ok_or("a report")?.status, Status::Done);
    let added = session.start(&mut source, CallRequest::json("gi.generate", &value(5)))?;
    session.queue(&mut source, "gi.import", "{}")?;
    session.step();
    session.jobs.finish(&session.registry);
    session.step();
    assert_eq!(session.final_answer(added.invocation)?.status, Status::Done);
    assert_eq!(session.main.world.value, 7);
    let script = session.export(&mut source)?;
    assert_eq!(
        lines_of(&script),
        ["script.run", "gi.generate", "gi.import", "end of 3"]
    );
    // Replayed on a host born alike: each call once, the calls of the nested script once, under
    // the source of that script.
    let mut again = Session::new()?;
    let mut run = replay_of(script);
    for _ in 0..32 {
        if run.is_done() {
            break;
        }
        again.jobs.finish(&again.registry);
        let _checkpoint = run.submit_due(&again.registry, TickIndex(again.main.tick));
        again.step();
        while let Some(envelope) = again.registry.take_outbound() {
            run.collect(&again.registry, &envelope);
        }
    }
    assert!(run.is_done(), "{:?}", run.stopped());
    assert_eq!(run.results().len(), 3, "{:?}", run.results());
    assert!(
        run.results().iter().all(|line| line.status == Status::Done),
        "{:?}",
        run.results()
    );
    assert_eq!(again.main.world.value, 7);
    Ok(())
}

// --- The corrections of the full review, tour 1 ------------------------------------------------

/// Steps the job `job` alone among those `session` holds, the others kept.
fn step_only(session: &Session, job: crate::ids::JobId) {
    for task in session.jobs.take_all() {
        if task.id() != job {
            session.jobs.hold(task);
            continue;
        }
        if let crate::jobs::JobPoll::Continue(task) = session.registry.step_job(task) {
            session.jobs.hold(task);
        }
    }
}

/// The jobs `session` holds, oldest first, kept held.
fn jobs_held(session: &Session) -> Vec<crate::ids::JobId> {
    let held = session.jobs.take_all();
    let ids = held.iter().map(crate::jobs::JobTask::id).collect();
    for task in held {
        session.jobs.hold(task);
    }
    ids
}

/// Every answer out, taken: those of a replay of `script.run` go to its inbox.
fn take_out(session: &Session) {
    while session.registry.take_outbound().is_some() {}
}

/// The state `job.status` says of `job`.
fn state_of(session: &Session, job: crate::ids::JobId) -> Outcome<String> {
    let report = called_at_once(
        &session.registry,
        &mut interface(),
        "job.status",
        &format!("{{\"id\":\"{job}\"}}"),
    )?
    .result_as::<crate::commands::JobReport>()
    .cloned()
    .ok_or("a report")?;
    Ok(report.state)
}

/// Starts `script` with `script.run`: its job.
fn run_script(session: &Session, script: &str, timing: &str) -> Outcome<crate::ids::JobId> {
    let args = serde_json::json!({"script": script, "timing": timing}).to_string();
    let pending = session.start(&mut interface(), CallRequest::json("script.run", &args))?;
    Ok(pending.job.ok_or("its job")?)
}

#[test]
fn a_prepared_command_whose_job_cannot_start_is_recorded_as_a_call_then_its_end() -> Outcome {
    let mut values = settings();
    values.job_max_running = 1;
    values.job_finished_kept = 0;
    let mut session = Session::with(&values)?;
    let mut source = interface();
    // The one place of job taken: the job of the prepared command cannot start.
    session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    session.queue(&mut source, "gi.save", &value(2))?;
    session.step();
    let page = session.list(&mut source, "{\"scope\":\"global\"}")?;
    let marks: Vec<_> = page
        .calls
        .iter()
        .map(|entry| (entry.status.clone(), entry.job_end))
        .collect();
    assert_eq!(
        marks,
        [("failed".to_owned(), false), ("failed".to_owned(), true)],
        "{page:?}"
    );
    let script = session.export(&mut source)?;
    assert_eq!(lines_of(&script), ["gi.check", "gi.save", "end of 3"]);
    Ok(())
}

#[test]
fn a_replay_gives_a_later_line_while_a_job_runs() -> Outcome {
    let mut session = Session::new()?;
    let script = script_text(&[
        r#"{"call":"gi.check","args":{"value":1},"track":0,"tick":0}"#,
        r#"{"call":"demo.set","args":{"value":3},"track":0,"tick":2}"#,
    ]);
    let replay = run_script(&session, &script, "recorded")?;
    // The job of the first line never runs: the second line is given at its step all the same.
    for _ in 0..6 {
        step_only(&session, replay);
        session.step();
        take_out(&session);
    }
    assert_eq!(session.main.world.value, 3);
    Ok(())
}

#[test]
fn a_replay_ended_stops_the_jobs_of_the_answers_it_did_not_read() -> Outcome {
    let mut session = Session::new()?;
    let script = script_text(&[r#"{"call":"gi.import","args":{},"track":0}"#]);
    // Its `pending` in the inbox, unread, when the replay ends.
    let replay = run_script(&session, &script, "asap")?;
    step_only(&session, replay);
    session.step();
    take_out(&session);
    let job = jobs_held(&session)
        .into_iter()
        .find(|job| *job != replay)
        .ok_or("the job of the line")?;
    session.registry.cancel_job(replay)?;
    step_only(&session, replay);
    session.jobs.finish(&session.registry);
    assert_eq!(state_of(&session, job)?, "cancelled");
    // Its `pending` out after the replay ended.
    let replay = run_script(&session, &script, "asap")?;
    step_only(&session, replay);
    session.registry.cancel_job(replay)?;
    step_only(&session, replay);
    session.step();
    take_out(&session);
    let job = *jobs_held(&session).last().ok_or("the job of the line")?;
    session.jobs.finish(&session.registry);
    assert_eq!(state_of(&session, job)?, "cancelled");
    Ok(())
}

#[test]
fn an_end_collected_late_is_dated_by_the_step_it_is_read_at() -> Outcome {
    let mut session = Session::new()?;
    let script = script_text(&[
        r#"{"call":"gi.generate","args":{"value":5},"track":0,"tick":0}"#,
        r#"{"job_end":{"of":2,"at":3}}"#,
    ]);
    let replay = run_script(&session, &script, "recorded")?;
    step_only(&session, replay);
    let generated = jobs_held(&session)
        .into_iter()
        .find(|job| *job != replay)
        .ok_or("the job of the line")?;
    // The end comes at step 6, after the step 3 it was recorded at; the replay reads it then.
    for _ in 0..6 {
        session.step();
    }
    step_only(&session, generated);
    session.step();
    take_out(&session);
    let mut report = None;
    for _ in 0..4 {
        step_only(&session, replay);
        session.step();
        report = session.answers.take_final(
            &session.registry,
            crate::ids::InvocationId {
                source: interface().id(),
                seq: 1,
            },
        );
        if report.is_some() {
            break;
        }
    }
    let report = report.ok_or("the report")?;
    let report = report
        .result_as::<crate::scripts::ScriptReport>()
        .ok_or("a report")?;
    assert_eq!(report.ends_early, 0, "{report:?}");
    Ok(())
}

#[test]
fn the_global_calls_left_aside_count_no_end() -> Outcome {
    let mut session = Session::new()?;
    let _second = Track::open(&session.registry, TrackId::from_raw(1))?;
    let mut source = interface();
    session.queue(&mut source, "gi.save", &value(2))?;
    session.step();
    session.jobs.run_once(&session.registry);
    session.step();
    let (_, _, left) = session.export_with(&mut source, "{\"track\":1}")?;
    assert_eq!(left, 1);
    Ok(())
}

#[test]
fn the_starts_of_a_closed_track_are_exported() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    session.closed_second_track_with_a_start(&mut source)?;
    let (script, lost, _) = session.export_with(&mut source, "{\"track\":1}")?;
    assert_eq!(lines_of(&script), ["gi.check"]);
    assert_eq!(lost, 0);
    Ok(())
}

#[test]
fn a_replayed_line_whose_name_another_provider_holds_now_fails() -> Outcome {
    // The host holds `demo.set`: a line recorded from a provider is never played by the host,
    // even when no validation ran before the replay.
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"demo.set\",\"args\":{\"value\":4},\"track\":0,\"tick\":0,\"provider\":\"dev\"}",
    ])?;
    let mut run = replay_of(script);
    for _ in 0..4 {
        if run.is_done() {
            break;
        }
        replay_step(&mut session, &mut run);
    }
    assert!(run.is_done());
    assert_eq!(session.main.world.value, 0);
    let [line] = run.results() else {
        return Err(format!("{:?}", run.results()).into());
    };
    assert_eq!(line.status, Status::Failed);
    assert!(line.envelope.contains("command.unavailable"), "{line:?}");
    Ok(())
}

#[test]
fn a_replay_keeps_no_end_no_line_of_end_reads() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.check\",\"args\":{\"value\":1},\"track\":0,\"tick\":0}",
        "{\"call\":\"gi.check\",\"args\":{\"value\":2},\"track\":0,\"tick\":0}",
    ])?;
    let mut run = replay_of(script);
    for _ in 0..4 {
        if run.is_done() {
            break;
        }
        replay_step(&mut session, &mut run);
        session.jobs.finish(&session.registry);
    }
    assert!(run.is_done());
    assert_eq!(run.ended_capacity(), 0);
    Ok(())
}

#[test]
fn the_steps_of_an_export_count_from_its_first_line_written() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    session.start(&mut source, CallRequest::json("gi.generate", &value(1)))?;
    for _ in 0..3 {
        session.step();
    }
    session.jobs.run_once(&session.registry);
    session.step();
    session.step();
    session.queue(&mut source, "demo.set", &value(2))?;
    session.step();
    // From step 2: the start is out, its end in but not written.
    let (script, _, _) = session.export_with(&mut source, "{\"from\":2}")?;
    assert_eq!(lines_of(&script), ["demo.set"]);
    assert_eq!(steps_of(&script), [0]);
    Ok(())
}

/// A pause, a setting written in that pause, a resume: the export keeps that order, and gives the
/// three the step the track stood at. Node S2 dated the setting by the last step played, one
/// before. Fault posed: the step compared before the pass → the setting leaves before the pause, and
/// its replay applies it a step early.
#[test]
fn a_global_call_made_in_a_pause_stays_between_the_pause_and_the_resume() {
    let record = |tick, pass| crate::record::CallRecordEntry {
        tick,
        pass,
        ..crate::record::CallRecordEntry::default()
    };
    let track = [(1, record(30, 10)), (2, record(30, 11))];
    let global = [(1, record(29, 11))];
    let merged = crate::record::Merged::of(&track, &global);
    let order: Vec<_> = merged
        .order
        .iter()
        .map(|(call, step)| (call.tick, call.pass, *step))
        .collect();
    assert_eq!(order, [(30, 10, 30), (29, 11, 30), (30, 11, 30)]);
    assert_eq!(
        merged.before_step_after(29),
        0,
        "none of them before step 30"
    );
}

#[test]
fn a_place_by_its_step_is_found_by_halves() {
    let record = |tick| crate::record::CallRecordEntry {
        tick,
        ..crate::record::CallRecordEntry::default()
    };
    let track = [(1, record(0)), (2, record(1)), (3, record(3))];
    let global = [(1, record(1)), (2, record(4))];
    let merged = crate::record::Merged::of(&track, &global);
    let places: Vec<_> = [0, 1, 2, 3, 4, 9]
        .into_iter()
        .map(|tick| merged.before_step_after(tick))
        .collect();
    assert_eq!(places, [1, 3, 3, 4, 5, 5]);
}

#[test]
fn the_starts_keep_their_numbers_and_their_losses_from_one_ring_to_the_next() -> Outcome {
    let mut session = Session::new()?;
    let mut source = interface();
    for round in 1..=2 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    // Made again at another size, then again at the size the gate reads.
    source.starts.follow(8);
    for _ in 0..5 {
        session.step();
    }
    session.start(&mut source, CallRequest::json("gi.check", &value(3)))?;
    session.start(&mut source, CallRequest::json("gi.check", &value(4)))?;
    let all = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!(all.calls.len(), 2);
    assert_eq!(all.missed, 2);
    let first = session.list(&mut source, "{\"scope\":\"started\",\"limit\":1}")?;
    assert!(first.next > 2, "{first:?}");
    let rest = session.list(
        &mut source,
        &format!("{{\"scope\":\"started\",\"from\":{}}}", first.next),
    )?;
    assert_eq!(rest.calls.len(), 1);
    assert_eq!(rest.missed, 0);
    // The starts lost are older than the oldest kept, of step 5: from after it, none is lost.
    let (_, lost, _) = session.export_with(&mut source, "{\"from\":6}")?;
    assert_eq!(lost, 0);
    let (_, lost, _) = session.export_with(&mut source, "{}")?;
    assert_eq!(lost, 2);
    Ok(())
}

// --- The corrections of the full review, tour 2 ------------------------------------------------

#[test]
fn the_starts_lost_to_a_remade_ring_are_those_after_the_number_read() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    for round in 1..=5 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    source.starts.follow(8);
    // Read after the start 3: the starts 4 and 5 are lost, not five.
    let after = session.list(&mut source, "{\"scope\":\"started\",\"from\":3}")?;
    assert_eq!(after.missed, 2, "{after:?}");
    // Made again twice, with two starts between: from the start 5, those two only.
    for round in 6..=7 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    source.starts.follow(8);
    let after = session.list(&mut source, "{\"scope\":\"started\",\"from\":5}")?;
    assert_eq!(after.missed, 2, "{after:?}");
    Ok(())
}

#[test]
fn a_page_of_starts_moves_past_the_starts_lost() -> Outcome {
    let session = Session::new()?;
    let mut source = interface();
    for round in 1..=5 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    // Made again, no start since: the page says the five lost and moves past them.
    source.starts.follow(8);
    let first = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!(
        (first.calls.len(), first.missed, first.next),
        (0, 5, 5),
        "{first:?}"
    );
    let again = session.list(
        &mut source,
        &format!("{{\"scope\":\"started\",\"from\":{}}}", first.next),
    )?;
    assert_eq!((again.missed, again.next), (0, 5), "{again:?}");
    // Without a ring at all, the same.
    source.starts.follow(0);
    let none = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert_eq!((none.missed, none.next), (5, 5), "{none:?}");
    Ok(())
}

#[test]
fn a_start_lost_of_the_track_exported_is_counted_whatever_another_track_keeps() -> Outcome {
    let mut session = Session::new()?;
    let second = TrackId::from_raw(1);
    let mut track = Track::open(&session.registry, second)?;
    let mut source = interface();
    // A start of the main track, lost to a ring made again.
    session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    source.starts.follow(8);
    // A start of another track, at a late step of that track.
    for _ in 0..8 {
        track.step(&session.registry);
        session.step();
    }
    session.start(
        &mut source,
        CallRequest::json("gi.check", &value(2)).on(second),
    )?;
    let (_, lost, _) = session.export_with(&mut source, "{\"from\":9}")?;
    assert_eq!(lost, 1);
    Ok(())
}

#[test]
fn a_replay_as_soon_as_possible_keeps_no_end() -> Outcome {
    let mut session = Session::new()?;
    let script = script_of(&[
        "{\"call\":\"gi.generate\",\"args\":{\"value\":5},\"track\":0}",
        "{\"job_end\":{\"of\":2,\"at\":0}}",
    ])?;
    let mut run = replay_of(script).asap();
    for _ in 0..6 {
        if run.is_done() {
            break;
        }
        replay_step(&mut session, &mut run);
        session.jobs.finish(&session.registry);
    }
    assert!(run.is_done());
    assert_eq!(run.ended_capacity(), 0);
    Ok(())
}

// --- The conformity of the lot ----------------------------------------------------------------

/// A runner that runs a job to its end as it is given, then plays a boundary of the main track:
/// the end of the job is applied before the gate that started it comes back.
struct EndsAtOnce {
    registry: std::sync::Weak<Registry>,
    main: std::sync::Mutex<Option<Track>>,
}

impl crate::jobs::BackgroundRunner for EndsAtOnce {
    fn spawn(&self, mut job: crate::jobs::JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        let Some(registry) = self.registry.upgrade() else {
            return Ok(());
        };
        while let crate::jobs::JobPoll::Continue(next) = registry.step_job(job) {
            job = next;
        }
        if let Some(main) = self.main.locked().as_mut() {
            main.step(&registry);
        }
        Ok(())
    }
}

#[test]
fn a_job_ended_before_its_gate_came_back_is_exported_after_its_start() -> Outcome {
    let registry = Arc::new(registry_with(&settings(), host(true), |builder| {
        builder.add_set(&GI_JOBS)
    })?);
    let main = Track::open(&registry, TrackId::MAIN)?;
    let runner = Arc::new(EndsAtOnce {
        registry: Arc::downgrade(&registry),
        main: std::sync::Mutex::new(Some(main)),
    });
    registry.set_runner(Box::new(SharedRunner(Arc::clone(&runner))));
    let mut source = interface();
    let started = called_at_once(&registry, &mut source, "gi.generate", &value(4))?;
    assert!(started.job.is_some(), "{started:?}");
    let script = Script::parse(&exported_script(&registry, &mut source)?)?;
    // Its end applied before the gate came back: still after its start, a line of end of it.
    assert_eq!(lines_of(&script), ["gi.generate", "end of 2"]);
    let world = runner.main.locked().as_ref().map(|main| main.world.value);
    assert_eq!(world, Some(4));
    Ok(())
}

/// A runner shared with the test.
struct SharedRunner(Arc<EndsAtOnce>);

impl crate::jobs::BackgroundRunner for SharedRunner {
    fn spawn(&self, job: crate::jobs::JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        self.0.spawn(job)
    }
}

// --- The setting of the ring of the starts ----------------------------------------------------

#[test]
fn the_starts_follow_session_starts_capacity() -> Outcome {
    // At 0, nothing is kept, nothing written.
    let mut values = settings();
    values.session_starts_capacity = 0;
    let session = Session::with(&values)?;
    let mut source = interface();
    session.start(&mut source, CallRequest::json("gi.check", &value(1)))?;
    let none = session.list(&mut source, "{\"scope\":\"started\"}")?;
    assert!(none.calls.is_empty(), "{none:?}");
    // Changed, the next start makes a new ring: what the old one held is lost, and counted.
    let mut more = values.clone();
    more.session_starts_capacity = 8;
    session
        .registry
        .apply_settings(&more, &crate::settings::CommandSettingsChanged::ALL);
    for round in 2..=3 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    let mut fewer = more.clone();
    fewer.session_starts_capacity = 4;
    session
        .registry
        .apply_settings(&fewer, &crate::settings::CommandSettingsChanged::ALL);
    session.start(&mut source, CallRequest::json("gi.check", &value(4)))?;
    let (script, lost, _) = session.export_with(&mut source, "{}")?;
    assert_eq!(calls_of(&script), [call("gi.check", 4)]);
    assert_eq!(lost, 2);
    Ok(())
}

#[test]
fn overwritten_starts_are_counted_in_lost_calls() -> Outcome {
    let mut values = settings();
    values.session_starts_capacity = 2;
    let session = Session::with(&values)?;
    let mut source = interface();
    for round in 1..=5 {
        session.start(&mut source, CallRequest::json("gi.check", &value(round)))?;
    }
    let (script, lost, _) = session.export_with(&mut source, "{}")?;
    assert_eq!(
        calls_of(&script),
        [call("gi.check", 4), call("gi.check", 5)]
    );
    assert_eq!(lost, 3);
    Ok(())
}

// --- The lines of a provider -------------------------------------------------------------------

/// The detail `name` of `error`, as a text.
fn detail_of(error: &CommandError, name: &str) -> Option<String> {
    let t3dd_base::ErrorMessage::Built(message) = &error.0.message else {
        return None;
    };
    message
        .details
        .iter()
        .find(|(detail, _)| *detail == name)
        .map(|(_, value)| match value {
            t3dd_base::BuiltDetail::Text(text) => text.clone(),
            t3dd_base::BuiltDetail::Unsigned(number) => number.to_string(),
            other => format!("{other:?}"),
        })
}

/// The one refusal the validation of `script` gives: its line and its error.
fn refusal_of(registry: &Registry, script: &Script) -> Outcome<(usize, CommandError)> {
    let mut errors = registry.validate_script(script);
    assert_eq!(errors.len(), 1, "{errors:?}");
    Ok(errors.pop().ok_or("a refusal")?)
}

#[cfg(feature = "federation")]
mod federated {
    use super::super::federation::{
        DEV_PROVIDER, Script as Provider, call_as_person, declare_dev, enable, serve, tooling,
    };
    use super::*;
    use core::sync::atomic::Ordering;

    /// A session whose provider `dev` inscribed the tooling of the tests of the federation.
    fn session() -> Outcome<(Session, Arc<Provider>)> {
        let session = Session::of(&settings(), &[&crate::FEDERATION_SET, &GI_JOBS])?;
        let (provider, _) = declare_dev(&session.registry)?;
        let inscribed = enable(&session.registry, &session.jobs, &provider, tooling())?;
        assert_eq!(inscribed.status, Status::Done, "{inscribed:?}");
        Ok((session, provider))
    }

    /// A script of one line of `command`, recorded from `provider` when given.
    fn provider_line(command: &str, provider: Option<&str>) -> Outcome<Script> {
        let provider =
            provider.map_or_else(String::new, |name| format!(",\"provider\":\"{name}\""));
        script_of(&[&format!(
            "{{\"call\":\"{command}\",\"args\":{{\"steps\":1}},\"track\":0,\"tick\":0{provider}}}"
        )])
    }

    /// Replays `script` on `session` as its host drives it, the provider answering each call
    /// handed `done`, until it is done.
    fn replay_answered(
        session: &mut Session,
        provider: &Provider,
        script: Script,
    ) -> Outcome<ScriptRun> {
        let mut run = replay_of(script);
        for _ in 0..16 {
            if run.is_done() {
                break;
            }
            replay_step(session, &mut run);
            session.jobs.run_once(&session.registry);
            while provider.answer_done("dev.check.run").is_ok() {}
            serve(&session.registry, &session.jobs);
            for envelope in drain(&session.registry) {
                run.collect(&session.registry, &envelope);
            }
        }
        assert!(run.is_done(), "{:?}", run.stopped());
        Ok(run)
    }

    #[test]
    fn a_federated_call_enters_the_record_and_replays_through_its_provider() -> Outcome {
        let (mut session, provider) = session()?;
        let mut source = interface();
        let pending = session.start(
            &mut source,
            CallRequest::json("dev.check.run", "{\"steps\":2}"),
        )?;
        session.jobs.run_once(&session.registry);
        provider.answer_done("dev.check.run")?;
        serve(&session.registry, &session.jobs);
        assert_eq!(
            session.final_answer(pending.invocation)?.status,
            Status::Done
        );
        let exported = session.export(&mut source)?;
        let [ScriptLine::Call(line)] = exported.lines.as_slice() else {
            return Err(format!("{exported:?}").into());
        };
        assert_eq!(
            (
                line.name.as_str(),
                line.args.as_str(),
                line.provider.as_deref()
            ),
            ("dev.check.run", "{\"steps\":2}", Some("dev"))
        );
        assert!(session.registry.validate_script(&exported).is_empty());
        // Replayed through the gate, and so through the provider: handed once more.
        let handed = provider.handed.load(Ordering::Relaxed);
        let run = replay_answered(&mut session, &provider, exported)?;
        assert_eq!(provider.handed.load(Ordering::Relaxed), handed + 1);
        let [result] = run.results() else {
            return Err(format!("{:?}", run.results()).into());
        };
        assert_eq!(result.status, Status::Done, "{result:?}");
        Ok(())
    }

    /// The federated part of `a_dry_run_or_a_refused_job_is_not_recorded`: the dry run of a
    /// command a provider inscribed is a job, its provider answers it, and it writes nothing.
    #[test]
    fn a_federated_dry_run_is_not_recorded() -> Outcome {
        let (session, _provider) = session()?;
        let mut source = interface();
        let planned = session.start(
            &mut source,
            CallRequest::json("dev.check.run", "{}").dry_run(),
        )?;
        assert!(planned.dry_run, "{planned:?}");
        let started = session.list(&mut source, "{\"scope\":\"started\"}")?;
        assert!(started.calls.is_empty(), "{started:?}");
        Ok(())
    }

    #[test]
    fn a_federated_line_takes_its_class_for_the_replay_scopes() -> Outcome {
        let (session, _provider) = session()?;
        let mut confirming = interface();
        confirming
            .set_grants(crate::endpoint::Grants::interface().under_confirmation(Effect::Persist));
        let mut replay = |command: &str| -> Outcome<Box<Envelope>> {
            let line = format!(r#"{{"call":"{command}","args":{{}},"track":0,"provider":"dev"}}"#);
            let args = serde_json::json!({"script": script_text(&[&line])}).to_string();
            called_at_once(&session.registry, &mut confirming, "script.run", &args)
        };
        // A line of the class `persist`, under confirmation for this caller: the replay asks a
        // person first, as for a command of the host.
        let asked = replay("dev.setting.save")?;
        assert_eq!(
            asked.error_code(),
            Some(codes::NEEDS_CONFIRMATION),
            "{asked:?}"
        );
        // A line of the class `observe`: it runs.
        let started = replay("dev.check.run")?;
        assert_eq!(started.status, Status::Pending, "{started:?}");
        Ok(())
    }

    /// Checks that `script`, of one line of `dev` recorded from it, is refused before anything
    /// runs on `session`: by `script.validate` and by `script.run`, `command.unavailable` with its
    /// line and its provider, no job given.
    fn refused_before_anything_runs(session: &Session, script: &Script) -> Outcome {
        let (line, error) = refusal_of(&session.registry, script)?;
        assert_eq!((line, error.code()), (2, codes::UNAVAILABLE), "{error:?}");
        assert_eq!(detail_of(&error, "provider").as_deref(), Some("dev"));
        assert_eq!(detail_of(&error, "line").as_deref(), Some("2"));
        let given = session.jobs.given();
        let args = serde_json::json!({"script": script.to_text()}).to_string();
        let refused = called_at_once(&session.registry, &mut interface(), "script.run", &args)?;
        assert_eq!(
            refused.error_code(),
            Some(codes::UNAVAILABLE),
            "{refused:?}"
        );
        assert_eq!(session.jobs.given(), given);
        let validated = called_at_once(
            &session.registry,
            &mut interface(),
            "script.validate",
            &args,
        )?
        .result_as::<crate::commands::ScriptErrors>()
        .cloned()
        .ok_or("the errors")?;
        assert_eq!(validated.errors.len(), 1, "{validated:?}");
        assert!(validated.errors[0].contains("dev"), "{validated:?}");
        Ok(())
    }

    #[test]
    fn a_federated_line_without_its_provider_is_refused_before_anything_runs() -> Outcome {
        let script = provider_line("dev.check.run", Some("dev"))?;
        // The provider not declared.
        let alone = Session::of(&settings(), &[&crate::FEDERATION_SET, &GI_JOBS])?;
        refused_before_anything_runs(&alone, &script)?;
        // Declared, then switched off.
        let (session, _provider) = session()?;
        assert!(session.registry.validate_script(&script).is_empty());
        let off = call_as_person(&session.registry, "command.provider.disable", DEV_PROVIDER)?;
        assert_eq!(off.status, Status::Done, "{off:?}");
        refused_before_anything_runs(&session, &script)?;
        Ok(())
    }

    #[test]
    fn a_provider_line_held_by_the_host_or_another_provider_is_refused() -> Outcome {
        let (session, _provider) = session()?;
        // A name the host declares itself.
        let host_held = script_of(&[
            "{\"call\":\"demo.set\",\"args\":{\"value\":1},\"track\":0,\"provider\":\"dev\"}",
        ])?;
        let (_, error) = refusal_of(&session.registry, &host_held)?;
        assert_eq!(error.code(), codes::UNAVAILABLE);
        assert_eq!(detail_of(&error, "held_by").as_deref(), Some("host"));
        // A name another provider inscribes now.
        let moved = provider_line("dev.check.run", Some("tool"))?;
        let (_, error) = refusal_of(&session.registry, &moved)?;
        assert_eq!(error.code(), codes::UNAVAILABLE);
        assert_eq!(detail_of(&error, "provider").as_deref(), Some("tool"));
        assert_eq!(detail_of(&error, "held_by").as_deref(), Some("dev"));
        Ok(())
    }

    #[test]
    fn a_provider_switched_off_during_a_replay_fails_its_line() -> Outcome {
        let (mut session, provider) = session()?;
        let script = script_of(&[
            "{\"call\":\"dev.check.run\",\"args\":{},\"track\":0,\"tick\":0,\"provider\":\"dev\"}",
            "{\"call\":\"dev.check.run\",\"args\":{},\"track\":0,\"tick\":4,\"provider\":\"dev\"}",
        ])?;
        let mut run = replay_of(script);
        replay_step(&mut session, &mut run);
        session.jobs.run_once(&session.registry);
        provider.answer_done("dev.check.run")?;
        serve(&session.registry, &session.jobs);
        for envelope in drain(&session.registry) {
            run.collect(&session.registry, &envelope);
        }
        assert_eq!(run.results().len(), 1);
        let off = call_as_person(&session.registry, "command.provider.disable", DEV_PROVIDER)?;
        assert_eq!(off.status, Status::Done, "{off:?}");
        for _ in 0..8 {
            if run.is_done() {
                break;
            }
            replay_step(&mut session, &mut run);
        }
        assert!(run.is_done());
        let statuses: Vec<_> = run.results().iter().map(|line| line.status).collect();
        assert_eq!(statuses, [Status::Done, Status::Failed]);
        assert!(
            run.results()[1]
                .envelope
                .contains("command.unknown_command"),
            "{:?}",
            run.results()
        );
        Ok(())
    }

    #[test]
    fn a_line_without_provider_is_played_by_whoever_inscribes_it() -> Outcome {
        let (mut session, provider) = session()?;
        let script = provider_line("dev.check.run", None)?;
        assert!(session.registry.validate_script(&script).is_empty());
        // Its arguments are read by the gate of the provider: here, an object of JSON only.
        let listed = script_of(&["{\"call\":\"dev.check.run\",\"args\":[1],\"track\":0}"])?;
        let (_, error) = refusal_of(&session.registry, &listed)?;
        assert_eq!(error.code(), codes::INVALID_ARGUMENTS);
        let handed = provider.handed.load(Ordering::Relaxed);
        let run = replay_answered(&mut session, &provider, script)?;
        assert_eq!(provider.handed.load(Ordering::Relaxed), handed + 1);
        assert_eq!(run.results().len(), 1);
        assert_eq!(run.results()[0].status, Status::Done);
        Ok(())
    }
}

#[cfg(not(feature = "federation"))]
#[test]
fn a_provider_line_is_refused_without_the_federation() -> Outcome {
    let session = Session::new()?;
    let script =
        script_of(&["{\"call\":\"dev.check.run\",\"args\":{},\"track\":0,\"provider\":\"dev\"}"])?;
    let (line, error) = refusal_of(&session.registry, &script)?;
    assert_eq!((line, error.code()), (2, codes::UNAVAILABLE), "{error:?}");
    assert!(
        error.to_string().contains("this build has no federation"),
        "{error}"
    );
    assert_eq!(detail_of(&error, "provider").as_deref(), Some("dev"));
    // Without its provider, an unknown name, as at the gate.
    let unknown = script_of(&["{\"call\":\"dev.check.run\",\"args\":{},\"track\":0}"])?;
    let (_, error) = refusal_of(&session.registry, &unknown)?;
    assert_eq!(error.code(), codes::UNKNOWN_COMMAND);
    Ok(())
}

/// A call gone on as a job at a boundary, the outbound queue full: its job, known (`running`),
/// waits with its `pending` in the table of the track, not spawned, and no step takes the lock of
/// the overflow; once the `pending` is out, the job is spawned, so its end, sent by its thread,
/// comes after it: `[Pending, end]`.
#[test]
fn a_job_end_never_passes_the_pending_of_its_call() -> Outcome {
    let mut values = settings();
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    let mut session = Session::with(&values)?;
    let mut source = interface();
    for filler in 0..values.outbound_capacity {
        session.queue(&mut source, "demo.set", &value(i64::from(filler)))?;
    }
    let invocation = super::global_service::queued(
        session
            .registry
            .call(&mut source, CallRequest::json("gi.import", "{}")),
    )?;
    let locks = crate::probe::counted(crate::probe::Probe::OverflowLock);
    session.step();
    assert_eq!(
        session.main.commands.waiting(),
        1,
        "its pending waits for room"
    );
    assert_eq!(session.jobs.run_once(&session.registry), 0, "its job waits");
    // What the client receives, in its order: the steps after send what waited, its job then
    // spawned and finished at once.
    let mut kept = KeptAnswers::default();
    let mut received = kept.take_all(&session.registry);
    session.step();
    session.jobs.finish(&session.registry);
    received.extend(kept.take_all(&session.registry));
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::OverflowLock),
        locks,
        "a step took the lock of the overflow"
    );
    let statuses: Vec<_> = received
        .iter()
        .filter(|envelope| envelope.invocation == invocation)
        .map(|envelope| envelope.status)
        .collect();
    assert_eq!(statuses.len(), 2, "{statuses:?}");
    assert_eq!(statuses.first(), Some(&Status::Pending), "{statuses:?}");
    Ok(())
}

/// A slow endpoint leaves the overflow of the outbound queue holding the `pending` of a call,
/// room made in the queue meanwhile: the frames still find no room, so that they never pass
/// it. Their answers wait in the table of the track, never in the overflow: no frame takes its
/// lock; the table fills, and admission answers `busy`. Once the endpoint empties the overflow,
/// the room comes back, and the end of the job follows its `pending`: `[Pending, Done]`.
#[test]
fn a_slow_endpoint_keeps_the_frames_bounded_and_in_order() -> Outcome {
    let mut values = settings();
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    values.inbound_capacity = crate::settings::bounds::INBOUND_CAPACITY_LEAST;
    let mut session = Session::with(&values)?;
    let mut source = interface();
    let pending = session.start(&mut source, CallRequest::json("gi.generate", &value(4)))?;
    let invocation = pending.invocation;
    // The queue full, the `pending` sent past it, off the frame, into the overflow.
    for _ in 0..values.outbound_capacity {
        session.registry.send_out(crate::tests::filler());
    }
    session.registry.send_out(pending);
    // The endpoint takes one: room in the queue, the overflow still holding the `pending`.
    let mut received = vec![session.registry.take_outbound().ok_or("an answer")?];
    // The job ends; its end waits for the boundary of its track.
    session.jobs.finish(&session.registry);
    let locks = crate::probe::counted(crate::probe::Probe::OverflowLock);
    let mut busy = false;
    for round in 0..8 * values.inbound_capacity {
        if let CallTicket::Ready(refused) = session.registry.call(
            &mut source,
            CallRequest::json("demo.set", &value(i64::from(round))),
        ) {
            assert_eq!(refused.error_code(), Some(codes::BUSY), "{refused:?}");
            busy = true;
            break;
        }
        session.step();
    }
    assert!(busy, "admission answers busy once the table is full");
    assert_eq!(
        crate::probe::counted(crate::probe::Probe::OverflowLock),
        locks,
        "a frame took the lock of the overflow"
    );
    // The endpoint takes everything, lot after lot.
    for _ in 0..8 * values.inbound_capacity {
        received.extend(KeptAnswers::default().take_all(&session.registry));
        if received
            .iter()
            .any(|envelope| envelope.invocation == invocation && envelope.status == Status::Done)
        {
            break;
        }
        session.step();
    }
    let statuses: Vec<_> = received
        .iter()
        .filter(|envelope| envelope.invocation == invocation)
        .map(|envelope| envelope.status)
        .collect();
    assert_eq!(statuses, [Status::Pending, Status::Done]);
    Ok(())
}

/// The job of a call gone on as a job at a boundary is known, running, once its `pending` is
/// out, before it is spawned: a `job.status` or `job.wait` that reads the number of the `pending`
/// finds it.
#[test]
fn a_job_is_known_once_its_pending_is_out() -> Outcome {
    let registry = Arc::new(Session::registry_of(&settings(), &[&GI_JOBS])?);
    let _jobs = held_jobs(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let invocation = super::global_service::queued(
        registry.call(&mut interface(), CallRequest::json("gi.import", "{}")),
    )?;
    let seen = std::rc::Rc::new(core::cell::RefCell::new(Vec::new()));
    let (endpoint, into) = (Arc::clone(&registry), std::rc::Rc::clone(&seen));
    crate::boundary::AFTER_PENDING_SENT.with(|pause| {
        *pause.borrow_mut() = Some(Box::new(move || {
            for envelope in core::iter::from_fn(|| endpoint.take_outbound()) {
                if envelope.invocation == invocation {
                    let known = envelope.job.and_then(|job| endpoint.job_info(job));
                    into.borrow_mut().push(known.map(|info| info.state));
                }
            }
        }));
    });
    main.step(&registry);
    crate::boundary::AFTER_PENDING_SENT.with(|pause| *pause.borrow_mut() = None);
    assert_eq!(*seen.borrow(), [Some(crate::jobs::JobState::Running)]);
    Ok(())
}

/// The job of a call gone on as a job at a boundary that the runner refuses once its `pending`
/// is out: the conductor runs the pass of node S2 that closes it; the job named by that
/// `pending` stays known, ended failed, or cancelled when the
/// engine stops, and its end, naming it, follows its `pending`.
#[test]
fn a_job_refused_after_its_pending_stays_known() -> Outcome {
    for (stops, state) in [
        (false, crate::jobs::JobState::Failed),
        (true, crate::jobs::JobState::Cancelled),
    ] {
        let (mut session, runner) = Session::refusing(&settings())?;
        runner
            .refuses
            .store(true, core::sync::atomic::Ordering::Relaxed);
        runner
            .stops
            .store(stops, core::sync::atomic::Ordering::Relaxed);
        let wakes = super::count_service_wakes(&session.registry);
        let invocation = super::global_service::queued(
            session
                .registry
                .call(&mut interface(), CallRequest::json("gi.import", "{}")),
        )?;
        // Its boundary sends its `pending`, then the runner refuses its job: the conductor
        // learns of the work of node S2 by its mark alone, and runs the pass that closes it.
        let played = TickIndex(session.main.tick);
        let before = super::global_service::wakes_of(&wakes);
        assert!(
            !session.registry.global_wake_taken(),
            "no pass asked before"
        );
        session.main.step(&session.registry);
        assert!(
            super::global_service::wakes_of(&wakes) > before,
            "the refusal woke no service"
        );
        assert!(
            session.registry.global_wake_taken(),
            "the refusal asks for no pass of node S2"
        );
        session.service(played);
        let answers: Vec<_> = KeptAnswers::default()
            .take_all(&session.registry)
            .into_iter()
            .filter(|envelope| envelope.invocation == invocation)
            .collect();
        let statuses: Vec<_> = answers.iter().map(|envelope| envelope.status).collect();
        assert_eq!(statuses, [Status::Pending, Status::Failed], "{answers:?}");
        let job = answers[0].job.ok_or("the pending names its job")?;
        assert_eq!(answers[1].job, Some(job), "{answers:?}");
        assert_eq!(
            session.registry.job_info(job).map(|info| info.state),
            Some(state)
        );
    }
    Ok(())
}

/// A call gone on as a job whose `pending` waits for room when the table of its track is let go,
/// as a host that stops lets it go: its job, never spawned, asks for a pass of node S2, which
/// closes it, never left `running`; its end names it.
#[test]
fn a_job_whose_pending_is_let_go_is_closed() -> Outcome {
    let mut values = settings();
    values.outbound_capacity = crate::settings::bounds::OUTBOUND_CAPACITY_LEAST;
    let registry = Session::registry_of(&values, &[&GI_JOBS])?;
    let jobs = held_jobs(&registry);
    let wakes = super::count_service_wakes(&registry);
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for filler in 0..values.outbound_capacity {
        super::global_service::queued(registry.call(
            &mut source,
            CallRequest::json("demo.set", &value(i64::from(filler))),
        ))?;
    }
    let invocation = super::global_service::queued(
        registry.call(&mut source, CallRequest::json("gi.import", "{}")),
    )?;
    main.step(&registry);
    assert_eq!(main.commands.waiting(), 1, "its pending waits for room");
    let before = super::global_service::wakes_of(&wakes);
    drop(main);
    assert!(
        super::global_service::wakes_of(&wakes) > before,
        "the job let go woke no service"
    );
    assert!(
        registry.global_wake_taken(),
        "the job let go asks for a pass of node S2"
    );
    registry.service_storage();
    assert_eq!(jobs.run_once(&registry), 0, "its job never runs");
    let end = KeptAnswers::default()
        .take_all(&registry)
        .into_iter()
        .find(|envelope| envelope.invocation == invocation)
        .ok_or("the end of its job")?;
    assert_eq!(end.status, Status::Failed, "{end:?}");
    let job = end.job.ok_or("its end names its job")?;
    assert!(
        registry
            .job_info(job)
            .is_some_and(|info| info.state.is_over()),
        "its job is closed"
    );
    Ok(())
}

/// A runner that runs each `gi.check` to its end as it is given, then hands its answer to the
/// replay that called it: the end of a job that comes while the turn of that replay runs, as a
/// worker that ends at once does. Every other job is held for the test.
#[derive(Default)]
struct EndingJobs {
    inner: Arc<crate::test_support::HeldJobs>,
    registry: std::sync::OnceLock<std::sync::Weak<Registry>>,
}

impl BackgroundRunner for EndingJobs {
    fn spawn(&self, job: JobTask) -> Result<(), Box<crate::jobs::SpawnRefused>> {
        let Some(registry) = self
            .registry
            .get()
            .and_then(std::sync::Weak::upgrade)
            .filter(|_| job.command() == "gi.check")
        else {
            return self.inner.spawn(job);
        };
        let mut task = job;
        while let crate::jobs::JobPoll::Continue(next) = registry.step_job(task) {
            task = next;
        }
        // The answers to the calls of a replay go to its inbox; the others are not read here.
        while registry.take_outbound().is_some() {}
        Ok(())
    }
}

/// The end of a job comes inside the turn of `script.run`, at the same steps: the pause on its
/// line of end ends there, and the line after it is given in that turn, held first. Fault posed:
/// the turn leaves its loop as its steps did not change → the line waits for a turn more, and
/// the step that follows plays without it.
#[test]
fn an_end_inside_the_turn_gives_the_line_after_it_in_that_turn() -> Outcome {
    let registry = Arc::new(Session::registry_of(&settings(), &[&GI_JOBS])?);
    let runner = Arc::new(EndingJobs::default());
    registry.set_runner(Box::new(Arc::clone(&runner)));
    runner
        .registry
        .set(Arc::downgrade(&registry))
        .map_err(|_| "the registry of the runner")?;
    let mut main = Track::open(&registry, TrackId::MAIN)?;
    let script = script_text(&[
        "{\"call\":\"gi.check\",\"args\":{\"value\":5},\"track\":0,\"tick\":0}",
        "{\"job_end\":{\"of\":2,\"at\":0}}",
        "{\"call\":\"demo.set\",\"args\":{\"value\":1},\"track\":0,\"tick\":0}",
    ]);
    let args = serde_json::json!({ "script": script }).to_string();
    let pending = called_at_once(&registry, &mut interface(), "script.run", &args)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    // One turn of the replay: its job ends in it, and the line after its end is given.
    runner.inner.run_once(&registry);
    main.step(&registry);
    assert_eq!(
        main.world.value, 1,
        "the line after the end, given in the turn"
    );
    Ok(())
}
