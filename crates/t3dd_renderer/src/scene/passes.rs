//! The section of the scene, once in the contribution of an output: the arrays that changed sent,
//! then the placements of the steps written over the last state of the instances
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.6,
//! R2.11 to R2.20).
//!
//! Where the memory is shared, `scene_apply` reads the records in the upload ring; elsewhere
//! `scene_upload` copies them to a buffer of the card first. One shader for both.

use std::sync::Arc;

use t3dd_base::ErrorCode;
use t3dd_frame::publish::TRANSFORM_RECORD_BYTES;
use t3dd_gpu::{
    AccessMask, BufferCopy, BufferId, BufferRange, PassRecorder, PipelineId, StageMask, SyncCut,
    codes::UPLOAD_FULL,
};
use t3dd_render_graph::{
    BufferRead, BufferReadWrite, CurrentTextures, DeclaredBuffer, DeclaredBufferDesc,
    DeclaredResource, ImageFacts, ImportedBuffer, OutputOutcome, PassContext, PassRecord,
    PassSetBuilder, ReadStage, RecordFault, Stamp, Use, UseToken,
};

use crate::codes::{SCENE_NOT_ARRIVED, SCENE_NOT_THERE, SCENE_REPLACED};
use crate::scene::array::CardArray;
use crate::scene::at;
use crate::scene::card::Generation;
use crate::scene::intake::ImagesMade;
use crate::scene::lot::{ImageLot, PARTS, SceneLink};
use crate::scene::step_records::StepUnit;
use crate::shaders::generated::{PlacementMove, SceneApplyPush};
use crate::view::passes::{begin, fault, grid, names, of_rank, stamp_of};

/// Fixed (format): the records a group of `apply_moves` and `apply_steps` writes.
const GROUP_RECORDS: u32 = 64;
/// Fixed (format): the bytes of a word of a shader.
const WORD_BYTES: u32 = 4;

/// What a write of a dispatch waits for before the next one reads or writes the same places.
const AFTER_WRITES: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COMPUTE,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// The pipelines of the section of the scene, made at the loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenePipelines {
    /// `apply_moves`.
    pub apply_moves: PipelineId,
    /// `apply_steps`.
    pub apply_steps: PipelineId,
}

/// What the section of a scene is declared with. Another one asks a new contribution, off the
/// image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneShape {
    /// The rank of the world among those its output shows.
    pub world: u32,
    /// Whether the memory of the card is the processor's (`gpu.unified_memory`).
    pub unified: bool,
    /// The records of placement an image may apply.
    pub step_records: u32,
    /// `render.scene.upload_unit_slots`.
    pub unit_records: u32,
}

impl SceneShape {
    /// The units an image may hold, at least one.
    fn units(&self) -> u32 {
        self.step_records.div_ceil(self.unit_records.max(1)).max(1)
    }
}

/// The part of `units` the items `items` of a pass that declares `most` of them take: contiguous,
/// each unit in one part whatever their count.
fn share(items: &core::ops::Range<u32>, most: u32, units: &[StepUnit]) -> core::ops::Range<usize> {
    let count = t3dd_base::saturated_u64(units.len());
    let of = |item: u32| {
        let first = count * u64::from(item.min(most)) / u64::from(most.max(1));
        at(t3dd_base::saturated_u32_of(first))
    };
    of(items.start)..of(items.end)
}

/// The refusal of a code of the render.
fn refusal(code: ErrorCode) -> RecordFault {
    RecordFault { code }
}

/// Which contribution of its output a pass belongs to.
struct Rank {
    /// The images of the output, which count the contributions given.
    images: Arc<ImagesMade>,
    /// Its number, from one.
    own: u64,
    /// Whether the form that follows is refused.
    outcome: OutputOutcome,
}

impl Rank {
    /// The one being declared, which follows those given.
    fn next(images: &Arc<ImagesMade>, outcome: &OutputOutcome) -> Self {
        Self {
            images: Arc::clone(images),
            own: images.given().saturating_add(1),
            outcome: outcome.clone(),
        }
    }

    /// Whether the fault `code` counts against the graph. Not arrays the card does not have yet:
    /// the next head that reaches the scene sends them. Nor a lot the point of service settles at this
    /// instant: the next image finds it. Nor arrays newer than the graph while the
    /// contribution that knows them, given, is on its way, however long it compiles. Without one,
    /// or once it is refused, only a blame ends it. Nor an upload ring without room, even one that grows
    /// no more: the next image sends less, and when others hold it full, the image before stays, all is
    /// kept, until they give some back. The render graph counts that one against a new graph all the same,
    /// once the scene sends the least it can: the graph before then draws again.
    fn blames(&self, code: ErrorCode) -> bool {
        let followed = self.images.given() > self.own && !self.outcome.next_form_refused();
        code != SCENE_NOT_ARRIVED
            && code != SCENE_NOT_THERE
            && code != UPLOAD_FULL
            && !(code == SCENE_REPLACED && followed)
    }
}

/// Reads the lot of the image, which must be written for arrays the pass of `generation` knows: a
/// contribution declared with older ones, or with a buffer of `room` records the image passes, shows
/// the image before, until the graph takes the one that follows, or until an image applies no more
/// records than the buffer holds. The lot stays: nothing is lost.
fn with_lot(
    link: &SceneLink,
    generation: u64,
    room: Option<u32>,
    work: impl FnOnce(&ImageLot) -> Result<(), RecordFault>,
) -> Result<(), RecordFault> {
    let done = link.lots.read(|lot| {
        if let Some(room) = room.filter(|room| lot.window().len() > at(*room)) {
            link.note_short(room);
            return Err(refusal(SCENE_REPLACED));
        }
        if lot.generation > generation {
            return Err(refusal(SCENE_REPLACED));
        }
        work(lot)
    });
    done.unwrap_or(Err(refusal(SCENE_NOT_THERE)))
}

/// Counts `bytes` bytes sent by an image of the output of `images`.
fn note_sent((link, images): (&SceneLink, &ImagesMade), bytes: u64) {
    link.note_sent(bytes);
    images.note_sent(bytes);
}

/// `parts` put one after the other in the upload ring, counted in `counts`. Refused when it has no room left, and the image
/// is given up: without a move, or with a part of the records only, an instance would show where
/// another one was. The next image sends less.
fn put_in_ring(
    recorder: &mut PassRecorder<'_>,
    counts: (&SceneLink, &ImagesMade),
    [first, rest]: [&[u8]; PARTS],
) -> Result<BufferRange, RecordFault> {
    let bytes = first.len() + rest.len();
    let mut written = Ok(());
    let range = recorder
        .upload(bytes, &mut |ring| {
            written = ring
                .write(0, first)
                .and_then(|()| ring.write(first.len(), rest));
        })
        .map_err(fault)?;
    written.map_err(fault)?;
    note_sent(counts, t3dd_base::saturated_u64(bytes));
    Ok(range)
}

/// The records `parts` of a unit copied to the byte `to_offset` of `to`.
fn send_unit(
    recorder: &mut PassRecorder<'_>,
    counts: (&SceneLink, &ImagesMade),
    parts: [&[u8]; PARTS],
    (to, to_offset): (BufferId, u64),
) -> Result<(), RecordFault> {
    let from = put_in_ring(recorder, counts, parts)?;
    recorder.copy_buffer(&BufferCopy {
        from,
        to,
        to_offset,
    });
    Ok(())
}

/// The arrays sent, by differences; where the memory is not shared, the records of the steps too.
struct UploadPass {
    link: Arc<SceneLink>,
    rank: Rank,
    generation: Arc<Generation>,
    arrays: Box<[Arc<CardArray>]>,
    /// How many of them, the first ones, the steps and the elimination read; the rest is geometry.
    small: u32,
    /// The units the pass declares, and the buffer of the records, where the memory is not shared.
    records: Option<(u32, UseToken)>,
    /// The records that buffer holds, where there is one.
    room: Option<u32>,
}

impl UploadPass {
    fn units(
        &self,
        ctx: &mut PassContext<'_>,
        items: &core::ops::Range<u32>,
        (most, records): (u32, UseToken),
    ) -> Result<(), RecordFault> {
        let Some(to) = ctx.buffer(records) else {
            return Err(refusal(t3dd_gpu::codes::STALE_HANDLE));
        };
        let counts = (&*self.link, &*self.rank.images);
        with_lot(&self.link, self.generation.serial, self.room, |lot| {
            let units = lot.window_units();
            for unit in units.get(share(items, most, units)).unwrap_or(&[]) {
                let unit = lot.in_window(unit);
                let bytes = lot.records_of(&unit).map(bytemuck::cast_slice);
                let to_offset =
                    u64::from(unit.first) * t3dd_base::saturated_u64(TRANSFORM_RECORD_BYTES);
                send_unit(ctx.recorder(), counts, bytes, (to, to_offset))?;
            }
            Ok(())
        })
    }
}

impl PassRecord for UploadPass {
    fn blames(&self, code: ErrorCode) -> bool {
        self.rank.blames(code)
    }

    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        stamp_of(brings(&self.link, &self.generation))
    }

    fn due(&self, _image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        brings(&self.link, &self.generation)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let _zone = t3dd_profiling::cpu_zone!("render.scene.upload");
        let arrays = t3dd_base::saturated_u32(self.arrays.len());
        // An image whose head missed the scene sends nothing of it: the scene, which does not follow
        // it, would not know what is lost with it.
        let missed = self.rank.images.has_missed();
        // Arrays the card is not known to have had whole could be read empty: the image before stays.
        if missed && !self.generation.is_readable() {
            return Err(refusal(SCENE_NOT_ARRIVED));
        }
        let sent = if missed { 0 } else { arrays };
        for rank in items.start..items.end.min(sent) {
            if let Some(array) = self.arrays.get(at(rank)) {
                let allowance = if rank < self.small {
                    &self.link.arrays
                } else {
                    &self.link.geometry
                };
                let bytes = array.send(ctx.recorder(), allowance).map_err(fault)?;
                note_sent((&self.link, &self.rank.images), bytes);
            }
        }
        match self.records {
            Some(records) if items.end > arrays => {
                let items = items.start.saturating_sub(arrays)..items.end - arrays;
                self.units(ctx, &items, records)
            }
            _ => Ok(()),
        }
    }
}

/// Whether the image has something of the scene to carry to the card, or arrays its passes are not
/// to read: recorded then, which says why. An image between the two sends nothing and applies
/// nothing: its section of the scene is off.
fn brings(link: &SceneLink, generation: &Generation) -> bool {
    link.carries()
        || link.uploads()
        || !generation.is_readable()
        || link
            .lots
            .read(|lot| lot.has_work() || lot.generation > generation.serial)
            .unwrap_or(true)
}

/// The placements of the steps written over the last state of the instances.
struct ApplyPass {
    link: Arc<SceneLink>,
    rank: Rank,
    generation: Arc<Generation>,
    pipelines: ScenePipelines,
    units: u32,
    scene: BufferReadWrite,
    /// The buffer of the records, where the memory is not shared, and the records it holds.
    records: Option<BufferRead>,
    room: Option<u32>,
}

impl ApplyPass {
    /// Where the bytes it sends are counted.
    fn counts(&self) -> (&SceneLink, &ImagesMade) {
        (&self.link, &self.rank.images)
    }

    /// Records a dispatch over `count` records from the word `word` of the buffer `buffer`.
    fn dispatch(
        &self,
        ctx: &mut PassContext<'_>,
        pipeline: PipelineId,
        [buffer, word]: [u32; t3dd_math::PAIR_PARTS],
        count: u32,
    ) -> Result<(), RecordFault> {
        let groups = grid(count.div_ceil(GROUP_RECORDS));
        let push = SceneApplyPush {
            scene: ctx.bind(self.scene.token()).0,
            records: buffer,
            records_word: word,
            count,
            grid_width: groups[0],
            ..SceneApplyPush::default()
        };
        begin(ctx, pipeline, &push)?;
        ctx.recorder().dispatch(groups);
        Ok(())
    }

    /// Where a shader reads `range` of the upload ring: its buffer, its first word.
    fn in_ring(
        ctx: &mut PassContext<'_>,
        range: &BufferRange,
    ) -> Result<[u32; t3dd_math::PAIR_PARTS], RecordFault> {
        let span = ctx.recorder().upload_span(range).map_err(fault)?;
        Ok([span.index.0, span.offset / WORD_BYTES])
    }

    /// The moves: the places new to the card take their first placement.
    fn moves(&self, ctx: &mut PassContext<'_>, moves: &[PlacementMove]) -> Result<(), RecordFault> {
        if moves.is_empty() {
            return Ok(());
        }
        let range = put_in_ring(
            ctx.recorder(),
            self.counts(),
            [bytemuck::cast_slice(moves), &[]],
        )?;
        let span = Self::in_ring(ctx, &range)?;
        let count = t3dd_base::saturated_u32(moves.len());
        self.dispatch(ctx, self.pipelines.apply_moves, span, count)
    }

    /// One unit of a step.
    fn unit(
        &self,
        ctx: &mut PassContext<'_>,
        lot: &ImageLot,
        unit: &StepUnit,
    ) -> Result<(), RecordFault> {
        let span = match self.records {
            Some(buffer) => {
                let words = t3dd_base::saturated_u32(TRANSFORM_RECORD_BYTES) / WORD_BYTES;
                [ctx.bind(buffer.token()).0, unit.first * words]
            }
            None => {
                let bytes = lot.records_of(unit).map(bytemuck::cast_slice);
                let range = put_in_ring(ctx.recorder(), self.counts(), bytes)?;
                Self::in_ring(ctx, &range)?
            }
        };
        self.dispatch(ctx, self.pipelines.apply_steps, span, unit.count)
    }
}

impl PassRecord for ApplyPass {
    fn blames(&self, code: ErrorCode) -> bool {
        self.rank.blames(code)
    }

    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        // Recorded with the arrays too: it says the image carried them.
        stamp_of(brings(&self.link, &self.generation))
    }

    fn due(&self, _image: &ImageFacts, _current: &CurrentTextures<'_>) -> bool {
        brings(&self.link, &self.generation)
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let _zone = t3dd_profiling::cpu_zone!("render.scene.apply");
        with_lot(&self.link, self.generation.serial, self.room, |lot| {
            if items.start == 0 {
                self.moves(ctx, &lot.moves)?;
            }
            let units = lot.window_units();
            let part = share(&items, self.units, units);
            for (rank, unit) in units.iter().enumerate().skip(part.start).take(part.len()) {
                // The moves come before every step, whichever task records them.
                if unit.cut || (rank == 0 && !lot.moves.is_empty()) {
                    ctx.recorder().cuts(&[AFTER_WRITES]);
                }
                self.unit(ctx, lot, &lot.in_window(unit))?;
            }
            if items.start == 0 {
                if lot.waiting_bytes > 0 {
                    ctx.recorder().want_upload(lot.waiting_bytes);
                }
                self.link.note_applied(lot.serial, self.generation.serial);
                // An image whose head missed the scene sends none of its arrays: the next one does.
                if !self.rank.images.has_missed() {
                    let changes = self.link.newly_recorded(lot.changes);
                    self.rank.images.note_changes(changes);
                }
            }
            Ok(())
        })
    }
}

/// Declares the section of the scene, first of the contribution of an output: the arrays of
/// `generation` imported, sent, then the steps applied. The table it gives stands for them all.
/// Off the image.
pub fn declare_scene(
    set: &mut PassSetBuilder,
    shape: &SceneShape,
    generation: &Arc<Generation>,
    (link, images, outcome): (&Arc<SceneLink>, &Arc<ImagesMade>, &OutputOutcome),
    pipelines: &ScenePipelines,
) -> DeclaredBuffer {
    const COMPUTE: ReadStage = ReadStage::Compute;
    // Read by the passes of the image before, in any shader; left the same way.
    let read = Use::StorageRead(ReadStage::Any);
    let named = |name| of_rank(name, shape.world);
    let arrays: Box<[Arc<CardArray>]> = generation.written().map(Arc::clone).collect();
    let small = t3dd_base::saturated_u32(arrays.len() - generation.geometry.len());
    let mut import = |rank: usize, array: &CardArray| {
        let from = ImportedBuffer::Fixed {
            buffer: array.buffer(),
            version: array.version(),
        };
        // From one, so that the first array of the second world has not the name of the second
        // array of the first one.
        let rank = t3dd_base::saturated_u32(rank).saturating_add(1);
        let name = named(of_rank(names::SCENE_ARRAY, rank));
        set.import_buffer(name, from, read, read)
    };
    let imported: Vec<DeclaredBuffer> = arrays
        .iter()
        .enumerate()
        .map(|(rank, array)| import(rank, array))
        .collect();
    let waiting = import(arrays.len(), &generation.waiting);
    // The table comes first among the arrays written.
    let table = imported.first().copied().unwrap_or(waiting);
    let units = shape.units();
    let room = (!shape.unified).then_some(shape.step_records.max(1));
    let records = (!shape.unified).then(|| {
        set.buffer(
            named(names::STEP_RECORDS),
            &DeclaredBufferDesc {
                bytes: u64::from(shape.step_records.max(1))
                    * t3dd_base::saturated_u64(TRANSFORM_RECORD_BYTES),
            },
        )
    });

    let mut pass = set.pass(named(names::SCENE_UPLOAD_PASS));
    for buffer in &imported {
        pass.copy_to(DeclaredResource::Buffer(*buffer));
    }
    let written = records.map(|records| {
        let token = pass.copy_to(DeclaredResource::Buffer(records)).token();
        // Only the places the units of the image fill are read.
        pass.full_write(token);
        (units, token)
    });
    let count = t3dd_base::saturated_u32(arrays.len());
    pass.splittable(count + written.map_or(0, |(units, _)| units))
        .optional()
        .keeps_output();
    pass.record(Box::new(UploadPass {
        link: Arc::clone(link),
        rank: Rank::next(images, outcome),
        generation: Arc::clone(generation),
        arrays,
        small,
        records: written,
        room,
    }));

    let mut pass = set.pass(named(names::SCENE_APPLY_PASS));
    pass.pipeline(pipelines.apply_moves)
        .pipeline(pipelines.apply_steps)
        .splittable(units)
        .optional()
        .keeps_output();
    let scene = pass.storage_rw_buffer(table, COMPUTE);
    for buffer in imported.iter().skip(1).chain(core::iter::once(&waiting)) {
        pass.storage_rw_buffer(*buffer, COMPUTE);
    }
    let records = records.map(|records| pass.storage_read_buffer(records, COMPUTE));
    pass.record(Box::new(ApplyPass {
        link: Arc::clone(link),
        rank: Rank::next(images, outcome),
        generation: Arc::clone(generation),
        pipelines: *pipelines,
        units,
        scene,
        records,
        room,
    }));
    table
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use bytemuck::Zeroable;
    use t3dd_frame::publish::TransformRecord;
    use t3dd_gpu::conformance::open_reference_with;
    use t3dd_gpu::{
        BufferDesc, BufferUsage, DeviceOptions, GpuDevice, MemoryKind, Opcode, PassHeader,
        PassRegion, RegionOutcome,
    };
    use t3dd_render_graph::test_support::outcome_by_hand;

    use super::*;

    /// A lot larger than the buffer its pass declared, or written for newer arrays, is not read: the
    /// image before stays. Fault to see failing: the copy of the records past the end of the buffer.
    #[test]
    fn a_lot_past_the_declared_buffer_is_not_read() {
        const RECORDS: u32 = 4;
        const GENERATION: u64 = 3;
        let link = SceneLink::new(NonZeroUsize::MIN, 0);
        let rows = [TransformRecord::zeroed(); RECORDS as usize];
        let written = link.lots.change(|lot| {
            *lot = ImageLot::with_room(RECORDS, 1, 0);
            lot.generation = GENERATION;
            lot.add_step([&[][..], &rows[..]].into_iter(), RECORDS);
            lot.open_window(u32::MAX);
            lot.plan.records()
        });
        assert_eq!(written, Some(RECORDS));
        let read = |generation, room| with_lot(&link, generation, room, |_| Ok(()));
        let replaced = Err(refusal(SCENE_REPLACED));
        assert_eq!(read(GENERATION, Some(RECORDS)), Ok(()));
        assert_eq!(read(GENERATION, Some(RECORDS - 1)), replaced);
        // The images after it apply what the buffer holds.
        assert_eq!(link.take_short(), Some(RECORDS - 1));
        link.lots.change(|lot| lot.open_window(RECORDS - 1));
        assert_eq!(read(GENERATION, Some(RECORDS - 1)), Ok(()));
        link.lots.change(|lot| lot.open_window(RECORDS));
        assert_eq!(read(GENERATION - 1, Some(RECORDS)), replaced);
        // Read in the ring: no buffer to pass.
        assert_eq!(read(GENERATION, None), Ok(()));
    }

    /// A lot the point of service holds is said not there to a pass that reads it, and found again
    /// after. Fault to see failing: the refusal of a graph older than its arrays given for it, which a
    /// graph is blamed for.
    #[test]
    fn a_lot_held_by_the_point_of_service_is_found_again() {
        let link = SceneLink::new(NonZeroUsize::MIN, 0);
        let read = || with_lot(&link, 0, None, |_| Ok(()));
        let held = link.lots.change(|_| read());
        assert_eq!(held, Some(Err(refusal(SCENE_NOT_THERE))));
        assert_eq!(read(), Ok(()));
    }

    /// Arrays not there yet, or a lot held at this instant, blame no graph; a graph older than them is blamed unless
    /// the contribution that follows, given, is on its way, or a window nothing follows would stay
    /// still without a word. Fault to see failing: the graph excused though nothing follows
    /// it, or though what follows is refused.
    #[test]
    fn a_graph_older_than_its_arrays_is_blamed() {
        let images = Arc::new(ImagesMade::default());
        let [coming, refused] = [false, true].map(outcome_by_hand);
        let ranks = [&coming, &refused].map(|outcome| Rank::next(&images, outcome));
        for followed in [false, true] {
            // Its own contribution, then the next one.
            images.note_given();
            for rank in &ranks {
                assert!(!rank.blames(SCENE_NOT_ARRIVED));
                assert!(!rank.blames(SCENE_NOT_THERE));
                assert!(rank.blames(t3dd_gpu::codes::STALE_HANDLE));
            }
            let blamed = ranks.each_ref().map(|rank| rank.blames(SCENE_REPLACED));
            assert_eq!(blamed, [!followed, true]);
        }
    }

    /// The upload ring too short for a unit, the image is refused with the code that says so. Fault to
    /// see failing: the image left with a part of its records.
    #[test]
    fn a_unit_without_room_refuses_its_image() {
        const PLACE: u64 = 256;
        let device: GpuDevice = open_reference_with(&DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the reference: {error}"));
        assert_eq!(
            device.begin_upload_region(0),
            Ok(RegionOutcome::Opened),
            "a region of an image"
        );
        let past = usize::try_from(device.upload_ring().region_bytes())
            .unwrap_or_else(|error| panic!("the bytes of a region: {error}"))
            + size_of::<TransformRecord>();
        let bytes = vec![0_u8; past];
        let desc = BufferDesc {
            bytes: PLACE + t3dd_base::saturated_u64(past),
            kind: MemoryKind::Device,
            usage: BufferUsage::COPY_DESTINATION,
            account: t3dd_alloc::declare_account("render.tests.records")
                .unwrap_or_else(|error| panic!("an account: {error:?}")),
            name: t3dd_collections::intern("render.tests.records")
                .unwrap_or_else(|error| panic!("a name: {error:?}")),
        };
        let records = device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let mut pass = device
            .begin_copy(&PassHeader::main(1, PassRegion::image(0)))
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let small = &bytes[..size_of::<TransformRecord>()];
        let link = SceneLink::new(NonZeroUsize::MIN, 0);
        let sent = send_unit(
            &mut pass,
            (&link, &ImagesMade::default()),
            [small, &[]],
            (records, 0),
        );
        assert_eq!(sent, Ok(()));
        let sent = send_unit(
            &mut pass,
            (&link, &ImagesMade::default()),
            [&bytes, &[]],
            (records, PLACE),
        );
        assert_eq!(sent, Err(refusal(t3dd_gpu::codes::UPLOAD_FULL)));
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("the tape: {error}"));
        let mut read = tape.read();
        assert!(matches!(read.next(), Some((Opcode::CopyBuffer, _))));
        assert!(
            read.next().is_none(),
            "nothing recorded for the unit refused"
        );
    }

    /// Every unit is recorded once whatever the parts the graph cuts, and in order. Fault to see
    /// failing: the end of a part rounded up.
    #[test]
    fn each_unit_is_in_one_part() {
        for count in [0, 1, 5, 8, 13] {
            let units = vec![StepUnit::default(); count];
            for parts in 1..=4_u32 {
                let mut next = 0;
                for part in 0..parts {
                    let items = 8 * part / parts..8 * (part + 1) / parts;
                    let part = share(&items, 8, &units);
                    assert_eq!(part.start, next);
                    next = part.end;
                }
                assert_eq!(next, count);
            }
        }
    }
}
