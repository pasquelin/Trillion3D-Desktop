//! The worlds other than the main one whose graph of steps the host builds again
//! (`docs/design/ecs.md` amendment 57, `docs/design/core.md` amendment 52). Such a world runs no
//! system of a module (`core.md` amendment 25 point 74): its graph of steps is the template of
//! the facade with the systems every world brings itself, compiled for its target alone. A
//! wait for a new graph of steps of its track, or a common value that changes a count of passes
//! it reads, makes its recipe due; node S3 builds it after the recipe of the main world, the
//! facade takes it once the host is home, compiles it off the frame and carries its graphs to
//! the lot of its track, then tells the host their fate by the identity of the recipe.

use t3dd_base::{ErrorCode, TrackId};
use t3dd_ecs::{AuthorityCheck, STEP_GRAPH_RELOAD, SystemDecl};
use t3dd_frame::conductor::TrackHook;
use t3dd_frame::service::CompiledTrackGraphs;
use t3dd_frame::step::{
    OwnedStepSettings, OwnedStepTarget, StepSettings, StepTarget, StepTemplate,
};
use t3dd_frame::track::FrameError;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, SettingKey, SettingType, SettingValue, SettingsRegistry, TrackName};
use t3dd_tasks::GraphCompiler;

use super::ModuleHost;
use super::graph_reload::{Round, authority_key};
use super::recipe::RecipeId;
use super::serve::ServeReport;

/// The recipe of the graph of steps of a world other than the main one: its track, its identity,
/// the target it is compiled for — the counts of passes read in their effective values, the mode
/// of authority the world is to run in — and the mode its graphs carry when it changes. One per
/// world held, used again: node S3 fills it, the facade takes it (`ModuleHost::take_world_recipe`)
/// and gives it back once compiled (`ModuleHost::world_recipe_back`).
pub struct WorldRecipe {
    track: TrackId,
    id: RecipeId,
    target: OwnedStepTarget,
    authority: Option<AuthorityCheck>,
}

impl WorldRecipe {
    /// The track of the world it compiles the graph of steps of.
    pub fn track(&self) -> TrackId {
        self.track
    }

    /// Its identity, as node S3 last filled it: what the facade gives back with its graphs.
    pub fn id(&self) -> RecipeId {
        self.id
    }

    /// The mode of authority its graphs carry, when the world is to run in another mode than the
    /// one its graph in force is built for: node S6 sets it on the world before it binds them.
    pub fn authority(&self) -> Option<AuthorityCheck> {
        self.authority
    }

    /// Compiles the graph of steps of the world, off the frame, by `compiler`: assembled from
    /// `step` with the systems every world brings itself, for its target; the hook of the
    /// track, when one is given, judges it first. Its graph of service depends on none of what
    /// a recipe of a world changes, and is not compiled.
    ///
    /// # Errors
    ///
    /// The template refused the systems, the hook or the scheduler refused the graph.
    pub fn compile(
        &self,
        compiler: &GraphCompiler,
        step: StepTemplate,
        hook: Option<(TrackId, &mut dyn TrackHook)>,
    ) -> Result<CompiledTrackGraphs, FrameError> {
        let counts = |key| self.target.settings.count(key);
        let target = StepTarget {
            world: self.target.world,
            types: &self.target.types,
            authority: self.target.authority,
            settings: Some(StepSettings {
                index: &self.target.settings.index,
                count: &counts,
            }),
        };
        let step = step.assemble(&target, &[])?.compile_with(compiler, hook)?;
        Ok(CompiledTrackGraphs {
            step: Some(step),
            service: None,
            authority: self.authority,
        })
    }
}

impl core::fmt::Debug for WorldRecipe {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WorldRecipe")
            .field("track", &self.track)
            .field("id", &self.id)
            .field("authority", &self.authority)
            .finish_non_exhaustive()
    }
}

/// A world other than the main one the host holds.
pub(super) struct HeldWorld {
    track: TrackId,
    /// The target of its last graph built: its counts as they were read for it, and the mode
    /// of authority of its graph in force.
    base: OwnedStepTarget,
    /// The mode of authority of its last graph built.
    built_mode: AuthorityCheck,
    /// Its recipe, when it is home: built and not taken yet when `ready`.
    recipe: Option<WorldRecipe>,
    ready: bool,
    /// A recipe is due.
    due: bool,
    /// Its round holds waits of its own track, not only common values: its `Reloaded` is said.
    own: bool,
    /// The mode the recipe in flight that holds the waits carries, taken at its coming in force.
    flying_mode: Option<AuthorityCheck>,
    round: Round,
}

impl HeldWorld {
    /// Its track.
    pub(super) fn track(&self) -> TrackId {
        self.track
    }

    /// Whether a common value it is to hold is held by no graph of it in force yet.
    pub(super) fn common_open(&self) -> bool {
        self.round.common_open()
    }

    /// Whether its graphs came in force for the waits it is to hold.
    pub(super) fn landed(&self) -> bool {
        self.round.landed()
    }

    /// Whether its round holds waits of its own track.
    pub(super) fn holds_own_waits(&self) -> bool {
        self.own
    }

    /// Its `Reloaded` was said, or is owed no more.
    pub(super) fn reloaded(&mut self) {
        self.round.said();
        self.own = false;
    }

    /// A wait moved for it: its recipe is due; `own` when the wait is of its track, `common`
    /// when it is a common value whose count it reads.
    fn moved(&mut self, own: bool, common: bool) {
        self.round.moved(common);
        self.due = true;
        self.own |= own;
    }

    /// Whether a count of passes it reads is no longer the one of its last graph built.
    fn counts_moved(&self, registry: &SettingsRegistry) -> bool {
        self.base
            .settings
            .counts
            .iter()
            .any(|&(key, count)| registry.common_count(key) != Some(count))
    }

    /// The mode of authority it is to run in: the effective value of its setting, else the mode
    /// of its graph in force.
    fn effective_mode(
        &self,
        registry: &SettingsRegistry,
        key: Option<SettingKey>,
    ) -> AuthorityCheck {
        key.and_then(|key| registry.effective(key, Address::Track(TrackName::Id(self.track))))
            .and_then(|value| AuthorityCheck::from_value(value).ok())
            .unwrap_or(self.base.authority)
    }
}

/// The systems a world other than the main one reads counts of passes for: only those every
/// world brings itself, no system of a module.
fn no_module_system() -> core::iter::Empty<&'static SystemDecl> {
    core::iter::empty()
}

impl ModuleHost {
    /// Holds the world other than the main one of `track`, whose graph of steps in force was
    /// compiled for `target`: from now on, a wait for a new graph of steps of its track, or a
    /// common value that changes a count of passes it reads, compiles its graph again, and no
    /// such value is said in force before its graph holds it (`docs/design/ecs.md` amendment
    /// 57). Called again for the same track, the target is replaced: a world made again at that
    /// place. By whoever makes the world be born, with the target of the graphs of its birth;
    /// off the frame: the room of its recipe and of its counts is made here, once.
    pub fn hold_world_graph(&mut self, track: TrackId, target: OwnedStepTarget) {
        let passes = OwnedStepSettings::passes_room(&mut no_module_system());
        // A clone keeps no room: each copy makes its own.
        let with_room = |mut target: OwnedStepTarget| {
            let counts = &mut target.settings.counts;
            counts.reserve(passes.saturating_sub(counts.len()));
            target
        };
        let base = with_room(target);
        let recipe_target = with_room(base.clone());
        let held = HeldWorld {
            track,
            built_mode: base.authority,
            recipe: Some(WorldRecipe {
                track,
                id: RecipeId::default(),
                target: recipe_target,
                authority: None,
            }),
            base,
            ready: false,
            due: false,
            own: false,
            flying_mode: None,
            round: Round::default(),
        };
        match self.worlds.iter_mut().find(|world| world.track == track) {
            Some(world) => *world = held,
            None => self.worlds.push(held),
        }
    }

    /// The recipe of a world built at node S3 and not taken yet, for the facade to compile: the
    /// first one, in the order the worlds were held. While it is out, a recipe due for its world
    /// waits for it to come back.
    pub fn take_world_recipe(&mut self) -> Option<WorldRecipe> {
        let world = self.worlds.iter_mut().find(|world| world.ready)?;
        world.ready = false;
        world.recipe.take()
    }

    /// The recipe `recipe`, compiled, given back by the facade: node S3 fills it again when its
    /// world is due, and is woken for it. A recipe of a world no longer held drops here.
    pub fn world_recipe_back(&mut self, recipe: WorldRecipe) {
        let Some(world) = self
            .worlds
            .iter_mut()
            .find(|world| world.track == recipe.track && world.recipe.is_none())
        else {
            return;
        };
        world.recipe = Some(recipe);
        if world.due {
            self.board.wake();
        }
    }

    /// The graph of steps of the recipe of a world `recipe` is installed on its track: when it is
    /// the recipe that holds the waits of that world, the world runs in the mode it carries, and
    /// once every world holds its waits, node S3, woken, says them reloaded.
    pub fn world_recipe_in_force(&mut self, recipe: RecipeId) {
        let Some(world) = self
            .worlds
            .iter_mut()
            .find(|world| world.round.holds(recipe))
        else {
            return;
        };
        if let Some(mode) = world.flying_mode.take() {
            world.base.authority = mode;
        }
        if world.round.in_force(recipe) {
            self.board.wake();
        }
    }

    /// The graph of steps of the recipe of a world `recipe` was refused with `code` — its
    /// compilation, its binding twice, its installation —: when it held the waits of that
    /// world, they stay, and the common values with them, said in the journal; no recipe is made
    /// due for them (a compilation refused would be refused again): the next wait that moves
    /// builds the world again.
    pub fn world_recipe_refused(&mut self, recipe: RecipeId, code: ErrorCode) {
        let Some(world) = self
            .worlds
            .iter_mut()
            .find(|world| world.round.holds(recipe))
        else {
            return;
        };
        world.flying_mode = None;
        world.round.released(recipe);
        t3dd_journal::journal!(
            error,
            "module",
            "module.world_graphs_refused: the graph of steps of the world of the track {} was refused ({}); the values that wait for it, and the common values, keep waiting until the next change builds it again",
            world.track.to_raw(),
            code.as_str()
        );
    }

    /// The recipe of a world `recipe` was dropped by the facade, its graphs never carried —
    /// newer graphs of its track replaced them —: when it held the waits of that world, a recipe
    /// is due again, which holds them.
    pub fn world_recipe_dropped(&mut self, recipe: RecipeId) {
        let Some(world) = self
            .worlds
            .iter_mut()
            .find(|world| world.round.holds(recipe))
        else {
            return;
        };
        world.flying_mode = None;
        if world.round.released(recipe) {
            world.due = true;
            self.board.wake();
        }
    }

    /// Node S3, a pass lent `service`, the main world `main`: the waits for a new graph of steps
    /// of the worlds held. A wait of the track of a world moves it, as its own; a common wait
    /// that moved (`moved.0`) moves each world whose counts of passes it changes; a lot without
    /// the host that said a wait of another track (`moved.1`) moves each world whose mode or
    /// counts are no longer those of its last graph built. A wait of a track no world is held
    /// for is said in the journal: no graph of it is known to compile again. `own_ends`: the
    /// ends a `Reloaded` of the host made, which move nothing. Whether a world moved. At rest,
    /// the read of an empty list; nothing allocated.
    pub(super) fn take_world_waits(
        &mut self,
        service: &SettingsService,
        main: TrackId,
        moved: (bool, bool),
        own_ends: bool,
    ) -> bool {
        let (common, missed) = moved;
        let mut any = false;
        for wait in service
            .pending_reloads(STEP_GRAPH_RELOAD)
            .iter()
            .filter(|wait| wait.track != main && (wait.value.is_some() || !own_ends))
        {
            match self
                .worlds
                .iter_mut()
                .find(|world| world.track == wait.track)
            {
                Some(world) => {
                    world.moved(true, false);
                    any = true;
                }
                None => say_not_held(wait.track, wait.value.as_ref()),
            }
        }
        if !(common || missed) || self.worlds.is_empty() {
            return any;
        }
        let registry = service.registry();
        let key = if missed {
            authority_key(registry)
        } else {
            None
        };
        for world in &mut self.worlds {
            let mode = missed && world.effective_mode(registry, key) != world.built_mode;
            let counts = world.counts_moved(registry);
            if mode || counts {
                world.moved(mode, counts);
                any = true;
            }
        }
        any
    }

    /// Node S3: builds the recipe of each world held that is due and whose recipe is home, from
    /// `registry` — the counts of passes in their effective values, the mode its setting names
    /// for its track —; a recipe built and not taken yet is filled again in place, with a new
    /// identity. A recipe out waits for its return, which wakes node S3. No allocation: the
    /// copies of the target fit the room made when the world was held.
    pub(super) fn build_world_recipes(
        &mut self,
        registry: &SettingsRegistry,
        report: &mut ServeReport,
    ) {
        if !self.worlds.iter().any(|world| world.due) {
            return;
        }
        let key = authority_key(registry);
        for world in &mut self.worlds {
            if !world.due {
                continue;
            }
            let mode = world.effective_mode(registry, key);
            let Some(recipe) = world.recipe.as_mut() else {
                continue;
            };
            world
                .base
                .settings
                .read_counts(&mut no_module_system(), &|key| registry.common_count(key));
            // Its world, types and index are those of the base, copied when the world was held.
            let target = &mut recipe.target;
            target.authority = mode;
            target.settings.counts.clear();
            target
                .settings
                .counts
                .extend_from_slice(&world.base.settings.counts);
            recipe.authority = (mode != world.base.authority).then_some(mode);
            self.recipes_filled = self.recipes_filled.wrapping_add(1);
            recipe.id = RecipeId(self.recipes_filled);
            world.round.built(recipe.id);
            world.flying_mode = recipe.authority;
            world.built_mode = mode;
            world.ready = true;
            world.due = false;
            report.world_recipes_built += 1;
        }
    }
}

/// A wait for a new graph of steps of the world of `track`, which the host does not hold: said
/// in the journal, never in silence; it stays as it is.
fn say_not_held(track: TrackId, value: Option<&SettingValue>) {
    t3dd_journal::journal!(
        warn,
        "module",
        "module.world_graph_not_held: a value of the world of the track {} waits for its graph of steps ({}), which the host of the modules does not hold: it keeps waiting",
        track.to_raw(),
        if value.is_some() {
            "begins or changes"
        } else {
            "ends"
        }
    );
}
