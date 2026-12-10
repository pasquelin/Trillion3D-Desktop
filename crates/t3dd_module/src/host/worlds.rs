//! The worlds whose graph of steps the host builds (`docs/design/ecs.md` amendment 57,
//! `docs/design/core.md` amendment 52): the main world, held from the recipe of the launch, and
//! each world other than the main one held since its birth. One circuit for every world: node S3
//! fills one kind of recipe (`GraphRecipe`) for any of them and posts it in the one place of the
//! board; the facade compiles it, carries its graphs to the lot of the track of its world, and
//! tells the host their fate by the identity of the recipe, which names the world. A world other
//! than the main one runs no system of a module (amendment 25 point 74): its recipe holds none,
//! and only its graph of steps is compiled.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, TrackId};
use t3dd_ecs::{AuthorityCheck, SystemDecl};
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_settings::{Address, SettingKey, SettingType, SettingsRegistry, TrackName};

use super::ModuleHost;
use super::graph_reload::{Round, authority_key};
use super::recipe::{GraphRecipe, RecipeId};
use crate::codes;

/// Fixed (structure): the recipes of one world whose mode of authority the host remembers by
/// their identity, the last built: as many as may be out at once — one in its place, one
/// compiled, one waiting to be carried, one carried —, so that the graphs that come in force
/// set the mode they were built for.
const MODES_KEPT: usize = 4;

/// A world whose graph of steps the host builds.
pub(super) struct HeldWorld {
    /// Its track; `None` for the main world, whose track node S3 is lent.
    pub(super) track: Option<TrackId>,
    /// The target of its graphs: its counts as its last recipe read them, and the mode of
    /// authority of the graphs that came in force last.
    pub(super) base: OwnedStepTarget,
    /// A recipe is due.
    pub(super) due: bool,
    /// Its round holds waits of its own track, not only common values.
    own: bool,
    /// Its `Reloaded` was pushed at the last pass: the ends of its waits that `Reloaded` makes,
    /// said by the lot that applies it, move nothing.
    pub(super) said: bool,
    /// Where its waits stand.
    pub(super) round: Round,
    /// The last recipes built, with the mode of authority each was built for.
    built: [Option<(RecipeId, AuthorityCheck)>; MODES_KEPT],
    next_built: usize,
}

impl HeldWorld {
    /// The world of `track`, whose graphs in force were compiled for `base`.
    pub(super) fn new(track: Option<TrackId>, base: OwnedStepTarget) -> Self {
        Self {
            track,
            base,
            due: false,
            own: false,
            said: false,
            round: Round::default(),
            built: [None; MODES_KEPT],
            next_built: 0,
        }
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
    pub(super) fn moved(&mut self, own: bool, common: bool) {
        self.round.moved(common);
        self.due = true;
        self.own |= own;
    }

    /// Whether a count of passes it reads is no longer the one of its last recipe built.
    pub(super) fn counts_moved(&self, registry: &SettingsRegistry) -> bool {
        self.base
            .settings
            .counts
            .iter()
            .any(|&(key, count)| registry.common_count(key) != Some(count))
    }

    /// The mode of authority its setting gives the world of `track`, when the registry holds it.
    pub(super) fn effective_mode(
        registry: &SettingsRegistry,
        key: Option<SettingKey>,
        track: TrackId,
    ) -> Option<AuthorityCheck> {
        key.and_then(|key| registry.effective(key, Address::Track(TrackName::Id(track))))
            .and_then(|value| AuthorityCheck::from_value(value).ok())
    }

    /// The mode of authority of its last recipe built, else of its graphs in force.
    pub(super) fn built_mode(&self) -> AuthorityCheck {
        let last = (self.next_built + MODES_KEPT - 1) % MODES_KEPT;
        self.built[last].map_or(self.base.authority, |(_, mode)| mode)
    }

    /// Notes `recipe` built for the mode `mode`.
    fn note_built(&mut self, recipe: RecipeId, mode: AuthorityCheck) {
        self.built[self.next_built] = Some((recipe, mode));
        self.next_built = (self.next_built + 1) % MODES_KEPT;
    }

    /// The mode of authority `recipe` was built for, while the world remembers it.
    fn mode_of(&self, recipe: RecipeId) -> Option<AuthorityCheck> {
        self.built
            .iter()
            .flatten()
            .find(|(id, _)| *id == recipe)
            .map(|&(_, mode)| mode)
    }
}

impl ModuleHost {
    /// The place among the worlds held of the world of `track` (`None`: the main world).
    pub(super) fn world_at(&self, track: Option<TrackId>) -> Option<usize> {
        self.worlds.iter().position(|world| world.track == track)
    }

    /// Whether the main world is held: once the recipe of the launch is made.
    pub(super) fn holds_main_world(&self) -> bool {
        self.worlds
            .first()
            .is_some_and(|world| world.track.is_none())
    }

    /// The main world, held from the recipe of the launch.
    pub(super) fn main_world(&mut self) -> Option<&mut HeldWorld> {
        self.worlds
            .first_mut()
            .filter(|world| world.track.is_none())
    }

    /// Holds the world other than the main one of `track`, whose graph of steps in force was
    /// compiled for `target`: from now on, a wait for a new graph of steps of its track, or a
    /// common value that changes a count of passes it reads, compiles its graph again by the
    /// circuit of the main world, and no common value is said in force before its graph holds it
    /// (`docs/design/ecs.md` amendment 57). Called again for the same track, the target is
    /// replaced: a world made again at that place. By whoever makes the world be born, with the
    /// target of the graphs of its birth (the lot `mondes-naissances`); off the frame: the room
    /// of its counts and of its place among the worlds is made here, once.
    ///
    /// # Errors
    ///
    /// `module.world_not_held`: the host builds no graph — no recipe of the launch —, so it
    /// holds no world either.
    pub fn hold_world_graph(
        &mut self,
        track: TrackId,
        target: OwnedStepTarget,
    ) -> Result<(), EngineError> {
        if !self.holds_main_world() {
            return Err(EngineError::new(
                codes::WORLD_NOT_HELD,
                t3dd_base::message!(
                    "a world other than the main one is held by a host that builds no graph";
                    hint = "hold it once the recipe of the launch is made"
                ),
            ));
        }
        // Only the systems every world brings itself: no system of a module.
        let passes =
            OwnedStepSettings::passes_room(&mut core::iter::empty::<&'static SystemDecl>());
        let mut base = target;
        let counts = &mut base.settings.counts;
        counts.reserve(passes.saturating_sub(counts.len()));
        let held = HeldWorld::new(Some(track), base);
        match self.world_at(Some(track)) {
            Some(at) => self.worlds[at] = held,
            None => self.worlds.push(held),
        }
        Ok(())
    }

    /// Lets go of the world of `track`, its track ended: its waits hold back no `Reloaded` any
    /// more, and the fate of its recipes out reaches nothing. The facade drops its graphs
    /// (`docs/design/core.md` amendment 52 point 1). Nothing for a world not held.
    pub fn release_world_graph(&mut self, track: TrackId) {
        self.worlds.retain(|world| world.track != Some(track));
    }

    /// Whether the host holds the world of `track`, other than the main one.
    pub fn holds_world_graph(&self, track: TrackId) -> bool {
        self.world_at(Some(track)).is_some()
    }

    /// The worlds other than the main one the host holds: what the facade makes the room of
    /// their graphs for.
    pub fn worlds_held(&self) -> usize {
        self.worlds
            .iter()
            .filter(|world| world.track.is_some())
            .count()
    }

    /// The graphs of `recipe` are in force on the track of its world: the world runs the mode
    /// of authority that recipe was built for; for the main world, a mode it waited for is
    /// reached.
    pub(super) fn world_takes_mode(&mut self, recipe: RecipeId) {
        let Some(world) = self.world_at(recipe.1).map(|at| &mut self.worlds[at]) else {
            return;
        };
        let Some(mode) = world.mode_of(recipe) else {
            return;
        };
        world.base.authority = mode;
        if world.track.is_none() {
            if self.board.authority_waited() == Some(mode) {
                self.board.authority_reached();
            }
            if self.built_authority == Some(mode) {
                self.built_authority = None;
            }
        }
    }

    /// The graphs of `recipe` are in force: when they hold the waits of its world, node S3 is
    /// woken to say them reloaded.
    pub(super) fn world_waits_in_force(&mut self, recipe: RecipeId) {
        let Some(world) = self.world_at(recipe.1).map(|at| &mut self.worlds[at]) else {
            return;
        };
        if world.round.in_force(recipe) {
            self.board.wake();
        }
    }

    /// The graphs of `recipe` were refused, or the recipe dropped: when it held the waits of its
    /// world, they stay, and the next recipe built holds them. With `due`, a recipe is due again
    /// for them (a recipe dropped); none for a refusal, which would be refused again.
    pub(super) fn world_released(&mut self, recipe: RecipeId, due: bool) {
        let Some(world) = self.world_at(recipe.1).map(|at| &mut self.worlds[at]) else {
            return;
        };
        if world.round.released(recipe) && due {
            world.due = true;
            self.board.wake();
        }
    }

    /// Fills `recipe` for the world at `at`: for the main world, the generation and the modules
    /// of the set wanted; for another, none; the counts of passes read in `registry` when it is
    /// given — the systems every world brings itself, then those of the modules in the set —,
    /// the target of the world, and the mode of authority: the one the main world waits for, or
    /// the effective value of the setting of another world, carried by the graphs when it is not
    /// the mode of the graphs in force. Notes it as the last recipe built of that world. No
    /// allocation: the copies fit the room of the recipes made at the launch.
    pub(super) fn fill(
        &mut self,
        recipe: &mut GraphRecipe,
        at: usize,
        registry: Option<&SettingsRegistry>,
    ) {
        let track = self.worlds[at].track;
        let main = track.is_none();
        let generation = if main {
            self.board.wanted_generation()
        } else {
            0
        };
        recipe.track = track;
        recipe.generation = generation;
        for (place, included) in recipe.included.iter_mut().enumerate() {
            *included = main && self.in_set(place);
        }
        let asked = main.then(|| self.board.authority_waited()).flatten();
        let effective = match (registry, track) {
            (Some(registry), Some(track)) => {
                HeldWorld::effective_mode(registry, authority_key(registry), track)
            }
            _ => None,
        };
        let world = &mut self.worlds[at];
        if let Some(registry) = registry {
            // No value of a set made, no allocation within the room of the launch.
            let mut systems = self
                .parts
                .iter()
                .zip(&recipe.included)
                .filter(|(_, included)| **included)
                .flat_map(|(part, _)| part.systems.iter().map(|system| system.decl));
            world
                .base
                .settings
                .read_counts(&mut systems, &|key| registry.common_count(key));
        }
        let running = world.base.authority;
        let wanted = asked.or(effective).unwrap_or(running);
        recipe.authority = asked.or((wanted != running).then_some(wanted));
        let target = &mut recipe.target;
        target.world = world.base.world;
        target.types = Arc::clone(&world.base.types);
        target.authority = wanted;
        target.settings.index = Arc::clone(&world.base.settings.index);
        target.settings.counts.clear();
        target
            .settings
            .counts
            .extend_from_slice(&world.base.settings.counts);
        // Due for what the graphs hold, not for a new set: its graphs come in force at the
        // generation in force all the same.
        recipe.renewed = world.due;
        self.recipes_filled = self.recipes_filled.wrapping_add(1);
        recipe.id = RecipeId(self.recipes_filled, track);
        world.round.built(recipe.id);
        world.note_built(recipe.id, wanted);
        world.due = false;
        if main {
            self.built = generation;
            self.built_set.copy_from_slice(&recipe.included);
            self.built_authority = recipe.authority;
            self.built_id = recipe.id;
            self.in_flight = Some(recipe.id);
            self.board
                .counts
                .recipe_generation
                .store(generation, Ordering::Release);
        }
    }

    /// A recipe home for a world of `track` (`None`: the main world), when the place of the
    /// board takes it: the spare, one given back, or none — both out, the one given back wakes
    /// node S3; the place holding a recipe of another world, the facade that takes it wakes
    /// node S3.
    pub(super) fn recipe_home(&mut self, track: Option<TrackId>) -> Option<GraphRecipe> {
        if !self.board.place_takes(track) {
            return None;
        }
        self.spare
            .take()
            .or_else(|| self.board.recipe_back())
            .or_else(|| self.board.await_recipe())
    }

    /// Posts `recipe` in the place of the board; the older recipe of its world not taken yet
    /// becomes the spare.
    pub(super) fn post_recipe(&mut self, recipe: GraphRecipe) {
        if let Some(older) = self.board.post_recipe(recipe) {
            self.spare = Some(older);
        }
    }

    /// Node S3: builds the recipe of each world other than the main one that is due, by the
    /// circuit of the main world, from `registry`, one at a time in the place of the board.
    /// How many were built.
    pub(super) fn build_world_recipes(&mut self, registry: &SettingsRegistry) -> u32 {
        let mut built = 0;
        for at in 0..self.worlds.len() {
            let world = &self.worlds[at];
            if world.track.is_none() || !world.due {
                continue;
            }
            let Some(mut recipe) = self.recipe_home(world.track) else {
                return built;
            };
            self.fill(&mut recipe, at, Some(registry));
            self.post_recipe(recipe);
            built += 1;
        }
        built
    }
}
