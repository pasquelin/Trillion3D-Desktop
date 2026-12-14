//! The witness T1 with the chunks of a column side by side, by segments (the second round of
//! the bench, DEC-128, correction 2): a segment is one `Vec<T>` of a fixed capacity, a power of
//! two of chunks, allocated once and never moved; a chunk is a range of rows of its segment,
//! reached by cutting the slice (`chunks_mut`, `split_at_mut`), in safe Rust. A column grows by
//! one segment, never by moving all its rows; the marks of the rows sit beside the rows, in
//! segments of their own, and the versions stay per chunk.
//!
//! The world is T1's converted (its rows copied in order, its entity table kept), as T1-B is:
//! the traversals of A1, A2, A7 and B1 run over it. Only the stores that a traversal reads are
//! converted (`Position`, `Velocity`); structural changes are not measured on this form.

use crate::components::{Position, Velocity};
use crate::t1::{self, Handle, Slot, Store, World};

/// The versions of one chunk, as T1 keeps them in its chunk.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChunkVersions {
    pub epoch: u64,
    /// The last version a row of the chunk changed at.
    pub changed: u64,
    /// The last version every row of the chunk was written at once.
    pub bulk_changed: u64,
}

/// The column of one archetype in one store, its chunks side by side in segments.
pub struct SegmentedColumn<T> {
    segments: Vec<Vec<T>>,
    /// The version of each row, an offset from its chunk's epoch, in segments of the same
    /// shape as the rows; none when the store is not tracked. No traversal of this form reads
    /// or writes them, as `t1/slices-raw`, its twin, leaves the marks of T1: they are kept so
    /// that the column holds what T1's holds and what the design's keeps (the marks of a
    /// tracked store), and the comparison measures the arrangement alone, not a lighter world.
    marks: Vec<Vec<u32>>,
    pub chunks: Vec<ChunkVersions>,
    /// The last version a row of the column changed at.
    pub version: u64,
    chunk_shift: u32,
    /// The chunks of a segment, as a shift.
    segment_shift: u32,
    len: usize,
    tracked: bool,
}

impl<T: Copy> SegmentedColumn<T> {
    fn new(chunk_shift: u32, segment_shift: u32, tracked: bool) -> SegmentedColumn<T> {
        SegmentedColumn {
            segments: Vec::new(),
            marks: Vec::new(),
            chunks: Vec::new(),
            version: 0,
            chunk_shift,
            segment_shift,
            len: 0,
            tracked,
        }
    }

    /// The rows per chunk.
    pub fn rows_per_chunk(&self) -> usize {
        1usize << self.chunk_shift
    }

    fn rows_per_segment(&self) -> usize {
        1usize << (self.chunk_shift + self.segment_shift)
    }

    /// Appends a row at `version`, the version of the conversion, the same for every row: a
    /// new segment at its fixed capacity when the last one is full, a new chunk when the row
    /// starts one.
    fn push(&mut self, value: T, version: u64) {
        let per_segment = self.rows_per_segment();
        if self.segments.last().is_none_or(|s| s.len() == per_segment) {
            self.segments.push(Vec::with_capacity(per_segment));
            if self.tracked {
                self.marks.push(Vec::with_capacity(per_segment));
            }
        }
        if self.len.is_multiple_of(self.rows_per_chunk()) {
            self.chunks.push(ChunkVersions {
                epoch: version,
                ..ChunkVersions::default()
            });
        }
        if let Some(segment) = self.segments.last_mut() {
            segment.push(value);
        }
        if let Some(chunk) = self.chunks.last_mut() {
            if let Some(marks) = self.marks.last_mut() {
                // Every row of a converted world is pushed at the one version of the
                // conversion, which is also the epoch of its chunk: its offset is 0 (checked
                // in the builds of the tests; the measured builds have no debug assertion).
                debug_assert_eq!(version, chunk.epoch);
                marks.push(0);
            }
            chunk.changed = chunk.changed.max(version);
        }
        self.len += 1;
        self.version = self.version.max(version);
    }

    /// Row `row`.
    #[inline(always)]
    pub fn get(&self, row: usize) -> Option<&T> {
        self.segments
            .get(row >> (self.chunk_shift + self.segment_shift))?
            .get(row & (self.rows_per_segment() - 1))
    }

    /// The rows of chunk `i` (the tests read a chunk by its rank; the traversals cut).
    #[cfg(test)]
    fn chunk(&self, i: usize) -> Option<&[T]> {
        let segment = self.segments.get(i >> self.segment_shift)?;
        let start = (i & ((1usize << self.segment_shift) - 1)) << self.chunk_shift;
        segment.get(start..(start + self.rows_per_chunk()).min(segment.len()))
    }

    /// Its chunks cut into parts of `chunks_per_part` chunks each (the last one fewer), in
    /// order: each part writes its rows and its chunks' versions, apart from the others.
    pub fn cut(&mut self, chunks_per_part: usize) -> Cuts<'_, T> {
        Cuts {
            pending: &mut [],
            rest: &mut self.segments,
            versions: &mut self.chunks,
            rows_per_chunk: 1usize << self.chunk_shift,
            per: chunks_per_part.max(1),
        }
    }

    /// Its chunks cut, for reading, into parts of `chunks_per_part` chunks each (the last one
    /// fewer), in order, at the places [`SegmentedColumn::cut`] cuts a column of the same
    /// shape: the twin of the parts written, read beside them.
    pub fn read_cut(&self, chunks_per_part: usize) -> ReadCuts<'_, T> {
        ReadCuts {
            pending: &[],
            rest: &self.segments,
            left: self.chunks.len(),
            rows_per_chunk: self.rows_per_chunk(),
            per: chunks_per_part.max(1),
        }
    }
}

/// The rows of a part of a column cut by whole chunks: the end of a segment the part before
/// began, whole segments, then the start of the next segment; and the versions of its chunks.
pub struct Part<'a, T> {
    first: &'a mut [T],
    middle: &'a mut [Vec<T>],
    last: &'a mut [T],
    pub versions: &'a mut [ChunkVersions],
}

impl<'a, T> Part<'a, T> {
    /// Its runs of rows in order, each starting on a chunk; the versions of its chunks.
    pub fn split(self) -> (impl Iterator<Item = &'a mut [T]>, &'a mut [ChunkVersions]) {
        let runs = std::iter::once(self.first)
            .chain(self.middle.iter_mut().map(Vec::as_mut_slice))
            .chain(std::iter::once(self.last));
        (runs, self.versions)
    }
}

/// The parts of a column, cut in order (see [`SegmentedColumn::cut`]).
pub struct Cuts<'a, T> {
    /// What is left of the segment the last part ended in.
    pending: &'a mut [T],
    /// The segments after it.
    rest: &'a mut [Vec<T>],
    versions: &'a mut [ChunkVersions],
    rows_per_chunk: usize,
    per: usize,
}

impl<'a, T> Iterator for Cuts<'a, T> {
    type Item = Part<'a, T>;

    fn next(&mut self) -> Option<Part<'a, T>> {
        if self.versions.is_empty() {
            return None;
        }
        let count = self.per.min(self.versions.len());
        let (versions, others) = std::mem::take(&mut self.versions).split_at_mut(count);
        self.versions = others;
        // The rows of `count` chunks (fewer in the last chunk of the column: its slices end).
        let mut need = count * self.rows_per_chunk;
        let taken = need.min(self.pending.len());
        let (first, pending) = std::mem::take(&mut self.pending).split_at_mut(taken);
        self.pending = pending;
        need -= taken;
        let mut whole = 0;
        while let Some(segment) = self.rest.get(whole)
            && segment.len() <= need
        {
            need -= segment.len();
            whole += 1;
        }
        let (middle, after) = std::mem::take(&mut self.rest).split_at_mut(whole);
        self.rest = after;
        let mut last: &'a mut [T] = &mut [];
        if need > 0
            && let Some((segment, after)) = std::mem::take(&mut self.rest).split_first_mut()
        {
            let at = need.min(segment.len());
            let (head, tail) = segment.as_mut_slice().split_at_mut(at);
            last = head;
            self.pending = tail;
            self.rest = after;
        }
        Some(Part {
            first,
            middle,
            last,
            versions,
        })
    }
}

/// The rows of a part of a column cut for reading (see [`SegmentedColumn::read_cut`]): the
/// read-only twin of [`Part`], cut at the same places.
pub struct ReadPart<'a, T> {
    first: &'a [T],
    middle: &'a [Vec<T>],
    last: &'a [T],
    rows_per_chunk: usize,
}

impl<'a, T> ReadPart<'a, T> {
    /// Its chunks in order.
    pub fn chunks(self) -> impl Iterator<Item = &'a [T]> {
        let per = self.rows_per_chunk;
        std::iter::once(self.first)
            .chain(self.middle.iter().map(Vec::as_slice))
            .chain(std::iter::once(self.last))
            .flat_map(move |run| run.chunks(per))
    }
}

/// The parts of a column cut for reading, in order (see [`SegmentedColumn::read_cut`]).
pub struct ReadCuts<'a, T> {
    /// What is left of the segment the last part ended in.
    pending: &'a [T],
    /// The segments after it.
    rest: &'a [Vec<T>],
    /// The chunks not yet in a part.
    left: usize,
    rows_per_chunk: usize,
    per: usize,
}

impl<'a, T> Iterator for ReadCuts<'a, T> {
    type Item = ReadPart<'a, T>;

    fn next(&mut self) -> Option<ReadPart<'a, T>> {
        if self.left == 0 {
            return None;
        }
        let count = self.per.min(self.left);
        self.left -= count;
        // The rows of `count` chunks (fewer in the last chunk of the column: its slices end).
        let mut need = count * self.rows_per_chunk;
        let (first, pending) = self.pending.split_at(need.min(self.pending.len()));
        self.pending = pending;
        need -= first.len();
        let mut whole = 0;
        while let Some(segment) = self.rest.get(whole)
            && segment.len() <= need
        {
            need -= segment.len();
            whole += 1;
        }
        let (middle, after) = self.rest.split_at(whole);
        self.rest = after;
        let mut last: &'a [T] = &[];
        if need > 0
            && let Some((segment, after)) = self.rest.split_first()
        {
            let (head, tail) = segment.split_at(need.min(segment.len()));
            last = head;
            self.pending = tail;
            self.rest = after;
        }
        Some(ReadPart {
            first,
            middle,
            last,
            rows_per_chunk: self.rows_per_chunk,
        })
    }
}

/// A store of one type, its columns arranged by segments.
pub struct SegmentedStore<T> {
    column_of: Vec<u32>,
    pub columns: Vec<SegmentedColumn<T>>,
    /// The last version a row of the type changed at, in the whole world.
    pub version: u64,
}

impl<T: Copy> SegmentedStore<T> {
    /// The rows of `store` copied in order, column by column, `segment_shift` giving the
    /// chunks of a segment; `None` for a column without chunks (one `Vec` already).
    fn from_store(store: &Store<T>, segment_shift: u32, version: u64) -> Option<SegmentedStore<T>> {
        let mut columns = Vec::with_capacity(store.columns.len());
        for column in &store.columns {
            let shift = column.shift();
            // A column without chunks is one `Vec` already: nothing to arrange.
            (shift != t1::CONTIGUOUS_SHIFT).then_some(())?;
            // The rows of a segment are counted by a row of 32 bits (`Slot::row`), and their
            // count, `1 << (shift + segment_shift)`, stays inside a `usize` of 32 bits or more.
            (shift + segment_shift < u32::BITS).then_some(())?;
            let mut arranged = SegmentedColumn::new(shift, segment_shift, store.tracked);
            for chunk in &column.chunks {
                for &row in &chunk.rows {
                    arranged.push(row, version);
                }
            }
            columns.push(arranged);
        }
        Some(SegmentedStore {
            column_of: store.column_of().to_vec(),
            columns,
            version,
        })
    }

    #[inline(always)]
    pub fn column(&self, archetype: usize) -> Option<&SegmentedColumn<T>> {
        match self.column_of.get(archetype) {
            Some(&c) if c != t1::NO_COLUMN => self.columns.get(c as usize),
            _ => None,
        }
    }

    #[inline(always)]
    pub fn column_mut(&mut self, archetype: usize) -> Option<&mut SegmentedColumn<T>> {
        match self.column_of.get(archetype) {
            Some(&c) if c != t1::NO_COLUMN => self.columns.get_mut(c as usize),
            _ => None,
        }
    }
}

/// The world of T1 with the columns of its traversal arranged by segments.
pub struct SegmentedWorld {
    entities: Vec<Slot>,
    pub positions: SegmentedStore<Position>,
    pub velocities: SegmentedStore<Velocity>,
    /// The version of the last node that ran.
    pub version: u64,
}

impl SegmentedWorld {
    /// The witness T1, `world`, arranged by segments ([`from_world`](Self::from_world)); refused,
    /// said so, when it cannot be.
    pub fn of_the_witness(world: World, segment_blocks: usize) -> Result<SegmentedWorld, String> {
        Self::from_world(world, segment_blocks)
            .ok_or_else(|| "the witness T1 could not be arranged by segments".to_owned())
    }

    /// The world `world` converted, `segment_blocks` chunks to a segment (a power of two);
    /// `None` when it has no chunks (one `Vec` per column already), the count is not a power
    /// of two, or the rows of a segment would not be counted on 32 bits.
    pub fn from_world(world: World, segment_blocks: usize) -> Option<SegmentedWorld> {
        segment_blocks.is_power_of_two().then_some(())?;
        let shift = segment_blocks.trailing_zeros();
        let version = world.version;
        let positions = SegmentedStore::from_store(world.store::<Position>()?, shift, version)?;
        let velocities = SegmentedStore::from_store(world.store::<Velocity>()?, shift, version)?;
        Some(SegmentedWorld {
            entities: world.entities,
            positions,
            velocities,
            version,
        })
    }

    /// The archetype and the row of a live entity.
    #[inline(always)]
    pub fn locate(&self, h: Handle) -> Option<(usize, usize)> {
        t1::locate(&self.entities, h)
    }

    /// The position of a live entity.
    pub fn position(&self, h: Handle) -> Option<Position> {
        let (a, row) = self.locate(h)?;
        self.positions.column(a)?.get(row).copied()
    }

    /// Starts a node: the version its writes carry.
    pub fn next_version(&mut self) -> u64 {
        self.version += 1;
        self.version
    }
}

/// `p += v * dt` over the rows of the archetypes `archetypes`, chunk by chunk, each chunk cut
/// from its segment and marked at once (the raw slice of T1, arranged by segments).
pub fn integrate_raw(world: &mut SegmentedWorld, archetypes: &[usize], dt: f32) -> Option<()> {
    let version = world.next_version();
    let (ps, vs) = (&mut world.positions, &world.velocities);
    for &a in archetypes {
        let (colp, colv) = (ps.column_mut(a)?, vs.column(a)?);
        let rows_per_chunk = colp.rows_per_chunk();
        let mut versions = colp.chunks.iter_mut();
        for (sp, sv) in colp.segments.iter_mut().zip(&colv.segments) {
            for (cp, cv) in sp.chunks_mut(rows_per_chunk).zip(sv.chunks(rows_per_chunk)) {
                t1::integrate_chunk(cp, cv, dt);
                let chunk = versions.next()?;
                chunk.bulk_changed = version;
                chunk.changed = version;
            }
        }
        colp.version = version;
    }
    ps.version = version;
    Some(())
}

/// `p += v * dt` over one part of a column (A7: one part per thread), walked with the part of
/// the velocities cut at the same places (as `t1/scope` walks its two columns together), each
/// chunk marked at once; false when a chunk is missing.
pub fn integrate_part(
    part: Part<'_, Position>,
    velocities: ReadPart<'_, Velocity>,
    rows_per_chunk: usize,
    dt: f32,
    version: u64,
) -> bool {
    let (runs, versions) = part.split();
    let mut versions = versions.iter_mut();
    let mut velocities = velocities.chunks();
    for run in runs {
        for cp in run.chunks_mut(rows_per_chunk) {
            let (Some(cv), Some(chunk)) = (velocities.next(), versions.next()) else {
                return false;
            };
            t1::integrate_chunk(cp, cv, dt);
            chunk.bulk_changed = version;
            chunk.changed = version;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Health;
    use crate::t1::{ChunkRule, bit};

    fn rule(segment_blocks: usize) -> ChunkRule {
        ChunkRule {
            target_bytes: Some(64),
            min_rows: 4,
            max_rows: 64,
            spare_per_column: 1,
            segment_blocks,
        }
    }

    fn filled(n: usize, segment_blocks: usize) -> (World, Vec<Handle>) {
        let mut w = World::new(rule(segment_blocks));
        w.register::<Position>(true);
        w.register::<Velocity>(false);
        w.register::<Health>(true);
        let hs = (0..n)
            .filter_map(|i| {
                let x = i as f32;
                w.spawn(
                    (
                        Position { x, y: -x, z: 1.0 },
                        Velocity {
                            x: 1.0,
                            y: 2.0,
                            z: 3.0,
                        },
                    ),
                    0,
                )
            })
            .collect();
        (w, hs)
    }

    #[test]
    fn a_segment_holds_whole_chunks_and_never_grows() {
        let (w, hs) = filled(37, 4);
        let s = SegmentedWorld::from_world(w, 4);
        assert!(s.is_some());
        let Some(s) = s else { return };
        let a = 0;
        let column = s.positions.column(a);
        assert!(column.is_some());
        let Some(column) = column else { return };
        // 24 bytes a row, 64 targeted: 4 rows a chunk (the least), 16 a segment.
        assert_eq!(column.rows_per_chunk(), 4);
        assert_eq!(column.segments.len(), 3);
        assert!(column.segments.iter().all(|seg| seg.capacity() == 16));
        // A tracked store keeps a mark per row, in segments of the shape of the rows, as T1.
        assert_eq!(
            column.marks.iter().map(Vec::len).collect::<Vec<_>>(),
            column.segments.iter().map(Vec::len).collect::<Vec<_>>()
        );
        assert!(column.marks.iter().flatten().all(|&m| m == 0));
        assert_eq!(column.chunks.len(), 10);
        assert_eq!(column.chunk(9).map(<[_]>::len), Some(1));
        assert_eq!(column.chunk(4).map(|c| c[0].x), Some(16.0));
        for (i, &h) in hs.iter().enumerate() {
            assert_eq!(s.position(h).map(|p| p.x), Some(i as f32));
        }
        // A world without chunks, or a count that is not a power of two, is refused.
        let (w, _) = filled(5, 3);
        assert!(SegmentedWorld::from_world(w, 3).is_none());
        let mut w = World::new(ChunkRule {
            target_bytes: None,
            ..rule(4)
        });
        w.register::<Position>(true);
        w.register::<Velocity>(false);
        let _ = w.spawn((Position::default(), Velocity::default()), 0);
        assert!(SegmentedWorld::from_world(w, 4).is_none());
    }

    #[test]
    fn the_parts_cover_every_chunk_once_in_order() {
        for (n, per) in [
            (37, 1),
            (37, 3),
            (37, 4),
            (37, 5),
            (37, 10),
            (64, 4),
            (1, 2),
        ] {
            let (w, _) = filled(n, 4);
            let s = SegmentedWorld::from_world(w, 4);
            assert!(s.is_some());
            let Some(mut s) = s else { return };
            // The parts read cover the same rows, cut at the same places.
            let read: Option<Vec<Vec<usize>>> = s.positions.column(0).map(|column| {
                column
                    .read_cut(per)
                    .map(|part| part.chunks().flatten().map(|p| p.x as usize).collect())
                    .collect()
            });
            let column = s.positions.column_mut(0);
            assert!(column.is_some());
            let Some(column) = column else { return };
            let mut seen = Vec::new();
            let mut written = Vec::new();
            let mut next = 0;
            for part in column.cut(per) {
                let (runs, versions) = part.split();
                let chunks = versions.len();
                assert!(chunks <= per);
                let mut rows = 0;
                let mut this_part = Vec::new();
                for run in runs {
                    // Each run starts on a chunk.
                    assert!(run.is_empty() || (run[0].x as usize).is_multiple_of(4));
                    rows += run.len();
                    this_part.extend(run.iter().map(|p| p.x as usize));
                }
                assert_eq!(rows, (chunks * 4).min(n - next * 4), "n={n} per={per}");
                next += chunks;
                seen.extend_from_slice(&this_part);
                written.push(this_part);
            }
            assert_eq!(read, Some(written), "n={n} per={per}");
            assert_eq!(next, n.div_ceil(4));
            assert_eq!(seen, (0..n).collect::<Vec<_>>(), "n={n} per={per}");
        }
    }

    #[test]
    fn the_traversals_match_the_one_of_t1() {
        let (mut w, hs) = filled(37, 4);
        let (t, _) = filled(37, 4);
        let all = t.matching(bit(t1::POSITION) | bit(t1::VELOCITY));
        let s = SegmentedWorld::from_world(t, 4);
        assert!(s.is_some());
        let Some(mut s) = s else { return };
        assert!(t1::integrate_raw(&mut w, &all, 0.5).is_some());
        assert!(integrate_raw(&mut s, &all, 0.5).is_some());
        let version = s.next_version();
        let (ps, vs) = (&mut s.positions, &s.velocities);
        let (Some(colp), Some(colv)) = (ps.column_mut(0), vs.column(0)) else {
            return;
        };
        let rows_per_chunk = colp.rows_per_chunk();
        assert!(
            colp.cut(3)
                .zip(colv.read_cut(3))
                .all(|(part, vs)| integrate_part(part, vs, rows_per_chunk, -0.25, version))
        );
        assert!(colp.chunks.iter().all(|c| c.bulk_changed == version));
        assert!(t1::integrate_raw(&mut w, &all, -0.25).is_some());
        for &h in &hs {
            assert_eq!(s.position(h), crate::part_a::t1_position(&w, h), "{h:?}");
        }
    }
}
