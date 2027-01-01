//! The worlds whose graph of steps the host builds (`004-monde-entites-et-composants` 57.1,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the main world, held from the recipe of the launch, and
//! each world other than the main one held since its birth. One circuit for every world: node S3
//! fills one kind of recipe (`GraphRecipe`) for any of them and posts it in the one place of the
//! board; the facade compiles it, carries its graphs to the lot of the track of its world, and
//! tells the host their fate by the identity of the recipe, which names the world. A world other
//! than the main one runs no system of a module: its recipe holds none, and only its graph of steps
//! is compiled. The twin of the main world, the authority of a pair
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`),
//! is the exception: its graph of steps runs the systems of simulation of the modules in the set.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::{EngineError, TrackId};
use t3dd_ecs::{AuthorityCheck, WorldId};
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_settings::{Address, SettingKey, SettingType, SettingsRegistry, TrackName};

use super::graph_reload::{Round, authority_key};
use super::recipe::{GraphRecipe, RecipeId};
use super::{ModuleHost, Phase};
use crate::codes;

/// Fixed (structure): the recipes of one world whose mode of authority the host remembers by
/// their identity, while they are out, so that the graphs that come in force set the mode they
/// were built for. As many as may be out at once when a new one is noted: one compiling, two
/// whose graphs the facade holds for its track (carried, and waiting behind them), one in the
/// place of the board, and the new one, noted before the post hands the older back — the
/// recipe in the place is forgotten only then, since the facade may take it meanwhile. A
/// recipe is forgotten once its fate is known — in force, refused, dropped, or replaced in its
/// place —, never while it is out; the oldest is overwritten only past these five.
const MODES_KEPT: usize = 5;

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
    /// The recipes out, with the mode of authority each was built for.
    built: [Option<(RecipeId, AuthorityCheck)>; MODES_KEPT],
    /// The mode of authority of its last recipe built.
    built_mode: AuthorityCheck,
    /// The last recipe filled when it was held: its own recipes come after (`holds_world_of`),
    /// so that a track given again to another world takes none of the former's.
    held_since: u64,
    /// Held at its birth with the target its graphs were compiled for, maybe some time before:
    /// node S3 compares it once with the registry — the counts of passes, and the mode of
    /// authority its track resolves, a named track's own files included — and makes its recipe
    /// due if either moved since (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    pub(super) check: bool,
    /// The twin of the main world, with the generation of the set of modules its last recipe was
    /// built for; none for every other world.
    twin: Option<u64>,
}

impl HeldWorld {
    /// The world of `track`, whose graphs in force were compiled for `base`, held after the
    /// recipe `held_since` was filled.
    pub(super) fn new(track: Option<TrackId>, base: OwnedStepTarget, held_since: u64) -> Self {
        Self {
            track,
            built_mode: base.authority,
            base,
            due: false,
            own: false,
            said: false,
            round: Round::default(),
            built: [None; MODES_KEPT],
            held_since,
            check: false,
            twin: None,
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

    /// The mode of authority of its last recipe built.
    pub(super) fn built_mode(&self) -> AuthorityCheck {
        self.built_mode
    }

    /// Notes `recipe` built for the mode `mode`, out from now on: in a free place, else in the
    /// place of the oldest, which only more recipes out than `MODES_KEPT` would reach.
    fn note_built(&mut self, recipe: RecipeId, mode: AuthorityCheck) {
        self.built_mode = mode;
        // `None` orders first: the first free place, else the oldest.
        if let Some(place) = self
            .built
            .iter_mut()
            .min_by_key(|place| place.map(|(id, _)| id))
        {
            *place = Some((recipe, mode));
        }
    }

    /// The mode of authority `recipe` was built for, while it is out.
    fn mode_of(&self, recipe: RecipeId) -> Option<AuthorityCheck> {
        self.built
            .iter()
            .flatten()
            .find(|(id, _)| *id == recipe)
            .map(|&(_, mode)| mode)
    }

    /// `recipe` is out no more: its fate is known.
    fn forget(&mut self, recipe: RecipeId) {
        for place in &mut self.built {
            if place.is_some_and(|(id, _)| id == recipe) {
                *place = None;
            }
        }
    }
}

impl ModuleHost {
    /// The place among the worlds held of the world of `track` (`None`: the main world).
    pub(super) fn world_at(&self, track: Option<TrackId>) -> Option<usize> {
        self.worlds.iter().position(|world| world.track == track)
    }

    /// The world held on the track `recipe` was built for, when held.
    #[inline]
    fn world_of_recipe(&mut self, recipe: RecipeId) -> Option<&mut HeldWorld> {
        self.world_at(recipe.1).map(|at| &mut self.worlds[at])
    }

    /// Whether the main world is held: once the recipe of the launch is made.
    pub(super) fn holds_main_world(&self) -> bool {
        self.held_main().is_some()
    }

    /// The main world, when held.
    fn held_main(&self) -> Option<&HeldWorld> {
        self.worlds.first().filter(|world| world.track.is_none())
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
    /// (`004-monde-entites-et-composants` 57.1). Called again for the same track, the target is
    /// replaced: a world made again at that place. By the facade, at the birth of a world, with
    /// the target of the graphs of its birth (the lot `mondes-naissances`); off the frame: the
    /// room of its counts and of its place among the worlds is made here, once.
    ///
    /// # Errors
    ///
    /// `module.world_not_held`: the host builds no graph — no recipe of the launch —, so it
    /// holds no world either; or `track` or `target` is the main world's, held already.
    pub fn hold_world_graph(
        &mut self,
        track: TrackId,
        target: OwnedStepTarget,
    ) -> Result<(), EngineError> {
        self.hold(track, target, None)
    }

    /// Holds the twin of the main world on `track`, as `hold_world_graph` holds any world, its
    /// graph of steps in force compiled by `recipe` (`twin_recipe`): compiled again when the set of
    /// modules changes too, it follows the systems of the main world.
    ///
    /// # Errors
    ///
    /// Those of `hold_world_graph`.
    pub fn hold_twin_graph(
        &mut self,
        track: TrackId,
        recipe: GraphRecipe,
    ) -> Result<(), EngineError> {
        self.hold(track, recipe.target, Some(recipe.generation))
    }

    /// `hold_world_graph`, for a twin whose graph was compiled at the generation `twin`.
    fn hold(
        &mut self,
        track: TrackId,
        target: OwnedStepTarget,
        twin: Option<u64>,
    ) -> Result<(), EngineError> {
        let Some(main) = self.held_main() else {
            return Err(EngineError::new(
                codes::WORLD_NOT_HELD,
                t3dd_base::message!(
                    "a world other than the main one is held by a host that builds no graph";
                    hint = "hold it once the recipe of the launch is made"
                ),
            ));
        };
        if self.main_track == Some(track) || main.base.world == target.world {
            return Err(EngineError::new(
                codes::WORLD_NOT_HELD,
                t3dd_base::message!(
                    "the main world is held as a world other than the main one (track {track})",
                    track = track.to_raw();
                    hint = "hold only a world born on a track of its own"
                ),
            ));
        }
        // The systems every world brings itself, and, for a twin, those of the modules.
        let parts = if twin.is_some() {
            self.parts.as_ref()
        } else {
            &[]
        };
        let passes = OwnedStepSettings::passes_room(
            &mut parts
                .iter()
                .flat_map(|part| part.systems.iter().map(|system| system.decl)),
        );
        let mut base = target;
        let counts = &mut base.settings.counts;
        counts.reserve(passes.saturating_sub(counts.len()));
        let mut held = HeldWorld::new(Some(track), base, self.recipes_filled);
        // The registry may have moved since the target was copied: node S3 compares it once.
        held.check = true;
        held.twin = twin;
        self.board.wake();
        match self.world_at(Some(track)) {
            Some(at) => self.worlds[at] = held,
            None => self.worlds.push(held),
        }
        self.worlds_version = self.worlds_version.wrapping_add(1);
        Ok(())
    }

    /// The target of the graphs of a world being born of the identity `world`, under the mode of
    /// authority `authority` its rules give it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the types
    /// and the index of the settings of the main world, and the counts of passes its last recipe
    /// read — a world born runs no system of a module, so the counts of the systems every world
    /// brings are among them. The facade compiles the graphs of the birth for it, then holds the
    /// world with it (`hold_world_graph`) once the track is born. None before the recipe of the
    /// launch. Off the frame: it copies the counts.
    pub fn birth_target(
        &self,
        world: WorldId,
        authority: AuthorityCheck,
    ) -> Option<OwnedStepTarget> {
        self.held_main().map(|main| OwnedStepTarget {
            world,
            authority,
            ..main.base.clone()
        })
    }

    /// The recipe of the graph of steps of the twin of the main world, being born of the identity
    /// `world` under the mode of authority `authority`: the systems of simulation and the families
    /// of the modules of the set wanted now. None before the recipe of the launch. Off the frame.
    pub fn twin_recipe(&self, world: WorldId, authority: AuthorityCheck) -> Option<GraphRecipe> {
        let target = self.birth_target(world, authority)?;
        let mut recipe = GraphRecipe::new(
            Arc::clone(&self.parts),
            target,
            Arc::clone(&self.board),
            self.clock,
        );
        recipe.twin = true;
        recipe.generation = self.board.wanted_generation();
        for (place, included) in recipe.included.iter_mut().enumerate() {
            *included = self.in_set(place);
        }
        Some(recipe)
    }

    /// Whether a module is being switched on: its preparation runs, or waits for its installation.
    pub fn modules_starting(&self) -> bool {
        self.modules
            .iter()
            .any(|module| matches!(module.phase, Phase::Preparing | Phase::Prepared(_)))
    }

    /// Lets go of the world of `track`, its track ended: its waits hold back no `Reloaded` any
    /// more, and the fate of its recipes out reaches nothing. The facade drops its graphs
    /// (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md`
    /// clarification 57). Nothing for a world not held.
    pub fn release_world_graph(&mut self, track: TrackId) {
        self.worlds.retain(|world| world.track != Some(track));
        self.worlds_version = self.worlds_version.wrapping_add(1);
    }

    /// The version of the worlds held, one more at each world held or let go: the facade follows
    /// them only when it changes.
    pub fn worlds_version(&self) -> u64 {
        self.worlds_version
    }

    /// Whether the host holds the world of `track`, other than the main one.
    pub fn holds_world_graph(&self, track: TrackId) -> bool {
        self.world_at(Some(track)).is_some()
    }

    /// Whether the host still holds the very world `recipe` was built for — not only a world on
    /// its track, which may have been given to another world since: what the facade keeps the
    /// graphs of a recipe for.
    pub fn holds_world_of(&self, recipe: RecipeId) -> bool {
        self.world_at(recipe.1)
            .is_some_and(|at| recipe.0 > self.worlds[at].held_since)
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
        let Some(world) = self.world_of_recipe(recipe) else {
            return;
        };
        let Some(mode) = world.mode_of(recipe) else {
            return;
        };
        world.forget(recipe);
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
        let Some(world) = self.world_of_recipe(recipe) else {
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
        let Some(world) = self.world_of_recipe(recipe) else {
            return;
        };
        world.forget(recipe);
        if !world.round.released(recipe) {
            return;
        }
        if due {
            world.due = true;
            self.board.wake();
        }
    }

    /// Fills `recipe` for the world at `at`: for the main world, the generation and the modules
    /// of the set wanted; for its twin, these modules; for another, none; the counts of passes read in `registry` when it is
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
        let wanted_generation = self.board.wanted_generation();
        let generation = if main { wanted_generation } else { 0 };
        let twin = &mut self.worlds[at].twin;
        recipe.twin = twin.is_some();
        if let Some(built) = twin {
            *built = wanted_generation;
        }
        recipe.track = track;
        recipe.generation = generation;
        for (place, included) in recipe.included.iter_mut().enumerate() {
            *included = (main || recipe.twin) && self.in_set(place);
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

    /// Posts `recipe` in the place of the board; the older recipe of its world not taken yet —
    /// the only one the place takes, `place_takes` — is replaced, out no more, and becomes the
    /// spare.
    pub(super) fn post_recipe(&mut self, recipe: GraphRecipe) {
        let Some(older) = self.board.post_recipe(recipe) else {
            return;
        };
        let id = older.id;
        self.spare = Some(older);
        if let Some(world) = self.world_of_recipe(id) {
            world.forget(id);
        }
    }

    /// Node S3: builds the recipe of each world other than the main one that is due, by the
    /// circuit of the main world, from `registry`, one at a time in the place of the board.
    /// How many were built.
    pub(super) fn build_world_recipes(&mut self, registry: &SettingsRegistry) -> u32 {
        let mut built = 0;
        for at in 0..self.worlds.len() {
            let world = &self.worlds[at];
            let another_set = world
                .twin
                .is_some_and(|built| built != self.board.wanted_generation());
            if world.track.is_none() || !(world.due || another_set) {
                continue;
            }
            let Some(mut recipe) = self.recipe_home(world.track) else {
                // The recipe given back, or the place taken, wakes node S3.
                return built;
            };
            self.fill(&mut recipe, at, Some(registry));
            self.post_recipe(recipe);
            built += 1;
        }
        built
    }
}
