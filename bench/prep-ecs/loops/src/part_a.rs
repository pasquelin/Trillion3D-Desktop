//! Part A: storage and traversal, one thread (A7 apart, in `part_a7.rs`). Every candidate
//! gets the same population, in the same order, and does the same work: the same arithmetic in
//! the same order of operations, the same handles in the same shuffled order, the same
//! entities changed.

use crate::components::{Health, HealthSummarised, Mass, Position, Velocity, step_of_pass};
use crate::data::{Population, Rng, rank_of};
use crate::kernel::{
    Case, GroupFields, IntegrationCheck, Kernel, Metric, Written, timed_passes, timed_whole,
};
use crate::segmented::{self, SegmentedWorld};
use crate::t1::{self, ChunkRule, Handle, Prepared};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

// --- Integration: `p += v * dt` (A1, A2, B1) -------------------------------------------------

/// Reads the position of the entity of rank `i` in a state, for a check.
type PositionOf<S> = Box<dyn Fn(&S, usize) -> Option<Position>>;

/// A pass load of `n` entities: `step` runs one pass with the given step and says whether it
/// did its work (a refused borrow, a dead worker: false). With a check, a few entities are
/// replayed and read back; without one (a pass that writes nothing: the probes and the
/// overheads), only the passes' own answers are checked.
struct Integrate<S, F> {
    state: S,
    step: F,
    n: usize,
    passes: u64,
    check: Option<(IntegrationCheck, PositionOf<S>)>,
    failed: bool,
}

impl<S, F> Kernel for Integrate<S, F>
where
    F: FnMut(&mut S, f32) -> bool,
{
    fn metrics(&self) -> Vec<Metric> {
        vec![Metric::new("pass", "entity", self.n)]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let (state, step, failed) = (&mut self.state, &mut self.step, &mut self.failed);
        timed_whole(times, passes, &mut self.passes, |pass| {
            *failed |= !step(state, step_of_pass(pass));
        });
    }

    fn check(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("a pass failed".into());
        }
        match &self.check {
            Some((check, position_of)) => {
                check.verify(self.passes, |i| position_of(&self.state, i))
            }
            None => Ok(()),
        }
    }
}

/// An integration load, its positions checked by replay.
pub(crate) fn integrate_kernel<S: 'static>(
    state: S,
    pop: &Population,
    step: impl FnMut(&mut S, f32) -> bool + 'static,
    position_of: impl Fn(&S, usize) -> Option<Position> + 'static,
) -> Box<dyn Kernel> {
    Box::new(Integrate {
        state,
        step,
        n: pop.len(),
        passes: 0,
        check: Some((
            IntegrationCheck::new(&pop.positions, &pop.velocities),
            Box::new(position_of),
        )),
        failed: false,
    })
}

/// A pass load that writes nothing to read back (a probe, an overhead), divided by the same
/// `n` entities: only each pass's own answer is checked.
pub(crate) fn pass_kernel<S: 'static>(
    state: S,
    n: usize,
    step: impl FnMut(&mut S, f32) -> bool + 'static,
) -> Box<dyn Kernel> {
    Box::new(Integrate {
        state,
        step,
        n,
        passes: 0,
        check: None,
        failed: false,
    })
}

/// A component of an entity of the witness T1.
fn t1_component<T: t1::Stored>(w: &t1::World, h: Handle) -> Option<T> {
    let (a, row) = w.locate(h)?;
    w.store::<T>()?.get(a, row).copied()
}

/// A component of an entity of the witness T1-B, its chunk taken shared.
fn t1b_component<T: t1::Stored>(w: &CellWorld, h: Handle) -> Option<T> {
    let (a, row) = w.locate(h)?;
    let store = w.store::<T>().ok()?;
    let column = store.column(a)?;
    let (c, r) = column.locate(row);
    let chunk = column.chunks.get(c)?.try_borrow().ok()?;
    chunk.rows.get(r).copied()
}

/// The position of an entity of the witness T1.
pub fn t1_position(w: &t1::World, h: Handle) -> Option<Position> {
    t1_component(w, h)
}

/// The position of an entity of the witness T1-B.
pub fn t1b_position(w: &CellWorld, h: Handle) -> Option<Position> {
    t1b_component(w, h)
}

/// Which forms of each candidate an integration group builds.
pub struct Forms {
    pub t0: bool,
    pub t1: &'static [T1Form],
    pub t1b: bool,
    pub libraries: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum T1Form {
    /// Slices of each chunk, the chunk marked at once (`write_all`).
    RawSlices,
    /// Slices of each chunk, each row marked when it changes, without a branch.
    TrackedSlices,
    /// Row by row, a row marked when it is really written.
    Rows,
    /// The raw slices, the chunks of a column side by side in segments (second round,
    /// correction 2; not built without chunks: a column is one `Vec` already).
    RawSlicesSegmented,
}

impl T1Form {
    fn name(self) -> &'static str {
        match self {
            T1Form::RawSlices => "slices-raw",
            T1Form::TrackedSlices => "slices-tracked",
            T1Form::Rows => "rows",
            T1Form::RawSlicesSegmented => "slices-raw-segmented",
        }
    }
}

/// The name of a form, followed by `@label` when the group has a chunk label (B1).
fn labelled(form: &str, label: &str) -> String {
    if label.is_empty() {
        form.to_owned()
    } else {
        format!("{form}@{label}")
    }
}

/// The cases of `group`, each form followed by `label` as [`labelled`] writes it.
fn labelled_case<'a>(
    group: &'a GroupFields,
    label: &'a str,
) -> impl Fn(&'static str, &str, &'static str, Box<dyn Kernel>) -> Case + 'a {
    move |candidate, form, how, kernel| group.case(candidate, labelled(form, label), how, kernel)
}

/// The integration cases of one group: every form asked, on the same population.
pub fn integration_cases(
    part: &'static str,
    op: &'static str,
    pop: &Population,
    shape: Shape,
    rule: ChunkRule,
    forms: &Forms,
    label: &str,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    let bits = t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY);
    let group = GroupFields {
        part,
        op,
        n,
        config: json!({ "shape": shape.name(), "chunk": label, "chunk_layout": worlds::chunk_layout(rule, shape, false)?.json() }),
    };
    let mut cases = Vec::new();
    let case = labelled_case(&group, label);
    if forms.t0 {
        let t0 = worlds::t0(pop, shape);
        cases.push(case(
            "t0",
            "slices",
            "reference loop: one Vec per type, zipped",
            integrate_kernel(
                t0,
                pop,
                |s: &mut worlds::T0, dt| {
                    for (p, v) in s.positions.iter_mut().zip(&s.velocities) {
                        *p = p.integrated(v, dt);
                    }
                    true
                },
                |s: &worlds::T0, i| s.positions.get(i).copied(),
            ),
        ));
    }
    for &form in forms.t1 {
        // The form arranged by segments is built on T1's world converted, and not at all
        // without chunks; the others run on T1's own world, by their tracking.
        if form == T1Form::RawSlicesSegmented && rule.target_bytes.is_none() {
            continue;
        }
        let (w, handles) = worlds::t1(pop, shape, rule)?;
        let archetypes = w.matching(bits);
        let tracking = match form {
            T1Form::RawSlicesSegmented => {
                let s = SegmentedWorld::from_world(w, rule.segment_blocks)
                    .ok_or("the witness T1 could not be arranged by segments")?;
                cases.push(case(
                    "t1",
                    form.name(),
                    "reference loop over the chunks of the witness, the chunks of a column side by side in segments of a fixed capacity, each chunk a range of its segment cut by `chunks_mut`, marked at once",
                    integrate_kernel(
                        (s, archetypes, handles),
                        pop,
                        |s: &mut (SegmentedWorld, Vec<usize>, Vec<Handle>), dt| {
                            segmented::integrate_raw(&mut s.0, &s.1, dt).is_some()
                        },
                        |s, i| s.0.position(*s.2.get(i)?),
                    ),
                ));
                continue;
            }
            T1Form::RawSlices => None,
            T1Form::TrackedSlices => Some(t1::Tracking::Slice),
            T1Form::Rows => Some(t1::Tracking::Rows),
        };
        cases.push(case(
            "t1",
            form.name(),
            "reference loop over the chunks of the witness",
            integrate_kernel(
                (w, archetypes, handles),
                pop,
                move |s: &mut (t1::World, Vec<usize>, Vec<Handle>), dt| {
                    match tracking {
                        None => t1::integrate_raw(&mut s.0, &s.1, dt),
                        Some(t1::Tracking::Slice) => {
                            t1::integrate_tracked(&mut s.0, &s.1, dt, t1::Tracking::Slice)
                        }
                        Some(t1::Tracking::Rows) => {
                            t1::integrate_tracked(&mut s.0, &s.1, dt, t1::Tracking::Rows)
                        }
                    }
                    .is_some()
                },
                |s, i| t1_position(&s.0, *s.2.get(i)?),
            ),
        ));
    }
    if forms.t1b {
        let (w, handles) = worlds::t1(pop, shape, rule)?;
        let archetypes = w.matching(bits);
        let cells = CellWorld::from_world(w);
        let counts = archetypes
            .iter()
            .map(|&a| t1b::chunk_count(&cells, a))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("T1-B: {e:?}"))?;
        cases.push(case(
            "t1b",
            "slices-raw",
            "reference loop over the chunks, each store and chunk borrowed through its cell",
            integrate_kernel(
                (cells, archetypes, counts, handles, 1u64),
                pop,
                |s: &mut (CellWorld, Vec<usize>, Vec<usize>, Vec<Handle>, u64), dt| {
                    s.4 += 1;
                    // The stores taken once per pass, as a task takes them once.
                    let Ok(stores) = s.0.integration_stores() else {
                        return false;
                    };
                    s.1.iter()
                        .zip(&s.2)
                        .all(|(&a, &c)| stores.integrate_range(a, 0..c, dt, s.4, false).is_ok())
                        && stores.mark_written(&s.1, s.4).is_ok()
                },
                |s, i| t1b_position(&s.0, *s.3.get(i)?),
            ),
        ));
    }
    if forms.libraries {
        cases.extend(library_integration(
            pop,
            shape,
            &|candidate, form, how, kernel| case(candidate, form, how, kernel),
        )?);
    }
    Ok(cases)
}

pub(crate) type BevyIntegrate = (
    bevy_ecs::world::World,
    bevy_ecs::query::QueryState<(Written<'static, Position>, &'static Velocity)>,
    Vec<bevy_ecs::entity::Entity>,
);
type HecsIntegrate = (
    hecs::World,
    hecs::PreparedQuery<(Written<'static, Position>, &'static Velocity)>,
    Vec<hecs::Entity>,
);

pub(crate) fn bevy_position(s: &BevyIntegrate, i: usize) -> Option<Position> {
    s.0.get::<Position>(*s.2.get(i)?).copied()
}

fn hecs_position(s: &HecsIntegrate, i: usize) -> Option<Position> {
    s.0.get::<&Position>(*s.2.get(i)?).ok().map(|p| *p)
}

pub(crate) fn bevy_state(pop: &Population, shape: Shape) -> Result<BevyIntegrate, String> {
    let (mut w, entities) = worlds::bevy(pop, shape)?;
    let state = w.query::<(&mut Position, &Velocity)>();
    Ok((w, state, entities))
}

fn hecs_state(pop: &Population, shape: Shape) -> Result<HecsIntegrate, String> {
    let (w, entities) = worlds::hecs(pop, shape)?;
    Ok((w, hecs::PreparedQuery::new(), entities))
}

/// Makes a case of a group from its candidate, form, description and load.
type CaseMaker<'a> = dyn Fn(&'static str, &str, &'static str, Box<dyn Kernel>) -> Case + 'a;

/// The integration forms of `bevy_ecs` and `hecs`.
fn library_integration(
    pop: &Population,
    shape: Shape,
    case: &CaseMaker,
) -> Result<Vec<Case>, String> {
    Ok(vec![
        case(
            "bevy_ecs",
            "rows",
            "its query, entity by entity (`QueryState::iter_mut`), each row marked by `Mut`",
            integrate_kernel(
                bevy_state(pop, shape)?,
                pop,
                |s: &mut BevyIntegrate, dt| {
                    s.1.iter_mut(&mut s.0)
                        .for_each(|(mut p, v)| *p = p.integrated(v, dt));
                    true
                },
                bevy_position,
            ),
        ),
        case(
            "bevy_ecs",
            "slices",
            "its contiguous query (`QueryState::contiguous_iter_mut`), slices of each table, every row marked",
            integrate_kernel(
                bevy_state(pop, shape)?,
                pop,
                |s: &mut BevyIntegrate, dt| {
                    let Ok(tables) = s.1.contiguous_iter_mut(&mut s.0) else {
                        return false;
                    };
                    for (mut ps, vs) in tables {
                        let ps: &mut [Position] = &mut ps;
                        for (p, v) in ps.iter_mut().zip(vs) {
                            *p = p.integrated(v, dt);
                        }
                    }
                    true
                },
                bevy_position,
            ),
        ),
        case(
            "hecs",
            "rows",
            "its prepared query on `&mut World` (`PreparedQuery::query_mut`), entity by entity, no run-time borrow",
            integrate_kernel(
                hecs_state(pop, shape)?,
                pop,
                |s: &mut HecsIntegrate, dt| {
                    s.1.query_mut(&mut s.0)
                        .for_each(|(p, v)| *p = p.integrated(v, dt));
                    true
                },
                hecs_position,
            ),
        ),
        case(
            "hecs",
            "rows-shared",
            "its prepared query on `&World` (`PreparedQuery::query`), the form of the switch: borrows checked at run time",
            integrate_kernel(
                hecs_state(pop, shape)?,
                pop,
                |s: &mut HecsIntegrate, dt| {
                    s.1.query(&s.0)
                        .iter()
                        .for_each(|(p, v)| *p = p.integrated(v, dt));
                    true
                },
                hecs_position,
            ),
        ),
        case(
            "hecs",
            "slices-shared",
            "the columns of each archetype on `&World` (`Archetype::get`), borrowed at run time, zipped",
            integrate_kernel(
                hecs_state(pop, shape)?,
                pop,
                |s: &mut HecsIntegrate, dt| {
                    for a in s.0.archetypes() {
                        let (Some(mut ps), Some(vs)) =
                            (a.get::<&mut Position>(), a.get::<&Velocity>())
                        else {
                            continue;
                        };
                        for (p, v) in ps.iter_mut().zip(vs.iter()) {
                            *p = p.integrated(v, dt);
                        }
                    }
                    true
                },
                hecs_position,
            ),
        ),
    ])
}

// --- A3: reads by handle -------------------------------------------------------------------

/// A load of reads: `step` sums the `Health` of every handle, in their order.
struct Reads<S, F> {
    state: S,
    step: F,
    n: usize,
    expected: f32,
    last: Option<f32>,
}

impl<S, F: FnMut(&mut S) -> Option<f32>> Kernel for Reads<S, F> {
    fn metrics(&self) -> Vec<Metric> {
        vec![Metric::new("pass", "read", self.n)]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let (state, step, last) = (&mut self.state, &mut self.step, &mut self.last);
        timed_passes(times, passes, || {
            *last = black_box(step(state));
        });
    }

    fn check(&mut self) -> Result<(), String> {
        match self.last {
            Some(sum) if sum.to_bits() == self.expected.to_bits() => Ok(()),
            got => Err(format!("sum {got:?}, expected {}", self.expected)),
        }
    }
}

fn reads<S: 'static>(
    state: S,
    n: usize,
    expected: f32,
    step: impl FnMut(&mut S) -> Option<f32> + 'static,
) -> Box<dyn Kernel> {
    Box::new(Reads {
        state,
        step,
        n,
        expected,
        last: None,
    })
}

/// A prepared table kept from one pass to the next, empty between them.
type PreparedTable<T> = Vec<Option<Prepared<'static, T>>>;

/// The sum of `Health` read through `hs` by a prepared table: entity table, prepared table,
/// chunk, row.
fn sum_prepared(
    w: &t1::World,
    hs: &[Handle],
    table: &[Option<Prepared<'_, Health>>],
) -> Option<f32> {
    let mut sum = 0.0f32;
    for &h in hs {
        let (a, row) = w.locate(h)?;
        sum += table.get(a)?.as_ref()?.get(row)?.0;
    }
    Some(sum)
}

/// A3 and B1 A3: the `Health` of every entity read through its handle, in a shuffled order.
pub fn read_cases(
    part: &'static str,
    pop: &Population,
    seed: u64,
    rule: ChunkRule,
    label: &str,
    all: bool,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    let order = Rng::new(seed, "A3 order").permutation(n);
    let expected = order.iter().fold(0.0f32, |s, &i| s + pop.healths[i].0);
    let group = GroupFields {
        part,
        op: "A3",
        n,
        config: json!({ "shape": Shape::Tagged.name(), "order": "shuffled", "chunk": label, "chunk_layout": worlds::chunk_layout(rule, Shape::Tagged, false)?.json() }),
    };
    let case = labelled_case(&group, label);
    let mut cases = Vec::new();
    {
        let (w, handles) = worlds::t1(pop, Shape::Tagged, rule)?;
        let hs: Vec<Handle> = order.iter().map(|&i| handles[i]).collect();
        cases.push(case(
            "t1",
            "get",
            "reference loop: entity table, the store's column of the archetype, chunk, row",
            reads((w, hs), n, expected, |s: &mut (t1::World, Vec<Handle>)| {
                let (w, hs) = (&s.0, &s.1);
                let store = w.store::<Health>()?;
                let mut sum = 0.0f32;
                for &h in hs {
                    let (a, row) = w.locate(h)?;
                    sum += store.get(a, row)?.0;
                }
                Some(sum)
            }),
        ));
    }
    {
        let (w, handles) = worlds::t1(pop, Shape::Tagged, rule)?;
        let hs: Vec<Handle> = order.iter().map(|&i| handles[i]).collect();
        let table: PreparedTable<Health> = Vec::with_capacity(w.archetypes.len());
        cases.push(case(
            "t1",
            "get-prepared",
            "reference loop: the prepared query of the design, made once per pass and timed with it (for each archetype, the chunks of its column, or nothing); then entity table, prepared table, chunk, row",
            reads(
                (w, hs, table),
                n,
                expected,
                |s: &mut (t1::World, Vec<Handle>, PreparedTable<Health>)| {
                    let (w, hs) = (&s.0, &s.1);
                    let store = w.store::<Health>()?;
                    let mut table: Vec<Option<Prepared<'_, Health>>> = std::mem::take(&mut s.2);
                    store.prepare(w.archetypes.len(), &mut table);
                    let sum = sum_prepared(w, hs, &table);
                    s.2 = t1::recycled(table);
                    sum
                },
            ),
        ));
    }
    if all {
        let (w, handles) = worlds::t1(pop, Shape::Tagged, rule)?;
        let hs: Vec<Handle> = order.iter().map(|&i| handles[i]).collect();
        cases.push(case(
            "t1b",
            "get",
            "reference loop: the store borrowed once, each chunk borrowed shared per read",
            reads(
                (CellWorld::from_world(w), hs),
                n,
                expected,
                |s: &mut (CellWorld, Vec<Handle>)| t1b::read_health(&s.0, &s.1).ok(),
            ),
        ));
        let (w, handles) = worlds::t1(pop, Shape::Tagged, rule)?;
        let hs: Vec<Handle> = order.iter().map(|&i| handles[i]).collect();
        let table: t1b::CellTable<Health> = Vec::with_capacity(w.archetypes.len());
        cases.push(case(
            "t1b",
            "get-prepared",
            "reference loop: the store borrowed once, the prepared query made once per pass and timed with it, then each chunk borrowed shared per read",
            reads(
                (CellWorld::from_world(w), hs, table),
                n,
                expected,
                |s: &mut (CellWorld, Vec<Handle>, t1b::CellTable<Health>)| {
                    t1b::read_health_prepared(&s.0, &s.1, &mut s.2).ok()
                },
            ),
        ));
        let t0 = worlds::t0(pop, Shape::Tagged);
        cases.push(case(
            "t0",
            "index",
            "reference loop: an index into one Vec",
            reads(
                (t0, order.clone()),
                n,
                expected,
                |s: &mut (worlds::T0, Vec<usize>)| {
                    let mut sum = 0.0f32;
                    for &i in &s.1 {
                        sum += s.0.healths.get(i)?.0;
                    }
                    Some(sum)
                },
            ),
        ));
        let (mut w, entities) = worlds::bevy(pop, Shape::Tagged)?;
        let es: Vec<_> = order.iter().map(|&i| entities[i]).collect();
        let state = w.query::<&Health>();
        cases.push(case(
            "bevy_ecs",
            "get",
            "its query's `get` (`QueryState::query_manual`, then `Query::get`)",
            reads(
                (w, state, es),
                n,
                expected,
                |s: &mut (
                    bevy_ecs::world::World,
                    bevy_ecs::query::QueryState<&'static Health>,
                    Vec<bevy_ecs::entity::Entity>,
                )| {
                    let q = s.1.query_manual(&s.0);
                    let mut sum = 0.0f32;
                    for &e in &s.2 {
                        sum += q.get(e).ok()?.0;
                    }
                    Some(sum)
                },
            ),
        ));
        for shared in [false, true] {
            let (w, entities) = worlds::hecs(pop, Shape::Tagged)?;
            let es: Vec<_> = order.iter().map(|&i| entities[i]).collect();
            let kernel = if shared {
                reads(
                    (w, es),
                    n,
                    expected,
                    |s: &mut (hecs::World, Vec<hecs::Entity>)| {
                        let view = s.0.view::<&Health>();
                        let mut sum = 0.0f32;
                        for &e in &s.1 {
                            sum += view.get(e)?.0;
                        }
                        Some(sum)
                    },
                )
            } else {
                reads(
                    (w, hecs::PreparedQuery::<&Health>::new(), es),
                    n,
                    expected,
                    |s: &mut (
                        hecs::World,
                        hecs::PreparedQuery<&'static Health>,
                        Vec<hecs::Entity>,
                    )| {
                        let view = s.1.view_mut(&mut s.0);
                        let mut sum = 0.0f32;
                        for &e in &s.2 {
                            sum += view.get(e)?.0;
                        }
                        Some(sum)
                    },
                )
            };
            cases.push(case(
                "hecs",
                if shared { "view-shared" } else { "view" },
                if shared {
                    "its view on `&World` (`World::view`), the form of the switch: one borrow per pass"
                } else {
                    "its prepared view on `&mut World` (`PreparedQuery::view_mut`, then `get`)"
                },
                kernel,
            ));
        }
    }
    Ok(cases)
}

// --- A4: add then remove `Mass` through each candidate's deferred queue -------------------------

/// A load of structural changes: `pass` queues the additions and applies them, then the
/// removals; `holders` counts the entities with `Mass`.
struct Changes<S, F, H> {
    state: S,
    pass: F,
    holders: H,
    picked: usize,
    failed: bool,
}

impl<S, F: FnMut(&mut S, bool) -> bool, H: Fn(&mut S) -> usize> Kernel for Changes<S, F, H> {
    fn metrics(&self) -> Vec<Metric> {
        vec![Metric::new("pass", "change", 2 * self.picked)]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let (state, pass, failed) = (&mut self.state, &mut self.pass, &mut self.failed);
        timed_passes(times, passes, || {
            *failed |= !(pass(state, true) && pass(state, false));
        });
    }

    fn check(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("a change was refused".into());
        }
        let ok = (self.pass)(&mut self.state, true);
        let after_add = (self.holders)(&mut self.state);
        let ok = ok && (self.pass)(&mut self.state, false);
        let after_remove = (self.holders)(&mut self.state);
        if ok && after_add == self.picked && after_remove == 0 {
            Ok(())
        } else {
            Err(format!(
                "with Mass after the additions: {after_add} (expected {}), after the removals: {after_remove}",
                self.picked
            ))
        }
    }
}

fn changes<S: 'static>(
    state: S,
    picked: usize,
    pass: impl FnMut(&mut S, bool) -> bool + 'static,
    holders: impl Fn(&mut S) -> usize + 'static,
) -> Box<dyn Kernel> {
    Box::new(Changes {
        state,
        pass,
        holders,
        picked,
        failed: false,
    })
}

/// The key of a case's configuration that says how many heap allocations and reallocations a
/// pass of it must make in steady state (the corrected forms of T1 in A4 and A5: none); the
/// count of the allocations reads it (`main.rs`).
pub const ALLOCATIONS_EXPECTED: &str = "allocations_expected_per_pass";

/// `rule` with every chunk a column empties kept in its reserve, without a ceiling (second
/// round, correction 3: the design gives memory back at its step `trim` only).
fn keeping(rule: ChunkRule) -> ChunkRule {
    ChunkRule {
        spare_per_column: usize::MAX,
        ..rule
    }
}

/// The value of `Mass` given to the entity of rank `i`.
fn mass_of(i: usize) -> Mass {
    Mass(1.0 + (i % 7) as f32)
}

/// A4 and B1 A4: `Mass` added to `fraction` of the entities, drawn at random, then removed, by
/// the candidate's deferred queue applied at once.
pub fn change_cases(
    part: &'static str,
    pop: &Population,
    fraction: f64,
    seed: u64,
    rule: ChunkRule,
    label: &str,
    all: bool,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    // Rounded to the nearest whole entity: the count the load announces.
    let count = (n as f64 * fraction).round() as usize;
    let picked = Rng::new(seed, "A4 picked").pick(n, count);
    let group = GroupFields {
        part,
        op: "A4",
        n,
        config: json!({
            "shape": Shape::Living.name(),
            "fraction": fraction,
            "changed_entities": count,
            "chunk": label,
            "chunk_layout": worlds::chunk_layout(rule, Shape::Living, false)?.json(),
            // The archetype the changed entities go through, one column more.
            "chunk_layout_with_mass": worlds::chunk_layout(rule, Shape::Living, true)?.json(),
        }),
    };
    let case = labelled_case(&group, label);
    let mut cases = Vec::new();
    for kept in [false, true] {
        let (w, handles) = worlds::t1(pop, Shape::Living, if kept { keeping(rule) } else { rule })?;
        let hs: Vec<(Handle, Mass)> = picked.iter().map(|&i| (handles[i], mass_of(i))).collect();
        let (form, how) = if kept {
            (
                "deferred-kept-blocks",
                "reference loop: records in a Vec kept between passes, applied in order (one move per store); every chunk a column empties kept in its reserve, without a ceiling (second round, correction 3)",
            )
        } else {
            (
                "deferred",
                "reference loop: records in a Vec kept between passes, applied in order (one move per store)",
            )
        };
        let mut made = case(
            "t1",
            form,
            how,
            changes(
                (w, hs, t1::DeferredQueue::default()),
                count,
                |s: &mut (t1::World, Vec<(Handle, Mass)>, t1::DeferredQueue), add| {
                    let (w, hs, q) = (&mut s.0, &s.1, &mut s.2);
                    if add {
                        q.0.extend(hs.iter().map(|&(h, m)| t1::Deferred::AddMass(h, m)));
                    } else {
                        q.0.extend(hs.iter().map(|&(h, _)| t1::Deferred::RemoveMass(h)));
                    }
                    q.apply(w) == 0
                },
                |s| {
                    let w = &s.0;
                    w.matching(t1::bit(t1::MASS))
                        .iter()
                        .map(|&a| w.archetypes[a].len())
                        .sum()
                },
            ),
        );
        if kept {
            made.config[ALLOCATIONS_EXPECTED] = json!(0);
        }
        cases.push(made);
    }
    if all {
        let (w, entities) = worlds::hecs(pop, Shape::Living)?;
        let es: Vec<_> = picked.iter().map(|&i| (entities[i], mass_of(i))).collect();
        cases.push(case(
            "hecs",
            "insert-remove",
            "`World::insert_one` and `World::remove_one` on `&mut World`, entity by entity in the order of the list, no command buffer: the form of the switch",
            changes(
                (w, es),
                count,
                |s: &mut (hecs::World, Vec<(hecs::Entity, Mass)>), add| {
                    let (w, es) = (&mut s.0, &s.1);
                    es.iter().all(|&(e, m)| {
                        if add {
                            w.insert_one(e, m).is_ok()
                        } else {
                            w.remove_one::<Mass>(e).is_ok()
                        }
                    })
                },
                |s| s.0.query::<&Mass>().iter().count(),
            ),
        ));
        let (w, entities) = worlds::bevy(pop, Shape::Living)?;
        let es: Vec<_> = picked.iter().map(|&i| (entities[i], mass_of(i))).collect();
        cases.push(case(
            "bevy_ecs",
            "commands",
            "its command queue (`Commands` over a `CommandQueue`), applied by `CommandQueue::apply`",
            changes(
                (w, es, bevy_ecs::world::CommandQueue::default()),
                count,
                |s: &mut (bevy_ecs::world::World, Vec<(bevy_ecs::entity::Entity, Mass)>, bevy_ecs::world::CommandQueue), add| {
                    let (w, es, q) = (&mut s.0, &s.1, &mut s.2);
                    {
                        let mut commands = bevy_ecs::system::Commands::new(q, w);
                        for &(e, m) in es {
                            if add {
                                commands.entity(e).insert(m);
                            } else {
                                commands.entity(e).remove::<Mass>();
                            }
                        }
                    }
                    q.apply(w);
                    true
                },
                |s| {
                    let mut q = s.0.query::<&Mass>();
                    q.iter(&s.0).count()
                },
            ),
        ));
        let (w, entities) = worlds::bevy(pop, Shape::Living)?;
        let es: Arc<[(bevy_ecs::entity::Entity, Mass)]> =
            picked.iter().map(|&i| (entities[i], mass_of(i))).collect();
        cases.push(case(
            "bevy_ecs",
            "commands-batch",
            "its command queue: the additions by one `Commands::insert_batch` (which takes its list by value, `'static`: the list kept behind an `Arc`, read by an iterator that holds it and an index, nothing copied), the removals by `remove` per entity; applied by `CommandQueue::apply`",
            changes(
                (w, es, bevy_ecs::world::CommandQueue::default()),
                count,
                |s: &mut (bevy_ecs::world::World, Arc<[(bevy_ecs::entity::Entity, Mass)]>, bevy_ecs::world::CommandQueue), add| {
                    let (w, es, q) = (&mut s.0, &s.1, &mut s.2);
                    {
                        let mut commands = bevy_ecs::system::Commands::new(q, w);
                        if add {
                            // The list shared, not copied: an atomic increment.
                            let list = Arc::clone(es);
                            commands.insert_batch(SharedList { list, at: 0 });
                        } else {
                            for &(e, _) in es.iter() {
                                commands.entity(e).remove::<Mass>();
                            }
                        }
                    }
                    q.apply(w);
                    true
                },
                |s| {
                    let mut q = s.0.query::<&Mass>();
                    q.iter(&s.0).count()
                },
            ),
        ));
        let (w, entities) = worlds::hecs(pop, Shape::Living)?;
        let es: Vec<_> = picked.iter().map(|&i| (entities[i], mass_of(i))).collect();
        cases.push(case(
            "hecs",
            "command-buffer",
            "its command buffer (`CommandBuffer::insert_one`, `remove_one`), applied by `run_on`",
            changes(
                (w, es, hecs::CommandBuffer::new()),
                count,
                |s: &mut (hecs::World, Vec<(hecs::Entity, Mass)>, hecs::CommandBuffer), add| {
                    let (w, es, q) = (&mut s.0, &s.1, &mut s.2);
                    for &(e, m) in es {
                        if add {
                            q.insert_one(e, m);
                        } else {
                            q.remove_one::<Mass>(e);
                        }
                    }
                    q.run_on(w);
                    true
                },
                |s| s.0.query::<&Mass>().iter().count(),
            ),
        ));
    }
    Ok(cases)
}

/// A list shared behind an `Arc`, given by value one element after another: what an API that
/// takes its iterator by value and `'static` reads, without the list being copied.
struct SharedList<T> {
    list: Arc<[T]>,
    at: usize,
}

impl<T: Copy> Iterator for SharedList<T> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        let x = *self.list.get(self.at)?;
        self.at += 1;
        Some(x)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.list.len().saturating_sub(self.at);
        (left, Some(left))
    }
}

impl<T: Copy> ExactSizeIterator for SharedList<T> {}

// --- A5: creations and destructions in steady state ------------------------------------------

/// A load of creations and destructions: each pass creates `fresh.len()` entities, then
/// destroys as many drawn at random among the live ones (`picks`); the two timed apart.
struct Lifecycle<S, C, D, L> {
    state: S,
    create: C,
    destroy: D,
    live: L,
    fresh: Population,
    picks: Vec<u64>,
    base: usize,
    failed: bool,
}

impl<S, C, D, L> Kernel for Lifecycle<S, C, D, L>
where
    C: FnMut(&mut S, &Population) -> bool,
    D: FnMut(&mut S, &[u64]) -> bool,
    L: Fn(&S) -> Result<usize, String>,
{
    fn metrics(&self) -> Vec<Metric> {
        vec![
            Metric::new("create", "creation", self.fresh.len()),
            Metric::new("destroy", "destruction", self.picks.len()),
        ]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        for _ in 0..passes {
            let start = Instant::now();
            self.failed |= !(self.create)(&mut self.state, &self.fresh);
            let middle = Instant::now();
            self.failed |= !(self.destroy)(&mut self.state, &self.picks);
            let end = Instant::now();
            if let [create, destroy, ..] = times {
                *create += middle - start;
                *destroy += end - middle;
            }
        }
    }

    fn check(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("a creation or a destruction failed".into());
        }
        let live = (self.live)(&self.state)?;
        if live == self.base {
            Ok(())
        } else {
            Err(format!("{live} live entities, expected {}", self.base))
        }
    }
}

/// A5: entities `Position`, `Velocity`, `Health` created then destroyed at random, the
/// population back to `n` after each pass.
pub fn lifecycle_cases(
    pop: &Population,
    churn: usize,
    seed: u64,
    rule: ChunkRule,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    let fresh = Population::draw(churn, seed, "A5 fresh");
    let mut rng = Rng::new(seed, "A5 picks");
    let picks: Vec<u64> = (0..churn).map(|_| rng.next_u64()).collect();
    let group = GroupFields {
        part: "A",
        op: "A5",
        n,
        config: json!({ "shape": Shape::Living.name(), "created_and_destroyed_per_pass": churn, "chunk_layout": worlds::chunk_layout(rule, Shape::Living, false)?.json() }),
    };
    let mut cases = Vec::new();
    let case = |candidate: &'static str, form: &str, how: &'static str, kernel: Box<dyn Kernel>| {
        group.case(candidate, form.to_owned(), how, kernel)
    };
    {
        let (w, handles) = worlds::t1(pop, Shape::Living, rule)?;
        cases.push(case(
            "t1",
            "one-by-one",
            "reference loop: `spawn` per entity (the witness has no batch creation), `despawn` per entity",
            boxed_lifecycle(
                (w, handles),
                |s: &mut (t1::World, Vec<Handle>), f: &Population| {
                    for i in 0..f.len() {
                        match s
                            .0
                            .spawn((f.positions[i], f.velocities[i], f.healths[i]), 0)
                        {
                            Some(h) => s.1.push(h),
                            None => return false,
                        }
                    }
                    true
                },
                |s: &mut (t1::World, Vec<Handle>), picks: &[u64]| {
                    picks.iter().all(|&d| {
                        let h = s.1.swap_remove(rank_of(d, s.1.len()));
                        s.0.despawn(h).is_some()
                    })
                },
                |s: &(t1::World, Vec<Handle>)| {
                    let alive = s.1.iter().filter(|&&h| s.0.locate(h).is_some()).count();
                    if alive == s.1.len() && s.0.len() == alive {
                        Ok(alive)
                    } else {
                        Err(format!(
                            "{alive} of {} handles alive, {} entities",
                            s.1.len(),
                            s.0.len()
                        ))
                    }
                },
                &fresh,
                &picks,
                n,
            ),
        ));
    }
    {
        let (w, handles) = worlds::t1(pop, Shape::Living, keeping(rule))?;
        let gone: Vec<Handle> = Vec::with_capacity(churn);
        let mut made = case(
            "t1",
            "batch",
            "reference loop (second round, correction 3): creation by batch (the handles taken in order in one pass over the entity table, then each store pushes its rows at once); the entities to destroy drawn as in the other forms, then destroyed grouped by store (the rows placed and sorted from the last, each store drops them by swaps that never move one still to drop); every chunk a column empties kept in its reserve, without a ceiling",
            boxed_lifecycle(
                (w, handles, gone),
                |s: &mut (t1::World, Vec<Handle>, Vec<Handle>), f: &Population| {
                    let columns = (
                        f.positions.as_slice(),
                        f.velocities.as_slice(),
                        f.healths.as_slice(),
                    );
                    s.0.create_batch(columns, 0, &mut s.1).is_some()
                },
                |s: &mut (t1::World, Vec<Handle>, Vec<Handle>), picks: &[u64]| {
                    s.2.clear();
                    for &d in picks {
                        let h = s.1.swap_remove(rank_of(d, s.1.len()));
                        s.2.push(h);
                    }
                    s.0.destroy_batch(&s.2).is_some()
                },
                |s: &(t1::World, Vec<Handle>, Vec<Handle>)| {
                    let alive = s.1.iter().filter(|&&h| s.0.locate(h).is_some()).count();
                    let dead = s.2.iter().all(|&h| s.0.locate(h).is_none());
                    if alive != s.1.len() || s.0.len() != alive || !dead {
                        return Err(format!(
                            "{alive} of {} handles alive, {} entities, the last destroyed all dead: {dead}",
                            s.1.len(),
                            s.0.len()
                        ));
                    }
                    // Each live handle at the row of its archetype the entity table gives, each
                    // entity of an archetype where the table puts it, and each column of each
                    // store as long as its archetype.
                    if let Some(&h) = s.1.iter().find(|&&h| {
                        s.0.locate(h).is_none_or(|(a, row)| {
                            s.0.archetypes.get(a).and_then(|x| x.entities.get(row)) != Some(&h)
                        })
                    }) {
                        return Err(format!("{h:?} is not at the row the entity table gives"));
                    }
                    match s.0.layout_error() {
                        None => Ok(alive),
                        Some(wrong) => Err(wrong),
                    }
                },
                &fresh,
                &picks,
                n,
            ),
        );
        // The corrected form of T1 must allocate nothing in steady state.
        made.config[ALLOCATIONS_EXPECTED] = json!(0);
        cases.push(made);
    }
    for batch in [false, true] {
        let (form, how) = if batch {
            ("batch", "`World::spawn_batch`, `World::despawn` per entity")
        } else {
            (
                "one-by-one",
                "`World::spawn` per entity, `World::despawn` per entity",
            )
        };
        let (w, entities) = worlds::bevy(pop, Shape::Living)?;
        cases.push(case(
            "bevy_ecs",
            form,
            how,
            boxed_lifecycle(
                (w, entities),
                move |s: &mut (bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>),
                      f: &Population| {
                    if batch {
                        let made = s.0.spawn_batch(
                            (0..f.len()).map(|i| (f.positions[i], f.velocities[i], f.healths[i])),
                        );
                        s.1.extend(made);
                    } else {
                        for i in 0..f.len() {
                            let e =
                                s.0.spawn((f.positions[i], f.velocities[i], f.healths[i]))
                                    .id();
                            s.1.push(e);
                        }
                    }
                    true
                },
                |s: &mut (bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>), picks: &[u64]| {
                    picks.iter().all(|&d| {
                        let e = s.1.swap_remove(rank_of(d, s.1.len()));
                        s.0.despawn(e)
                    })
                },
                |s: &(bevy_ecs::world::World, Vec<bevy_ecs::entity::Entity>)| {
                    let alive = s.1.iter().filter(|&&e| s.0.get_entity(e).is_ok()).count();
                    if alive == s.1.len() {
                        Ok(alive)
                    } else {
                        Err(format!("{alive} of {} handles alive", s.1.len()))
                    }
                },
                &fresh,
                &picks,
                n,
            ),
        ));
        let (w, entities) = worlds::hecs(pop, Shape::Living)?;
        cases.push(case(
            "hecs",
            form,
            how,
            boxed_lifecycle(
                (w, entities),
                move |s: &mut (hecs::World, Vec<hecs::Entity>), f: &Population| {
                    if batch {
                        let made = s.0.spawn_batch(
                            (0..f.len()).map(|i| (f.positions[i], f.velocities[i], f.healths[i])),
                        );
                        s.1.extend(made);
                    } else {
                        for i in 0..f.len() {
                            let e = s.0.spawn((f.positions[i], f.velocities[i], f.healths[i]));
                            s.1.push(e);
                        }
                    }
                    true
                },
                |s: &mut (hecs::World, Vec<hecs::Entity>), picks: &[u64]| {
                    picks.iter().all(|&d| {
                        let e = s.1.swap_remove(rank_of(d, s.1.len()));
                        s.0.despawn(e).is_ok()
                    })
                },
                |s: &(hecs::World, Vec<hecs::Entity>)| {
                    let alive = s.1.iter().filter(|&&e| s.0.contains(e)).count();
                    if alive == s.1.len() && s.0.len() as usize == alive {
                        Ok(alive)
                    } else {
                        Err(format!(
                            "{alive} of {} handles alive, {} entities",
                            s.1.len(),
                            s.0.len()
                        ))
                    }
                },
                &fresh,
                &picks,
                n,
            ),
        ));
    }
    Ok(cases)
}

fn boxed_lifecycle<S: 'static>(
    state: S,
    create: impl FnMut(&mut S, &Population) -> bool + 'static,
    destroy: impl FnMut(&mut S, &[u64]) -> bool + 'static,
    live: impl Fn(&S) -> Result<usize, String> + 'static,
    fresh: &Population,
    picks: &[u64],
    base: usize,
) -> Box<dyn Kernel> {
    Box::new(Lifecycle {
        state,
        create,
        destroy,
        live,
        fresh: Population {
            positions: fresh.positions.clone(),
            velocities: fresh.velocities.clone(),
            healths: fresh.healths.clone(),
            tags: Vec::new(),
        },
        picks: picks.to_vec(),
        base,
        failed: false,
    })
}

// --- A6: the reader of changes ---------------------------------------------------------------

/// A load of change detection: an untimed writer changes `Health` on the rows it was given
/// (none at 0 %), then the timed reader finds the rows changed since its last pass, copies
/// them into a buffer and sums them. With nothing to write, the passes are timed back to back,
/// each one advancing the version (or tick) the writer would have taken; a second metric then
/// times the same passes of that writer alone, which the reader's block contains.
struct ChangeRead<S, W, R> {
    state: S,
    write: W,
    read: R,
    n: usize,
    writes: usize,
    /// The rows the reader found at its last pass, and their sum.
    last: (usize, f32),
    passes: u64,
}

impl<S, W: FnMut(&mut S), R: FnMut(&mut S) -> (usize, f32)> Kernel for ChangeRead<S, W, R> {
    fn metrics(&self) -> Vec<Metric> {
        let reader = Metric::new("reader", "entity in the world", self.n);
        if self.writes == 0 {
            vec![
                reader,
                Metric::new("writer-alone", "entity in the world", self.n),
            ]
        } else {
            vec![reader]
        }
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        if self.writes == 0 {
            let [t, alone, ..] = times else { return };
            let start = Instant::now();
            // The writer called as in `writer-alone` below, behind the same barrier: the one
            // is taken from the other.
            for _ in 0..passes {
                (self.write)(black_box(&mut self.state));
                self.last = black_box((self.read)(&mut self.state));
            }
            *t += start.elapsed();
            let start = Instant::now();
            for _ in 0..passes {
                (self.write)(black_box(&mut self.state));
            }
            *alone += start.elapsed();
        } else {
            let Some(t) = times.first_mut() else { return };
            for _ in 0..passes {
                (self.write)(&mut self.state);
                let start = Instant::now();
                self.last = black_box((self.read)(&mut self.state));
                *t += start.elapsed();
            }
        }
        self.passes += passes;
    }

    fn check(&mut self) -> Result<(), String> {
        if self.passes > 1 && self.last.0 == self.writes {
            Ok(())
        } else {
            Err(format!(
                "the reader found {} rows, {} were written",
                self.last.0, self.writes
            ))
        }
    }

    fn facts(&mut self) -> Value {
        json!({ "rows_found_last_pass": self.last.0 })
    }
}

fn change_read<S: 'static>(
    state: S,
    n: usize,
    writes: usize,
    write: impl FnMut(&mut S) + 'static,
    read: impl FnMut(&mut S) -> (usize, f32) + 'static,
) -> Box<dyn Kernel> {
    Box::new(ChangeRead {
        state,
        write,
        read,
        n,
        writes,
        last: (0, 0.0),
        passes: 0,
    })
}

fn sum_of(rows: &[f32]) -> f32 {
    rows.iter().sum()
}

type BevyChanged = (
    bevy_ecs::world::World,
    Vec<bevy_ecs::entity::Entity>,
    bevy_ecs::query::QueryState<&'static Health, bevy_ecs::query::Changed<Health>>,
    Vec<f32>,
);
type BevySummarised = (
    bevy_ecs::world::World,
    Vec<bevy_ecs::entity::Entity>,
    bevy_ecs::query::QueryState<bevy_ecs::change_detection::Ref<'static, HealthSummarised>>,
    Vec<f32>,
);

/// A6: a writer changes `Health` on `fraction` of the rows (drawn once), or none; the reader
/// finds the rows changed since its last pass.
pub fn change_detection_cases(
    pop: &Population,
    fraction: f64,
    seed: u64,
    rule: ChunkRule,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    // Rounded to the nearest whole entity: the count the load announces.
    let writes = (n as f64 * fraction).round() as usize;
    let picked = Rng::new(seed, "A6 written").pick(n, writes);
    let group = GroupFields {
        part: "A",
        op: "A6",
        n,
        config: json!({ "shape": Shape::Living.name(), "fraction_written": fraction, "rows_written": writes, "chunk_layout": worlds::chunk_layout(rule, Shape::Living, false)?.json() }),
    };
    let mut cases = Vec::new();
    let mut case =
        |candidate: &'static str, form: &str, how: &'static str, kernel: Box<dyn Kernel>| {
            cases.push(group.case(
                candidate,
                format!("{form}@{}%", fraction * 100.0),
                how,
                kernel,
            ));
        };
    {
        let (w, handles) = worlds::t1(pop, Shape::Living, rule)?;
        let hs: Vec<Handle> = picked.iter().map(|&i| handles[i]).collect();
        let since = w.version;
        case(
            "t1",
            "versions",
            "reference loop: the store's version, then each column's, then each chunk's, then the row marks",
            change_read(
                (w, hs, since, Vec::with_capacity(n)),
                n,
                writes,
                |s: &mut (t1::World, Vec<Handle>, u64, Vec<Health>)| {
                    let w = &mut s.0;
                    let v = w.next_version();
                    for &h in &s.1 {
                        if let Some((a, row)) = w.locate(h)
                            && let Some(store) = w.store_mut::<Health>()
                            && let Some(old) = store.get(a, row).copied()
                        {
                            let _ = store.write(a, row, Health(old.0 + 1.0), v);
                        }
                    }
                },
                |s| {
                    s.3.clear();
                    let found =
                        s.0.store::<Health>()
                            .map_or(0, |store| t1::read_changed(store, s.2, &mut s.3));
                    s.2 = s.0.version;
                    let sum = s.3.iter().map(|h| h.0).sum();
                    (found, sum)
                },
            ),
        );
    }
    {
        let (mut w, entities) = worlds::bevy(pop, Shape::Living)?;
        let es: Vec<_> = picked.iter().map(|&i| entities[i]).collect();
        let state = w.query_filtered::<&Health, bevy_ecs::query::Changed<Health>>();
        case(
            "bevy_ecs",
            "changed",
            "its query filtered by `Changed<Health>` (`QueryState::iter`): each row's tick compared",
            change_read(
                (w, es, state, Vec::with_capacity(n)),
                n,
                writes,
                |s: &mut BevyChanged| {
                    s.0.clear_trackers();
                    for &e in &s.1 {
                        if let Some(mut h) = s.0.get_mut::<Health>(e) {
                            h.0 += 1.0;
                        }
                    }
                },
                |s| {
                    s.3.clear();
                    s.3.extend(s.2.iter(&s.0).map(|h| h.0));
                    (s.3.len(), sum_of(&s.3))
                },
            ),
        );
    }
    {
        // The same population, its health in the type with a summary tick.
        let (mut w, entities) = worlds::bevy_with(pop, Shape::Living, |h| HealthSummarised(h.0))?;
        let es: Vec<_> = picked.iter().map(|&i| entities[i]).collect();
        let state = w.query::<bevy_ecs::change_detection::Ref<HealthSummarised>>();
        case(
            "bevy_ecs",
            "summary-tick",
            "its contiguous query over `Ref<T>` of a type with `#[component(summary_tick)]`: an unchanged table skipped by its summary tick, then each row's tick compared",
            change_read(
                (w, es, state, Vec::with_capacity(n)),
                n,
                writes,
                |s: &mut BevySummarised| {
                    s.0.clear_trackers();
                    for &e in &s.1 {
                        if let Some(mut h) = s.0.get_mut::<HealthSummarised>(e) {
                            h.0 += 1.0;
                        }
                    }
                },
                |s| {
                    s.3.clear();
                    if let Ok(tables) = s.2.contiguous_iter(&s.0) {
                        for column in tables {
                            let (values, ticks) =
                                bevy_ecs::change_detection::ContiguousRef::split(column);
                            if ticks.summary_tick_is_changed() == Some(false) {
                                continue;
                            }
                            for (v, changed) in values.iter().zip(ticks.is_changed_iter()) {
                                if changed {
                                    s.3.push(v.0);
                                }
                            }
                        }
                    }
                    (s.3.len(), sum_of(&s.3))
                },
            ),
        );
    }
    {
        let (mut w, entities) = worlds::hecs(pop, Shape::Living)?;
        let es: Vec<_> = picked.iter().map(|&i| entities[i]).collect();
        let mut tracker = hecs::ChangeTracker::<Health>::new();
        // The first track records every entity as added (a private copy beside each value):
        // done once, before any measure.
        drop(tracker.track(&mut w));
        case(
            "hecs",
            "change-tracker",
            "its `ChangeTracker<Health>` (`track`, then `changed`): every row compared with its copy",
            change_read(
                (w, es, tracker, Vec::with_capacity(n)),
                n,
                writes,
                |s: &mut (
                    hecs::World,
                    Vec<hecs::Entity>,
                    hecs::ChangeTracker<Health>,
                    Vec<f32>,
                )| {
                    for &e in &s.1 {
                        if let Ok(mut h) = s.0.get::<&mut Health>(e) {
                            h.0 += 1.0;
                        }
                    }
                },
                |s| {
                    s.3.clear();
                    let mut changes = s.2.track(&mut s.0);
                    s.3.extend(changes.changed().map(|(_, _, new)| new.0));
                    drop(changes);
                    (s.3.len(), sum_of(&s.3))
                },
            ),
        );
    }
    Ok(cases)
}

// --- A8: memory per entity -------------------------------------------------------------------

/// The resident memory of the process, in bytes.
fn resident() -> Result<usize, String> {
    memory_stats::memory_stats()
        .map(|m| m.physical_mem)
        .ok_or_else(|| "memory-stats cannot read the resident memory".to_owned())
}

/// A8: the resident memory taken by `n` entities `Position`, `Velocity`, `Health` of one
/// candidate: the difference of the process's resident memory before and after they are
/// created, the inputs already drawn. One launch, one candidate: a fresh process.
pub fn memory(candidate: &str, n: usize, seed: u64, rule: ChunkRule) -> Result<Value, String> {
    let pop = Population::draw(n, seed, "A8");
    let before = resident()?;
    // The resident memory while `world` is alive (it is dropped after the read).
    fn resident_with<W>(world: &W) -> Result<usize, String> {
        let after = resident()?;
        black_box(world);
        Ok(after)
    }
    let after = match candidate {
        "t0" => resident_with(&worlds::t0(&pop, Shape::Living))?,
        "t1" => resident_with(&worlds::t1_reserved(&pop, rule)?)?,
        "t1b" => {
            let (mut w, handles) = worlds::t1_reserved(&pop, rule)?;
            // `from_world` drops the archetypes, which a whole world of T1-B keeps: they stay
            // alive beside the cells while the memory is read, as in T1.
            let archetypes = std::mem::take(&mut w.archetypes);
            resident_with(&(CellWorld::from_world(w), archetypes, handles))?
        }
        "bevy_ecs" => resident_with(&worlds::bevy_batch(&pop))?,
        "hecs" => resident_with(&worlds::hecs_batch(&pop))?,
        other => return Err(format!("A8: unknown candidate '{other}'")),
    };
    Ok(json!({
        "candidate": candidate,
        "n": n,
        "resident_before": before,
        "resident_after": after,
        "bytes_per_entity": (after as f64 - before as f64) / n as f64,
        // The chunks T1 and T1-B really built (read once the memory is read); the others have
        // none.
        "chunk_layout": if matches!(candidate, "t1" | "t1b") {
            worlds::chunk_layout(rule, Shape::Living, false)?.json()
        } else {
            Value::Null
        },
        "handles_included": "the Vec of the handles the bench keeps (8 bytes per entity for bevy_ecs, hecs, T1 and T1-B; none for T0) is counted",
        "filled": match candidate {
            "bevy_ecs" | "hecs" => "World::spawn_batch: the columns reserved once, exactly",
            "t0" => "the drawn Vecs copied, exactly",
            "t1" => "World::reserve, then spawn per entity: the entity table, the archetype's list of entities and its lists of chunks reserved once, exactly; the chunks of a fixed capacity",
            _ => "as T1, then its stores and chunks put behind cells; its archetypes (with their lists of entities) kept alive beside them, as a whole world of T1-B keeps them",
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> ChunkRule {
        ChunkRule {
            target_bytes: Some(1024),
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
            segment_blocks: 4,
        }
    }

    fn run_and_check(cases: &mut [Case], passes: u64) {
        for case in cases {
            let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
            case.kernel.run(passes, &mut times);
            let checked = case.kernel.check();
            assert!(checked.is_ok(), "{}: {checked:?}", case.id());
        }
    }

    #[test]
    fn every_integration_form_does_the_same_work() {
        let pop = Population::draw(500, 1, "t");
        let forms = Forms {
            t0: true,
            t1: &[
                T1Form::RawSlices,
                T1Form::TrackedSlices,
                T1Form::Rows,
                T1Form::RawSlicesSegmented,
            ],
            t1b: true,
            libraries: true,
        };
        for shape in [Shape::Moving, Shape::Tagged] {
            let cases = integration_cases("A", "A1", &pop, shape, rule(), &forms, "");
            assert!(cases.is_ok());
            let mut cases = cases.unwrap_or_default();
            assert_eq!(cases.len(), 11);
            run_and_check(&mut cases, 3);
        }
        // Without chunks, the arrangement by segments has nothing to arrange: not built.
        let none = ChunkRule {
            target_bytes: None,
            ..rule()
        };
        let cases = integration_cases("A", "A1", &pop, Shape::Moving, none, &forms, "");
        assert_eq!(cases.map(|c| c.len()), Ok(10));
    }

    #[test]
    fn a_skipped_pass_is_caught() {
        let pop = Population::draw(100, 1, "t");
        let mut k = integrate_kernel(
            worlds::t0(&pop, Shape::Moving),
            &pop,
            |_, _| true,
            |s: &worlds::T0, i| s.positions.get(i).copied(),
        );
        let mut times = [Duration::ZERO];
        k.run(3, &mut times);
        assert!(k.check().is_err());
    }

    #[test]
    fn reads_changes_lifecycles_and_readers_check() {
        let pop = Population::draw(400, 2, "t");
        let mut reads = read_cases("A", &pop, 2, rule(), "", true).unwrap_or_default();
        assert_eq!(reads.len(), 8);
        run_and_check(&mut reads, 2);
        let mut changes = change_cases("A", &pop, 0.1, 2, rule(), "", true).unwrap_or_default();
        assert_eq!(changes.len(), 6);
        run_and_check(&mut changes, 2);
        let living = Population::draw(400, 2, "l");
        let mut lives = lifecycle_cases(&living, 150, 2, rule()).unwrap_or_default();
        assert_eq!(lives.len(), 6);
        run_and_check(&mut lives, 3);
        // The corrected forms of T1 say they must allocate nothing; no other form does.
        let expecting: Vec<String> = changes
            .iter()
            .chain(&lives)
            .filter(|c| c.config[ALLOCATIONS_EXPECTED] == 0)
            .map(Case::id)
            .collect();
        assert_eq!(
            expecting,
            ["A/A4/n=400/t1/deferred-kept-blocks", "A/A5/n=400/t1/batch"]
        );
        for fraction in [0.01, 0.0] {
            let mut readers =
                change_detection_cases(&living, fraction, 2, rule()).unwrap_or_default();
            assert_eq!(readers.len(), 4);
            run_and_check(&mut readers, 3);
        }
    }

    #[test]
    fn a_shared_list_gives_each_element_once_and_its_exact_size() {
        let list: Arc<[u32]> = (10..15).collect();
        let mut it = SharedList {
            list: Arc::clone(&list),
            at: 0,
        };
        assert_eq!(it.len(), 5);
        assert_eq!(it.next(), Some(10));
        assert_eq!(it.size_hint(), (4, Some(4)));
        assert_eq!(it.collect::<Vec<_>>(), [11, 12, 13, 14]);
        let mut done = SharedList { list, at: 5 };
        assert_eq!(done.next(), None);
        assert_eq!(done.size_hint(), (0, Some(0)));
    }

    #[test]
    fn memory_is_read_for_each_candidate() {
        for c in ["t0", "t1", "t1b", "bevy_ecs", "hecs"] {
            assert!(memory(c, 1000, 1, rule()).is_ok(), "{c}");
        }
        assert!(memory("other", 10, 1, rule()).is_err());
    }

    /// A8 fills every candidate with the same drawn rows in the same order (the order of
    /// creation): the entity of each rank carries the same position, velocity and health in all
    /// five, and in T0 and T1 it sits at the row of its rank. No order of filling favours one
    /// of them.
    #[test]
    fn a8_fills_every_candidate_with_the_same_rows_in_the_same_order() {
        let pop = Population::draw(1000, 1, "A8");
        let want = |i: usize| Some((pop.positions[i], pop.velocities[i], pop.healths[i]));
        let t0 = worlds::t0(&pop, Shape::Living);
        let t1 = worlds::t1_reserved(&pop, rule());
        assert!(t1.is_ok());
        let Ok((t1, t1_handles)) = t1 else { return };
        let t1b = worlds::t1_reserved(&pop, rule());
        assert!(t1b.is_ok());
        let Ok((t1b, t1b_handles)) = t1b else { return };
        let t1b = CellWorld::from_world(t1b);
        let (bevy, bevy_entities) = worlds::bevy_batch(&pop);
        let (hecs, hecs_entities) = worlds::hecs_batch(&pop);
        // The position, velocity and health of the entity of rank `i` in each candidate.
        let in_t0 = |i: usize| {
            Some((
                t0.positions.get(i).copied()?,
                t0.velocities.get(i).copied()?,
                t0.healths.get(i).copied()?,
            ))
        };
        let in_t1 = |i: usize| {
            let h = *t1_handles.get(i)?;
            Some((
                t1_component(&t1, h)?,
                t1_component(&t1, h)?,
                t1_component(&t1, h)?,
            ))
        };
        let in_t1b = |i: usize| {
            let h = *t1b_handles.get(i)?;
            Some((
                t1b_component(&t1b, h)?,
                t1b_component(&t1b, h)?,
                t1b_component(&t1b, h)?,
            ))
        };
        let in_bevy = |i: usize| {
            let e = *bevy_entities.get(i)?;
            Some((
                *bevy.get::<Position>(e)?,
                *bevy.get::<Velocity>(e)?,
                *bevy.get::<Health>(e)?,
            ))
        };
        let in_hecs = |i: usize| {
            let e = *hecs_entities.get(i)?;
            Some((
                *hecs.get::<&Position>(e).ok()?,
                *hecs.get::<&Velocity>(e).ok()?,
                *hecs.get::<&Health>(e).ok()?,
            ))
        };
        // Every candidate holds the whole population, no more.
        assert_eq!(t0.positions.len(), pop.len());
        assert_eq!(t1_handles.len(), pop.len());
        assert_eq!(t1b_handles.len(), pop.len());
        assert_eq!(bevy_entities.len(), pop.len());
        assert_eq!(hecs_entities.len(), pop.len());
        for (i, &h) in t1_handles.iter().enumerate() {
            let got = [in_t0(i), in_t1(i), in_t1b(i), in_bevy(i), in_hecs(i)];
            assert!(got.iter().all(|g| *g == want(i)), "rank {i}: {got:?}");
            assert_eq!(t1.locate(h).map(|(_, row)| row), Some(i));
        }
    }
}
