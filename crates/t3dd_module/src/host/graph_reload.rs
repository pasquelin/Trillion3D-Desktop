//! The values that wait for a new graph of steps (`docs/design/ecs.md` amendments 55 and 57,
//! closing the gap of amendment 53 point 3; `docs/design/core.md` amendments 51 and 52): a
//! setting read when that graph is compiled takes effect at its reload (`STEP_GRAPH_RELOAD`), so
//! its new value changes no running value and no set, and node S3 learns of it from the waits
//! the settings service says (`pending_reloads` for the worlds, `pending_common_reloads` for the
//! common values). A wait that moved makes a recipe due — of the main world, of a world other
//! than the main one the host holds (`worlds`), or of each world whose counts it changes for a
//! common value —, which reads the counts of passes in their effective values; the mode of
//! authority named among them is asked as its effective value. Once the graphs of those very
//! recipes are in force — known by their identity, which the facade gives back with them, never
//! by a generation two recipes may share —, in every world, and no wait moved since, the next
//! pass lent the service says the target reloaded (`Reloaded`), once per world whose waits they
//! hold: the values become the running ones as the graphs that hold them run, never before, and
//! a common value never while a world keeps a graph built for the former one; the ends of waits
//! that `Reloaded` makes, said by the lot that applies it, ask nothing more.

use t3dd_base::{ErrorCode, TrackId};
use t3dd_ecs::settings::EcsAuthoritySettings;
use t3dd_ecs::{AuthorityCheck, STEP_GRAPH_RELOAD};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    Address, Lookup, Reloaded, SettingKey, SettingType, SettingValue, SettingsEntry,
    SettingsRegistry, TrackName,
};

use super::ModuleHost;
use super::recipe::RecipeId;

/// Where the waits the graph of steps of one world is to hold stand, between the waits node S3
/// reads and the graphs that hold them in force.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Round {
    /// A wait moved since the last recipe built: the next recipe carries it.
    carried: bool,
    /// The last recipe built that holds waits, until its graphs are in force or refused.
    flying: Option<RecipeId>,
    /// The graphs that carry the waits are in force, and no wait moved since: `Reloaded` is
    /// owed, said once no world holds a common value open (`Round::common_open`).
    landed: bool,
    /// Its waits count a common value, which every `Reloaded` ends: until its graphs hold it, no
    /// world says one.
    common: bool,
}

impl Round {
    /// The recipe `recipe` is built: it holds the waits that moved, and those an older recipe
    /// not in force yet holds, since it reads the same effective values; only its graphs say
    /// them reloaded.
    pub(super) fn built(&mut self, recipe: RecipeId) {
        if self.carried || self.flying.is_some() {
            self.carried = false;
            self.flying = Some(recipe);
        }
    }

    /// The graphs of `recipe` are in force: whether `Reloaded` became owed — they are those of
    /// the recipe that holds the waits, and none moved since (a newer wait is held by a later
    /// recipe, and said with it). The graphs of another recipe, older or of the same
    /// generation, owe nothing.
    pub(super) fn in_force(&mut self, recipe: RecipeId) -> bool {
        if self.flying != Some(recipe) {
            return false;
        }
        self.flying = None;
        self.landed = !self.carried;
        self.landed
    }

    /// A wait moved, of a common value with `common`: the next recipe built carries it, and a
    /// `Reloaded` owed for graphs that do not hold it is owed no more.
    pub(super) fn moved(&mut self, common: bool) {
        self.carried = true;
        self.landed = false;
        self.common |= common;
    }

    /// The graphs of `recipe` were refused, or the recipe dropped: when they held the waits, the
    /// waits stay, and the next recipe built holds them; whether they held them. Whether a
    /// recipe is made due for them is the caller's: none for a refusal, which would be refused
    /// again; one for a recipe dropped as out of date.
    pub(super) fn released(&mut self, recipe: RecipeId) -> bool {
        if self.flying != Some(recipe) {
            return false;
        }
        self.flying = None;
        self.carried = true;
        true
    }

    /// Whether `recipe` is the recipe in flight that holds the waits.
    pub(super) fn holds(&self, recipe: RecipeId) -> bool {
        self.flying == Some(recipe)
    }

    /// Whether a common value its waits count is held by no graph of it in force yet: carried
    /// by no recipe, or by one in flight. While one is, in any world, no `Reloaded` is said,
    /// since each ends the waits of the common values.
    pub(super) fn common_open(&self) -> bool {
        self.common && (self.carried || self.flying.is_some())
    }

    /// Whether `Reloaded` is owed for this world.
    pub(super) fn landed(&self) -> bool {
        self.landed
    }

    /// The `Reloaded` owed was pushed, or is owed no more: the common values it held are said
    /// with it.
    pub(super) fn said(&mut self) {
        self.landed = false;
        self.common = false;
    }
}

/// Where the values that wait for a new graph of steps of the main world stand, and whether the
/// host pushed a `Reloaded` at its last pass.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct GraphReload {
    /// The round of the main world.
    pub(super) main: Round,
    /// A `Reloaded` was pushed: the waits it ends, said by the lot that applies it, ask nothing.
    said: bool,
}

impl ModuleHost {
    /// The graphs of generation `generation` the facade compiled from the recipe `recipe` are
    /// installed on the main track: what `graphs_in_force` does, then, when they are the graphs
    /// of the recipe that holds the waits for a new graph of steps, their `Reloaded` is owed and
    /// node S3 woken to say it, once no other world holds a wait open. What the facade calls,
    /// the recipe known (`docs/design/core.md` amendment 51); `graphs_in_force` alone owes
    /// nothing.
    pub fn recipe_in_force(&mut self, generation: u64, recipe: RecipeId) {
        self.graphs_of_recipe_in_force(generation, Some(recipe));
        if self.graph_reload.main.in_force(recipe) {
            self.board.wake();
        }
    }

    /// The graphs of generation `generation` the facade compiled from the recipe `recipe` were
    /// refused with `code`: what `graphs_refused` does, then, when that recipe held the waits
    /// for a new graph of steps, the next recipe built holds them.
    pub fn recipe_refused(&mut self, generation: u64, recipe: RecipeId, code: ErrorCode) {
        self.graphs_of_recipe_refused(generation, Some(recipe), code);
        self.graph_reload.main.released(recipe);
    }

    /// The recipe `recipe` was taken by the facade and dropped as out of date (its generation
    /// below the generation in force, or at it without renewing the graphs in force,
    /// `GraphRecipe::renews_graphs_in_force`), its graphs never compiled or never carried: it is in
    /// flight no more; when it held the waits for a new graph of steps, a recipe is due again,
    /// which holds them (`docs/design/core.md` amendment 51). `RecipeId::default()` names no
    /// recipe (a compilation that found none to take): nothing.
    pub fn recipe_dropped(&mut self, recipe: RecipeId) {
        self.land(recipe);
        if self.graph_reload.main.released(recipe) {
            self.recipe_due = true;
            self.board.wake();
        }
    }

    /// Node S3, a pass lent `service`: reads the waits for the graph of steps the lot said, of
    /// the main world `track`, of the worlds the host holds and of the common values, or, with
    /// `missed`, the lots that came without the host, whose waits were not read — of the main
    /// world and the common values in `missed.0`, of another world in `missed.1`. Whether one
    /// moved: a recipe of each world it concerns is then due, it carries them, and a `Reloaded`
    /// owed for graphs that do not hold them is owed no more. At rest, two reads of empty lists;
    /// nothing allocated. Nothing when the host builds no graph (no recipe of the launch, no
    /// world held).
    pub(super) fn take_graph_waits(
        &mut self,
        service: &SettingsService,
        track: TrackId,
        missed: (bool, bool),
    ) -> bool {
        // A wait ended in the lot that applied the `Reloaded` this host pushed is its own end:
        // the graphs in force hold its value. A wait that begins or changes always moves.
        let own_ends = core::mem::take(&mut self.graph_reload.said);
        if self.base.is_none() && self.worlds.is_empty() {
            return false;
        }
        let moves = |value: &Option<SettingValue>| value.is_some() || !own_ends;
        let common_moved = service
            .pending_common_reloads(STEP_GRAPH_RELOAD)
            .iter()
            .any(|wait| moves(&wait.value));
        let worlds_moved =
            self.take_world_waits(service, track, (common_moved, missed.1), own_ends);
        if self.base.is_none() {
            return worlds_moved;
        }
        let worlds = service.pending_reloads(STEP_GRAPH_RELOAD);
        let mut main = worlds
            .iter()
            .filter(|wait| wait.track == track && moves(&wait.value))
            .peekable();
        if !(missed.0 || main.peek().is_some() || common_moved) {
            return worlds_moved;
        }
        let registry = service.registry();
        let address = Address::Track(TrackName::Id(track));
        // The mode of authority the world is to run in, the value that waits or, its wait
        // ended, the running one: the next recipe is built for it, as for a mode the world says
        // it waits for.
        let authority = if missed.0 {
            // Read again in the registry: asked only while a new mode waits.
            authority_key(registry).and_then(|key| {
                let effective = registry.effective(key, address);
                (effective != registry.running(key, address))
                    .then_some(effective)
                    .flatten()
            })
        } else {
            main.map(|wait| wait.key)
                .find(|key| names_the_authority(registry, *key))
                .and_then(|key| registry.effective(key, address))
        };
        if let Some(mode) = authority.and_then(|value| AuthorityCheck::from_value(value).ok()) {
            self.board.authority_waits(mode);
        }
        // A lot without the host may have said a common value: counted as one.
        self.graph_reload.main.moved(common_moved || missed.0);
        self.recipe_due = true;
        true
    }

    /// Node S3, a pass lent `service`: says the graph of steps reloaded for each world whose
    /// graphs came in force for waits — the main world `track` (its values and the common ones),
    /// and each other world the host holds for waits of its own; a world built again for the
    /// common values alone says nothing more —, once no world, the main one or another, holds a
    /// common value open: carried by no recipe, or by one whose graphs are not in force. Every
    /// `Reloaded` ends the waits of the common values, so none is said before every graph that
    /// reads them holds them; a world built again for a value of its own holds back no other.
    /// Those values become the running ones at the next node S1. A queue of the service full
    /// keeps the rest owed, for the next lot. At rest, two tests and one per world.
    pub(super) fn say_graph_reloaded(&mut self, service: &mut SettingsService, track: TrackId) {
        let main = &self.graph_reload.main;
        let owed = main.landed() || self.worlds.iter().any(super::worlds::HeldWorld::landed);
        if !owed
            || main.common_open()
            || self
                .worlds
                .iter()
                .any(super::worlds::HeldWorld::common_open)
        {
            return;
        }
        if self.graph_reload.main.landed() {
            if !push_reloaded(service, track) {
                self.board.wake();
                return;
            }
            self.graph_reload.main.said();
            self.graph_reload.said = true;
        }
        for at in 0..self.worlds.len() {
            let world = &mut self.worlds[at];
            if !world.landed() {
                continue;
            }
            if world.holds_own_waits() && !push_reloaded(service, world.track()) {
                self.board.wake();
                return;
            }
            self.graph_reload.said |= world.holds_own_waits();
            world.reloaded();
        }
    }
}

/// Pushes `Reloaded` of the graph of steps of the world of `track`: whether the queue of the
/// service took it.
fn push_reloaded(service: &mut SettingsService, track: TrackId) -> bool {
    let said = SettingsEntry::Reloaded(Reloaded {
        target: STEP_GRAPH_RELOAD,
        module: None,
        track: Some(track),
    });
    service.push(said).is_ok()
}

/// Whether `key` is the setting of the mode of authority of a world.
fn names_the_authority(registry: &SettingsRegistry, key: SettingKey) -> bool {
    let setting = EcsAuthoritySettings::CHECK;
    registry
        .decl_index()
        .location(key)
        .is_some_and(|(set, field)| core::ptr::eq(set, setting.set) && field == setting.field)
}

/// The key of the setting of the mode of authority, when the registry holds it: found by the
/// name of its declaration, without allocation.
pub(super) fn authority_key(registry: &SettingsRegistry) -> Option<SettingKey> {
    match registry
        .decl_index()
        .lookup(EcsAuthoritySettings::CHECK.name())
    {
        Lookup::Found { key, .. } => Some(key),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
    }
}
