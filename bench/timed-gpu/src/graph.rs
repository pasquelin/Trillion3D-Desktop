//! The graph of an image of a shape, set up and run image after image (README.md): the threads
//! the shape keeps busy checked against the units of the machine, the scheduler of P parts started
//! and its workers checked, the thread of the program attached, the graph installed; then each
//! image — its cases claimed, its bands lent by the program and taken back, its graph run to its
//! end, a value of its own submitted and waited for — and what the wrapped nodes read of it.
//! Dropped, the thread attached and the graph go first, then the scheduler stops.

use std::sync::Arc;

use t3dd_base::{ModuleName, NanoDuration};
use t3dd_gpu::{GpuDevice, GpuError, ImageTape, ImageTapes, QueueRole, TimelinePoint};
use t3dd_tasks::{
    AttachedRole, AttachedThread, CoreOccupancy, GraphSlot, Scheduler, SchedulerConfig,
};
use t3dd_topology::CpuTopology;

use crate::{Clocks, NO_SERVICE_WORKER, Reading, config, install, run_once};

/// Fixed (structure): the thread of the program, attached while the workers of frame run; a
/// shape refuses more busy threads than the units of the machine.
const ATTACHED_THREADS: u64 = 1;

/// The names a program gives its graph: the module of its nodes, the graph, the role of its
/// thread attached.
#[derive(Clone, Copy, Debug)]
pub struct GraphNames {
    /// The module the nodes belong to.
    pub module: ModuleName,
    /// The name of the graph of an image.
    pub graph: &'static str,
    /// The role of the thread of the program, attached to the scheduler.
    pub attached: &'static str,
}

/// The bands of an image, as a program makes them: lent to each image, taken back after it.
pub trait Bands {
    /// Puts the bands of the next image into `tapes` ([`push`]).
    ///
    /// # Errors
    ///
    /// Why a band could not be made or put: the launch stops.
    fn lend(&mut self, tapes: &mut ImageTapes) -> Result<(), String>;
    /// Takes back one band of the image that ended.
    fn take_back(&mut self, tape: ImageTape);
}

/// Puts `tape` into `tapes`.
///
/// # Errors
///
/// When the list of the tapes is full.
pub fn push(tapes: &mut ImageTapes, tape: ImageTape) -> Result<(), String> {
    tapes
        .push(tape)
        .map_err(|_| "the list of the tapes is full".to_owned())
}

/// The point of the last value submitted on the main queue of `device`.
pub fn last_submitted(device: &GpuDevice) -> TimelinePoint {
    let value = device
        .queue_report()
        .iter()
        .find(|entry| entry.role == QueueRole::Main)
        .map_or(0, |entry| entry.submitted);
    TimelinePoint {
        role: QueueRole::Main,
        value,
    }
}

/// Refuses more busy threads — `parts` and the thread of the program — than the units of
/// `topology` (DEC-148: the units read, never assumed): a thread that waits for a core measures
/// the system. `shape` names the shape in the refusal.
///
/// # Errors
///
/// The refusal.
pub fn threads_fit(parts: u32, topology: &CpuTopology, shape: &str) -> Result<(), String> {
    let units = u64::from(topology.permitted_units().len());
    let busy = u64::from(parts).saturating_add(ATTACHED_THREADS);
    if busy > units {
        return Err(format!(
            "{shape}: {busy} busy threads on a machine of {units} units; lower the parts"
        ));
    }
    Ok(())
}

/// The graph of an image of a shape on its device, with its scheduler.
pub struct ImageGraph {
    device: Arc<GpuDevice>,
    clocks: Arc<Clocks>,
    me: Option<AttachedThread>,
    slot: GraphSlot,
    scheduler: Option<Scheduler>,
    lists: Option<ImageTapes>,
    region: u32,
    submitted: u64,
    wait_limit: NanoDuration,
    config: SchedulerConfig,
}

impl ImageGraph {
    /// Starts the scheduler of `parts` parts on `topology`, checks its workers, attaches the
    /// thread of the program and installs the graph of an image of `device`, named by `names`;
    /// the wait for the value of an image at most `wait_limit`. An image must submit past the
    /// last value `device` submitted so far (a preparation's).
    ///
    /// # Errors
    ///
    /// Why the graph could not be set up; `shape` names the shape.
    pub fn start(
        device: &Arc<GpuDevice>,
        (parts, topology): (u32, &CpuTopology),
        names: &GraphNames,
        wait_limit: NanoDuration,
        shape: &str,
    ) -> Result<ImageGraph, String> {
        threads_fit(parts, topology, shape)?;
        let config = config(parts);
        let scheduler = Scheduler::start(&config, topology)
            .map_err(|e| format!("the scheduler of {shape}: {e}"))?;
        let counts = scheduler.worker_counts();
        if counts.frame != parts || counts.service != NO_SERVICE_WORKER {
            let why = format!(
                "{shape}: the scheduler runs {} workers of frame and {} of service, not {parts} \
                 and 0",
                counts.frame, counts.service
            );
            scheduler.stop();
            return Err(why);
        }
        let attached = scheduler
            .attach_current_thread(
                AttachedRole::Participant(names.attached),
                CoreOccupancy::Sleeping,
            )
            .map_err(|e| format!("the thread of the program: {e}"));
        let me = match attached {
            Ok(me) => me,
            Err(why) => {
                scheduler.stop();
                return Err(why);
            }
        };
        let clocks = Arc::new(Clocks::default());
        let slot = match install(&scheduler, device, &clocks, (names.module, names.graph)) {
            Ok(slot) => slot,
            Err(why) => {
                drop(me);
                scheduler.stop();
                return Err(why);
            }
        };
        Ok(ImageGraph {
            device: Arc::clone(device),
            clocks,
            me: Some(me),
            slot,
            scheduler: Some(scheduler),
            lists: Some(device.new_image_tapes()),
            region: 0,
            submitted: last_submitted(device).value,
            wait_limit,
            config,
        })
    }

    /// The configuration of its scheduler, as a result writes it.
    pub fn config_text(&self) -> String {
        format!("{:?}", self.config)
    }

    /// One image: its cases claimed, the bands of `bands` lent, its graph run to its end, its
    /// tapes taken back, its value waited for; then what the wrapped nodes read of it. The image
    /// did not run as asked (the inner error, which refuses its lot) when its cases were refused
    /// for want of a free one (`gpu.pool_exhausted`), when it submitted no value of its own, or
    /// when its value was not reached; any other failure stops the launch (the outer error). The
    /// cases are claimed before the list is filled: a refusal leaves the bands where they were.
    ///
    /// # Errors
    ///
    /// The outer error: the launch stops.
    pub fn image(&mut self, bands: &mut dyn Bands) -> Result<Result<Reading, String>, String> {
        match self.device.claim_image_cases(self.region) {
            Ok(()) => {}
            Err(e @ GpuError::PoolExhausted { .. }) => {
                return Ok(Err(format!("the cases of the image were refused: {e}")));
            }
            Err(e) => return Err(format!("the cases of the image: {e}")),
        }
        self.region = (self.region + 1) % self.device.upload_ring().regions().max(1);
        let mut tapes = self.lists.take().ok_or("the list of the tapes was lost")?;
        bands.lend(&mut tapes)?;
        self.device
            .lend_image_tapes(tapes)
            .map_err(|_| "the tapes were not lent".to_owned())?;
        let me = self
            .me
            .as_mut()
            .ok_or("the thread of the program was let go")?;
        run_once(me, self.slot)?;
        let mut tapes = self
            .device
            .take_back_image_tapes()
            .ok_or("the tapes were not given back")?;
        for tape in tapes.drain() {
            bands.take_back(tape);
        }
        self.lists = Some(tapes);
        let point = last_submitted(&self.device);
        if point.value <= self.submitted {
            return Ok(Err(format!(
                "the image submitted no value of its own ({} after {})",
                point.value, self.submitted
            )));
        }
        self.submitted = point.value;
        if let Err(e) = self.device.wait_until(point, self.wait_limit) {
            return Ok(Err(format!(
                "the value {} of the image was not reached: {e}",
                point.value
            )));
        }
        Ok(Ok(self.clocks.take()))
    }
}

impl Drop for ImageGraph {
    fn drop(&mut self) {
        // The thread attached first, then the scheduler stopped.
        drop(self.me.take());
        if let Some(scheduler) = self.scheduler.take() {
            scheduler.stop();
        }
    }
}
