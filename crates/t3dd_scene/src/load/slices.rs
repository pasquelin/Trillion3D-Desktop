//! The blocks of one file read by several jobs (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md
//! §3.12, step 4): the file is cut into slices of `scene.load.chunk_bytes` bytes, a block never
//! cut, each read into a document of its own, its place kept so that any worker carries it on
//! from where another gave way. The loading takes the slices in the order of the file
//! (`Document::absorb`): the document is the same whatever the workers and their count.
//!
//! One job per slice, each posting the next as it starts: the jobs held at once are those the
//! workers run and one more, never one per slice of a large file. A block longer than
//! `scene.load.large_block_bytes` is a slice alone, read by a job the workers of service alone
//! take (`JobTraits::indivisible`): no frame worker holds a step that long. Once a post is
//! refused, the loading reads every slice itself. Without helpers at all, it reads the blocks
//! straight into its document, in their order.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_command::{JobPriority, JobStep};
use t3dd_ecs::FrozenTypes;
use t3dd_tasks::{JobSpawner, JobTraits, SteppedJob, TaskContext};

use crate::document::{Document, DocumentLimits, DocumentRead, DocumentReading};
use crate::format::syntax::position::LineCursor;
use crate::format::syntax::{Blocks, DocumentFormat, SceneText};
use crate::format::{ReadReport, RecordReader, SceneError};
use crate::migrate::MigrationRegistry;
use crate::settings::SceneLoadSettings;

/// How a loading shares the reading of its files between workers.
#[derive(Clone)]
pub struct DecodeSlices {
    /// The bytes of text one job reads (`scene.load.chunk_bytes`).
    pub chunk_bytes: u32,
    /// The size past which a block is read apart (`scene.load.large_block_bytes`).
    pub large_block_bytes: u32,
    /// What starts the jobs that help the loading.
    pub spawner: JobSpawner,
    /// The priority of these jobs: the one of the loading.
    pub priority: JobPriority,
}

impl DecodeSlices {
    /// The slices `settings` say, read by jobs `spawner` starts with the priority `priority`.
    pub fn from_settings(
        settings: &SceneLoadSettings,
        spawner: JobSpawner,
        priority: JobPriority,
    ) -> Self {
        Self {
            chunk_bytes: settings.chunk_bytes,
            large_block_bytes: settings.large_block_bytes,
            spawner,
            priority,
        }
    }
}

/// What the reading of every slice needs, shared by the jobs.
pub(crate) struct SliceInputs {
    pub(crate) text: Arc<SceneText>,
    pub(crate) blocks: Blocks,
    pub(crate) format: DocumentFormat,
    pub(crate) types: Arc<FrozenTypes>,
    pub(crate) migrations: Arc<MigrationRegistry>,
    pub(crate) limits: DocumentLimits,
}

impl SliceInputs {
    fn context(&self) -> DocumentRead<'_> {
        DocumentRead {
            types: &self.types,
            migrations: &self.migrations,
            limits: self.limits,
        }
    }
}

/// The reading of the loading, which takes the slices in the order of the file.
pub(crate) struct ReadingTo<'a> {
    pub(crate) document: &'a mut Document,
    pub(crate) reading: &'a mut DocumentReading,
    pub(crate) reader: &'a mut RecordReader,
    pub(crate) report: &'a mut ReadReport,
}

/// One slice: consecutive blocks of one file.
struct Slice {
    /// Its blocks, by their rank among those of the document.
    blocks: Range<usize>,
    /// Whether it is one block too long for a step of a frame worker.
    large: bool,
    /// The lines of its file, counted up to its start.
    lines: LineCursor,
    /// Whether nothing of it is left to read ahead. Out of the lock, so that a loading that leaves
    /// a block to its job asks without taking the lock from it.
    done: AtomicBool,
    state: Mutex<SliceState>,
}

/// Where the reading of a slice stands. Held by the one job that reads it now.
struct SliceState {
    /// The next block to read.
    next: usize,
    /// Whether a block was begun and never ended: the step that read it panicked.
    in_block: bool,
    /// What was read; `None` before the first block, and once the loading took it.
    read: Option<Box<SliceRead>>,
}

/// What a slice read.
struct SliceRead {
    document: Document,
    reading: DocumentReading,
    report: ReadReport,
    reader: RecordReader,
    /// Whether the loading takes it as it is; otherwise it reads its blocks again in order.
    alone: bool,
}

/// Where a slice stands after a call that reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Decoded {
    /// No slice of that rank: the file is read.
    Past,
    /// Every block of it is read.
    Done,
    /// It gave way between two blocks.
    Yielded,
    /// Another job reads it now, or will.
    Elsewhere,
}

/// The slices of one file.
pub(crate) struct Slices {
    inputs: SliceInputs,
    slices: Vec<Slice>,
    /// What starts the helpers; `None` when the loading reads alone.
    helpers: Option<(JobSpawner, JobPriority)>,
    /// The next slice to look at for a helper, among those of blocks of any length.
    next: AtomicUsize,
    /// The next slice to look at for a helper, among the large blocks.
    next_large: AtomicUsize,
    /// Whether the large blocks have no job any more: the loading reads them itself.
    large_left: AtomicBool,
    /// Whether the loading ended: the helpers stop at their next block.
    stopped: AtomicBool,
}

impl Slices {
    /// Cuts the blocks of `inputs` into slices as `how` says — one slice for all when it says
    /// nothing — and starts the first helpers. The lines of the file are counted here, once.
    pub(crate) fn start(inputs: SliceInputs, how: Option<&DecodeSlices>) -> Arc<Self> {
        let (bytes, helpers) = how.map_or(((u32::MAX, u32::MAX), None), |how| {
            (
                (how.chunk_bytes, how.large_block_bytes),
                Some((how.spawner.clone(), how.priority)),
            )
        });
        let this = Arc::new(Self::cut(inputs, bytes, helpers));
        if how.is_none() {
            // Nobody reads ahead: each slice is read in its place, once, and nothing is moved
            // from one document to another.
            for slice in &this.slices {
                slice.done.store(true, Ordering::Release);
            }
        }
        this.post_next(false);
        this.post_next(true);
        this
    }

    /// The slices of the blocks of `inputs`, of at most `chunk` bytes, the blocks longer than
    /// `large` each alone in its own; none begun, and no helper started.
    fn cut(
        inputs: SliceInputs,
        (chunk, large): (u32, u32),
        helpers: Option<(JobSpawner, JobPriority)>,
    ) -> Self {
        let slices = cut_slices(&inputs, chunk as usize, large as usize);
        Self {
            inputs,
            slices,
            // The loading begins the first slice itself.
            next: AtomicUsize::new(1),
            next_large: AtomicUsize::new(0),
            large_left: AtomicBool::new(helpers.is_none()),
            stopped: AtomicBool::new(false),
            helpers,
        }
    }

    /// Starts the helper of the next slice without one, among the `large` ones or the others.
    fn post_next(self: &Arc<Self>, large: bool) {
        let Some((spawner, priority)) = &self.helpers else {
            return;
        };
        let next = if large { &self.next_large } else { &self.next };
        // Relaxed: the number alone is shared, the slice has its own lock.
        let at = loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            match self.slices.get(at) {
                None => return,
                Some(slice) if slice.large == large => break at,
                Some(_) => {}
            }
        };
        let traits = JobTraits {
            priority: *priority,
            blocking: false,
            indivisible: large,
            preparation: false,
        };
        let job = SliceJob {
            slices: Arc::clone(self),
            at,
            large,
            started: false,
            ended: false,
        };
        // Refused, it is dropped: the loading reads what no job reads (`SliceJob::drop`).
        let _refused = spawner.spawn_job(Box::new(job), traits);
    }

    /// Ends the help: the jobs still there end at their next block.
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    /// Carries on the slice `at` for the loading, which takes the slices in their order: read
    /// here when no other job reads it, looking at `yields` after each block. With `leaves_large`
    /// (`TaskContext::leaves_long_steps`), a large block is left to its job while it has one.
    pub(crate) fn carry_on(
        &self,
        at: usize,
        leaves_large: bool,
        yields: &mut dyn FnMut() -> bool,
    ) -> Decoded {
        let Some(slice) = self.slices.get(at) else {
            return Decoded::Past;
        };
        // Before the lock: its job ends when it finds the lock taken, and nobody would read it.
        if slice.large
            && leaves_large
            && !slice.done.load(Ordering::Acquire)
            && !self.large_left.load(Ordering::Acquire)
        {
            return Decoded::Elsewhere;
        }
        let Some(mut state) = slice.state.try_locked() else {
            return Decoded::Elsewhere;
        };
        self.read(slice, &mut state, yields)
    }

    /// Takes into the reading `to` of the loading what the slice `at` read, once it is done:
    /// `false` when the slice is to be read in its place (`read_in_place`), because the blocks
    /// before it change what it says.
    ///
    /// # Errors
    ///
    /// Those of `Document::absorb`: the reading stops.
    pub(crate) fn take_into(&self, at: usize, to: &mut ReadingTo<'_>) -> Result<bool, SceneError> {
        let Some(slice) = self.slices.get(at) else {
            return Ok(true);
        };
        let Some(mut read) = slice.state.locked().read.take() else {
            return Ok(false);
        };
        let taken = read.alone
            && !to.reader.reads_into_next()
            && to.document.absorb(
                (&mut read.document, &mut read.reading),
                to.reading,
                &self.inputs.types,
            )?;
        if taken {
            to.report.absorb(&read.report);
        }
        Ok(taken)
    }

    /// Reads the block `next` of the slice `at` into the reading `to` of the loading, after all
    /// the blocks before it: whether there was one.
    ///
    /// # Errors
    ///
    /// Those of `Document::read_blocks`: the reading stops.
    pub(crate) fn read_in_place(
        &self,
        at: usize,
        next: usize,
        to: &mut ReadingTo<'_>,
    ) -> Result<bool, SceneError> {
        let blocks = self
            .slices
            .get(at)
            .and_then(|slice| self.inputs.blocks.objects.get(slice.blocks.clone()))
            .unwrap_or_default();
        let Some(block) = blocks.get(next..=next) else {
            return Ok(false);
        };
        let inputs = &self.inputs;
        to.document.read_blocks(
            (&inputs.text, block, inputs.format),
            to.reading,
            &inputs.context(),
            (&mut *to.reader, &mut *to.report),
        )?;
        Ok(true)
    }

    /// Reads the blocks of `slice` from where `state` stands, one at a time.
    fn read(
        &self,
        slice: &Slice,
        state: &mut SliceState,
        yields: &mut dyn FnMut() -> bool,
    ) -> Decoded {
        if slice.done.load(Ordering::Acquire) {
            return Decoded::Done;
        }
        if state.in_block {
            // A step that panicked left the block half read: the slice begins again.
            *state = SliceState::new(slice);
        }
        let inputs = &self.inputs;
        let context = inputs.context();
        let read = state
            .read
            .get_or_insert_with(|| Box::new(SliceRead::new(slice, inputs.text.shards.len())));
        while state.next < slice.blocks.end {
            let block = inputs.blocks.objects.get(state.next..=state.next);
            state.in_block = true;
            let outcome = read.document.read_blocks(
                (&inputs.text, block.unwrap_or_default(), inputs.format),
                &mut read.reading,
                &context,
                (&mut read.reader, &mut read.report),
            );
            state.in_block = false;
            state.next += 1;
            if outcome.is_err() {
                // The loading meets the fault in its turn, as a reading in one piece does.
                slice.done.store(true, Ordering::Release);
                return Decoded::Done;
            }
            if state.next < slice.blocks.end && yields() {
                return Decoded::Yielded;
            }
        }
        read.alone = read.document.stands_alone(&read.reading) && !read.reader.reads_into_next();
        slice.done.store(true, Ordering::Release);
        Decoded::Done
    }
}

impl SliceState {
    /// A slice not begun.
    fn new(slice: &Slice) -> Self {
        Self::at(slice.blocks.start)
    }

    /// A slice not begun, whose first block is `next`.
    fn at(next: usize) -> Self {
        Self {
            next,
            in_block: false,
            read: None,
        }
    }
}

impl SliceRead {
    /// Nothing read yet of `slice`, of a document of `shards` shard files.
    fn new(slice: &Slice, shards: usize) -> Self {
        Self {
            document: Document::new(),
            reading: DocumentReading::of_slice(shards),
            report: ReadReport::new(),
            reader: RecordReader::of_slice(slice.lines),
            alone: false,
        }
    }
}

/// Cuts the blocks of `inputs` into slices of at most `chunk` bytes, none over two files; a block
/// longer than `large` bytes alone in its own.
fn cut_slices(inputs: &SliceInputs, chunk: usize, large: usize) -> Vec<Slice> {
    let (text, objects) = (&*inputs.text, &inputs.blocks.objects);
    let mut slices = Vec::new();
    let mut lines = LineCursor::new();
    let mut rest = objects.iter().enumerate().peekable();
    while let Some((start, first)) = rest.next() {
        let shard = text.shard_at(first.start);
        let is_large = first.len() > large;
        let (mut end, mut bytes) = (start + 1, first.len());
        while !is_large
            && let Some((_, block)) = rest.next_if(|(_, block)| {
                block.len() <= large
                    && bytes.saturating_add(block.len()) <= chunk
                    && text.shard_at(block.start) == shard
            })
        {
            bytes = bytes.saturating_add(block.len());
            end += 1;
        }
        // The lines are those of its own file, as the reader counts them.
        let file = match shard {
            Some(shard) => text.shard_range(shard),
            None => 0..text.shards.first().copied().unwrap_or(text.text.len()),
        };
        let offset = first.start.saturating_sub(file.start);
        lines.advance(text.text.get(file).unwrap_or_default(), offset);
        slices.push(Slice {
            blocks: start..end,
            large: is_large,
            lines,
            done: AtomicBool::new(false),
            state: Mutex::new(SliceState::at(start)),
        });
    }
    slices
}

/// The reading of one slice by a helper of the loading.
struct SliceJob {
    slices: Arc<Slices>,
    at: usize,
    large: bool,
    started: bool,
    ended: bool,
}

impl SliceJob {
    /// One step: the next helper posted first, then the blocks of the slice until `yields`.
    /// Whether the job ended: its slice read, or carried on by the loading.
    fn advance(&mut self, yields: &mut dyn FnMut() -> bool) -> bool {
        if !self.started {
            self.started = true;
            self.slices.post_next(self.large);
        }
        let slices = &*self.slices;
        let decoded = slices.slices.get(self.at).map(|slice| {
            let mut state = slice.state.try_locked()?;
            Some(slices.read(slice, &mut state, yields))
        });
        self.ended = !matches!(decoded, Some(Some(Decoded::Yielded)));
        self.ended
    }
}

impl SteppedJob for SliceJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        let stopped = Arc::clone(&self.slices);
        let stops = || stopped.stopped.load(Ordering::Acquire);
        if ctx.is_cancelled() || stops() {
            return JobStep::Done;
        }
        if self.advance(&mut || ctx.should_yield() || stops()) {
            JobStep::Done
        } else {
            JobStep::Continue
        }
    }

    fn name(&self) -> &'static str {
        "scene.load.slice"
    }
}

impl Drop for SliceJob {
    /// A job of a large block that ends before its slice is read — refused, cancelled, stopped,
    /// in fault — leaves the large blocks to the loading.
    fn drop(&mut self) {
        if self.large && !self.ended {
            self.slices.large_left.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

    use super::*;
    use crate::document::{DocumentWriter, things};
    use crate::format::syntax::cut_scene_text;

    /// Fixed (structure): no block of the tests is that long.
    const NONE_LARGE: u32 = u32::MAX;

    /// What the slices of `text` read, its blocks cut.
    fn inputs_of(text: SceneText) -> Outcome<SliceInputs> {
        let mut blocks = Blocks::new();
        cut_scene_text(&text, &mut blocks);
        Ok(SliceInputs {
            text: Arc::new(text),
            blocks,
            format: DocumentFormat::parse("t3dd.scene.v1").ok_or("the format")?,
            types: Arc::new(things()?),
            migrations: Arc::new(MigrationRegistry::new()),
            limits: DocumentLimits::default(),
        })
    }

    /// A document read by slices of `bytes`, the large blocks left to the loading: its text
    /// written back, its report, and how many of its slices were read in their place.
    fn sliced(text: &SceneText, bytes: (u32, u32)) -> Outcome<(String, String, usize)> {
        let inputs = inputs_of(text.clone())?;
        let (types, migrations) = (Arc::clone(&inputs.types), Arc::clone(&inputs.migrations));
        let (mut document, mut reading) = (Document::new(), DocumentReading::new());
        let (mut reader, mut report) = (RecordReader::new(), ReadReport::new());
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        document.begin_reading(
            (text, &inputs.blocks),
            &mut reading,
            &context,
            (&mut reader, &mut report),
        )?;
        let slices = Slices::cut(inputs, bytes, None);
        // Every slice read before the first is taken, the last one first: as helpers could.
        for at in (0..slices.slices.len()).rev() {
            assert_eq!(slices.carry_on(at, true, &mut || false), Decoded::Done);
        }
        let mut in_place = 0;
        for at in 0..slices.slices.len() {
            let mut to = ReadingTo {
                document: &mut document,
                reading: &mut reading,
                reader: &mut reader,
                report: &mut report,
            };
            if slices.take_into(at, &mut to)? {
                continue;
            }
            in_place += 1;
            let mut next = 0;
            while slices.read_in_place(at, next, &mut to)? {
                next += 1;
            }
        }
        document.finish_reading(&mut reading, &context, &mut report)?;
        let (written, said) = written(&document, &report)?;
        Ok((written, said, in_place))
    }

    /// `document` written back, and its identities and `report` as one text.
    fn written(document: &Document, report: &ReadReport) -> Outcome<(String, String)> {
        let mut out = String::new();
        DocumentWriter::new().write_text(document, &mut out)?;
        let remarks: Vec<_> = report
            .remarks
            .list()
            .iter()
            .map(|remark| (remark.code, remark.spot, report.remarks.subject(remark)))
            .collect();
        let counts = (report.objects, report.components, report.kept);
        Ok((out, format!("{counts:?} {:?} {remarks:#?}", report.filled)))
    }

    /// The document `text` read in one piece, as `sliced` says it.
    fn in_one_piece(text: &SceneText) -> Outcome<(String, String)> {
        let (types, migrations) = (things()?, MigrationRegistry::new());
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        let (mut document, mut report) = (Document::new(), ReadReport::new());
        document.read_scene_text(text, &context, &mut RecordReader::new(), &mut report)?;
        written(&document, &report)
    }

    /// A file with all that a block may carry: a component, references to objects before and
    /// after it, metadata, comments, a key of source, a component the code does not know, a
    /// field it does not know, an order out of its place, an identity twice, a block that cannot
    /// be read with the comments under it, a last table and last comments.
    const EVERYTHING: &str = r#"format = "t3dd.scene.v1"
id = "dddd000000000000-0000000000000001"

# Above the floor.
[[object]]
id = "dddd000000000000-0000000000000010"
name = "Floor"
order = "a1"
source_key = "floor-1"

[object."test.thing@1"]
level = 1 # a level
unheard = 3

[object."test.pointer@1"]
target = "dddd000000000000-0000000000000012"

[[object]]
id = "dddd000000000000-0000000000000011"
parent = "dddd000000000000-0000000000000012"
order = "a0"

[object.meta]
owner = "studio"

[object."test.nowhere@3"]
kept = true

[[object]]
id = "dddd000000000000-0000000000000012"
name = ""
order = "a0"

[object."test.pointer@1"]
target = "dddd000000000000-0000000000000010"

[[object]]
id = "dddd000000000000-0000000000000011"
name = "twice"

[[object]]
id = = broken
# Under the broken block.

[[object]]
id = "dddd000000000000-0000000000000013"
order = "a2"

[object."test.thing@1"]
level = "no number"

[[object]]
id = "dddd000000000000-0000000000000014"
order = "a3"

[object."test.pointer@1"]
target = "dddd000000000000-00000000000000ff"

# The end of the file.
"#;

    /// Whatever the size of the slices, the document and what the reading says are those of a
    /// reading in one piece.
    #[test]
    fn slices_give_the_document_of_a_reading_in_one_piece() -> Outcome {
        let text = SceneText::from(EVERYTHING.to_owned());
        let whole = in_one_piece(&text)?;
        for bytes in [1, 200, 400, u32::MAX] {
            let (written, said, _) = sliced(&text, (bytes, NONE_LARGE))?;
            assert_eq!((&written, &said), (&whole.0, &whole.1), "{bytes} bytes");
        }
        // The blocks that depend on none before them are taken, never read twice.
        let (_, _, in_place) = sliced(&text, (1, NONE_LARGE))?;
        assert!((1..=4).contains(&in_place), "{in_place} read in place");
        Ok(())
    }

    /// The files of the shards of a document are each cut alone, and read as in one piece.
    #[test]
    fn slices_never_hold_two_shard_files() -> Outcome {
        let head = "format = \"t3dd.scene.v1\"\nid = \"dddd000000000000-0000000000000001\"\n";
        let object = |low: u32| {
            format!("\n[[object]]\nid = \"dddd000000000000-{low:016x}\"\norder = \"a0\"\n")
        };
        let files = [
            [object(0x20), object(0x21)].concat(),
            format!("# first\n{}{}", object(0x22), object(0x23)),
            String::from("# nothing but this\n"),
        ];
        let (mut text, mut shards) = (head.to_owned(), Vec::new());
        for file in &files {
            shards.push(text.len());
            text.push_str(file);
        }
        let text = SceneText { text, shards };
        let whole = in_one_piece(&text)?;
        for bytes in [1, u32::MAX] {
            let (written, said, _) = sliced(&text, (bytes, NONE_LARGE))?;
            assert_eq!((&written, &said), (&whole.0, &whole.1), "{bytes} bytes");
        }
        Ok(())
    }

    /// A step reads one block when the scheduler asks to yield, whatever the slice; the next
    /// one goes on from there. A block longer than the bound is a slice alone, which the loading
    /// leaves to the workers of service while they have its job.
    #[test]
    fn decode_steps_yield_between_blocks() -> Outcome {
        let object = |low: u32, name: &str| {
            format!("\n[[object]]\nid = \"dddd000000000000-{low:016x}\"\nname = \"{name}\"\n")
        };
        let long = "long ".repeat(100);
        let text = SceneText::from(format!(
            "format = \"t3dd.scene.v1\"\n{}{}{}{}{}",
            object(1, "a"),
            object(2, "b"),
            object(3, "c"),
            object(4, &long),
            object(5, "d"),
        ));
        let inputs = || inputs_of(text.clone());
        let slices = Slices::cut(inputs()?, (u32::MAX, 200), None);
        let cut: Vec<_> = slices
            .slices
            .iter()
            .map(|slice| (slice.blocks.clone(), slice.large))
            .collect();
        assert_eq!(cut, [(0..3, false), (3..4, true), (4..5, false)]);
        let mut asked = 0;
        let steps: Vec<Decoded> = (0..3)
            .map(|_| {
                slices.carry_on(0, true, &mut || {
                    asked += 1;
                    true
                })
            })
            .collect();
        assert_eq!(steps, [Decoded::Yielded, Decoded::Yielded, Decoded::Done]);
        assert_eq!(asked, 2, "asked between two blocks, once");
        // Its job lives: a frame worker waits for it; then the job is gone: it reads it itself.
        slices.large_left.store(false, Ordering::Release);
        assert_eq!(slices.carry_on(1, true, &mut || false), Decoded::Elsewhere);
        slices.large_left.store(true, Ordering::Release);
        assert_eq!(slices.carry_on(1, true, &mut || false), Decoded::Done);
        assert_eq!(slices.carry_on(3, true, &mut || false), Decoded::Past);
        // A worker of service never waits for it, its job alive or not: it would take the loading
        // again and again before the step the loading waits for.
        let slices = Slices::cut(inputs()?, (u32::MAX, 200), None);
        slices.large_left.store(false, Ordering::Release);
        assert_eq!(slices.carry_on(1, false, &mut || false), Decoded::Done);
        Ok(())
    }

    /// A frame worker that waits for a large block never takes its lock: the job of the block, which
    /// ends when it finds the lock taken, would leave it unread, and the loading waiting for ever.
    #[test]
    fn a_waiting_loading_never_turns_the_job_of_a_large_block_away() -> Outcome {
        /// Fixed (structure): as many meetings of the job and the loading as blocks.
        const MEETINGS: u32 = 1_000;
        let mut text = String::from("format = \"t3dd.scene.v1\"\n");
        for low in 1..=MEETINGS {
            text += &format!("\n[[object]]\nid = \"dddd000000000000-{low:016x}\"\n");
        }
        let inputs = inputs_of(SceneText::from(text))?;
        // Every block is a large one, its job alive.
        let slices = Arc::new(Slices::cut(inputs, (u32::MAX, 1), None));
        slices.large_left.store(false, Ordering::Release);
        let (current, over) = (AtomicUsize::new(0), AtomicBool::new(false));
        let unread = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !over.load(Ordering::Acquire) {
                    slices.carry_on(current.load(Ordering::Acquire), true, &mut || false);
                }
            });
            let unread = (0..slices.slices.len())
                .filter(|&at| {
                    current.store(at, Ordering::Release);
                    let mut job = SliceJob {
                        slices: Arc::clone(&slices),
                        at,
                        large: true,
                        started: false,
                        ended: false,
                    };
                    job.advance(&mut || false);
                    slices.slices[at].state.locked().read.is_none()
                })
                .count();
            over.store(true, Ordering::Release);
            unread
        });
        assert_eq!(slices.slices.len(), MEETINGS as usize);
        assert_eq!(unread, 0, "blocks left by their job, which nobody reads");
        Ok(())
    }

    /// A loading without helpers reads nothing ahead: each slice is given as done, and read in
    /// its place, straight into the document.
    #[test]
    fn a_loading_without_helpers_reads_each_block_once_in_its_place() -> Outcome {
        let inputs = inputs_of(SceneText::from(EVERYTHING.to_owned()))?;
        let (types, migrations) = (Arc::clone(&inputs.types), Arc::clone(&inputs.migrations));
        let (mut document, mut reading) = (Document::new(), DocumentReading::new());
        let (mut reader, mut report) = (RecordReader::new(), ReadReport::new());
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        document.begin_reading(
            (&inputs.text, &inputs.blocks),
            &mut reading,
            &context,
            (&mut reader, &mut report),
        )?;
        let slices = Slices::start(inputs, None);
        assert_eq!(slices.carry_on(0, true, &mut || false), Decoded::Done);
        let mut to = ReadingTo {
            document: &mut document,
            reading: &mut reading,
            reader: &mut reader,
            report: &mut report,
        };
        let held = |slice: &Slice| slice.state.locked().read.is_some();
        assert!(!slices.slices.iter().any(held), "read apart, then moved");
        assert!(!slices.take_into(0, &mut to)?);
        let mut next = 0;
        while slices.read_in_place(0, next, &mut to)? {
            next += 1;
        }
        assert_eq!(slices.carry_on(1, true, &mut || false), Decoded::Past);
        document.finish_reading(&mut reading, &context, &mut report)?;
        let whole = in_one_piece(&SceneText::from(EVERYTHING.to_owned()))?;
        assert_eq!(written(&document, &report)?, whole);
        Ok(())
    }
}
