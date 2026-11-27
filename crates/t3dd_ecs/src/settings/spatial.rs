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
    /// and `n` nodes attached in all, the propagation goes by levels when `n` times the cost of
    /// a node by levels is under this margin times `d` times the cost of a node by dirty trees,
    /// both costs calibrated at start on the machine where the world runs. 1 takes the form
    /// predicted cheapest, without a bias.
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
}

/// What the placement and the hierarchy read of the settings: the values of `ecs.spatial.*` a
/// world reads, resolved once (REG-8): read by the propagation once per run, never per row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SpatialRules {
    /// `ecs.spatial.level_pass_margin`.
    pub level_pass_margin: f64,
    /// `ecs.spatial.shear_tolerance`.
    pub shear_tolerance: f64,
}

impl SpatialRules {
    /// The rules of the values `values`.
    pub fn from_settings(values: &EcsSpatialSettings) -> Self {
        Self {
            level_pass_margin: values.level_pass_margin,
            shear_tolerance: values.shear_tolerance,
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
