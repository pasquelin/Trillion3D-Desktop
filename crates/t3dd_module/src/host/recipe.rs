//! The recipe of the graphs of a world the host holds (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7):
//! what a work of the background compiles, without the host and without the scheduler in
//! hand. For the main world: the generation of the set of modules, which modules are in it,
//! their systems and families with their flags of presence, the two nodes of the modules, and
//! the owned target of the step graph. For a world other than the main one: its track and the owned
//! target of its step graph alone, no system of a module. One kind of recipe, one circuit, whatever
//! the world: a recipe is filled again for any world.
//!
//! Node S3 builds it, from the set wanted, never from a graph compiled elsewhere, so that the
//! systems of the modules and S3 itself never fall out of a recompilation. Two recipes are made
//! with the target the facade gives at the launch: one goes out to the facade, comes back once
//! compiled (`ModuleBoard::give_recipe_back`), and node S3 fills it again — two atomic
//! increments of the shared target and a walk of the modules, no allocation once the counts of
//! passes have their room.

use std::sync::Arc;

use t3dd_base::{ModuleName, MonotonicClock, TrackId};
use t3dd_ecs::AuthorityCheck;
use t3dd_frame::conductor::TrackHook;
use t3dd_frame::family::{Families, SystemFamily};
use t3dd_frame::service::{CompiledTrackGraphs, CompiledTypes, ServicePlace, ServiceTemplate};
use t3dd_frame::step::{OwnedStepTarget, StepSettings, StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_tasks::GraphCompiler;

use super::board::ModuleBoard;
use crate::service::{ModuleServiceNode, ModuleTrimNode};

/// Fixed (format): the owner of the nodes of the modules in the graph of service.
pub(crate) const NODES_OWNER: ModuleName = ModuleName("module");
/// Fixed (format): the name of node S3, the modules.
const SERVICE_NODE: &str = "module.service";
/// Fixed (format): the name of the trim of the modules, the exclusive part of node S5.
const TRIM_NODE: &str = "module.trim";
/// Fixed (structure): the rank of node S3 among the nodes before the trim: the first of them.
const SERVICE_NODE_RANK: u8 = 0;

/// What one module brings to a recipe: its systems, each with the flag of presence of its
/// module, and its families. Made once, at the declaration of the host.
#[derive(Clone)]
pub(crate) struct RecipePart {
    pub(crate) systems: Vec<StepSystem>,
    pub(crate) families: Vec<SystemFamily>,
}

impl RecipePart {
    /// Whether the module changes the graphs when it comes or goes.
    pub(crate) fn shapes_graphs(&self) -> bool {
        !self.systems.is_empty() || !self.families.is_empty()
    }
}

/// The identity of a recipe as node S3 filled it, one per fill, never given again in the life of
/// the host: what tells apart two recipes of one generation (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
/// The facade gives it back with the graphs it compiled, when they come in force or are
/// refused (`ModuleHost::recipe_in_force`, `ModuleHost::recipe_refused`). It names its world
/// too — `None` for the main world, the track of another (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) —,
/// so that its fate always reaches the world it was built for; recipes are ordered by their
/// fill first. `RecipeId::default()` names no recipe filled.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct RecipeId(pub(crate) u64, pub(crate) Option<TrackId>);

impl RecipeId {
    /// The track of the world of the recipe: `None` for the main world.
    pub fn track(self) -> Option<TrackId> {
        self.1
    }
}

/// The recipe of the graphs of one world: of the main track for one generation of the set of
/// modules, or of the graph of steps of another world the host holds.
pub struct GraphRecipe {
    /// The track of the world it compiles, `None` for the main world.
    pub(crate) track: Option<TrackId>,
    pub(crate) generation: u64,
    /// Its identity, given at each fill.
    pub(crate) id: RecipeId,
    /// Whether each module present, in the order of the start, is in the set compiled.
    pub(crate) included: Vec<bool>,
    pub(crate) parts: Arc<[RecipePart]>,
    /// The mode of authority the main world waits for, when the recipe is built for it.
    pub(crate) authority: Option<AuthorityCheck>,
    /// Whether it was built for what the graphs hold while the set of modules stays (a count of
    /// passes moved, values that wait for a new graph of steps, the types of the main world
    /// changed): its graphs come in force at the generation in force.
    pub(crate) renewed: bool,
    /// Whether its target holds the types of a reload its world waits for
    /// (`ModuleHost::reload_types`): every graph of the track is compiled for them.
    pub(crate) reloads_types: bool,
    pub(crate) target: OwnedStepTarget,
    board: Arc<ModuleBoard>,
    clock: MonotonicClock,
}

impl GraphRecipe {
    /// An empty recipe over `parts`, for `target`, whose nodes of the modules read `board`.
    pub(crate) fn new(
        parts: Arc<[RecipePart]>,
        target: OwnedStepTarget,
        board: Arc<ModuleBoard>,
        clock: MonotonicClock,
    ) -> Self {
        Self {
            track: None,
            generation: 0,
            id: RecipeId::default(),
            included: vec![false; parts.len()],
            parts,
            authority: None,
            renewed: false,
            reloads_types: false,
            target,
            board,
            clock,
        }
    }

    /// The generation of the set of modules it compiles; 0 for a world other than the main one.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Its identity, as node S3 last filled it: what the facade gives back with its graphs.
    pub fn id(&self) -> RecipeId {
        self.id
    }

    /// The mode of authority it is built for, when the main world waits for one: the graphs it
    /// compiles carry it.
    pub fn authority(&self) -> Option<AuthorityCheck> {
        self.authority
    }

    /// Whether it is built for the types of a reload its world waits for: a recipe refused ends
    /// that reload too.
    pub fn reloads_types(&self) -> bool {
        self.reloads_types
    }

    /// Whether its graphs come in force even at the generation in force: built for a mode of
    /// authority the main world waits for, or for what the graphs hold while the set of modules
    /// stays (`004-monde-entites-et-composants` 55.1); always for a world other than the main one,
    /// which no generation judges. Otherwise graphs not above the generation in force are out
    /// of date.
    pub fn renews_graphs_in_force(&self) -> bool {
        self.track.is_some() || self.authority.is_some() || self.renewed
    }

    /// Compiles the graphs of its world, off the frame, by `compiler`: the graph of its steps,
    /// assembled from `step` with the families and the systems of the modules in the set (the
    /// modules in the order of the start, the systems of each in the order of their
    /// declaration; none for a world other than the main one), for the owned target; and, for
    /// the main world, its graph of service from `service`, with node S3 first before the trim,
    /// and the trim of the modules after the trim of the frame when a module is present. The
    /// graph of service of another world depends on nothing else a recipe changes than the types
    /// of a reload: it is compiled for these alone. The graphs then carry the types to the point of
    /// service (`CompiledTypes`).
    /// The recipe is only borrowed: the facade gives it back once the result is posted. The
    /// hook of the track, when one is given, judges the graph of steps first.
    ///
    /// # Errors
    ///
    /// `module.recipe_not_main`: the recipe of the main world, and `service` is not the
    /// template of the main track, the only graph of service the nodes of the modules live in.
    /// A family refused, the template refused the systems, the hook or the scheduler refused a
    /// graph.
    pub fn compile(
        &self,
        compiler: &GraphCompiler,
        step: StepTemplate,
        service: ServiceTemplate,
        hook: Option<(TrackId, &mut dyn TrackHook)>,
    ) -> Result<CompiledTrackGraphs, FrameError> {
        if self.track.is_none() && !service.is_main() {
            return Err(FrameError::new(
                crate::codes::RECIPE_NOT_MAIN,
                t3dd_base::message!(
                    "the recipe of the graphs of the modules is compiled on the template of service of a track that is not the main one";
                    hint = "compile it on ServiceTemplate::main, the graph of service of the main track"
                ),
            ));
        }
        let mut families = Families::new();
        let mut systems = Vec::new();
        for (part, _) in self
            .parts
            .iter()
            .zip(&self.included)
            .filter(|(_, included)| **included)
        {
            for family in &part.families {
                families.declare(family.clone())?;
            }
            systems.extend(part.systems.iter().cloned());
        }
        let counts = |key| self.target.settings.count(key);
        let target = StepTarget {
            world: self.target.world,
            types: &self.target.types,
            authority: self.authority.unwrap_or(self.target.authority),
            settings: Some(StepSettings {
                index: &self.target.settings.index,
                count: &counts,
            }),
        };
        let step = step
            .with_families(families)
            .assemble(&target, &systems)?
            .compile_with(compiler, hook)?;
        let types = if self.reloads_types {
            Some(CompiledTypes::new(
                Arc::clone(&self.target.types),
                Arc::clone(&self.target.settings.index),
                compiler,
            )?)
        } else {
            None
        };
        if self.track.is_some() {
            let service = match types {
                Some(_) => Some(
                    ServiceTemplate::track()
                        .for_world(&target)
                        .compile_with(compiler)?,
                ),
                None => None,
            };
            return Ok(CompiledTrackGraphs {
                step: Some(step),
                service,
                authority: self.authority,
                types,
            });
        }
        // Compiled for the world of the main track, as the graph of steps: the nodes of the
        // trim of its stores before node S5.
        let mut service = service.for_world(&target).with_node(
            ServicePlace::BeforeTrim(SERVICE_NODE_RANK),
            SERVICE_NODE,
            NODES_OWNER,
            Box::new(ModuleServiceNode::new(Arc::clone(&self.board))),
        );
        if !self.parts.is_empty() {
            service = service.with_node(
                ServicePlace::AfterTrim,
                TRIM_NODE,
                NODES_OWNER,
                Box::new(ModuleTrimNode::new(self.clock)),
            );
        }
        Ok(CompiledTrackGraphs {
            step: Some(step),
            service: Some(service.compile_with(compiler)?),
            authority: self.authority,
            types,
        })
    }
}

impl core::fmt::Debug for GraphRecipe {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GraphRecipe")
            .field("track", &self.track)
            .field("generation", &self.generation)
            .field("included", &self.included)
            .field("authority", &self.authority)
            .finish_non_exhaustive()
    }
}
