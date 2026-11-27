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
//! - `ecs.spatial.calibration_nodes`, `calibration_children`, `calibration_rounds`: the shape
//!   of the tree the calibration times at start, and how many times it times each form
//!   (docs/design/ecs.md amendment 27 point 9).
//! - `ecs.spatial.depth_passes`: the passes the propagation by depths is compiled in: one per
//!   depth, the last one doing the deeper depths one after the other (amendment 27 point 1).
//!
//! The reader is `SpatialRules`: the values a world reads, taken from its published copy of
//! the set when the world reads it, from the defaults of the declaration otherwise.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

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

    /// The timed runs of each form the calibration keeps the fastest of: three set a
    /// preemption aside, for three times the cost of one run.
    #[reflect(range(1..=64), unit = "count(runs)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: the fastest of three runs sets a preemption aside, for three times the cost of one",
              sources = "project", writer = author,
              takes_effect = reload(resource("propagation_costs"), reason = "the calibration reads it when it runs: at start and when the topology of the machine changes"))]
    pub calibration_rounds: u32,

    /// The passes of the propagation by depths: pass d does the depth d, the last one the
    /// deeper depths one after the other. Deeper trees stay exact; a pass without work costs a
    /// plan.
    #[reflect(range(2..=64), unit = "count(passes)")]
    #[setting(default = 8, machine = none,
              origin = "to_measure: bench/ecs-hierarchie (a world deeper than the passes); the loads of the bench go to the depth 6, which 8 passes all do in parallel, with one to spare; a shape of the graph, not a value of the machine",
              sources = "project", writer = author,
              takes_effect = reload(resource("step_graph"), reason = "the passes are nodes of the compiled step graph"))]
    pub depth_passes: u32,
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
    /// `ecs.spatial.depth_passes`.
    pub depth_passes: u32,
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
            depth_passes: values.depth_passes,
        }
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
            if let Some(values) = t3dd_reflect::value_as::<EcsSpatialSettings>(copy) {
                rules = SpatialRules::from_settings(values);
            }
        })?;
        Ok(rules)
    }
}
