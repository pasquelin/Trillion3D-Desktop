//! Part B: the size of a chunk as a fraction of the L1 data cache (B1), and what marking the
//! rows that change costs, to the writer and downstream (B2). Witness T1 only (and T1-B in B1,
//! for Q-ECS10).

use crate::components::{PoseF64, Position, Velocity, step_of_pass};
use crate::data::Population;
use crate::fields;
use crate::kernel::{Case, IntegrationCheck, Kernel, Metric, sampled_ranks};
use crate::part_a::{self, Forms, T1Form, t1_position};
use crate::t1::{self, ChunkRule, Handle};
use crate::worlds::{self, Shape};
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::{Duration, Instant};

/// One chunk size of B1: its label and its rule.
#[derive(Clone)]
pub struct ChunkSize {
    pub label: String,
    pub rule: ChunkRule,
}

/// B1, one load at every chunk size: `A1`, `A2`, `A3` or `A4`.
pub fn chunk_size_cases(
    op: &str,
    n: usize,
    seed: u64,
    sizes: &[ChunkSize],
    fraction_a4: f64,
) -> Result<Vec<Case>, String> {
    // The same population at every size: drawn once.
    let pop = Population::draw(n, seed, op);
    let mut cases = Vec::new();
    for size in sizes {
        let more = match op {
            fields::A1 => part_a::integration_cases(
                fields::B1,
                fields::A1,
                &pop,
                Shape::Moving,
                size.rule,
                &Forms {
                    t0: false,
                    t1: &[T1Form::RawSlices, T1Form::RawSlicesSegmented],
                    t1b: true,
                    libraries: false,
                },
                &size.label,
            )?,
            fields::A2 => part_a::integration_cases(
                fields::B1,
                fields::A2,
                &pop,
                Shape::Tagged,
                size.rule,
                &Forms {
                    t0: false,
                    t1: &[T1Form::RawSlices, T1Form::RawSlicesSegmented],
                    t1b: false,
                    libraries: false,
                },
                &size.label,
            )?,
            fields::A3 => {
                part_a::read_cases(fields::B1, &pop, seed, size.rule, &size.label, false)?
            }
            fields::A4 => part_a::change_cases(
                fields::B1,
                &pop,
                fraction_a4,
                seed,
                size.rule,
                &size.label,
                false,
            )?,
            other => return Err(format!("B1: no load {other}")),
        };
        cases.extend(more);
    }
    Ok(cases)
}

// --- B2 --------------------------------------------------------------------------------------

/// The forms of writing of B2.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Writing {
    /// The slice loop, no column of marks (the witness).
    Unmarked,
    /// The slice loop, the chunk marked at once.
    RawSlice,
    /// The slice loop comparing old and new values, each row's mark set without a branch.
    TrackedSlice,
    /// Row by row, a row marked when it is really written.
    Rows,
    /// Under a toggle, a tracked slice per run of rows switched on.
    EnabledRuns,
    /// The pose in double precision with a rotation, no marks.
    PoseUnmarked,
    /// The pose, the chunk marked at once.
    PoseRaw,
    /// The pose, a tracked slice.
    PoseTracked,
}

impl Writing {
    pub const ALL: [Writing; 8] = [
        Writing::Unmarked,
        Writing::RawSlice,
        Writing::TrackedSlice,
        Writing::Rows,
        Writing::EnabledRuns,
        Writing::PoseUnmarked,
        Writing::PoseRaw,
        Writing::PoseTracked,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Writing::Unmarked => fields::UNMARKED,
            Writing::RawSlice => fields::RAW_SLICE,
            Writing::TrackedSlice => fields::TRACKED_SLICE,
            Writing::Rows => fields::ROWS,
            Writing::EnabledRuns => fields::ENABLED_RUNS,
            Writing::PoseUnmarked => fields::POSE_UNMARKED,
            Writing::PoseRaw => fields::POSE_RAW_SLICE,
            Writing::PoseTracked => fields::POSE_TRACKED_SLICE,
        }
    }

    fn pose(self) -> bool {
        matches!(
            self,
            Writing::PoseUnmarked | Writing::PoseRaw | Writing::PoseTracked
        )
    }

    fn tracked(self) -> bool {
        !matches!(self, Writing::Unmarked | Writing::PoseUnmarked)
    }

    /// The rows the downstream reader must find after a pass: every row when nothing tells
    /// which changed, or when the chunk is marked at once; only the moving rows otherwise.
    fn expected_found(self, n: usize, moving: usize) -> usize {
        match self {
            Writing::Unmarked | Writing::RawSlice | Writing::PoseUnmarked | Writing::PoseRaw => n,
            Writing::TrackedSlice | Writing::Rows | Writing::EnabledRuns | Writing::PoseTracked => {
                moving
            }
        }
    }
}

/// The first row at or after `from` whose bit is set; `len` when none.
fn next_set(words: &[u64], from: usize, len: usize) -> usize {
    let mut i = from;
    while i < len {
        let w = words.get(i / 64).copied().unwrap_or(0) >> (i % 64);
        if w != 0 {
            return (i + w.trailing_zeros() as usize).min(len);
        }
        i = (i / 64 + 1) * 64;
    }
    len
}

/// The first row at or after `from` whose bit is clear; `len` when none.
fn next_clear(words: &[u64], from: usize, len: usize) -> usize {
    let mut i = from;
    while i < len {
        let w = !words.get(i / 64).copied().unwrap_or(0) >> (i % 64);
        if w != 0 {
            return (i + w.trailing_zeros() as usize).min(len);
        }
        i = (i / 64 + 1) * 64;
    }
    len
}

/// The world of B2 and what its writers need.
struct MarkedWorld {
    world: t1::World,
    archetype: usize,
    handles: Vec<Handle>,
    /// The toggles of each chunk, one bit per row (`EnabledRuns`), on exactly for the moving
    /// rows: the best case of the form, whose runs hold no row that keeps its value.
    enabled: Vec<Vec<u64>>,
    since: u64,
    out_positions: Vec<Position>,
    out_poses: Vec<PoseF64>,
}

/// Writes positions with `form`; false when a part is missing.
fn write(s: &mut MarkedWorld, form: Writing, dt: f32) -> Option<()> {
    let a = [s.archetype];
    match form {
        Writing::Unmarked => t1::integrate_unmarked(&mut s.world, &a, dt),
        Writing::RawSlice => t1::integrate_raw(&mut s.world, &a, dt),
        Writing::TrackedSlice => t1::integrate_tracked(&mut s.world, &a, dt, t1::Tracking::Slice),
        Writing::Rows => t1::integrate_tracked(&mut s.world, &a, dt, t1::Tracking::Rows),
        Writing::EnabledRuns => write_runs(s, dt),
        Writing::PoseUnmarked | Writing::PoseRaw | Writing::PoseTracked => {
            write_poses(s, form, f64::from(dt))
        }
    }
}

fn write_runs(s: &mut MarkedWorld, dt: f32) -> Option<()> {
    let version = s.world.next_version();
    let (ps, vs) = s.world.pair_mut::<Position, Velocity>()?;
    let (cp, cv) = (ps.column_index(s.archetype)?, vs.column_index(s.archetype)?);
    let (colp, colv) = (ps.columns.get_mut(cp)?, vs.columns.get(cv)?);
    let mut any_column = false;
    for ((chp, chv), words) in colp.chunks.iter_mut().zip(&colv.chunks).zip(&s.enabled) {
        let offset = chp.offset(version);
        let len = chp.rows.len();
        let mut any = false;
        let mut i = next_set(words, 0, len);
        while i < len {
            let end = next_clear(words, i, len);
            any |= t1::integrate_chunk_tracked(
                chp.rows.get_mut(i..end)?,
                chp.marks.get_mut(i..end)?,
                chv.rows.get(i..end)?,
                dt,
                offset,
            );
            i = next_set(words, end, len);
        }
        if any {
            chp.changed = version;
        }
        any_column |= any;
    }
    if any_column {
        colp.version = version;
        ps.version = version;
    }
    Some(())
}

fn write_poses(s: &mut MarkedWorld, form: Writing, dt: f64) -> Option<()> {
    let version = s.world.next_version();
    let (ps, vs) = s.world.pair_mut::<PoseF64, Velocity>()?;
    let (cp, cv) = (ps.column_index(s.archetype)?, vs.column_index(s.archetype)?);
    let (colp, colv) = (ps.columns.get_mut(cp)?, vs.columns.get(cv)?);
    let mut any_column = false;
    for (chp, chv) in colp.chunks.iter_mut().zip(&colv.chunks) {
        match form {
            Writing::PoseTracked => {
                let offset = chp.offset(version);
                let any = t1::integrate_pose_chunk_tracked(
                    &mut chp.rows,
                    &mut chp.marks,
                    &chv.rows,
                    dt,
                    offset,
                );
                if any {
                    chp.changed = version;
                }
                any_column |= any;
            }
            Writing::PoseRaw => {
                t1::integrate_pose_chunk(&mut chp.rows, &chv.rows, dt);
                chp.bulk_changed = version;
                chp.changed = version;
                any_column = true;
            }
            _ => t1::integrate_pose_chunk(&mut chp.rows, &chv.rows, dt),
        }
    }
    if any_column {
        colp.version = version;
        ps.version = version;
    }
    Some(())
}

/// The downstream reader: the rows marked since its last pass, copied into a buffer.
fn read(s: &mut MarkedWorld, pose: bool) -> usize {
    let since = s.since;
    let found = if pose {
        s.out_poses.clear();
        s.world
            .store::<PoseF64>()
            .map_or(0, |store| t1::read_changed(store, since, &mut s.out_poses))
    } else {
        s.out_positions.clear();
        s.world.store::<Position>().map_or(0, |store| {
            t1::read_changed(store, since, &mut s.out_positions)
        })
    };
    s.since = s.world.version;
    found
}

/// A load of B2: the writer, then the downstream reader, timed apart and together.
struct WriterReader {
    state: MarkedWorld,
    form: Writing,
    n: usize,
    moving: usize,
    passes: u64,
    found: usize,
    failed: bool,
    check: IntegrationCheck,
    /// Start poses of the checked entities, for the forms in double precision.
    poses: Vec<(usize, PoseF64, Velocity)>,
}

impl Kernel for WriterReader {
    fn metrics(&self) -> Vec<Metric> {
        vec![
            Metric::new(fields::WRITER, "row", self.n),
            Metric::new(fields::READER, "row", self.n),
            Metric::new(fields::WRITER_READER, "row", self.n),
        ]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let pose = self.form.pose();
        for _ in 0..passes {
            let dt = step_of_pass(self.passes);
            let start = Instant::now();
            self.failed |= write(&mut self.state, self.form, dt).is_none();
            let middle = Instant::now();
            self.found = black_box(read(&mut self.state, pose));
            let end = Instant::now();
            if let [w, r, both, ..] = times {
                *w += middle - start;
                *r += end - middle;
                *both += end - start;
            }
            self.passes += 1;
        }
    }

    /// `writer+reader` alone: it contains the two others.
    fn timed(&self, times: &[Duration]) -> Duration {
        match times {
            [_, _, both, ..] => *both,
            _ => Duration::ZERO,
        }
    }

    fn check(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("a pass failed".into());
        }
        let expected = self.form.expected_found(self.n, self.moving);
        if self.found != expected {
            return Err(format!(
                "the reader found {} rows, expected {expected}",
                self.found
            ));
        }
        if self.form.pose() {
            let store = self
                .state
                .world
                .store::<PoseF64>()
                .ok_or("no store of poses")?;
            for &(i, start, v) in &self.poses {
                let mut expected = start;
                for pass in 0..self.passes {
                    expected = t1::pose_integrated(&expected, &v, f64::from(step_of_pass(pass)));
                }
                let h = *self.state.handles.get(i).ok_or("no handle")?;
                let (a, row) = self.state.world.locate(h).ok_or("a lost entity")?;
                let got = store.get(a, row).copied();
                if got != Some(expected) {
                    return Err(format!(
                        "pose of entity {i}: {got:?}, expected {expected:?}"
                    ));
                }
            }
            Ok(())
        } else {
            let (w, hs) = (&self.state.world, &self.state.handles);
            self.check
                .verify(self.passes, |i| t1_position(w, *hs.get(i)?))
        }
    }

    fn facts(&mut self) -> Value {
        json!({ "rows_found_last_pass": self.found, "rows_really_changed": self.moving })
    }
}

/// The start pose of an entity of the second form: its position widened, no rotation.
fn start_pose(p: Position) -> PoseF64 {
    PoseF64 {
        position: [f64::from(p.x), f64::from(p.y), f64::from(p.z)],
        rotation: [0.0, 0.0, 0.0, 1.0],
    }
}

/// B2 at one fraction of rows really changed: every form of writing, on the same entities.
pub fn marking_cases(
    n: usize,
    fraction: f64,
    seed: u64,
    rule: ChunkRule,
) -> Result<Vec<Case>, String> {
    let pop =
        Population::draw(n, seed, fields::B2).with_moving_fraction(fraction, seed, "B2 moving");
    let moving = pop
        .velocities
        .iter()
        .filter(|v| **v != Velocity::default())
        .count();
    let mut cases = Vec::new();
    for form in Writing::ALL {
        let mut world = t1::World::new(rule);
        world.register::<Position>(form.tracked() && !form.pose());
        world.register::<PoseF64>(form.tracked() && form.pose());
        world.register::<Velocity>(false);
        let mut handles = Vec::with_capacity(n);
        for i in 0..n {
            let v = pop.velocities[i];
            let h = if form.pose() {
                world.spawn((start_pose(pop.positions[i]), v), 0)
            } else {
                world.spawn((pop.positions[i], v), 0)
            };
            handles.push(h.ok_or("the witness refused an entity")?);
        }
        let key = if form.pose() { t1::POSE } else { t1::POSITION };
        let archetype = world.single_archetype(t1::bit(key) | t1::bit(t1::VELOCITY))?;
        let enabled = if form == Writing::EnabledRuns {
            let vs = world.store::<Velocity>().ok_or("no velocities")?;
            let column = vs
                .columns
                .get(vs.column_index(archetype).ok_or("no column")?)
                .ok_or("no column")?;
            column
                .chunks
                .iter()
                .map(|chunk| {
                    let mut words = vec![0u64; chunk.rows.len().div_ceil(64)];
                    for (r, v) in chunk.rows.iter().enumerate() {
                        if *v != Velocity::default() {
                            words[r / 64] |= 1 << (r % 64);
                        }
                    }
                    words
                })
                .collect()
        } else {
            Vec::new()
        };
        let since = world.version;
        let poses = sampled_ranks(n)
            .map(|i| (i, start_pose(pop.positions[i]), pop.velocities[i]))
            .collect();
        // The rows per chunk of the column built (its rule applied to its row of data).
        let rows_per_chunk = world
            .store::<Velocity>()
            .and_then(|vs| vs.columns.get(vs.column_index(archetype)?))
            .map(t1::Column::rows_per_chunk)
            .ok_or("no column")?;
        cases.push(Case {
            part: fields::B2,
            op: fields::B2,
            n,
            candidate: fields::T1,
            form: format!("{}@{}", form.name(), worlds::percent(fraction)),
            how: if form == Writing::EnabledRuns {
                "reference loops over the chunks of the witness, a tracked slice per run of rows switched on, the toggles on exactly for the moving rows (the best case of the form); the reader skips store, column and chunk by their versions, then reads the row marks"
            } else {
                "reference loops over the chunks of the witness; the reader skips store, column and chunk by their versions, then reads the row marks"
            },
            config: json!({
                fields::WRITING: form.name(),
                "toggles": if form == Writing::EnabledRuns { json!("on exactly for the moving rows: the best case") } else { Value::Null },
                fields::FRACTION_REALLY_CHANGED: fraction,
                "rows_really_changed": moving,
                "rows_per_chunk": rows_per_chunk,
                "component": if form.pose() { "PoseF64: [f64; 3] and [f32; 4], 40 bytes" } else { "Position: 3 × f32, 12 bytes" },
            }),
            kernel: Box::new(WriterReader {
                state: MarkedWorld {
                    world,
                    archetype,
                    handles,
                    enabled,
                    since,
                    out_positions: Vec::with_capacity(if form.pose() { 0 } else { n }),
                    out_poses: Vec::with_capacity(if form.pose() { n } else { 0 }),
                },
                form,
                n,
                moving,
                passes: 0,
                found: 0,
                failed: false,
                check: IntegrationCheck::new(&pop.positions, &pop.velocities),
                poses,
            }),
            classes: None,
        });
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> ChunkRule {
        ChunkRule {
            target_bytes: Some(2048),
            min_rows: 64,
            max_rows: 1 << 14,
            spare_per_column: 1,
            segment_blocks: 4,
        }
    }

    #[test]
    fn runs_are_found_across_words() {
        let words = [0b1110_0000u64 | (1 << 63), 0b11, 0];
        assert_eq!(next_set(&words, 0, 192), 5);
        assert_eq!(next_clear(&words, 5, 192), 8);
        assert_eq!(next_set(&words, 8, 192), 63);
        assert_eq!(next_clear(&words, 63, 192), 66);
        assert_eq!(next_set(&words, 66, 192), 192);
        assert_eq!(next_clear(&words, 0, 3), 0);
        assert_eq!(next_set(&words, 0, 4), 4);
    }

    #[test]
    fn every_form_finds_what_it_must() {
        for fraction in [0.01, 0.1, 1.0] {
            let cases = marking_cases(3000, fraction, 5, rule());
            assert!(cases.is_ok(), "{:?}", cases.as_ref().err());
            for mut case in cases.unwrap_or_default() {
                let mut times = vec![Duration::ZERO; 3];
                case.kernel.run(4, &mut times);
                let checked = case.kernel.check();
                assert!(checked.is_ok(), "{}: {checked:?}", case.id());
            }
        }
    }

    #[test]
    fn b1_builds_every_load() {
        let sizes = [
            ChunkSize {
                label: "a".into(),
                rule: rule(),
            },
            ChunkSize {
                label: "none".into(),
                rule: ChunkRule {
                    target_bytes: None,
                    ..rule()
                },
            },
        ];
        for op in ["A1", "A2", "A3", "A4"] {
            let cases = chunk_size_cases(op, 500, 1, &sizes, 0.1);
            assert!(cases.is_ok(), "{op}: {:?}", cases.as_ref().err());
            for mut case in cases.unwrap_or_default() {
                let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
                case.kernel.run(3, &mut times);
                assert!(case.kernel.check().is_ok(), "{}", case.id());
            }
        }
    }
}
