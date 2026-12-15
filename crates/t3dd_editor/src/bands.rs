//! The view in space drawn on several cores. Its rows are cut into bands, dealt in turn to the
//! threads (the first band to the thread that composes the image, the next to the first worker, and
//! so on, round again), so that the sky above and the floor below are shared alike. Each band has
//! buffers of its own, the pixels and the depths of its rows, handed to the thread that draws it and
//! back by channel, never shared: no lock, and each band the same pixels as the view drawn whole.
//! The threads are started once, with the view, and woken at each image; the marks of the image are
//! read by all of them through one shared, counted reference, which each lets go of before it hands
//! a band back; each mark is dealt to the bands it reaches as it is laid, so that a band reads only
//! its own. The thread that composes the image draws its own bands and, between them and after,
//! lays each band handed back into the image, while the others still draw. The bands keep the last
//! image of the view: an image for the interface alone lays them again.

use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::thread::{JoinHandle, Thread};
use std::time::Duration;

use crate::space::{
    Draw, FAR, FloorGrid, FloorSample, Mark, ScreenPoint, Target, floor_samples_most,
};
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
/// empty), the band `band` drawn by the thread `band % threads`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Split {
    view: Rect,
    threads: usize,
    count: usize,
    rows: usize,
}

impl Split {
    /// The split of `view` into `count` bands among `threads` threads.
    fn of(view: Rect, threads: usize, count: usize) -> Self {
        let height = usize::try_from(view.h).unwrap_or(0);
        Self {
            view,
            threads: threads.max(1),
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

    /// The most samples of the floor a band reads at the edges of its pieces.
    fn floor_samples(&self) -> usize {
        floor_samples_most(self.rows, usize::try_from(self.view.w).unwrap_or(0))
    }

    /// The pixels the buffers of a band hold: its rows, as wide as the view.
    fn pixels(&self) -> usize {
        self.rows * usize::try_from(self.view.w).unwrap_or(0)
    }

    /// The number of the thread that draws the band `band`: 0 for the one that composes.
    fn thread(&self, band: usize) -> usize {
        band % self.threads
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
    floor_ends: Vec<FloorSample>,
}

impl Band {
    /// Buffers that hold `pixels` pixels and `samples` samples of the floor. Off the images: it
    /// allocates.
    fn with_capacity((pixels, samples): (usize, usize)) -> Self {
        Self {
            pixels: Vec::with_capacity(pixels),
            depth: Vec::with_capacity(pixels),
            depth_written: false,
            floor_ends: Vec::with_capacity(samples),
        }
    }

    /// Draws the band `band` of `split`: its ground (under the tint of the floor), then each mark
    /// of `sketch` that reaches it, in their order. Its buffers made to hold it first: they
    /// allocate only past their storage. Its depths are cleared only when a mark wrote one the
    /// image before: a band that holds the floor and the sky alone clears none.
    fn draw(&mut self, sketch: &Sketch, split: Split, band: usize) {
        // A zone of the profiler per band, on the thread that draws it (docs/design/editeur.md §5).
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
        // Room for the samples of the floor of the view, made when the view grows, as for its
        // pixels: never while the floor is drawn.
        let samples = split.floor_samples();
        if self.floor_ends.capacity() < samples {
            self.floor_ends.reserve(samples);
        }
        self.depth.resize(pixels, FAR);
        let rows = split.band(band);
        let buffers = (
            &mut self.pixels[..],
            &mut self.depth[..],
            &mut self.floor_ends,
        );
        let mut target = Target::band(buffers, split.view, rows, 0);
        let (marks, floor) = sketch.of_band(band);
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

/// What a worker is given to draw: the marks of the image, the split of the view, the number of a
/// band and its buffers.
struct Job {
    marks: Arc<Sketch>,
    split: Split,
    band: usize,
    buffers: Band,
}

/// What a worker hands back: the number of the band and its buffers, drawn unless it failed.
struct Done {
    band: usize,
    buffers: Band,
    drawn: bool,
    /// For the tests: the allocations the worker made while it drew the band.
    #[cfg(test)]
    allocations: u64,
}

/// A thread that draws bands, and the channel that wakes it.
struct Worker {
    jobs: SyncSender<Job>,
    thread: JoinHandle<()>,
}

/// Waits on `from` for what a thread hands back, then takes it; none once every thread that hands
/// back is gone. It never waits in the channel's own wait, whose first use on a thread (the first
/// time a band is late, as on a machine under load) makes that thread's context of waiting and a
/// place in the channel's list of those who wait, three small allocations in an image: it takes
/// what is there, else sleeps until the thread that hands back wakes it (`unpark`), or a short
/// while (`wait`, `editor.chart.view_band_wait_ms`) in case it was made on another thread. No
/// allocation.
fn wait_for<T>(from: &Receiver<T>, wait: Duration) -> Option<T> {
    loop {
        match from.try_recv() {
            Ok(back) => return Some(back),
            Err(TryRecvError::Empty) => std::thread::park_timeout(wait),
            Err(TryRecvError::Disconnected) => return None,
        }
    }
}

/// The work of a thread that draws bands: each band it is given, drawn and handed back to the
/// thread that composes (`composer`, woken), until the view is gone.
fn work(jobs: &Receiver<Job>, done: &SyncSender<Done>, composer: &Thread) {
    while let Ok(job) = jobs.recv() {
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
        // The tests count what the worker allocates while it draws, which the thread that composes
        // cannot see.
        #[cfg(test)]
        let (drawn, allocations) = {
            let mut drawn = false;
            let counted = allocation_counter::measure(|| drawn = draw());
            (drawn, counted.count_total)
        };
        // The marks let go of before the band goes back: the thread that composes may then fill
        // them again once every band is back.
        drop(marks);
        if done
            .send(Done {
                band,
                buffers,
                drawn,
                #[cfg(test)]
                allocations,
            })
            .is_err()
        {
            return;
        }
        composer.unpark();
    }
}

/// The view drawn in bands: the threads that draw beside the composing one, the bands, the marks of
/// the image, and how the last image was split.
pub(crate) struct Bands {
    workers: Vec<Worker>,
    done: Receiver<Done>,
    /// A band by its number; none while a worker holds it.
    bands: Vec<Option<Band>>,
    marks: Arc<Sketch>,
    /// How the last image drawn was split; none before one, or after a failed one.
    split: Option<Split>,
    /// For the tests: the allocations the workers made while they drew, all bands handed back.
    #[cfg(test)]
    pub(crate) worker_allocations: u64,
}

impl Bands {
    /// Bands for a view of at most `largest_pixels` pixels, drawn on `threads` threads, the
    /// composing one among them: the others are started here. A thread the system refuses is
    /// gone without: its bands are dealt to the others.
    /// `count` bands in all, dealt in turn to the threads (no more threads than bands).
    pub(crate) fn new(largest_pixels: usize, (threads, count): (usize, usize)) -> Self {
        let count = count.max(1);
        let threads = threads.clamp(1, count);
        let (done_sender, done) = sync_channel(count);
        // The thread that composes, the one that makes the bands: the workers wake it.
        let composer = std::thread::current();
        let workers = (1..threads)
            .filter_map(|number| {
                // Room for every band: were some threads refused, the bands are dealt over fewer,
                // and a hand never waits on a full queue.
                let (jobs, given) = sync_channel(count);
                let done = done_sender.clone();
                let composer = composer.clone();
                let thread = std::thread::Builder::new()
                    .name(format!("view-band-{number}"))
                    .spawn(move || work(&given, &done, &composer))
                    .ok()?;
                Some(Worker { jobs, thread })
            })
            .collect::<Vec<_>>();
        // Only the workers hold a way back: were they all gone, a wait for them would end.
        drop(done_sender);
        // Each band at most its share of the largest view, and a row more.
        let per_band =
            largest_pixels.div_ceil(count) + largest_pixels.isqrt() * crate::numbers::TWICE_USIZE;
        // Its samples of the floor, for rows about as many as the side of a band taken square.
        let samples = floor_samples_most(per_band.isqrt(), per_band.isqrt());
        Self {
            workers,
            done,
            bands: (0..count)
                .map(|_| Some(Band::with_capacity((per_band, samples))))
                .collect(),
            marks: Arc::new(Sketch::with_capacity(MARKS_RESERVED, count)),
            split: None,
            #[cfg(test)]
            worker_allocations: 0,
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
        let split = Split::of(view, self.workers.len() + 1, self.bands.len());
        // Every worker let go of them when it handed its bands back: no copy is made.
        let sketch = Arc::make_mut(&mut self.marks);
        sketch.start(split);
        sketch
    }

    /// Draws the marks of the last sketch into its bands and lays them into `canvas`: the bands of
    /// the workers sent to them, then those of this thread drawn here, each laid at once, and
    /// between two, each band handed back laid; then the rest, as they come back. An error when a
    /// band could not be drawn, or nothing was sketched.
    pub(crate) fn draw(&mut self, canvas: &mut Canvas) -> Result<(), String> {
        let Some(split) = self.marks.split else {
            return Err("no image of the view was sketched".to_owned());
        };
        self.split = None;
        let mut out = 0;
        let mut drawn = true;
        for band in 0..split.count {
            let Some(worker) = split
                .thread(band)
                .checked_sub(1)
                .and_then(|index| self.workers.get(index))
            else {
                continue;
            };
            let Some(buffers) = self.bands.get_mut(band).and_then(Option::take) else {
                drawn = false;
                continue;
            };
            let job = Job {
                marks: Arc::clone(&self.marks),
                split,
                band,
                buffers,
            };
            match worker.jobs.send(job) {
                Ok(()) => out += 1,
                // A worker gone: its band is drawn here.
                Err(refused) => {
                    let mut job = refused.0;
                    job.buffers.draw(&job.marks, split, band);
                    job.buffers.lay(canvas, split, band);
                    self.bands[band] = Some(job.buffers);
                }
            }
        }
        for band in (0..split.count).step_by(split.threads) {
            if let Some(own) = self.bands.get_mut(band).and_then(Option::as_mut) {
                own.draw(&self.marks, split, band);
                own.lay(canvas, split, band);
            }
            while let Ok(done) = self.done.try_recv() {
                out -= 1;
                drawn &= self.take_back(done, canvas, split);
            }
        }
        let wait = Duration::from_millis(theme::chart().view_band_wait_ms);
        for _ in 0..out {
            let Some(done) = wait_for(&self.done, wait) else {
                return Err("the threads that draw the view stopped".to_owned());
            };
            drawn &= self.take_back(done, canvas, split);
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
    /// Each worker's channel closed, so that it ends, then waited for.
    fn drop(&mut self) {
        for Worker { jobs, thread } in self.workers.drain(..) {
            drop(jobs);
            // A worker that ended on a fault has nothing more to give back.
            let _ended = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    use super::{Sketch, Split, wait_for};
    use crate::space::{Draw, FloorGrid, Mark, ScreenPoint};
    use crate::ui::Rect;
    use t3dd_controls::canvas::rgb;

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
        let split = Split::of(view, 1, 4);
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

    #[test]
    fn a_wait_for_a_band_handed_back_late_allocates_nothing_even_the_first_of_a_thread() {
        const WAIT: Duration = Duration::from_millis(1);
        // A thread of its own, which never waited on a channel: as the thread that composes the
        // first time a band comes back late, on a machine under load.
        let waited = std::thread::spawn(|| {
            let composer = std::thread::current();
            let (back, from) = sync_channel::<u32>(1);
            let late = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                let _ = back.send(7);
                composer.unpark();
            });
            let mut got = None;
            let counted = allocation_counter::measure(|| got = wait_for(&from, WAIT));
            let _ = late.join();
            (got, counted.count_total, wait_for(&from, WAIT))
        })
        .join();
        let Ok((got, allocations, after)) = waited else {
            panic!("the thread that waits");
        };
        assert_eq!(got, Some(7));
        assert_eq!(allocations, 0, "the wait allocated");
        assert_eq!(
            after, None,
            "none once every thread that hands back is gone"
        );
    }
}
