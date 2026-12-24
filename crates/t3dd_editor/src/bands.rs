//! The view in space drawn on several cores. Its rows are cut into bands, laid on a board; the thread
//! that composes the image and those that help it take them one after another, so that the sky above
//! and the floor below are shared alike. Each band has buffers of its own, the pixels and the depths
//! of its rows, handed to the thread that draws it and back by the board, never shared: no lock, and
//! each band the same pixels as the view drawn whole.
//!
//! The helpers are tasks of the scheduler of the host, one for each thread beside the composing one,
//! posted at each image drawn: no thread is made for them, and nothing runs at rest. Without a host,
//! or once it stopped, threads of the editor help in their place, asleep between two images.
//!
//! The marks of the image are read by all of them through one shared, counted reference, which each
//! lets go of before it hands a band back; each mark is dealt to the bands it reaches as it is laid,
//! so that a band reads only its own. The thread that composes the image lays each band handed back
//! into it, and draws one itself when none is: it only ever waits for bands a helper began. The bands
//! keep the last image of the view: an image for the interface alone lays them again.

use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{JoinHandle, Thread};
use std::time::Duration;

use arc_swap::ArcSwapOption;
use t3dd_collections::BoundedQueue;
use t3dd_tasks::{TaskContext, TaskError, TaskKind, TaskPayload};

use crate::space::{Draw, FAR, FloorGrid, FloorKept, Mark, ScreenPoint, Target};
use crate::theme;
use crate::ui::Rect;
use t3dd_controls::canvas::{Canvas, Pixel};

/// Fixed (structure): the marks of an image held in store at the start, before a first image says
/// how many it takes: a first room, which grows to what an image takes, never a bound.
const MARKS_RESERVED: usize = 4096;

/// The threads that draw the view, the one that composes the image among them: as many as the
/// machine has cores, `most` at most (`editor.view.threads_most`). Read once, when the view is
/// made.
pub(crate) fn threads(most: usize) -> usize {
    std::thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .clamp(1, most.max(1))
}

/// How the rows of a view are cut: `count` bands of `rows` rows each (the last ones shorter, or
/// empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Split {
    view: Rect,
    count: usize,
    rows: usize,
}

impl Split {
    /// The split of `view` into `count` bands.
    fn of(view: Rect, count: usize) -> Self {
        let height = usize::try_from(view.h).unwrap_or(0);
        Self {
            view,
            count,
            rows: height.div_ceil(count.max(1)).max(1),
        }
    }

    /// The rows of the band `band`: the first, and the one past the end.
    fn band(&self, band: usize) -> (i64, i64) {
        let bottom = self.view.bottom();
        let top = (self.view.y + (band * self.rows) as i64).min(bottom);
        (top, (top + self.rows as i64).min(bottom))
    }

    /// The floor a band can show: its rows, and the columns of the view.
    fn floor_size(&self) -> (usize, usize) {
        (self.rows, usize::try_from(self.view.w).unwrap_or(0))
    }

    /// The pixels the buffers of a band hold: its rows, as wide as the view.
    fn pixels(&self) -> usize {
        self.rows * usize::try_from(self.view.w).unwrap_or(0)
    }
}

/// What an image of the view draws, kept to be drawn band by band: its marks in their order, its
/// floor beside them, and for each band the marks that reach it, by their place, in their order,
/// dealt as each mark is laid: a band reads only its own, never the whole list.
#[derive(Debug, Default, Clone)]
pub(crate) struct Sketch {
    marks: Vec<Mark>,
    floor: Option<FloorGrid>,
    by_band: Vec<Vec<u32>>,
    /// How the view of the image is split: the bands the marks are dealt to.
    split: Option<Split>,
}

impl Sketch {
    /// Room made for `marks` marks, dealt to `bands` bands. Off the images: it allocates.
    fn with_capacity(marks: usize, bands: usize) -> Self {
        Self {
            marks: Vec::with_capacity(marks),
            floor: None,
            by_band: (0..bands).map(|_| Vec::with_capacity(marks)).collect(),
            split: None,
        }
    }

    /// Emptied for an image split as `split`.
    fn start(&mut self, split: Split) {
        self.marks.clear();
        self.floor = None;
        for band in &mut self.by_band {
            band.clear();
        }
        self.split = Some(split);
    }

    /// Lays `mark`, which reaches the rows `low` to `high`: kept, and dealt to each band it
    /// reaches. A mark past the bands (or of no row, as one of a point not a number) is dealt to
    /// none. Allocates only past the room made.
    fn lay(&mut self, mark: Mark, (low, high): (f32, f32)) {
        let Some(split) = self.split else {
            return;
        };
        let (top, bottom) = (split.view.y as f32, split.view.bottom() as f32);
        if !(high >= top && low < bottom) {
            return;
        }
        let Ok(place) = u32::try_from(self.marks.len()) else {
            return;
        };
        self.marks.push(mark);
        let rows = split.rows as f32;
        let last = split.count.min(self.by_band.len()).saturating_sub(1);
        let first = (((low - top) / rows).floor().max(0.0) as usize).min(last);
        let to = (((high - top) / rows).floor().max(0.0) as usize).min(last);
        for band in &mut self.by_band[first..=to] {
            band.push(place);
        }
    }

    /// Lays `mark` over the rows it reaches; the floor, of no rows of its own, is laid apart.
    fn lay_mark(&mut self, mark: Mark) {
        if let Some(rows) = mark.rows() {
            self.lay(mark, rows);
        }
    }

    /// The marks the band `band` draws, in their order, and the floor of the image.
    fn of_band(&self, band: usize) -> (impl Iterator<Item = &Mark>, Option<&FloorGrid>) {
        let places = self.by_band.get(band).map_or(&[][..], Vec::as_slice);
        (
            places
                .iter()
                .filter_map(|place| self.marks.get(*place as usize)),
            self.floor.as_ref(),
        )
    }
}

impl Draw for Sketch {
    fn line(&mut self, from: ScreenPoint, to: ScreenPoint, color: Pixel, size: i64) {
        self.lay_mark(Mark::Line {
            ends: (from, to),
            color,
            size,
        });
    }

    fn floor(&mut self, grid: &FloorGrid) {
        // One floor an image: a second takes the place of the first.
        self.floor = Some(*grid);
        self.lay(Mark::Floor, grid.rows());
    }

    fn fill_triangle(&mut self, a: ScreenPoint, b: ScreenPoint, c: ScreenPoint, color: Pixel) {
        self.lay_mark(Mark::Triangle([a, b, c], color));
    }

    fn plot(&mut self, x: i64, y: i64, depth: f32, color: Pixel, size: i64) {
        self.lay_mark(Mark::Dot {
            at: (x, y),
            depth,
            color,
            size,
        });
    }
}

/// The buffers of a band: the pixels of its rows, and their depths; and whether a mark wrote a
/// depth since they were last cleared (all of them nothing in front, else).
#[derive(Debug, Default)]
struct Band {
    pixels: Vec<Pixel>,
    depth: Vec<f32>,
    depth_written: bool,
    /// The samples at the edges of the pieces of the floor, read once for its tint and its lines.
    floor_kept: FloorKept,
}

impl Band {
    /// Buffers that hold `pixels` pixels; none for the samples of the floor, made the first time
    /// a tinted floor is drawn. Off the images: it allocates.
    fn with_capacity(pixels: usize) -> Self {
        Self {
            pixels: Vec::with_capacity(pixels),
            depth: Vec::with_capacity(pixels),
            depth_written: false,
            floor_kept: FloorKept::default(),
        }
    }

    /// Draws the band `band` of `split`: its ground (under the tint of the floor), then each mark
    /// of `sketch` that reaches it, in their order. Its buffers made to hold it first: they
    /// allocate only past their storage. Its depths are cleared only when a mark wrote one the
    /// image before: a band that holds the floor and the sky alone clears none.
    fn draw(&mut self, sketch: &Sketch, split: Split, band: usize) {
        // A zone of the profiler per band, on the thread that draws it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md §5).
        let _zone = t3dd_profiling::cpu_zone!("editor.view.band");
        let pixels = split.pixels();
        // The depths held are those of this image alone: past them, none is kept (the room is), so
        // that a clear never reaches past the view of the image.
        self.depth.truncate(pixels);
        if self.depth_written {
            self.depth.fill(FAR);
            self.depth_written = false;
        }
        if self.pixels.len() < pixels {
            self.pixels.resize(pixels, Pixel::default());
        }
        self.depth.resize(pixels, FAR);
        let (marks, floor) = sketch.of_band(band);
        // Room for the samples of a tinted floor, made when the view grows, as for its pixels:
        // never while the floor is drawn; none for a floor that is not tinted, which keeps none.
        if floor.is_some_and(FloorGrid::tinted) {
            self.floor_kept.make_room(split.floor_size());
        }
        let rows = split.band(band);
        let buffers = (
            &mut self.pixels[..],
            &mut self.depth[..],
            &mut self.floor_kept,
        );
        let mut target = Target::band(buffers, split.view, rows, 0);
        target.ground(floor);
        for mark in marks {
            self.depth_written |= mark.writes_depth();
            mark.draw(&mut target, floor);
        }
    }

    /// Lays its rows, those of the band `band` of `split`, into `canvas`, within its clip.
    fn lay(&self, canvas: &mut Canvas, split: Split, band: usize) {
        let view = split.view;
        let width = usize::try_from(view.w).unwrap_or(0);
        let (top, bottom) = split.band(band);
        for (row, at) in (top..bottom).zip((0..).map(|row: usize| row * width)) {
            let Some((left, line)) = canvas.span_mut(row, view.x, view.w) else {
                continue;
            };
            let skip = usize::try_from(left - view.x).unwrap_or(0) + at;
            if let Some(source) = self.pixels.get(skip..skip + line.len()) {
                line.copy_from_slice(source);
            }
        }
    }
}

/// A band to draw: the marks of the image, the split of the view, the number of the band and its
/// buffers.
struct Job {
    marks: Arc<Sketch>,
    split: Split,
    band: usize,
    buffers: Band,
}

/// A band handed back: its number and its buffers, drawn unless the drawing failed.
struct Done {
    band: usize,
    buffers: Band,
    drawn: bool,
    /// For the tests: the allocations made while the band was drawn by a helper, and whether that one
    /// was a task of the scheduler.
    #[cfg(test)]
    allocations: u64,
    #[cfg(test)]
    in_task: bool,
}

/// Where the bands of an image wait to be drawn, then to be laid, between the thread that composes and
/// its helpers: no lock, and room for every band.
struct Board {
    /// What a task names it by.
    id: u64,
    jobs: BoundedQueue<Job>,
    done: BoundedQueue<Done>,
    /// The thread that composes, woken at each band handed back.
    composer: Thread,
    /// Whether the view is gone: a thread that helps ends.
    closed: AtomicBool,
}

/// The board of the view, which the tasks that help read by its number: a task carries no reference.
/// One view is drawn at a time; a task that comes for another finds nothing to do, and the thread that
/// composes draws every band.
static BOARD: ArcSwapOption<Board> = ArcSwapOption::const_empty();

/// The number of the next board: zero is that of none.
static NEXT_BOARD: AtomicU64 = AtomicU64::new(1);

/// A task that helps to draw the view of the board its payload names.
static HELP: TaskKind = TaskKind {
    name: "editor.view.bands",
    run: help_in_task,
};

fn help_in_task(_: &TaskContext<'_>, TaskPayload([id, ..]): TaskPayload) {
    if let Some(board) = BOARD.load_full().filter(|board| board.id == id) {
        board.help(true);
    }
}

impl Board {
    /// Draws the bands that wait, one after another, each handed back to the thread that composes,
    /// woken; `in_task` tells the tests who draws. Returns once none waits.
    fn help(&self, in_task: bool) {
        while let Some(job) = self.jobs.pop() {
            self.draw(job, in_task);
        }
    }

    /// Draws `job` and hands it back to the thread that composes, woken.
    fn draw(&self, job: Job, in_task: bool) {
        let Job {
            marks,
            split,
            band,
            mut buffers,
        } = job;
        let mut draw =
            || catch_unwind(AssertUnwindSafe(|| buffers.draw(&marks, split, band))).is_ok();
        #[cfg(not(test))]
        let drawn = draw();
        // The tests count what a helper allocates while it draws, which the thread that composes
        // cannot see.
        #[cfg(test)]
        let (drawn, allocations) = {
            let mut drawn = false;
            let counted = allocation_counter::measure(|| drawn = draw());
            (drawn, counted.count_total)
        };
        #[cfg(not(test))]
        let _ = in_task;
        // The marks let go of before the band goes back: the thread that composes may then fill
        // them again once every band is back.
        drop(marks);
        let done = Done {
            band,
            buffers,
            drawn,
            #[cfg(test)]
            allocations,
            #[cfg(test)]
            in_task,
        };
        // Never full: it has room for every band.
        let _room = self.done.push(done);
        self.composer.unpark();
    }

    /// The work of a thread of the editor that helps: asleep until bands wait, or the view is gone.
    fn help_until_closed(&self) {
        // The first read of the theme by a thread takes its slot, an allocation: made as it starts,
        // since its first band may come many images later.
        drop(theme::chart());
        while !self.closed.load(Ordering::Acquire) {
            self.help(false);
            // Woken since the last look, it does not sleep.
            std::thread::park();
        }
    }
}

/// The view drawn in bands: the board, the bands, the marks of the image, and how the last image was
/// split.
pub(crate) struct Bands {
    board: Arc<Board>,
    /// The threads that draw, the one that composes among them.
    threads: usize,
    /// The threads of the editor that help where no scheduler does.
    helpers: Vec<JoinHandle<()>>,
    /// A band by its number; none while it is on the board.
    bands: Vec<Option<Band>>,
    marks: Arc<Sketch>,
    /// How the last image drawn was split; none before one, or after a failed one.
    split: Option<Split>,
    /// For the tests: the allocations the helpers made while they drew, and the bands tasks of the
    /// scheduler drew, all bands handed back.
    #[cfg(test)]
    pub(crate) worker_allocations: u64,
    #[cfg(test)]
    in_tasks: usize,
}

impl Bands {
    /// Bands for a view of at most `largest_pixels` pixels, drawn on `threads` threads, the
    /// composing one, which calls this, among them; `count` bands in all (no more threads than
    /// bands). The others are workers of the scheduler of the host; without one, threads started here.
    pub(crate) fn new(largest_pixels: usize, (threads, count): (usize, usize)) -> Self {
        let count = NonZeroUsize::new(count).unwrap_or(NonZeroUsize::MIN);
        let board = Arc::new(Board {
            id: NEXT_BOARD.fetch_add(1, Ordering::Relaxed),
            jobs: BoundedQueue::new(count),
            done: BoundedQueue::new(count),
            composer: std::thread::current(),
            closed: AtomicBool::new(false),
        });
        BOARD.store(Some(Arc::clone(&board)));
        let count = count.get();
        // Each band at most its share of the largest view, and a row more.
        let per_band =
            largest_pixels.div_ceil(count) + largest_pixels.isqrt() * crate::numbers::TWICE_USIZE;
        let mut bands = Self {
            board,
            threads: threads.clamp(1, count),
            helpers: Vec::new(),
            bands: (0..count)
                .map(|_| Some(Band::with_capacity(per_band)))
                .collect(),
            marks: Arc::new(Sketch::with_capacity(MARKS_RESERVED, count)),
            split: None,
            #[cfg(test)]
            worker_allocations: 0,
            #[cfg(test)]
            in_tasks: 0,
        };
        if !crate::answering::with_tasks(|tasks| tasks.is_some()) {
            bands.start_helpers();
        }
        bands
    }

    /// Starts the threads of the editor that help, once. One the system refuses is gone without: the
    /// others draw its share.
    fn start_helpers(&mut self) {
        if !self.helpers.is_empty() {
            return;
        }
        self.helpers.extend((1..self.threads).filter_map(|number| {
            let board = Arc::clone(&self.board);
            std::thread::Builder::new()
                .name(format!("view-band-{number}"))
                .spawn(move || board.help_until_closed())
                .ok()
        }));
    }

    /// Asks help for the bands that wait: a task for each helper, or the threads of the editor where
    /// there is no scheduler, or one that stopped, which starts them once. A scheduler that is full
    /// helps less for this image: the thread that composes draws what is left.
    fn ask_help(&mut self) {
        let payload = TaskPayload([self.board.id, 0, 0, 0]);
        let serves = crate::answering::with_tasks(|tasks| {
            tasks.is_some_and(|tasks| {
                (1..self.threads).all(|_| {
                    let posted = tasks.spawn_fixed(&HELP, payload, t3dd_tasks::Band::Frame);
                    !matches!(posted, Err(TaskError::Stopping))
                })
            })
        });
        if serves {
            return;
        }
        self.start_helpers();
        for helper in &self.helpers {
            helper.thread().unpark();
        }
    }

    /// How many bands the rows are cut into.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.bands.len()
    }

    /// The marks of the next image, of the view `view`, emptied, to be filled: each laid is dealt
    /// to the bands it reaches.
    pub(crate) fn sketch(&mut self, view: Rect) -> &mut Sketch {
        let split = Split::of(view, self.bands.len());
        // Every helper let go of them when it handed its bands back: no copy is made.
        let sketch = Arc::make_mut(&mut self.marks);
        sketch.start(split);
        sketch
    }

    /// Draws the marks of the last sketch into its bands and lays them into `canvas`. An error when a
    /// band could not be drawn, or nothing was sketched.
    pub(crate) fn draw(&mut self, canvas: &mut Canvas) -> Result<(), String> {
        let (split, out) = self.lay_out()?;
        self.ask_help();
        self.gather(canvas, split, out)
    }

    /// Puts every band of the last sketch on the board: how the view is split, and how many are out.
    fn lay_out(&mut self) -> Result<(Split, usize), String> {
        let Some(split) = self.marks.split else {
            return Err("no image of the view was sketched".to_owned());
        };
        self.split = None;
        let mut out = 0;
        for (band, held) in self.bands.iter_mut().enumerate() {
            let Some(buffers) = held.take() else {
                continue;
            };
            let job = Job {
                marks: Arc::clone(&self.marks),
                split,
                band,
                buffers,
            };
            match self.board.jobs.push(job) {
                Ok(()) => out += 1,
                Err(refused) => *held = Some(refused.buffers),
            }
        }
        Ok((split, out))
    }

    /// Lays the `out` bands of the board into `canvas`, each as it is handed back; while none is, draws
    /// one that waits; then waits for those a helper draws.
    fn gather(&mut self, canvas: &mut Canvas, split: Split, out: usize) -> Result<(), String> {
        let wait = Duration::from_millis(theme::chart().view_band_wait_ms);
        let mut drawn = out == split.count;
        let mut left = out;
        while left > 0 {
            if let Some(done) = self.board.done.pop() {
                left -= 1;
                drawn &= self.take_back(done, canvas, split);
            } else if let Some(mut job) = self.board.jobs.pop() {
                left -= 1;
                job.buffers.draw(&job.marks, split, job.band);
                job.buffers.lay(canvas, split, job.band);
                if let Some(slot) = self.bands.get_mut(job.band) {
                    *slot = Some(job.buffers);
                }
            } else {
                // Woken by each band handed back (`unpark`), or a short while in case the bands were
                // made on another thread. It allocates nothing, unlike the first wait on a channel.
                std::thread::park_timeout(wait);
            }
        }
        if !drawn {
            return Err("a band of the view could not be drawn".to_owned());
        }
        self.split = Some(split);
        Ok(())
    }

    /// Takes the band `done` back, laid into `canvas`; whether it was drawn.
    fn take_back(&mut self, done: Done, canvas: &mut Canvas, split: Split) -> bool {
        #[cfg(test)]
        {
            self.worker_allocations += done.allocations;
            self.in_tasks += usize::from(done.in_task);
        }
        if done.drawn {
            done.buffers.lay(canvas, split, done.band);
        }
        if let Some(slot) = self.bands.get_mut(done.band) {
            *slot = Some(done.buffers);
        }
        done.drawn
    }

    /// Lays the bands of the last image drawn into `canvas` again, where the view was, within its
    /// clip.
    pub(crate) fn lay(&self, canvas: &mut Canvas) {
        let Some(split) = self.split else {
            return;
        };
        for (band, buffers) in self.bands.iter().enumerate().take(split.count) {
            if let Some(buffers) = buffers {
                buffers.lay(canvas, split, band);
            }
        }
    }
}

impl Drop for Bands {
    /// The board let go of, unless another view took its place, and its threads ended.
    fn drop(&mut self) {
        let own = BOARD
            .load()
            .as_ref()
            .is_some_and(|board| board.id == self.board.id);
        if own {
            BOARD.store(None);
        }
        self.board.closed.store(true, Ordering::Release);
        for helper in self.helpers.drain(..) {
            helper.thread().unpark();
            // One that ended on a fault has nothing more to give back.
            let _ended = helper.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bands, Sketch, Split};
    use crate::engine_host::{EDITOR_PROGRAM, HostStart, HostWake, arguments};
    use crate::space::{Draw, FloorGrid, Mark, ScreenPoint};
    use crate::test_kit::{host_turn, until};
    use crate::ui::Rect;
    use t3dd_controls::canvas::{Canvas, rgb};

    /// A mark is no larger than a triangle and its colour, a tag and a word of room: the floor, a
    /// hundred bytes, is kept beside the marks, not in each.
    #[test]
    fn a_mark_is_as_small_as_a_triangle_the_floor_kept_beside_the_marks() {
        let triangle = std::mem::size_of::<([ScreenPoint; 3], t3dd_controls::canvas::Pixel)>();
        assert!(
            std::mem::size_of::<Mark>() <= triangle + std::mem::size_of::<u64>(),
            "a mark of {} bytes, a triangle of {triangle}",
            std::mem::size_of::<Mark>()
        );
        assert!(std::mem::size_of::<Mark>() < std::mem::size_of::<FloorGrid>());
    }

    /// Each band is dealt only the marks that reach its rows, in their order: none of a mark above
    /// or below the view, every band a mark crosses.
    #[test]
    fn each_band_is_dealt_only_the_marks_that_reach_it_in_their_order() {
        let view = Rect {
            x: 0,
            y: 20,
            w: 64,
            h: 100,
        };
        // Four bands of 25 rows: 20 to 45, 45 to 70, 70 to 95, 95 to 120.
        let split = Split::of(view, 4);
        let mut sketch = Sketch::with_capacity(8, 4);
        sketch.start(split);
        let at = |y: f32| ScreenPoint {
            x: 10.0,
            y,
            depth: 0.5,
        };
        let ink = rgb(1, 2, 3);
        // In the first band; across the second and the third; above the view; below it.
        sketch.fill_triangle(at(22.0), at(30.0), at(40.0), ink);
        sketch.fill_triangle(at(50.0), at(60.0), at(80.0), ink);
        sketch.fill_triangle(at(-40.0), at(-30.0), at(0.0), ink);
        sketch.fill_triangle(at(130.0), at(140.0), at(150.0), ink);
        sketch.plot(5, 100, 0.5, ink, 1);
        assert_eq!(sketch.by_band, [vec![0], vec![1], vec![1], vec![2]]);
        assert_eq!(sketch.marks.len(), 3, "the marks off the view are not kept");
    }

    /// The view of these tests.
    const VIEW: Rect = Rect {
        x: 0,
        y: 0,
        w: 32,
        h: 64,
    };

    /// Fixed (test): the bands of these tests, and the threads that draw them.
    const BANDS: usize = 8;
    const THREADS: usize = 3;

    fn canvas() -> Canvas {
        t3dd_controls::widgets::test_kit::canvas(32, 64)
    }

    /// Lays a triangle across every band as the marks of the next image of `bands`.
    fn sketched(bands: &mut Bands) {
        let at = |x: f32, y: f32| ScreenPoint { x, y, depth: 0.5 };
        let sketch = bands.sketch(VIEW);
        sketch.fill_triangle(at(1.0, 0.0), at(30.0, 0.0), at(16.0, 63.0), rgb(9, 8, 7));
    }

    /// The pixels of an image drawn by the thread that composes and its helpers.
    fn image(bands: &mut Bands) -> Canvas {
        let mut image = canvas();
        sketched(bands);
        if let Err(why) = bands.draw(&mut image) {
            panic!("{why}");
        }
        image
    }

    /// With a host, the bands are drawn by tasks of its scheduler, no thread made; once it stopped,
    /// threads of the editor help; the same pixels either way, and as drawn by one thread. Faults
    /// posed: no task posted → no band drawn while the thread that composes waits; the threads not
    /// started once the scheduler stopped → none helps.
    #[test]
    fn the_bands_are_drawn_by_tasks_of_the_scheduler_of_the_host() {
        let limit = t3dd_base::test_support::TEST_WAIT_LIMIT;
        // The join gives this thread the scheduler of the host.
        let mut turn = host_turn();
        let folder = turn.alone();
        let started = HostStart::begin(
            arguments(&folder.project(), &[], &folder.facts()),
            (limit, limit),
            &crate::engine_settings::FOLLOWED,
            (HostWake::new(), EDITOR_PROGRAM),
        );
        let (link, served) = started
            .join(limit)
            .unwrap_or_else(|absent| panic!("the host starts: {}", absent.why));
        let mut bands = Bands::new(32 * 64, (THREADS, BANDS));
        let mut by_tasks = canvas();
        sketched(&mut bands);
        let (split, out) = bands.lay_out().unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(out, BANDS);
        bands.ask_help();
        // This thread draws none meanwhile.
        let drawn = until(|| bands.board.done.len() == BANDS);
        assert!(drawn, "the tasks draw every band");
        assert_eq!(bands.gather(&mut by_tasks, split, out), Ok(()));
        assert_eq!(bands.in_tasks, BANDS);
        assert!(bands.helpers.is_empty(), "no thread of the editor");
        drop(served);
        assert!(link.stop_within(limit), "the host ends");
        let after = image(&mut bands);
        assert_eq!(bands.helpers.len(), THREADS - 1, "threads help instead");
        assert_eq!(bands.in_tasks, BANDS, "no task any more");
        let alone = image(&mut Bands::new(32 * 64, (1, BANDS)));
        for (y, x) in (0..64).flat_map(|y| (0..32).map(move |x| (y, x))) {
            let pixel = alone.pixel(x, y);
            assert_eq!(by_tasks.pixel(x, y), pixel, "drawn by tasks, at {x} {y}");
            assert_eq!(after.pixel(x, y), pixel, "drawn by threads, at {x} {y}");
        }
    }

    /// A band a helper hands back late is waited for with no allocation, the first time on a thread
    /// too. Fault posed: the wait on a channel of the standard library → three allocations.
    #[test]
    fn a_wait_for_a_band_handed_back_late_allocates_nothing_even_the_first_of_a_thread() {
        // A thread of its own, which never waited: as the thread that composes the first time a band
        // comes back late, on a machine under load.
        let waited = std::thread::spawn(|| {
            let mut bands = Bands::new(32 * 64, (1, 1));
            let mut image = canvas();
            sketched(&mut bands);
            let laid = bands.lay_out();
            let (split, out) = laid.unwrap_or_else(|why| panic!("{why}"));
            let job = bands.board.jobs.pop();
            let board = std::sync::Arc::clone(&bands.board);
            // Kept off the board until it is drawn: the thread that waits, woken meanwhile, would else
            // take it and draw it itself.
            let (waits, begun) = std::sync::mpsc::channel();
            let late = std::thread::spawn(move || {
                let _begun = begun.recv();
                std::thread::sleep(std::time::Duration::from_millis(30));
                if let Some(job) = job {
                    board.draw(job, false);
                }
            });
            // The values of the theme read once before, as by the image before.
            let _read = crate::theme::chart().view_band_wait_ms;
            let mut got = Err(String::new());
            let _told = waits.send(());
            let counted = allocation_counter::measure(|| {
                got = bands.gather(&mut image, split, out);
            });
            let _ = late.join();
            (got, counted.count_total)
        })
        .join();
        let Ok((got, allocations)) = waited else {
            panic!("the thread that waits");
        };
        assert_eq!(got, Ok(()));
        assert_eq!(allocations, 0, "the wait allocated");
    }
}
