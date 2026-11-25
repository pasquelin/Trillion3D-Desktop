//! The stack of a panic of a system (docs/design/ordonnanceur.md §3.24 point 1, amendment 25
//! point 13): captured on the thread that panics without its symbols, written to the journal
//! with them only at a service point, off the frame — the pump of the topics — and always the
//! stack of the panic of the system named, never one left by an earlier panic of the thread.
//! In a program of its own: it reads the journal of the process.

mod l5_common;

use core::ops::Range;
use core::time::Duration;

use t3dd_base::ModuleName;
use t3dd_journal::{JournalEntry, JournalFilter, JournalGap, JournalSink, drain, read_after};
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, CoreOccupancy, Count, FrameTask, GraphSlot, GraphSpec,
    NodeKind, NodeSpec, PlanInput, RunOutcome, RunWait, SchedulerConfig, TaskContext, TaskEvents,
    TaskFault, VersionBase, WorkPlan,
};

use l5_common::{one_level, quiet, registry, start, within};

/// The node that panics.
const NODE: &str = "test.stack_panics";

/// What a line of its stack begins with in the journal.
const STACK_LINE: &str = "the stack of the panic of the node `test.stack_panics`: ";

/// A system that panics at each run, from a function of its own name.
struct Panics;

/// Where the system panics.
#[inline(never)]
fn panic_in_the_system() -> Result<(), TaskFault> {
    panic!("the system of the test panics");
}

impl FrameTask for Panics {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        panic_in_the_system()
    }
}

/// A panic of the thread that nobody reports.
#[inline(never)]
fn panic_nobody_reports() {
    panic!("a panic nobody reports");
}

/// The messages of the channel `task` of the journal.
#[derive(Default)]
struct Messages(Vec<String>);

impl JournalSink for Messages {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        assert!(entry.write_message(&mut message).is_ok());
        self.0.push(message);
    }

    fn gap(&mut self, _gap: &JournalGap) {}
}

/// Every message of the channel `task` written so far, once the journal drained them.
fn journal() -> Vec<String> {
    for _ in 0..2 {
        while drain().busy {
            std::thread::yield_now();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut messages = Messages::default();
    let filter = JournalFilter {
        channel: Some("task"),
        ..JournalFilter::ALL
    };
    read_after(0, &filter, &mut messages);
    messages.0
}

/// The lines of the stacks of `NODE` in the journal.
fn stack_lines() -> Vec<String> {
    journal()
        .into_iter()
        .filter(|message| message.starts_with(STACK_LINE))
        .collect()
}

/// Runs the graph of `slot` once on `me`.
fn run(me: &mut AttachedThread, slot: GraphSlot) {
    let ticket = match me.run_graph(slot, Band::Frame, VersionBase(0)) {
        Ok(ticket) => ticket,
        Err(error) => panic!("{error}"),
    };
    assert!(matches!(
        me.wait(ticket),
        Ok(RunWait::Finished(RunOutcome::Done))
    ));
}

#[test]
fn the_stack_of_a_panic_is_written_at_the_service_point() {
    within(|| {
        // One participant, the calling thread: the system panics on it.
        let mut config = SchedulerConfig {
            frame_workers: Count::Set(0),
            service_workers: Count::Set(0),
            ..quiet()
        };
        assert!(config.graph.capture_backtrace, "captured by default");
        let scheduler = start(&config, &one_level(2));
        let registry = registry(Some(&scheduler));
        let mut events = TaskEvents::new(&registry, &scheduler);
        let mut me = match scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        {
            Ok(me) => me,
            Err(error) => panic!("{error}"),
        };
        let slot = match scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("{error}"),
        };
        let compiled = match scheduler.compile_graph(GraphSpec::new(
            "test.stack",
            vec![NodeSpec::new(
                NODE,
                ModuleName("test"),
                NodeKind::Parallel(Box::new(Panics)),
            )],
        )) {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
        let bound = match compiled.bind(&mut ()) {
            Ok(bound) => bound,
            Err(refused) => panic!("{}", refused.node),
        };
        if let Err(refused) = scheduler.install_graph(slot, bound) {
            panic!("{}", refused.error);
        }
        // A panic of this thread nobody reports, before the system's.
        assert!(std::panic::catch_unwind(panic_nobody_reports).is_err());
        run(&mut me, slot);
        // The panic is in the journal at once; its stack is not, until the service point.
        assert!(
            journal()
                .iter()
                .any(|message| message.contains(NODE) && message.contains("panicked")),
            "the panic is journaled"
        );
        assert!(stack_lines().is_empty(), "not resolved in the frame");
        events.observe(&registry, &scheduler);
        let lines = stack_lines();
        assert!(!lines.is_empty(), "written at the service point");
        assert!(
            lines
                .iter()
                .any(|line| line.contains("panic_in_the_system")),
            "the stack of the system's panic: {lines:#?}"
        );
        assert!(
            lines
                .iter()
                .all(|line| !line.contains("panic_nobody_reports")),
            "never the stack of an earlier panic: {lines:#?}"
        );
        // Written once.
        events.observe(&registry, &scheduler);
        assert_eq!(stack_lines().len(), lines.len());
        // The capture off: a panic nobody reports while it was on leaves nothing for the
        // system that panics after.
        assert!(std::panic::catch_unwind(panic_nobody_reports).is_err());
        config.graph.capture_backtrace = false;
        if let Err(error) = scheduler.apply(&config, &one_level(2)) {
            panic!("{error}");
        }
        for system in scheduler.suspended_systems() {
            if let Err(error) = scheduler.resume_system(system.slot, system.node) {
                panic!("{error}");
            }
        }
        run(&mut me, slot);
        events.observe(&registry, &scheduler);
        assert_eq!(
            stack_lines().len(),
            lines.len(),
            "nothing captured when off"
        );
        drop(me);
    });
}
