//! The stack of a panic of a system (docs/design/ordonnanceur.md §3.24 point 1, amendment 25
//! point 13): captured on the thread that panics without its symbols, written to the journal
//! with them only at a service point where no image runs — the pump of the topics — even
//! after its graph was replaced, and always the stack of the panic of the system named,
//! never one left by an earlier panic of the thread (amendment 25 points 13 and 15).
//! In a program of its own: it reads the journal of the process.

mod l5_common;
mod l5_graphs;

use core::ops::Range;
use core::time::Duration;

use t3dd_base::ModuleName;
use t3dd_journal::{JournalEntry, JournalFilter, JournalGap, JournalSink, drain, read_after};
use t3dd_tasks::{
    Count, FrameTask, GraphSpec, NodeKind, NodeSpec, PlanInput, SchedulerConfig, TaskContext,
    TaskEvents, TaskFault, WorkPlan,
};

use l5_common::bound::within;
use l5_common::{one_level, quiet, registry, start};
use l5_graphs::{install, participant, run_once, slot};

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

/// The graph of one node that panics.
fn panicking_graph() -> GraphSpec {
    GraphSpec::new(
        "test.stack",
        vec![NodeSpec::new(
            NODE,
            ModuleName("test"),
            NodeKind::Parallel(Box::new(Panics)),
        )],
    )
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
        let mut me = participant(&scheduler);
        let slot = slot(&scheduler);
        install(&scheduler, slot, panicking_graph());
        // A panic of this thread nobody reports, before the system's.
        assert!(std::panic::catch_unwind(panic_nobody_reports).is_err());
        run_once(&mut me, slot);
        // The panic is in the journal at once; its stack is not, until the service point.
        assert!(
            journal()
                .iter()
                .any(|message| message.contains(NODE) && message.contains("panicked")),
            "the panic is journaled"
        );
        assert!(stack_lines().is_empty(), "not resolved in the frame");
        // A service point while an image is in flight: the stack waits, so that a worker
        // that panics never waits behind its resolution.
        scheduler.open_frame_run();
        events.observe(&registry, &scheduler);
        assert!(stack_lines().is_empty(), "not resolved while an image runs");
        scheduler.close_frame_run();
        // The graph replaced before the service point: the stack survives it.
        install(&scheduler, slot, panicking_graph());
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
        // The system of the graph installed panics in its turn, the capture on: its stack,
        // kept in the body still installed, is written at the next service point.
        run_once(&mut me, slot);
        events.observe(&registry, &scheduler);
        let written = stack_lines().len();
        assert!(written > lines.len(), "the stack of the body installed");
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
        run_once(&mut me, slot);
        events.observe(&registry, &scheduler);
        assert_eq!(stack_lines().len(), written, "nothing captured when off");
        drop(me);
    });
}
