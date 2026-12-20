//! The values that wait for a new graph of steps (`004-monde-entites-et-composants` 55.1 and `004-monde-entites-et-composants` 57.1,
//! closing the gap of `001-socle-du-moteur-et-reglages/amendements/051-l-arret-sur-un-signal-du-systeme.md` point 3; `001-socle-du-moteur-et-reglages/amendements/049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent.md` and `001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md`): a
//! setting read when that graph is compiled takes effect at its reload (`STEP_GRAPH_RELOAD`), so
//! its new value changes no running value and no set, and node S3 learns of it from the waits
//! the settings service says (`pending_reloads` for the worlds, `pending_common_reloads` for the
//! common values). One circuit for every world the host holds (`worlds`), the main one among
//! them: a wait of its track, or a common value that changes a count of passes it reads, makes
//! its recipe due, which reads the counts in their effective values and the mode of authority it
//! is to run in. Once the graphs of that very recipe are in force — known by its identity, which
//! the facade gives back with them and which names the world —, and no common value is held by
//! no graph of a world in force, the next pass lent the service says the target reloaded
//! (`Reloaded`) for each world whose waits they hold: the values become the running ones as the
//! graphs that hold them run, never before, and a common value never while a world keeps a
//! graph built for the former one; the ends of waits a `Reloaded` makes, said by the lot that
//! applies it, ask nothing more.

use t3dd_base::{ErrorCode, TrackId};
use t3dd_ecs::STEP_GRAPH_RELOAD;
use t3dd_ecs::settings::EcsAuthoritySettings;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Lookup, Reloaded, SettingKey, SettingValue, SettingsEntry, SettingsRegistry};

use super::ModuleHost;
use super::recipe::RecipeId;
use super::worlds::HeldWorld;
use crate::codes;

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
        if self.open() {
            self.carried = false;
            self.flying = Some(recipe);
        }
    }

    /// The graphs of `recipe` are in force: whether `Reloaded` became owed — they are those of
    /// the recipe that holds the waits, and none moved since (a newer wait is held by a later
    /// recipe, and said with it). The graphs of another recipe owe nothing.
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
    /// waits stay, and the next recipe built holds them; whether they held them.
    pub(super) fn released(&mut self, recipe: RecipeId) -> bool {
        if self.flying != Some(recipe) {
            return false;
        }
        self.flying = None;
        self.carried = true;
        true
    }

    /// Whether a wait is held by no graph in force yet: carried by no recipe, or by one in
    /// flight.
    fn open(&self) -> bool {
        self.carried || self.flying.is_some()
    }

    /// Whether a common value its waits count is held by no graph of it in force yet. While one
    /// is, in any world, no `Reloaded` is said, since each ends the waits of the common values.
    pub(super) fn common_open(&self) -> bool {
        self.common && self.open()
    }

    /// A common value every graph already holds: its `Reloaded` is owed at once, nothing built.
    fn owe_common(&mut self) {
        self.landed = true;
        self.common = true;
    }

    /// The `Reloaded` owed was pushed, or is owed no more: the common values it held are said
    /// with it.
    pub(super) fn said(&mut self) {
        self.landed = false;
        self.common = false;
    }
}

impl ModuleHost {
    /// The graphs of generation `generation` the facade compiled from the recipe `recipe` are
    /// installed on the track of its world: for the main world, what `graphs_in_force` does;
    /// for every world, the mode of authority the recipe was built for is the one it runs, and,
    /// when they are the graphs of the recipe that holds its waits for a new graph of steps,
    /// their `Reloaded` is owed and node S3 woken to say it, once no world holds a common value
    /// open. What the facade calls, the recipe known (`001-socle-du-moteur-et-reglages/amendements/049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent.md` and
    /// 54); `graphs_in_force` alone owes nothing.
    pub fn recipe_in_force(&mut self, generation: u64, recipe: RecipeId) {
        if recipe.1.is_none() {
            self.graphs_of_recipe_in_force(generation, Some(recipe));
        } else {
            self.world_takes_mode(recipe);
        }
        self.world_waits_in_force(recipe);
    }

    /// The graphs of generation `generation` the facade compiled from the recipe `recipe` were
    /// refused with `code`: for the main world, what `graphs_refused` does; for another, said in
    /// the journal. Then, when that recipe held the waits of its world, they stay, and the next
    /// recipe built holds them: no recipe is made due for them, which would be refused again.
    pub fn recipe_refused(&mut self, generation: u64, recipe: RecipeId, code: ErrorCode) {
        match recipe.1 {
            None => self.graphs_of_recipe_refused(generation, Some(recipe), code),
            Some(track) => t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                code = codes::WORLD_GRAPHS_REFUSED,
                "the graph of steps of the world of the track {} was refused ({}); the values that wait for it, and the common values, keep waiting until a wait of that world, or a common value it reads, moves and builds it again",
                track.to_raw(),
                code.as_str()
            ),
        }
        self.world_released(recipe, false);
    }

    /// The recipe `recipe` was taken by the facade and dropped, its graphs never compiled or
    /// never carried: out of date for the main world (its generation below the generation in
    /// force, or at it without renewing the graphs in force,
    /// `GraphRecipe::renews_graphs_in_force`), or behind newer graphs of the same world. It is in
    /// flight no more; when it held the waits of its world, a recipe is due again, which holds
    /// them (`001-socle-du-moteur-et-reglages/amendements/049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent.md`). `RecipeId::default()` names no recipe (a
    /// compilation that found none to take): nothing.
    pub fn recipe_dropped(&mut self, recipe: RecipeId) {
        if recipe.1.is_none() {
            self.land(recipe);
        }
        self.world_released(recipe, true);
    }

    /// Node S3, a pass lent `service`, the main world on the track `track`: reads the waits for
    /// the graph of steps the lot said, of every world held and of the common values, or, with
    /// `missed`, of the lots that came without the host, whose waits were not read. A wait of the
    /// track of a world moves that world; a common value that moved, or a lot missed, moves each
    /// world whose counts of passes, or mode of authority for a lot missed, are no longer those of
    /// its last recipe built; a common value no world's graph reads is owed at once by the main
    /// world. A world moved has its recipe due, which carries the waits; a `Reloaded` owed for
    /// graphs that do not hold them is owed no more. The ends a `Reloaded` of the host made are
    /// its own: of the tracks it was said for, and of the common values. Whether a world moved.
    /// At rest, two reads of empty lists; nothing allocated. Nothing when the host builds no
    /// graph (no recipe of the launch).
    pub(super) fn take_graph_waits(
        &mut self,
        service: &SettingsService,
        track: TrackId,
        missed: bool,
    ) -> bool {
        let said_any = core::mem::take(&mut self.reload_said);
        let moved =
            self.holds_main_world() && self.read_graph_waits(service, track, missed, said_any);
        let checked = self.check_held_worlds(service.registry());
        // The `Reloaded` of the last pass is taken into account: a later end is not its own. A
        // world is said only in a pass that said one.
        if said_any {
            for world in &mut self.worlds {
                world.said = false;
            }
        }
        moved || checked
    }

    /// Each world held since the last pass compared once with `registry`: its recipe due when a
    /// count of passes it reads, or the mode of authority its track resolves, is no longer the
    /// one its graphs were compiled for. Whether one became due. At rest, one test per world.
    fn check_held_worlds(&mut self, registry: &t3dd_settings::SettingsRegistry) -> bool {
        let mut due = false;
        // Looked up at the first world to compare: none at rest.
        let mut key = None;
        for world in &mut self.worlds {
            if !core::mem::take(&mut world.check) {
                continue;
            }
            let Some(track) = world.track else {
                continue;
            };
            let key = *key.get_or_insert_with(|| authority_key(registry));
            let mode = HeldWorld::effective_mode(registry, key, track)
                .is_some_and(|mode| mode != world.built_mode());
            if world.counts_moved(registry) || mode {
                world.due = true;
                due = true;
            }
        }
        due
    }

    /// `take_graph_waits`, a main world held, `said_any` when a `Reloaded` was said at the last
    /// pass.
    fn read_graph_waits(
        &mut self,
        service: &SettingsService,
        track: TrackId,
        missed: bool,
        said_any: bool,
    ) -> bool {
        // A wait that begins or changes always moves; one that ends, unless a `Reloaded` this
        // host said made it end.
        let moves = |value: &Option<SettingValue>, said: bool| value.is_some() || !said;
        let common_moved = service
            .pending_common_reloads(STEP_GRAPH_RELOAD)
            .iter()
            .any(|wait| moves(&wait.value, said_any));
        let registry = service.registry();
        let mut any = false;
        for wait in service.pending_reloads(STEP_GRAPH_RELOAD) {
            let of = (wait.track != track).then_some(wait.track);
            let Some(at) = self.world_at(of) else {
                if moves(&wait.value, false) {
                    say_not_held(wait.track, wait.value.is_some());
                }
                continue;
            };
            if !moves(&wait.value, self.worlds[at].said) {
                continue;
            }
            self.worlds[at].moved(true, false);
            any = true;
            // The mode of authority the main world is to run in, the value that waits or, its
            // wait ended, the running one: asked as a mode the world waits for.
            if of.is_none()
                && names_the_authority(registry, wait.key)
                && let Some(mode) = HeldWorld::effective_mode(registry, Some(wait.key), track)
            {
                self.board.authority_waits(mode);
            }
        }
        if common_moved || missed {
            // The mode of authority is read again only for a lot missed, whose waits were not.
            let key = missed.then(|| authority_key(registry)).flatten();
            for world in &mut self.worlds {
                let counts = world.counts_moved(registry);
                let mode = HeldWorld::effective_mode(registry, key, world.track.unwrap_or(track))
                    .filter(|mode| *mode != world.built_mode());
                if counts || mode.is_some() {
                    world.moved(mode.is_some(), counts);
                    any = true;
                }
                if world.track.is_none()
                    && let Some(mode) = mode
                {
                    self.board.authority_waits(mode);
                }
            }
            // A common value no graph reads, or every graph holds already, or a lot missed that
            // moved no world: said at once.
            let open = self.worlds.iter().any(|world| world.round.common_open());
            if !open
                && let Some(main) = self.main_world()
                && !main.round.open()
            {
                main.round.owe_common();
                any = true;
            }
        }
        any
    }

    /// Node S3, a pass lent `service`, the main world on the track `track`: once no world holds
    /// a common value open — carried by no recipe, or by one whose graphs are not in force —,
    /// says the graph of steps reloaded for each world whose graphs came in force for waits: the
    /// main world (its values and the common ones), each other world for waits of its own, and a
    /// world built again for common values alone when no `Reloaded` is said before it in this
    /// pass. Every `Reloaded` ends the waits of the common values, so none is said before every
    /// graph that reads them holds them; a world built again for a value of its own holds back no
    /// other. Those values become the running ones at the next node S1. A queue of the service
    /// full keeps the rest owed, for the next lot. At rest, two tests per world.
    pub(super) fn say_graph_reloaded(&mut self, service: &mut SettingsService, track: TrackId) {
        let (mut owed, mut open) = (false, false);
        for world in &self.worlds {
            owed |= world.round.landed;
            open |= world.round.common_open();
        }
        if !owed || open {
            return;
        }
        let mut commons_said = false;
        for world in &mut self.worlds {
            if !world.round.landed {
                continue;
            }
            let push = world.track.is_none()
                || world.holds_own_waits()
                || (world.round.common && !commons_said);
            if push {
                if !push_reloaded(service, world.track.unwrap_or(track)) {
                    self.board.wake();
                    return;
                }
                commons_said = true;
                self.reload_said = true;
            }
            world.said = push;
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

/// A wait for a new graph of steps of the world of `track`, which the host does not hold: said
/// in the journal, never in silence; it stays as it is.
fn say_not_held(track: TrackId, begins: bool) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        code = codes::WORLD_GRAPH_NOT_HELD,
        "a value of the world of the track {} waits for its graph of steps ({}), which the host of the modules does not hold: it keeps waiting",
        track.to_raw(),
        if begins { "begins or changes" } else { "ends" }
    );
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
