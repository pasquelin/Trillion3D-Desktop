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

use bench_runner::pair::PROGRAM_THREADS;

use timed_tasks::{RunWords, fits, run_once, started};

use crate::{Clocks, Reading, config, install};

/// The words a run of the graph of an image is said with when it fails.
const RUN_WORDS: RunWords = RunWords {
    run: "a run of the image",
    ended: "an image ended so",
    wait: "the wait of an image",
};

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

/// The names of the graph of a program whose module is `$module` (a text written in the source,
/// `bench.<bench>`): the module of its nodes, the graph `<module>.image`, the role of its thread
/// attached, the module itself. The one writing of these names for every program.
#[macro_export]
macro_rules! graph_names {
    ($module:literal) => {
        $crate::GraphNames {
            module: ::t3dd_base::ModuleName($module),
            graph: concat!($module, ".image"),
            attached: $module,
        }
    };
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
fn last_submitted(device: &GpuDevice) -> TimelinePoint {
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

/// Refuses more busy threads — `parts` and the thread of the program
/// (`bench_runner::pair::PROGRAM_THREADS`, the one count the command checks too) — than the units
/// of `topology` (`timed_tasks::fits`). `shape` names the shape in the refusal.
fn threads_fit(parts: u32, topology: &CpuTopology, shape: &str) -> Result<(), String> {
    let busy = u64::from(parts).saturating_add(PROGRAM_THREADS);
    fits(busy, topology, shape, "the parts")
}

/// A scheduler that stops when dropped.
struct Running(Option<Scheduler>);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(scheduler) = self.0.take() {
            scheduler.stop();
        }
    }
}

impl Running {
    /// The scheduler, running.
    fn get(&self) -> Result<&Scheduler, String> {
        self.0
            .as_ref()
            .ok_or_else(|| "the scheduler stopped".to_owned())
    }
}

/// The graph of an image of a shape on its device, with its scheduler. Its fields drop in their
/// order: the thread attached first, then the scheduler stops, then the rest.
pub struct ImageGraph {
    me: AttachedThread,
    /// Held for its drop alone: the scheduler stops after the thread attached went.
    _scheduler: Running,
    device: Arc<GpuDevice>,
    clocks: Arc<Clocks>,
    slot: GraphSlot,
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
        // Stopped when dropped, a refusal below included; `me`, declared after it, goes first.
        let scheduler = Running(Some(started(&config, topology, parts, shape)?));
        let me = scheduler
            .get()?
            .attach_current_thread(
                AttachedRole::Participant(names.attached),
                CoreOccupancy::Sleeping,
            )
            .map_err(|e| format!("the thread of the program: {e}"))?;
        let clocks = Arc::new(Clocks::default());
        let slot = install(
            scheduler.get()?,
            device,
            &clocks,
            (names.module, names.graph),
        )?;
        Ok(ImageGraph {
            me,
            _scheduler: scheduler,
            device: Arc::clone(device),
            clocks,
            slot,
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
        run_once(&mut self.me, self.slot, &RUN_WORDS)?;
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
