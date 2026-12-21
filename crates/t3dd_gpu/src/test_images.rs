//! The graph of the images of one device the tests of this crate and of its backends run, and
//! nothing the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids
//! shared between crates): its encoding by blocks on the frame workers, then its submission, run
//! from the thread of the test, written once.
//!
//! Exception (4) of the rule (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): under
//! `cfg(any(test, feature = "test-support"))` alone, without the barrier of the debug assertions,
//! because the tests of `t3dd_gpu_metal` build it under the profile `bridge-alloc`, which turns
//! the debug assertions off to count the allocations.
//!
//! It starts the watcher of the device on its scheduler (`GpuDevice::start_watch_on`) and waits
//! until the watcher entered its loop (`GpuDevice::watcher_looping`), so that what its thread
//! makes once is made before the first image, never inside the window of a test of the
//! allocations (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`); it makes its nodes through the gate of the
//! image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3 (f)): the thread of the test runs each image to its end (`run`), so
//! that no task of an image is inside the gate when the test lets the device go, on its own
//! thread.
//!
//! It builds neither the machine nor the configuration of its scheduler and keeps no constant of
//! them (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): the caller gives both, built by the aids of `t3dd_topology` and
//! `t3dd_tasks` (`one_level_machine`, `SchedulerConfig::for_tests`); the graph sets on the
//! configuration only what it needs: its service never helps the frame.

use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_tasks::{
    AttachedRole, AttachedThread, Band, Choice, CoreOccupancy, ExclusiveTask, GraphSlot, GraphSpec,
    NativeThreads, NodeKind, NodeSpec, RunWait, Scheduler, SchedulerConfig, VersionBase,
};
use t3dd_topology::CpuTopology;

use crate::{GpuDevice, NativeEncodeTask, SubmitTask};

/// Fixed (test): the bound of the wait for the watcher of the device to enter its loop, far past
/// what the start of a thread takes.
const WATCHER_START: Duration = Duration::from_secs(10);
/// Fixed (test): the pause between two readings of the start of the watcher, so that the wait
/// leaves the cores to the thread it waits for.
const WATCHER_START_PAUSE: Duration = Duration::from_micros(100);

/// A scheduler whose service never helps the frame, running the graph of an image of one
/// device: its encoding, then its submission when asked.
pub struct TestImages {
    me: AttachedThread,
    slot: GraphSlot,
    // Dropped last: the thread attached and the graph go before it.
    _scheduler: Scheduler,
}

impl TestImages {
    /// The graph of the images of `device` on a scheduler of `config` on the machine `topology`,
    /// the watcher of the device started on that scheduler when it was not; its node of
    /// submission when `submits` (else the test submits). `config` is the caller's
    /// (`SchedulerConfig::for_tests`), taken with its service set never to help the frame
    /// (`service_helps_frame` at `Choice::Off`), the one field this graph changes.
    pub fn new(
        device: &Arc<GpuDevice>,
        topology: &CpuTopology,
        config: &SchedulerConfig,
        submits: bool,
    ) -> Self {
        let config = SchedulerConfig {
            service_helps_frame: Choice::Off,
            ..*config
        };
        let scheduler = Scheduler::start_with(&config, topology, Box::new(NativeThreads))
            .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
            .unwrap_or_else(|error| panic!("attached: {error}"));
        device
            .start_watch_on(&scheduler)
            .unwrap_or_else(|error| panic!("the watcher: {error}"));
        // Its thread starts asynchronously: what it makes once is made before the first image,
        // never inside the window of a test of the allocations. Not `t3dd_base`'s `until_within`,
        // which needs the debug assertions that the profile `bridge-alloc` turns off.
        let deadline = Instant::now() + WATCHER_START;
        while !device.watcher_looping() {
            assert!(Instant::now() < deadline, "the watcher enters its loop");
            std::thread::sleep(WATCHER_START_PAUSE);
        }
        let access = device
            .image_access()
            .unwrap_or_else(|error| panic!("the gate of the image: {error}"));
        let module = crate::MODULE_NAME;
        let mut nodes = vec![NodeSpec::new(
            "encode",
            module,
            NodeKind::Parallel(Box::new(NativeEncodeTask::new(&access))),
        )];
        if submits {
            let submit: Box<dyn ExclusiveTask> = Box::new(SubmitTask::new(&access));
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
    use crate::encode::tests::{buffer, images, lend_all, tape_on, words};
    use crate::queue::QueueRole;
    use crate::retire::tests::{device, reference};
    use crate::tape::format::{BufferCopy, BufferRange, BufferRef};

    /// Fixed (test): the word the band writes, then copies.
    const WORD: u32 = 7;
    /// Fixed (test): the bytes of that word.
    const WORD_BYTES: u64 = 4;

    /// `run` runs an image to its end (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4 (d)): a band that
    /// fills a buffer and copies it, encoded and submitted on a device of the reference; once
    /// `run` returns, the main queue reached what the image submitted and the copy arrived.
    /// Fault seen failing: `run` that returns without waiting for its run (a participant is never
    /// told "not yet": it waits for the end).
    #[test]
    fn images_run_an_image_to_its_end() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let (source, target) = (buffer(&device, 1), buffer(&device, 1));
        let band = tape_on(&device, QueueRole::Main, 1, |pass| {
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
        lend_all(&device, vec![ImageTape::Recorded(band)]);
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
