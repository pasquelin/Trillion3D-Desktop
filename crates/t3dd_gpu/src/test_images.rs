//! The graph of the images of one device the tests of this crate and of its backends run, and
//! nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): its encoding by blocks on the frame workers, then its submission, run
//! from the thread of the test, written once.
//!
//! Exception (4) of the rule (docs/design/gpu.md amendment 39, draft): under
//! `cfg(any(test, feature = "test-support"))` alone, without the barrier of the debug assertions,
//! because the tests of `t3dd_gpu_metal` build it under the profile `bridge-alloc`, which turns
//! the debug assertions off to count the allocations.

use std::sync::Arc;

use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, Count, ExclusiveTask, GraphSlot,
    GraphSpec, NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::CpuTopology;

use crate::{GpuDevice, NativeEncodeTask, SubmitTask};

/// Fixed (structure): the stack of each worker of the scheduler of the images, small so that
/// many fit.
const STACK_BYTES: usize = 256 << 10;
/// Fixed (structure): the first arena of a task of the scheduler of the images.
const ARENA_BYTES: usize = 64 << 10;

/// A scheduler whose service never helps the frame, running the graph of an image of one
/// device: its encoding, then its submission when asked.
pub struct TestImages {
    me: AttachedThread,
    slot: GraphSlot,
    // Dropped last: the thread attached and the graph go before it.
    _scheduler: Scheduler,
}

impl TestImages {
    /// The graph of the images of `device` on `frame` workers of frame of the machine
    /// `topology`; its node of submission when `submits` (else the test submits).
    pub fn new(device: &Arc<GpuDevice>, topology: &CpuTopology, frame: u32, submits: bool) -> Self {
        let config = SchedulerConfig {
            frame_workers: Count::Set(frame),
            service_workers: Count::Set(1),
            max_participants: Count::Set(frame + 2),
            service_helps_frame: Choice::Off,
            stack_bytes_frame: STACK_BYTES,
            stack_bytes_service: STACK_BYTES,
            arena_initial_bytes: Some(ARENA_BYTES),
            ..SchedulerConfig::default()
        };
        let scheduler = Scheduler::start_with(&config, topology, Box::new(NativeThreads))
            .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("attached: {error}"));
        let module = ModuleName("gpu");
        let mut nodes = vec![NodeSpec::new(
            "encode",
            module,
            NodeKind::Parallel(Box::new(NativeEncodeTask::new(device))),
        )];
        if submits {
            let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(device));
            nodes.push(NodeSpec::new("submit", module, NodeKind::Exclusive(submit)));
        }
        let slot = scheduler
            .reserve_graph_slot()
            .unwrap_or_else(|error| panic!("a slot: {error}"));
        let compiled = scheduler
            .compile_graph(GraphSpec::new("image", nodes))
            .unwrap_or_else(|error| panic!("compiled: {error}"));
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("the graph of an image is bound");
        };
        if let Err(refused) = scheduler.install_graph(slot, bound) {
            panic!("installed: {}", refused.error);
        }
        Self {
            me,
            slot,
            _scheduler: scheduler,
        }
    }

    /// Runs the graph of one image, to its end.
    pub fn run(&mut self) {
        let ticket = self
            .me
            .run_graph(self.slot, Band::Frame, VersionBase(0))
            .unwrap_or_else(|error| panic!("a run: {error}"));
        loop {
            match self.me.wait(ticket) {
                Ok(RunWait::Finished(_)) => break,
                Ok(RunWait::NotYet) => {}
                Err(error) => panic!("a wait: {error}"),
            }
        }
    }
}
