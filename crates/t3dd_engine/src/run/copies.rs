//! The measure of the threads past which the copies of memory of this machine stop gaining
//! (`memory.copy_saturation_threads`,
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! §3.9 and A13.95 (e)): a short series of copies, run once per machine and again at each change
//! of the topology the scheduler runs on, shaped by `frame.publish.probe.*`.
//!
//! Never in an image: a slice of a round of copies is posted at the return of a lot of the main
//! track, on the workers of the frame, which are the threads that publish; each part of it gives
//! way as soon as a run of the frame opens, and the next slice goes on from there. A round is
//! over once its slices copied its bytes: a round longer than the time between two steps is
//! measured all the same. What blocks — the file of
//! the machine, the memory of the copies — is a task of service.
//!
//! The answer is kept per machine in the folder of cache of the person (`os.user_cache_dir`),
//! never in the project: a next start reads it instead of measuring. A file absent, damaged, or
//! of another machine is measured again. Without that folder, the answer lives as long as the
//! process.

use std::hint::black_box;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{MonotonicClock, NS_PER_SECOND, Nanos};
use t3dd_collections::ContentHash;
use t3dd_frame::publish::copy_saturation_threads;
use t3dd_frame::settings::{COPY_SATURATION_FACT, FramePublishProbeSettings};
use t3dd_module::{ModuleBoard, ModuleDemand};
use t3dd_settings::fact_names::{CPU_MODEL, USER_CACHE_DIR};
use t3dd_settings::{FactSet, FactValue, SettingsRegistry};
use t3dd_tasks::{Band, Scheduler, TaskContext, TaskError, TaskTraits};
use t3dd_topology::CpuTopology;
use t3dd_user_folders::ENGINE_USER_FOLDER;

use crate::settings::resolved;

/// Fixed (structure): the bytes copied between two looks at the frame. Not a setting: it only
/// bounds how late a copy gives way, a few microseconds.
const GRAIN_BYTES: usize = 64 * 1024;

/// Fixed (structure): the fewest workers of the frame worth a measure: one alone has no other to
/// share a copy with.
const WORKERS_LEAST: u32 = 2;

/// Fixed (format): the first line of the file of a machine.
const FORMAT: &str = "t3dd.copy_saturation.v1";

/// Fixed (format): the longest file read: past it, the file is not one of ours.
const FILE_BYTES_MOST: u64 = 1024 * 1024;

/// For the tests: the series of copies the process ran to their answer.
#[cfg(test)]
pub(crate) static MEASURES: AtomicU32 = AtomicU32::new(0);

/// The measure of the saturation of the copies of a host that runs a conductor.
pub(crate) struct CopyMeasure {
    /// The model of the processor, as the facts of the start say it.
    model: String,
    /// The folder of the engine in the folder of cache of the person, if the system gives one.
    folder: Option<PathBuf>,
    clock: MonotonicClock,
    /// Where the measure stands. Held for a few instructions, never while it copies nor reads a
    /// file.
    stage: Mutex<Stage>,
    /// The next piece of work of the measure is to be posted at the return of a lot.
    due: AtomicBool,
    /// A task of the measure is posted and has not ended.
    in_flight: AtomicBool,
    /// An answer waits for node S3.
    told: AtomicBool,
    /// The answer in force as `engine.info` reads it, 0 while there is none.
    shown: Arc<AtomicU64>,
    /// Raised when a lot of the main track has something to post or to hand.
    board: Arc<ModuleBoard>,
}

/// Where the measure stands.
struct Stage {
    /// The values the next measure reads.
    probe: FramePublishProbeSettings,
    /// The topology the scheduler runs on.
    topology: CpuTopology,
    /// Counts the changes of the topology: a work begun on another life is dropped at its end.
    life: u64,
    step: Step,
    /// The answer in force, `None` while there is none.
    threads: Option<u32>,
}

/// The next piece of work of the measure.
enum Step {
    /// The file of the machine to read, else the memory of the copies to take.
    Open,
    /// A round of copies.
    Round(Series),
    /// The series is over: its memory to give back, its answer to keep and to tell.
    Close(Series, Option<u32>),
    /// Nothing left for these workers of the frame, whether an answer was found or not.
    Rest(u32),
}

/// A block of the memory of the copies.
struct Block {
    from: Box<[u8]>,
    to: Box<[u8]>,
}

/// A series of copies: its memory, and the throughputs measured so far.
struct Series {
    probe: FramePublishProbeSettings,
    /// The workers of the frame it was opened for: the most threads it tries.
    workers: u32,
    /// Each lock is taken by one part of a round alone: it only says so to the compiler.
    blocks: Arc<[Mutex<Block>]>,
    /// The best throughput of one thread, two, three and so on, in bytes per second.
    throughputs: Vec<u64>,
    /// The best throughput of the rounds counted for the next number of threads.
    best: u64,
    counted: u32,
    /// What the slices of the round under way copied, and the time they took.
    under_way: Slice,
    /// The slices lost in a row: a part of them copied nothing, or its parts did not run together.
    lost: u32,
}

/// What a slice of a round copied, or several added.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Slice {
    blocks: usize,
    /// From the first start to the last end of its parts, in nanoseconds.
    time_ns: u64,
    /// The most blocks one part copied: where each part goes on in the next slice.
    furthest: usize,
}

impl Slice {
    /// Its bytes per second; 0 when no time passed.
    fn throughput(&self) -> u64 {
        let bytes = self.blocks as u128 * GRAIN_BYTES as u128;
        let rate = (bytes * u128::from(NS_PER_SECOND)).checked_div(u128::from(self.time_ns));
        u64::try_from(rate.unwrap_or_default()).unwrap_or(u64::MAX)
    }
}

/// What a round leaves to do.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// Another round.
    Goes,
    /// The answer; `None` when the machine never gave the rounds asked.
    Over(Option<u32>),
}

impl Series {
    fn new(probe: FramePublishProbeSettings, workers: u32, blocks: Arc<[Mutex<Block>]>) -> Self {
        Self {
            probe,
            workers,
            blocks,
            throughputs: Vec::new(),
            best: 0,
            counted: 0,
            under_way: Slice::default(),
            lost: 0,
        }
    }

    /// The threads of the next round.
    fn threads(&self) -> u32 {
        u32::try_from(self.throughputs.len())
            .unwrap_or(u32::MAX)
            .saturating_add(1)
    }

    /// Takes a slice of the round under way, `None` when it is lost. The series stops at the first
    /// number of threads whose next gains nothing. It gives up once it lost in a row as many
    /// slices as all its rounds: a machine too busy is not measured.
    fn take(&mut self, slice: Option<Slice>) -> Verdict {
        let Some(slice) = slice else {
            self.lost += 1;
            return if self.lost > self.probe.rounds.saturating_mul(self.workers) {
                Verdict::Over(None)
            } else {
                Verdict::Goes
            };
        };
        self.lost = 0;
        self.under_way.blocks += slice.blocks;
        self.under_way.time_ns += slice.time_ns;
        self.under_way.furthest += slice.furthest;
        if self.under_way.blocks < self.blocks.len() {
            return Verdict::Goes;
        }
        let round = core::mem::take(&mut self.under_way);
        self.best = self.best.max(round.throughput());
        self.counted += 1;
        if self.counted < self.probe.rounds {
            return Verdict::Goes;
        }
        let tried = self.threads();
        self.throughputs.push(self.best);
        (self.best, self.counted) = (0, 0);
        let answer = copy_saturation_threads(&self.throughputs, self.probe.min_gain_permille);
        if tried >= self.workers || answer != Some(tried) {
            return Verdict::Over(answer);
        }
        Verdict::Goes
    }
}

/// When the parts of a slice ran, and what they copied.
#[derive(Default)]
struct Spans {
    /// The first start and the last end: the time of the slice.
    whole: Option<(Nanos, Nanos)>,
    /// The last start and the first end: every part ran at once when the first is before.
    shared: Option<(Nanos, Nanos)>,
    blocks: usize,
    furthest: usize,
}

impl Spans {
    fn add(&mut self, start: Nanos, end: Nanos, blocks: usize) {
        let (first, last) = self.whole.unwrap_or((start, end));
        self.whole = Some((first.min(start), last.max(end)));
        let (latest, earliest) = self.shared.unwrap_or((start, end));
        self.shared = Some((latest.max(start), earliest.min(end)));
        self.blocks += blocks;
        self.furthest = self.furthest.max(blocks);
    }

    /// The slice the parts made; `None` when they did not run together, or no time passed.
    fn slice(&self) -> Option<Slice> {
        let ((first, last), (latest, earliest)) = self.whole.zip(self.shared)?;
        let time_ns = last.saturating_since(first).0;
        (latest < earliest && time_ns > 0).then_some(Slice {
            blocks: self.blocks,
            time_ns,
            furthest: self.furthest,
        })
    }
}

/// A slice of a round in flight, shared by its parts.
struct Flight {
    measure: Arc<CopyMeasure>,
    life: u64,
    blocks: Arc<[Mutex<Block>]>,
    /// The parts not ended.
    left: AtomicU32,
    /// A part copied nothing, or never ran.
    lost: AtomicBool,
    spans: Mutex<Spans>,
}

/// One part of a slice: its blocks, next to one another as the parts of a publication are. A part
/// dropped before it copied one — the frame came, a panic, a scheduler that stops — loses the
/// slice.
struct Part {
    flight: Arc<Flight>,
    blocks: core::ops::Range<usize>,
    /// The blocks the slices before copied: it goes on after them, and comes back to its first
    /// block past its last, so that no slice copies what the caches still hold.
    skipped: usize,
    done: bool,
}

impl Part {
    fn copy(mut self, context: &TaskContext<'_>) {
        let _zone = t3dd_profiling::cpu_zone!("engine measure of the copies");
        let clock = self.flight.measure.clock;
        let mine = self.flight.blocks.get(self.blocks.clone());
        let mine = mine.unwrap_or_default();
        let from = self.skipped.checked_rem(mine.len()).unwrap_or_default();
        let mut copied = 0;
        let start = clock.now();
        for block in mine.iter().cycle().skip(from).take(mine.len()) {
            if context.frame_run_open() {
                break;
            }
            let mut block = block.locked();
            let Block { from, to } = &mut *block;
            to.copy_from_slice(from);
            black_box(to);
            copied += 1;
        }
        if copied > 0 {
            self.flight.spans.locked().add(start, clock.now(), copied);
            self.done = true;
        }
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.done {
            self.flight.lost.store(true, Ordering::Relaxed);
        }
        // The last part reads what every other wrote.
        if self.flight.left.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.flight.end();
        }
    }
}

impl Flight {
    /// The blocks of the part `part` of `parts`.
    fn blocks_of(blocks: usize, part: usize, parts: usize) -> core::ops::Range<usize> {
        blocks * part / parts..blocks * (part + 1) / parts
    }

    /// Its last part ended: the series takes its slice.
    fn end(&self) {
        let slice = if self.lost.load(Ordering::Relaxed) {
            None
        } else {
            self.spans.locked().slice()
        };
        let flight = InFlight(&self.measure);
        let mut stage = self.measure.stage.locked();
        if stage.life == self.life
            && let Step::Round(series) = &mut stage.step
            && let Verdict::Over(answer) = series.take(slice)
            && let Step::Round(series) = core::mem::replace(&mut stage.step, Step::Open)
        {
            stage.step = Step::Close(series, answer);
        }
        drop(stage);
        flight.goes_on();
    }
}

/// Lowers the flight of a task of the measure at whatever end of it, a panic included.
struct InFlight<'a>(&'a CopyMeasure);

impl InFlight<'_> {
    /// Ends the flight, and asks a lot of the main track for the piece that follows.
    fn goes_on(self) {
        self.0.due.store(true, Ordering::SeqCst);
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.in_flight.store(false, Ordering::SeqCst);
        // After the flight is lowered: the lot this asks finds the piece free to post.
        if self.0.due.load(Ordering::SeqCst) {
            self.0.board.raise(ModuleDemand::WORK);
        }
    }
}

/// What a task of service does with the stage it took.
struct Opening {
    life: u64,
    workers: u32,
    probe: FramePublishProbeSettings,
    topology: CpuTopology,
}

impl CopyMeasure {
    /// The measure of a host started on `topology`, its registry resolved; due at once, posted at
    /// the first return of a lot of the main track. `None` when the launch gives the fact: it wins
    /// over every measure.
    pub(crate) fn start(
        registry: &SettingsRegistry,
        given: &FactSet,
        topology: &CpuTopology,
        shown: Arc<AtomicU64>,
        clock: MonotonicClock,
        board: Arc<ModuleBoard>,
    ) -> Option<Arc<Self>> {
        if given.get(COPY_SATURATION_FACT).is_present() {
            return None;
        }
        let text = |name: &str| match registry.facts().get(name) {
            FactValue::Text(text) if !text.is_empty() => Some(text.to_string()),
            _ => None,
        };
        board.raise(ModuleDemand::WORK);
        Some(Arc::new(Self {
            model: text(CPU_MODEL).unwrap_or_default(),
            folder: text(USER_CACHE_DIR).map(|cache| Path::new(&cache).join(ENGINE_USER_FOLDER)),
            clock,
            stage: Mutex::new(Stage {
                probe: resolved(registry, FramePublishProbeSettings::DECL),
                topology: topology.clone(),
                life: 0,
                step: Step::Open,
                threads: None,
            }),
            due: AtomicBool::new(true),
            in_flight: AtomicBool::new(false),
            told: AtomicBool::new(false),
            shown,
            board,
        }))
    }

    /// Node S3 resolved `frame.publish.probe.*` to `probe`: the next measure reads it.
    pub(crate) fn deposit(&self, probe: FramePublishProbeSettings) {
        self.stage.locked().probe = probe;
    }

    /// The scheduler took `topology`, which changed what the process may use: the fact goes
    /// absent, and the measure is made again. A work in flight on the topology before is dropped
    /// at its end.
    pub(crate) fn topology_changed(&self, topology: &CpuTopology) {
        let mut stage = self.stage.locked();
        stage.topology = topology.clone();
        stage.life += 1;
        let left = core::mem::replace(&mut stage.step, Step::Open);
        let had = stage.threads.take().is_some();
        drop(stage);
        // The memory of a series cut short goes back once the lock is let go.
        drop(left);
        if had {
            self.shown.store(0, Ordering::Relaxed);
            self.told.store(true, Ordering::SeqCst);
        }
        self.due.store(true, Ordering::SeqCst);
        self.board.raise(ModuleDemand::WORK);
    }

    /// The scheduler took new values of `task.*`, its topology kept: looked at the return of the
    /// next lot, since the workers of the frame may have changed.
    pub(crate) fn applied(&self) {
        self.due.store(true, Ordering::SeqCst);
        self.board.raise(ModuleDemand::WORK);
    }

    /// Whether the fact waits for node S3: one atomic load.
    pub(crate) fn fact_waiting(&self) -> bool {
        self.told.load(Ordering::SeqCst)
    }

    /// Adds the fact to `into` when it changed since the last call: absent after a change of the
    /// topology.
    pub(crate) fn take_fact(&self, into: &mut FactSet) {
        if self.told.swap(false, Ordering::SeqCst) {
            let threads = self.stage.locked().threads;
            into.set(
                COPY_SATURATION_FACT,
                threads.map_or(FactValue::Absent, |threads| {
                    FactValue::Unsigned(u64::from(threads))
                }),
            );
        }
    }

    /// At the return of a lot of the main track, its step over: the next piece of the measure
    /// posted, unless one is in flight. One atomic load when none is due.
    pub(crate) fn post_due(self: &Arc<Self>, scheduler: &Scheduler) {
        if !self.due.load(Ordering::SeqCst) || self.in_flight.load(Ordering::SeqCst) {
            return;
        }
        self.due.store(false, Ordering::SeqCst);
        let workers = scheduler.frame_workers();
        let mut stage = self.stage.locked();
        // Other workers of the frame than those the measure was made for: made again, its answer
        // kept until then, since the rule of `frame.publish.threads` bounds it by the workers.
        let mut left = None;
        let stale = match &stage.step {
            Step::Open => false,
            Step::Round(series) | Step::Close(series, _) => series.workers != workers,
            Step::Rest(measured) => *measured != workers,
        };
        if stale {
            stage.life += 1;
            // Its memory goes back in the task that opens the next series, off this thread.
            left = Some(core::mem::replace(&mut stage.step, Step::Open));
        }
        if workers < WORKERS_LEAST {
            stage.step = Step::Rest(workers);
            return;
        }
        let life = stage.life;
        let posted = match &stage.step {
            Step::Rest(_) => return,
            Step::Round(series) => {
                let (blocks, parts) = (Arc::clone(&series.blocks), series.threads());
                let skipped = series.under_way.furthest;
                drop(stage);
                self.post_slice(scheduler, life, blocks, parts, skipped)
            }
            Step::Open => {
                let opening = Opening {
                    life,
                    workers,
                    probe: stage.probe.clone(),
                    topology: stage.topology.clone(),
                };
                drop(stage);
                self.post_service(scheduler, move |measure| {
                    drop(left);
                    measure.open(opening);
                })
            }
            Step::Close(..) => {
                drop(stage);
                self.post_service(scheduler, move |measure| measure.close(life))
            }
        };
        if let Err(refused) = posted {
            // Full for now: tried again at a later return. Without a worker of service: when
            // `task.*` changes (`applied`).
            if matches!(refused, TaskError::QueueFull | TaskError::PoolFull) {
                self.due.store(true, Ordering::SeqCst);
            }
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the measure of the saturation of the copies was not posted: {}",
                refused.to_string()
            );
        }
    }

    /// Posts `work` as a task of service that blocks in the system.
    fn post_service(
        self: &Arc<Self>,
        scheduler: &Scheduler,
        work: impl FnOnce(&Self) + Send + 'static,
    ) -> Result<(), TaskError> {
        self.in_flight.store(true, Ordering::SeqCst);
        let measure = Arc::clone(self);
        let posted = scheduler.spawn_boxed(
            Band::Service,
            TaskTraits {
                blocking: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| {
                let flight = InFlight(&measure);
                work(&measure);
                drop(flight);
            }),
        );
        if posted.is_err() {
            self.in_flight.store(false, Ordering::SeqCst);
        }
        posted.map(drop)
    }

    /// Posts a slice of a round of copies of `blocks` in `parts` parts, each a task on the workers
    /// of the frame, `skipped` blocks past its first. A part refused loses the slice, whose end
    /// then asks the next one.
    fn post_slice(
        self: &Arc<Self>,
        scheduler: &Scheduler,
        life: u64,
        blocks: Arc<[Mutex<Block>]>,
        parts: u32,
        skipped: usize,
    ) -> Result<(), TaskError> {
        self.in_flight.store(true, Ordering::SeqCst);
        let count = blocks.len();
        let flight = Arc::new(Flight {
            measure: Arc::clone(self),
            life,
            blocks,
            left: AtomicU32::new(parts),
            lost: AtomicBool::new(false),
            spans: Mutex::default(),
        });
        for part in 0..parts {
            let part = Part {
                flight: Arc::clone(&flight),
                blocks: Flight::blocks_of(count, part as usize, parts as usize),
                skipped,
                done: false,
            };
            // Refused, its part is dropped with its body.
            let _posted = scheduler.spawn_boxed(
                Band::Frame,
                TaskTraits::default(),
                Box::new(move |context| part.copy(context)),
            );
        }
        Ok(())
    }

    /// The task that opens the measure: the answer of the file of this machine, else the memory
    /// of the copies, every page of it touched.
    fn open(&self, opening: Opening) {
        let Opening {
            life,
            workers,
            probe,
            topology,
        } = opening;
        let machine = self.machine(&topology);
        if let Some(threads) = self
            .file(&machine)
            .and_then(|file| read(&file, &words(&machine, workers, &probe), workers))
        {
            self.answer(life, workers, Some(threads));
            return;
        }
        let Some(blocks) = blocks(probe.bytes) else {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the saturation of the copies is not measured: no memory for {} bytes twice",
                probe.bytes
            );
            self.answer(life, workers, None);
            return;
        };
        let mut stage = self.stage.locked();
        if stage.life == life {
            stage.step = Step::Round(Series::new(probe, workers, blocks));
            self.due.store(true, Ordering::SeqCst);
        }
    }

    /// The task that ends a series: its memory given back, its answer told, then kept in the file
    /// of this machine.
    fn close(&self, life: u64) {
        let mut stage = self.stage.locked();
        if stage.life != life || !matches!(stage.step, Step::Close(..)) {
            return;
        }
        let Step::Close(series, answer) = core::mem::replace(&mut stage.step, Step::Open) else {
            return;
        };
        let machine = self.machine(&stage.topology);
        drop(stage);
        let (probe, workers) = (series.probe.clone(), series.workers);
        drop(series);
        self.answer(life, workers, answer);
        let Some(threads) = answer else {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the saturation of the copies is not measured: the machine is too busy, it is tried again at the next start"
            );
            return;
        };
        #[cfg(test)]
        MEASURES.fetch_add(1, Ordering::SeqCst);
        if let Some(file) = self.file(&machine)
            && let Err(refused) = write(&file, &words(&machine, workers, &probe), threads)
        {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the saturation of the copies is measured again at the next start, its file is not written: {}",
                refused.to_string()
            );
        }
    }

    /// The measure of the life `life` ends on `threads`, for `workers` workers of the frame: told
    /// to node S3 when it changes the fact.
    fn answer(&self, life: u64, workers: u32, threads: Option<u32>) {
        let mut stage = self.stage.locked();
        if stage.life != life {
            return;
        }
        stage.step = Step::Rest(workers);
        if stage.threads == threads {
            return;
        }
        stage.threads = threads;
        self.shown
            .store(threads.map_or(0, u64::from), Ordering::Relaxed);
        drop(stage);
        self.told.store(true, Ordering::SeqCst);
        self.board.raise(ModuleDemand::WORK);
    }

    /// What tells this machine from another, in one line.
    fn machine(&self, topology: &CpuTopology) -> String {
        format!(
            "{} {} {:?} {topology:?}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.model,
        )
    }

    /// The file of `machine`, one per machine: a folder shared by several keeps one for each.
    fn file(&self, machine: &str) -> Option<PathBuf> {
        let hash = ContentHash::of(machine.as_bytes());
        let name = hash.0.iter().take(size_of::<u64>()).fold(
            String::from("copy-saturation-"),
            |mut name, byte| {
                let _written = core::fmt::Write::write_fmt(&mut name, format_args!("{byte:02x}"));
                name
            },
        );
        Some(self.folder.as_ref()?.join(name))
    }
}

/// What the file of a measure says of it, before its answer: the machine, the workers of the
/// frame and the values of `frame.publish.probe.*` it was made with.
fn words(machine: &str, workers: u32, probe: &FramePublishProbeSettings) -> String {
    let FramePublishProbeSettings {
        bytes,
        rounds,
        min_gain_permille,
    } = probe;
    format!(
        "{FORMAT}\nmachine {machine}\nworkers {workers} bytes {bytes} rounds {rounds} gain {min_gain_permille}\nthreads "
    )
}

/// The answer the file `file` keeps, when it was made with `words`; `None` for a file absent,
/// damaged, or made otherwise.
fn read(file: &Path, words: &str, workers: u32) -> Option<u32> {
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(FILE_BYTES_MOST)
        .read_to_string(&mut text)
        .ok()?;
    // The end of the line says the file is whole.
    let threads = text.strip_prefix(words)?.strip_suffix('\n')?.parse().ok()?;
    (1..=workers).contains(&threads).then_some(threads)
}

/// Writes the answer `threads` of a measure made with `words` in `file`, whole, by one renaming.
fn write(file: &Path, words: &str, threads: u32) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let fresh = file.with_extension(std::process::id().to_string());
    let written = std::fs::write(&fresh, format!("{words}{threads}\n"))
        .and_then(|()| std::fs::rename(&fresh, file));
    if written.is_err() {
        let _removed = std::fs::remove_file(&fresh);
    }
    written
}

/// The memory of a round that copies `bytes` bytes, each page written once, so that no round pays
/// for the first touch of a page; `None` when the system refuses it.
fn blocks(bytes: u64) -> Option<Arc<[Mutex<Block>]>> {
    let count = usize::try_from(bytes).ok()? / GRAIN_BYTES;
    let side = || {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(GRAIN_BYTES).ok()?;
        bytes.resize(GRAIN_BYTES, 1_u8);
        Some(bytes.into_boxed_slice())
    };
    (0..count)
        .map(|_| {
            Some(Mutex::new(Block {
                from: side()?,
                to: side()?,
            }))
        })
        .collect()
}

#[cfg(test)]
impl CopyMeasure {
    /// For the tests: the topology the next measure is made on.
    pub(crate) fn topology(&self) -> CpuTopology {
        self.stage.locked().topology.clone()
    }
}

#[cfg(test)]
mod tests;
