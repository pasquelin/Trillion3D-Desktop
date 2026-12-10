//! The values that wait for a new graph of steps (`docs/design/ecs.md` amendment 54, closing the
//! gap of amendment 53 point 3): a setting read when that graph is compiled takes effect at its
//! reload (`STEP_GRAPH_RELOAD`), so its new value changes no running value and no set, and node
//! S3 learns of it from the waits the settings service says (`pending_reloads` for the main
//! world, `pending_common_reloads` for the common values). A wait that moved makes a recipe due,
//! which reads the counts of passes in their effective values; the mode of authority of the
//! main world named among them is asked as its effective value. Once the graphs that recipe
//! compiles are in force, and no wait moved since, the next pass lent the service says the
//! target reloaded (`Reloaded`), once: the values become the running ones as the graphs that
//! hold them run, never before; the ends of waits that `Reloaded` makes, said by the lot that
//! applies it, ask nothing more.

use t3dd_base::TrackId;
use t3dd_ecs::settings::EcsAuthoritySettings;
use t3dd_ecs::{AuthorityCheck, STEP_GRAPH_RELOAD};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    Address, Lookup, Reloaded, SettingKey, SettingType, SettingValue, SettingsEntry,
    SettingsRegistry, TrackName,
};

use super::ModuleHost;

/// Where the values that wait for a new graph of steps stand, between the waits node S3 reads
/// and the `Reloaded` it says.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct GraphReload {
    /// A wait moved since the last recipe built: the next recipe carries it.
    carried: bool,
    /// The generation of the last recipe built that carries waits, until its graphs are in
    /// force or refused.
    flying: Option<u64>,
    /// The graphs that carry the waits are in force, and no wait moved since: `Reloaded` is
    /// owed, said at the next pass lent the settings service.
    landed: bool,
    /// `Reloaded` was pushed: the waits it ends, said by the lot that applies it, ask nothing.
    said: bool,
}

impl GraphReload {
    /// A recipe of generation `generation` is built: it carries the waits that moved.
    pub(super) fn built(&mut self, generation: u64) {
        if self.carried {
            self.carried = false;
            self.flying = Some(generation);
        }
    }

    /// The graphs of `generation` are in force: whether `Reloaded` became owed, when they carry
    /// the waits and none moved since — a newer wait is carried by a later recipe, and said
    /// with it.
    pub(super) fn in_force(&mut self, generation: u64) -> bool {
        if !self.flying.is_some_and(|flying| flying <= generation) {
            return false;
        }
        self.flying = None;
        self.landed = !self.carried;
        self.landed
    }

    /// The graphs of `generation` were refused: the waits they carried stay, and the next
    /// recipe built carries them. None is made due for them: a compilation refused would be
    /// refused again.
    pub(super) fn refused(&mut self, generation: u64) {
        if self.flying.is_some_and(|flying| flying <= generation) {
            self.flying = None;
            self.carried = true;
        }
    }
}

impl ModuleHost {
    /// Node S3, a pass lent `service`: reads the waits for the graph of steps the lot said, of
    /// the main world `track` and of the common values, or, with `missed`, the lots that came
    /// without the host, whose waits were not read. Whether one moved: a recipe is then due, it
    /// carries them, and a `Reloaded` owed for graphs that do not hold them is owed no more. At
    /// rest, two reads of empty lists; nothing allocated. Nothing when the host builds no
    /// graph (no recipe of the launch).
    pub(super) fn take_graph_waits(
        &mut self,
        service: &SettingsService,
        track: TrackId,
        missed: bool,
    ) -> bool {
        // A wait ended in the lot that applied the `Reloaded` this host pushed is its own end:
        // the graphs in force hold its value. A wait that begins or changes always moves.
        let own_ends = core::mem::take(&mut self.graph_reload.said);
        let moves = |value: &Option<SettingValue>| value.is_some() || !own_ends;
        let worlds = service.pending_reloads(STEP_GRAPH_RELOAD);
        let common = service.pending_common_reloads(STEP_GRAPH_RELOAD);
        let mut main = worlds
            .iter()
            .filter(|wait| wait.track == track && moves(&wait.value))
            .peekable();
        let common_moved = common.iter().any(|wait| moves(&wait.value));
        if !(missed || main.peek().is_some() || common_moved) || self.base.is_none() {
            return false;
        }
        let registry = service.registry();
        let authority = if missed {
            // Read again in the registry: asked only while a new mode waits.
            let address = Address::Track(TrackName::Id(track));
            authority_key(registry)
                .filter(|&key| registry.effective(key, address) != registry.running(key, address))
        } else {
            main.map(|wait| wait.key)
                .find(|key| names_the_authority(registry, *key))
        };
        if let Some(key) = authority {
            self.ask_authority(registry, track, key);
        }
        self.graph_reload.carried = true;
        self.graph_reload.landed = false;
        self.recipe_due = true;
        true
    }

    /// Node S3, a pass lent `service`: says the graph of steps of the main world `track`
    /// reloaded, when it is owed; the values of the main world and the common values that
    /// waited for it become the running ones at the next node S1. A queue of the service full
    /// keeps it owed, for the next lot.
    pub(super) fn say_graph_reloaded(&mut self, service: &mut SettingsService, track: TrackId) {
        if !self.graph_reload.landed {
            return;
        }
        let said = SettingsEntry::Reloaded(Reloaded {
            target: STEP_GRAPH_RELOAD,
            module: None,
            track: Some(track),
        });
        if service.push(said).is_ok() {
            self.graph_reload.landed = false;
            self.graph_reload.said = true;
        } else {
            self.board.wake();
        }
    }

    /// The main world `track` is to run in the mode of authority its setting `key` gives now,
    /// the value that waits or, its wait ended, the running one: the next recipe is built for
    /// it, as for a mode the world says it waits for.
    fn ask_authority(&self, registry: &SettingsRegistry, track: TrackId, key: SettingKey) {
        let mode = registry
            .effective(key, Address::Track(TrackName::Id(track)))
            .and_then(|value| AuthorityCheck::from_value(value).ok());
        if let Some(mode) = mode {
            self.board.authority_waits(mode);
        }
    }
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
fn authority_key(registry: &SettingsRegistry) -> Option<SettingKey> {
    let name = EcsAuthoritySettings::CHECK.decl()?.name;
    match registry.decl_index().lookup(name) {
        Lookup::Found { key, .. } => Some(key),
        Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
    }
}
