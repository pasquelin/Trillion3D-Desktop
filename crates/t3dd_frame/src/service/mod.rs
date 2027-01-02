//! The service lot of a track and its graph: the settings service of the main track taken,
//! closed and published once per lot, the global commands, the swap of game code between two
//! steps, the trim and the end of the lot.
//!
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.8.
//!
//! - **The graph of service, in its order**, one node after the other so that the order is
//!   the same at each run: S1 (the settings service takes the lot: `begin_lot`, the buffers the
//!   tracks and stages applied given back, `apply_waiting`, then the saves due started,
//!   `start_due_saves`), S2 (the global commands, `apply_global_writes`, on the settings
//!   service and the world of the main track; then the pass closed: one version at most for
//!   the whole lot, `close_pass`, the fan-out told of each buffer of a track, its buffers on
//!   the route dated at the first step not planned of their track, those of a profile given
//!   back at once, the shell of the version given back), the hook of the service lot (the swap
//!   of the game code), S5 (what the settings service released is freed) and S6 (the deadline
//!   of the service of the main track, written in the return of the lot: the nearer of the
//!   deadline of the settings service, `next_due`, and of the due of service of the modules,
//!   `MainServiceLoad::modules_due`). S1, S2 and the
//!   hook are in the graph of the main track only: only its lot carries the service. The nodes
//!   of the modules and of the scene (S3, S4) belong to their lots. A graph compiled for the
//!   world of its track (`ServiceTemplate::for_world`) holds, before S5, one parallel node per
//!   store (`trim_nodes`), under a flag of presence the conductor sets, with the request of the
//!   world, only for a lot that trims: in any other lot the scheduler ends them on the spot,
//!   without a plan nor a task. S5 trims the world of the track (`World::trim`) and gives back
//!   the room of the lanes of the free slots the conductor lent the lot above their need
//!   (`frame.pipeline.trim_keep_permille`), when the demand of the lot carries the trim, and
//!   only then; it leaves the request of the world raised: the conductor lets it down, with the
//!   flag of the nodes of the stores, when the lot comes back or the scheduler refuses it
//!   (`TrackEntry::end_trim`).
//! - **Bound to the world.** A graph of service binds to the world of its track on a binding of
//!   its storage (node S6, or S2 for a track being born): the nodes of the stores take a share of
//!   upkeep, which leaves the mode of authority of the world free to change.
//! - **Lent without a lock.** The settings service, the state of S2 and the source of the
//!   saves travel in the lot of the main track (`MainServiceLoad`), given once by
//!   `FrameConductor::set_settings_service`: each node reaches them through the owned input,
//!   in `&mut`.
//! - **Nothing is published in the lot**: the conductor delivers the route into the mailboxes
//!   of the tracks and stages when the lot comes back.

mod birth;
// The context of the main track without a board, for the tests
// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md A60.1).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod context;
mod nodes;
mod rekey;
mod swap;
mod template;
#[cfg(test)]
mod tests;

pub(crate) use birth::errors::not_prepared as birth_not_prepared;
pub use birth::{BornTrack, CompiledTrackGraphs, TrackBirth};
pub(crate) use nodes::global_pass_at_the_stop;
pub use rekey::CompiledTypes;
pub(crate) use rekey::{RekeyLoad, graphs_not_built};
pub use swap::{CodeSwap, ServiceContext, ServiceHook, SwapReport};
pub use template::{
    CompiledService, GROUP_CHECK_NODE, ServiceBindRefused, ServiceNode, ServicePlace,
    ServiceTemplate, ServiceVariant,
};

/// The codes of the domain `frame` about the graphs of service: the conductor gives them.
pub mod codes {
    t3dd_base::error_codes! {
        /// A track whose graph of service is not the main one cannot be the main track.
        pub MAIN_SERVICE_MISSING = "frame.main_service_missing";
        /// A track is born only in the lot of service of the main track, at the place reserved
        /// for it, with the identity of its world not yet taken.
        pub BIRTH_OUTSIDE_MAIN_SERVICE = "frame.birth_outside_main_service";
        /// A track is born with its graph of steps and its graph of service, both compiled.
        pub BIRTH_WITHOUT_GRAPHS = "frame.birth_without_graphs";
    }
}

/// A graph of service, bound, and whether it is the main one (`ServiceTemplate::main`): only a
/// track of a main graph of service can be the main track, which carries the settings service
/// and the hook of the service lot.
pub struct ServiceGraph {
    /// The graph.
    pub graph: t3dd_tasks::BoundGraph,
    /// Whether it holds the nodes of the main track (S1, S2, the hook).
    pub main: bool,
    /// The flag of presence of its nodes of the trim of the stores of its world
    /// (`ServiceTemplate::for_world`): the conductor sets it present for a lot of service that
    /// trims, and absent when it comes back. None: a graph compiled for no world, or for a world
    /// without a store of columns.
    pub trim: Option<t3dd_tasks::ModulePresence>,
}

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::SequencedRing;
use t3dd_command::{CallRecordEntry, CallSource, GlobalCommands};
use t3dd_settings::SettingsVersion;
use t3dd_settings::commands::SettingsService;

use crate::conductor::{FrameConductor, MainServiceLoad};

/// The hook node S2 tells of each buffer it deposits for a track, before the buffer leaves on
/// the route: `at` is the step the track applies it at, the first it had not planned when the
/// lot left (a paired track imposes the same values on its mirror at the same step). Called on
/// the worker of the lot of service, never in a step; without allocation.
pub trait SettingsFanout: Send {
    /// The version `version` holds a buffer for `track`, applied at its step `at`.
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex);
}

/// What the main track's lots of service carry for the settings and the global commands,
/// given by the host once, before `run`.
pub struct MainSettings {
    /// The settings service.
    pub service: Box<SettingsService>,
    /// The ring of the record of the global commands (`Registry::open_global_record`).
    pub global_record: SequencedRing<CallRecordEntry>,
    /// What node S2 holds of its own (`Registry::open_global`).
    pub global: GlobalCommands,
    /// The source the service calls `setting.user.save` by: the one whose identity it was
    /// made with (`SettingsService::save_source`).
    pub saves: CallSource,
    /// The hook told of each buffer deposited for a track; none for a host alone.
    pub fanout: Option<Box<dyn SettingsFanout>>,
}

impl MainSettings {
    /// Places them in the main service state `load`.
    pub(crate) fn place(self, load: &mut MainServiceLoad) {
        load.settings = Some(self.service);
        load.global_record = Some(self.global_record);
        load.reserve_wanted(self.global.lent_tracks_most());
        load.global = Some(self.global);
        load.saves = Some(self.saves);
        load.fanout = self.fanout;
    }
}

impl FrameConductor {
    /// Gives the conductor the settings of the main track: placed at once when the main service
    /// state is at home, otherwise kept and placed when it comes back from its lot, as the hook
    /// of the service lot is. They travel in each service lot of the main track.
    pub fn set_settings_service(&mut self, settings: MainSettings) {
        match self.main_service_load() {
            Some(load) => settings.place(load),
            None => self.kept_settings = Some(settings),
        }
    }
}
