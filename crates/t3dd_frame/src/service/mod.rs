//! The service lot of a track and its graph: the settings service of the main track taken,
//! closed and published once per lot, the swap of game code between two steps, the trim and
//! the end of the lot. The settings fan-out, the birth and removal of a track and the service
//! budget come with frame-L3b.
//!
//! Written by the lot frame-L3 (`docs/design/frame.md` §3.8, amendment 7; `reglages.md`
//! amendments 16 and 17).
//!
//! - **The graph of service, in its order**, one node after the other so that the order is
//!   the same at each run: S1 (the settings service takes the lot: `begin_lot`, the buffers the
//!   tracks and stages applied given back, `apply_waiting`), S2 (the pass closed: one version
//!   at most for the whole lot, `close_pass`, its buffers on the route dated at the first step
//!   not planned of their track, those of a profile given back at once, the shell of the
//!   version given back), the hook of the service lot (the swap of the game code), S5 (what
//!   the settings service released is freed) and S6 (the deadline of the settings service,
//!   `next_due`, written in the return of the lot). S1, S2 and the hook are in the graph of the
//!   main track only: only its lot carries the service. The nodes of the modules and of the
//!   scene (S3, S4) belong to their lots. S5 trims the world of the track (`World::trim`) when
//!   the demand of the lot carries the trim, and only then; the parallel nodes per store are
//!   frame-L3b's, the modules served core-L6's, the room of the slots frame-L4's. The saves
//!   due at S1 and the global writes at S2 are frame-L3b's: until then a write of the source
//!   `user` would launch a lot of service of the main track at each cycle (amendment 13
//!   point 86).
//! - **Lent without a lock.** The settings service travels boxed in the lot of the main track
//!   (`MainServiceLoad::settings`): each node reaches it through the owned input, in `&mut`.
//! - **Nothing is published in the lot**: the conductor delivers the route into the mailboxes
//!   of the tracks and stages when the lot comes back.

mod nodes;
mod swap;
mod template;
#[cfg(test)]
mod tests;

pub use swap::{CodeSwap, ServiceContext, ServiceHook, SwapReport};
pub use template::ServiceTemplate;

/// The codes of the domain `frame` about the graphs of service: the conductor gives them.
pub mod codes {
    t3dd_base::error_code!(
        /// A track whose graph of service is not the main one cannot be the main track.
        pub MAIN_SERVICE_MISSING = "frame.main_service_missing"
    );
}

/// A graph of service, bound, and whether it is the main one (`ServiceTemplate::main`): only a
/// track of a main graph of service can be the main track, which carries the settings service
/// and the hook of the service lot (amendment 13 point 84).
pub struct ServiceGraph {
    /// The graph.
    pub graph: t3dd_tasks::BoundGraph,
    /// Whether it holds the nodes of the main track (S1, S2, the hook).
    pub main: bool,
}

use t3dd_collections::SequencedRing;
use t3dd_command::CallRecordEntry;
use t3dd_settings::commands::SettingsService;

use crate::conductor::FrameConductor;

impl FrameConductor {
    /// Gives the conductor the settings service and the global ring of the record of calls,
    /// before `run`: they travel in each service lot of the main track (amendment 7, points 1
    /// and 9). `false` when the state of the main service is out, in a lot: nothing is placed.
    pub fn set_settings_service(
        &mut self,
        service: Box<SettingsService>,
        global_record: SequencedRing<CallRecordEntry>,
    ) -> bool {
        let Some(load) = self.main_service_load() else {
            return false;
        };
        load.settings = Some(service);
        load.global_record = Some(global_record);
        true
    }
}
