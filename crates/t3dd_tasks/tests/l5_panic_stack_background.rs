//! A run of the background in flight does not delay the stacks of the panics; an image in
//! flight does, the background running or not (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md amendment 25 point
//! 15). In a program of its own: it reads the journal of the process, and a panic captured by
//! another test at the same moment would delay the stack.

mod l5_common;
mod l5_graphs;
mod poll;
mod wait;

use core::ops::Range;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::{Lift, TEST_MODULE, held_until};
use t3dd_journal::test_support::settle;
use t3dd_tasks::test_support::AlwaysPanics;
use t3dd_tasks::{
    Band, FrameTask, GraphSpec, NodeKind, NodeSpec, PlanInput, RunOutcome, RunWait,
    SchedulerConfig, TaskContext, TaskEvents, TaskFault, VersionBase, WorkPlan,
};

use l5_common::bound::within;
use l5_common::{one_level, registry, start};
use l5_graphs::{install, participant, run_once, slot};
use wait::until;

/// A node of the background that runs until it is released.
struct Held {
    inside: Arc<AtomicBool>,
    release: Arc<AtomicBool>,
}

impl FrameTask for Held {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        self.inside.store(true, Ordering::Release);
        held_until(&self.release);
        Ok(())
    }
}

/// The lines of the stacks of the node `test.panics` in the journal.
fn stack_lines() -> usize {
    settle();
    t3dd_journal::test_support::messages_after(0, Some(t3dd_tasks::CHANNEL))
        .0
        .iter()
        .filter(|message| message.starts_with("the stack of the panic of the node `test.panics`: "))
        .count()
}

#[test]
fn a_run_of_the_background_never_delays_a_stack() {
    within(|| {
        let config = SchedulerConfig::for_tests(0, 1);
        assert!(config.graph.capture_backtrace, "captured by default");
        let scheduler = start(&config, &one_level(2));
        let registry = registry(Some(&scheduler));
        let mut events = TaskEvents::new(&registry, &scheduler);
        let mut me = participant(&scheduler);
        let (inside, release) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        // A long run of the background, held in its node by the worker of service.
        let mut held = NodeSpec::new(
            "test.held",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(Held {
                inside: Arc::clone(&inside),
                release: Arc::clone(&release),
            })),
        );
        held.band = Band::Service;
        let background = slot(&scheduler);
        install(
            &scheduler,
            background,
            GraphSpec::new("test.background", vec![held]),
        );
        let released = Lift::releasing(&release);
        let ticket = match me.run_graph(background, Band::Service, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("the run starts: {error}"),
        };
        assert!(
            until(|| inside.load(Ordering::Acquire)),
            "the background runs"
        );
        // A system of an image panics meanwhile: its stack is kept.
        let image = slot(&scheduler);
        let panics = NodeSpec::new(
            "test.panics",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(AlwaysPanics)),
        );
        install(
            &scheduler,
            image,
            GraphSpec::new("test.image", vec![panics]),
        );
        run_once(&mut me, image);
        // An image in flight delays it still.
        scheduler.open_frame_run();
        events.observe(&registry, &scheduler);
        assert_eq!(stack_lines(), 0, "resolved while an image runs");
        scheduler.close_frame_run();
        events.observe(&registry, &scheduler);
        assert!(me.is_done(ticket).is_none(), "the background still runs");
        assert!(stack_lines() > 0, "the background delayed the stack");
        drop(released);
        assert_eq!(me.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)));
    });
}
