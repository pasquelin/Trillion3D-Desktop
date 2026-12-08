//! The graph of the images of one device the tests of this crate and of its backends run, and
//! nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): its encoding by blocks on the frame workers, then its submission, run
//! from the thread of the test, written once.
//!
//! Exception (4) of the rule (docs/design/gpu.md amendment 39): under
//! `cfg(any(test, feature = "test-support"))` alone, without the barrier of the debug assertions,
//! because the tests of `t3dd_gpu_metal` build it under the profile `bridge-alloc`, which turns
//! the debug assertions off to count the allocations.
//!
//! It builds neither the machine nor the configuration of its scheduler and keeps no constant of
//! them (amendment 34 line 4): the caller gives both, built by the aids of `t3dd_topology` and
//! `t3dd_tasks` (`one_level_machine`, `SchedulerConfig::for_tests`), and sets on the
//! configuration only what differs: its service never helps the frame.

use std::sync::Arc;

use t3dd_base::ModuleName;
use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, ExclusiveTask, GraphSlot, GraphSpec,
    NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::CpuTopology;

use crate::{GpuDevice, NativeEncodeTask, SubmitTask};

/// A scheduler whose service never helps the frame, running the graph of an image of one
/// device: its encoding, then its submission when asked.
pub struct TestImages {
    me: AttachedThread,
    slot: GraphSlot,
    // Dropped last: the thread attached and the graph go before it.
    _scheduler: Scheduler,
}

impl TestImages {
    /// The graph of the images of `device` on a scheduler of `config` on the machine `topology`;
    /// its node of submission when `submits` (else the test submits). `config` is the caller's;
    /// the caller sets its service never to help the frame (`service_helps_frame` at
    /// `Choice::Off`), which a debug assertion checks.
    pub fn new(
        device: &Arc<GpuDevice>,
        topology: &CpuTopology,
        config: &SchedulerConfig,
        submits: bool,
    ) -> Self {
        debug_assert!(
            matches!(config.service_helps_frame, Choice::Off),
            "the service of the scheduler of the test images never helps the frame"
        );
        let scheduler = Scheduler::start_with(config, topology, Box::new(NativeThreads))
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

    /// Runs the graph of one image, to its end: the thread of the test, a participant, runs
    /// work of the graph while it waits, and is woken by its last node.
    pub fn run(&mut self) {
        let ticket = self
            .me
            .run_graph(self.slot, Band::Frame, VersionBase(0))
            .unwrap_or_else(|error| panic!("a run: {error}"));
        match self.me.wait(ticket) {
            Ok(RunWait::Finished(_)) => {}
            // Only a participant that may not block is told "not yet"; this one may: it waits
            // for the end.
            Ok(RunWait::NotYet) => panic!("a participant is told its run is not done"),
            Err(error) => panic!("a wait: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::objects::ObjectBackend;
    use crate::encode::ImageTape;
    use crate::encode::tests::{buffer, copy_pass, images, words};
    use crate::queue::QueueRole;
    use crate::retire::tests::{device, reference};
    use crate::tape::format::{BufferCopy, BufferRange, BufferRef};

    /// Fixed (test): the word the band writes, then copies.
    const WORD: u32 = 7;
    /// Fixed (test): the bytes of that word.
    const WORD_BYTES: u64 = 4;

    /// `run` runs an image to its end (`docs/design/gpu.md` amendment 34 line 4 (d)): a band that
    /// fills a buffer and copies it, encoded and submitted on a device of the reference; once
    /// `run` returns, the main queue reached what the image submitted and the copy arrived.
    /// Fault seen failing: `run` that returns without waiting for its run (a participant is never
    /// told "not yet": it waits for the end).
    #[test]
    fn images_run_an_image_to_its_end() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (source, target) = (buffer(&device, 1), buffer(&device, 1));
        let band = copy_pass(&device, |pass| {
            let whole = BufferRange {
                buffer: BufferRef::Buffer(source),
                offset: 0,
                bytes: WORD_BYTES,
            };
            pass.fill_buffer(whole, WORD);
            pass.copy_buffer(&BufferCopy {
                from: whole,
                to: target,
                to_offset: 0,
            });
        });
        let mut tapes = device.new_image_tapes();
        assert!(tapes.push(ImageTape::Recorded(band)).is_ok());
        assert!(device.lend_image_tapes(tapes).is_ok());
        let main = device.queues().native(QueueRole::Main);
        let before = reference(&device).completed(main);
        let mut images = images(&device, 1, true);
        images.run();
        assert!(
            reference(&device).completed(main) > before,
            "the main queue reached the value of the image"
        );
        assert_eq!(words(&device, target), [WORD], "the copy arrived");
        assert!(device.take_back_image_tapes().is_some());
    }
}
