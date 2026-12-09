//! The settings of the placement and the hierarchy (`ecs.spatial.*`, docs/design/ecs.md §9,
//! §3.12): declared once here, with their reader, by the lot ecs-L7.
//!
//! - `ecs.spatial.level_pass_margin`: the multiple of the two costs calibrated at start on
//!   the machine itself that chooses, at each step, between the propagation by dirty trees and
//!   the propagation by levels. Its right value does not depend on the machine: the costs it
//!   multiplies do.
//! - `ecs.spatial.shear_tolerance`: under it, the columns of a global placement count as
//!   orthogonal, and the placement is published as a position, a rotation and a scale; above
//!   it, the placement is sheared.
//! - `ecs.spatial.calibration_nodes`, `calibration_children`, `calibration_rounds`,
//!   `calibration_tick_reads`, `calibration_min_ticks`: the shape of the tree the calibration
//!   times at start, the rounds it times each form in, the gaps of the clock it reads its tick
//!   in, and the ticks of the clock each round covers (docs/design/ecs.md amendment 27 point 9,
//!   amendment 31 points 10 and 13).
//! - `ecs.spatial.spare_pages`: the emptied pages of the table of the hierarchy a trim keeps.
//! - `ecs.spatial.page_merge_fill`: the fill under which a page of the table gives its slots
//!   to a neighbour.
//! - `ecs.spatial.depth_passes`: the passes the propagation by depths is compiled in: one per
//!   depth, the last one doing the deeper depths one after the other (amendment 27 point 1).
//!
//! The reader is `SpatialRules`: the values a world reads, taken from its published copy of
//! the set when the world reads it, from the defaults of the declaration otherwise.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingSetValue, Settings};

use crate::entity::world::World;
use crate::registry::error::EcsError;

/// The settings of the domain `ecs.spatial`: the placement and the hierarchy.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.spatial_settings", version = 1, default)]
#[settings(domain = "ecs.spatial", group = none)]
pub struct EcsSpatialSettings {
    /// The margin of the choice of the form of the propagation: with `d` nodes to compute again
    /// in series and `n` nodes attached in all, the propagation goes by depths when
    /// `n × c_levels / W + passes × c_wake` is under this margin times `d × c_dirty`: the cost of
    /// a node by depths shared among the `W` workers that run them, plus the wake of each pass,
    /// against the cost of the dirty nodes in series; costs calibrated at start on the machine
    /// where the world runs (one worker and no wake while the system runs in one pass). 1 takes
    /// the form predicted cheapest, without a bias.
    #[reflect(range(0.25..=4.0), unit = "ratio")]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: a multiple of two costs calibrated at start on the machine itself, so its value does not depend on the machine; 1 takes the cheapest form predicted; checked by bench/ecs-hierarchie",
              sources = "project", writer = author)]
    pub level_pass_margin: f64,

    /// The tolerance on the dot product of the normed columns of the linear part of a global
    /// placement: under it on every pair, the columns count as orthogonal and the placement is
    /// published as a position, a rotation and a scale; above it on a pair, it is sheared.
    #[reflect(range(0.0..=0.01), unit = "ratio")]
    #[setting(default = 0.00001, machine = none,
              origin = "to_measure: against the image; a numeric tolerance on normed columns, which does not depend on the machine",
              sources = "project", writer = author)]
    pub shear_tolerance: f64,

    /// The nodes of the tree the calibration of the propagation times: "a few thousand nodes"
    /// (§3.12); at four children per parent they fill the depths 0 to 6, those of the loads of
    /// `bench/ecs-hierarchie`.
    #[reflect(range(64..=262_144), unit = "count(nodes)")]
    #[setting(default = 4_096, machine = none,
              origin = "to_measure: bench/ecs-hierarchie (the calibrated choice is beaten by no form past the noise); a size of trial, not a value of the machine",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_nodes: u32,

    /// The children of each parent of the tree the calibration times: its depth (log₄ 4 096 =
    /// 6) covers those of the bench.
    #[reflect(range(1..=256), unit = "count(children)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the depth of the tree of trial covers those of bench/ecs-hierarchie",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_children: u32,

    /// The rounds of each form the calibration keeps the fastest of, each covering
    /// `calibration_min_ticks` ticks of the clock. Three set a preemption aside. The calibration
    /// lasts at least 2 forms × rounds × `calibration_min_ticks` ticks, on a worker, out of any
    /// frame, the propagation in series meanwhile.
    #[reflect(range(1..=64), unit = "count(rounds)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: the fastest of three rounds sets a preemption aside; the calibration lasts at least 2 forms × rounds × calibration_min_ticks ticks (at the defaults, 600 ticks: nothing felt on a fine clock, about 0.6 s on a tick of 1 ms, 10 s on a tick of 16.7 ms), on a worker, out of any frame",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_rounds: u32,

    /// The gaps between successive changes of the clock the calibration reads its tick in, the
    /// smallest kept: one gap may hold a pause of the thread, which would make a tick of it and
    /// the calibration last that many times longer.
    #[reflect(range(2..=64), unit = "count(gaps)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: the smallest of three gaps of the clock sets a pause of the thread aside; one gap alone may be one, so the least is two",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_tick_reads: u32,

    /// The passes of the propagation by depths: pass d does the depth d, the last one the
    /// deeper depths one after the other. Deeper trees stay exact; a pass without work costs a
    /// plan.
    #[reflect(range(2..=64), unit = "count(passes)")]
    #[setting(default = 8, machine = none,
              origin = "to_measure: bench/ecs-hierarchie (a world deeper than the passes); the loads of the bench go to the depth 6, which 8 passes all do in parallel, with one to spare; a shape of the graph, not a value of the machine",
              sources = "project", writer = author,
              takes_effect = reload(resource("step_graph"), reason = "the passes are nodes of the compiled step graph"))]
    pub depth_passes: u32,

    /// The ticks of the clock each round of the calibration covers: the calibration reads the
    /// tick of the clock first, then, from a change of the clock, repeats the computation until
    /// it covers this many ticks, so that its time is read within one tick, one part in this
    /// many, whatever the fineness of the clock. The calibration lasts at least 2 forms ×
    /// `calibration_rounds` × this many ticks.
    #[reflect(range(1..=100_000), unit = "count(ticks)")]
    #[setting(default = 100, machine = none,
              origin = "to_measure: bench/ecs-hierarchie (the fewest ticks that give the same choice of form); a round started on a change of the clock that covers 100 ticks reads its time within one tick, 1 %; in all 2 forms × calibration_rounds × 100 ticks (at the defaults 600 ticks: nothing felt on a fine clock, about 0.6 s on a tick of 1 ms, 10 s on a tick of 16.7 ms), on a worker, out of any frame",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_min_ticks: u32,

    /// The emptied pages the table of the hierarchy keeps in reserve past what it gives back
    /// at a trim: a forest that oscillates around the edge of a page allocates nothing.
    #[reflect(range(0..=64), unit = "count(pages)")]
    #[setting(default = 1, machine = none,
              origin = "reasoning: the mechanism of ecs.chunk.spare_per_column (measure: prep-ecs A4 and A5, giving back every emptied chunk at once allocated at every pass), applied to the pages of the table",
              sources = "project", writer = author)]
    pub spare_pages: u32,

    /// The fill, as a fraction of the room of a page, under which a page of the table of the
    /// hierarchy gives its slots to a neighbour that has the room: a trade between memory and
    /// slots moved, amortised for every value of the bounds. 0 never merges: the memory comes
    /// back at a trim only.
    #[reflect(range(0.0..=0.45), unit = "ratio")]
    #[setting(default = 0.25, machine = none,
              origin = "to_measure: bench/ecs-hierarchie (a load of edits); a page cut in two halves (1/2) merges again only once it lost a quarter of its room, so that cuts and merges never follow each other closely and the slots moved stay amortised constant",
              sources = "project", writer = author)]
    pub page_merge_fill: f64,
}

/// What the placement and the hierarchy read of the settings: the values of `ecs.spatial.*` a
/// world reads, resolved once (REG-8): read by the propagation once per run, never per row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpatialRules {
    /// `ecs.spatial.level_pass_margin`.
    pub level_pass_margin: f64,
    /// `ecs.spatial.shear_tolerance`.
    pub shear_tolerance: f64,
    /// `ecs.spatial.calibration_nodes`.
    pub calibration_nodes: u32,
    /// `ecs.spatial.calibration_children`.
    pub calibration_children: u32,
    /// `ecs.spatial.calibration_rounds`.
    pub calibration_rounds: u32,
    /// `ecs.spatial.calibration_tick_reads`.
    pub calibration_tick_reads: u32,
    /// `ecs.spatial.depth_passes`.
    pub depth_passes: u32,
    /// `ecs.spatial.calibration_min_ticks`.
    pub calibration_min_ticks: u32,
    /// `ecs.spatial.spare_pages`.
    pub spare_pages: u32,
    /// `ecs.spatial.page_merge_fill`.
    pub page_merge_fill: f64,
}

impl SpatialRules {
    /// The rules of the values `values`.
    pub fn from_settings(values: &EcsSpatialSettings) -> Self {
        Self {
            level_pass_margin: values.level_pass_margin,
            shear_tolerance: values.shear_tolerance,
            calibration_nodes: values.calibration_nodes,
            calibration_children: values.calibration_children,
            calibration_rounds: values.calibration_rounds,
            calibration_tick_reads: values.calibration_tick_reads,
            depth_passes: values.depth_passes,
            calibration_min_ticks: values.calibration_min_ticks,
            spare_pages: values.spare_pages,
            page_merge_fill: values.page_merge_fill,
        }
    }
}

impl SpatialRules {
    /// The rules of `copy`, a published copy of the set `ecs.spatial`; the defaults of the
    /// declaration without one: the one decoding of the copy, for every reader.
    pub(crate) fn of_copy(copy: Option<&dyn SettingSetValue>) -> Self {
        copy.and_then(|copy| t3dd_reflect::value_as::<EcsSpatialSettings>(copy))
            .map_or_else(Self::default, Self::from_settings)
    }
}

impl Default for SpatialRules {
    /// The rules of the defaults of the declaration: those of a world that does not read the
    /// set.
    fn default() -> Self {
        Self::from_settings(&EcsSpatialSettings::default())
    }
}

impl World {
    /// The rules of the placement the world reads: its published copy of `ecs.spatial.*` when
    /// it reads that set (`World::install_settings`), the defaults of the declaration
    /// otherwise. One lookup of the copy by the address of its declaration, no search by name.
    pub fn spatial_rules(&self) -> Result<SpatialRules, EcsError> {
        let mut rules = SpatialRules::default();
        self.with_settings(EcsSpatialSettings::DECL, &mut |copy, _| {
            rules = SpatialRules::of_copy(Some(copy));
        })?;
        Ok(rules)
    }
}
