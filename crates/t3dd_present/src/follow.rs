//! The followers of the outputs
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PC.3, PC.6): the modules whose point of service is asked when the outputs are no longer those
//! they read, each for as long as it holds its lease.
//!
//! One lock, taken as a follower comes or leaves and at the point of service of the module, never
//! on an image nor on a thread of presentation.

use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_module::ServiceRequester;

/// One follower: the number of its lease, and what asks its service.
#[derive(Debug)]
struct Follower {
    lease: u64,
    service: ServiceRequester,
}

/// The list under its lock, and the number of the next lease, never given twice.
#[derive(Debug, Default)]
struct List {
    next: u64,
    followers: Vec<Follower>,
}

/// The followers of the outputs of one life of the module.
#[derive(Debug, Default)]
pub(crate) struct Followers {
    list: Mutex<List>,
}

impl Followers {
    /// Adds `service`, asked once now, so that it reads the outputs there are: followed until the
    /// lease is dropped.
    pub(crate) fn add(self: &Arc<Self>, service: ServiceRequester) -> OutputFollow {
        let mut list = self.list.locked();
        let lease = list.next;
        list.next += 1;
        // In the list before it is asked: a change said meanwhile is never missed.
        list.followers.push(Follower {
            lease,
            service: service.clone(),
        });
        drop(list);
        service.request();
        OutputFollow {
            followers: Arc::clone(self),
            lease,
        }
    }

    /// Asks the service of each follower.
    pub(crate) fn ask(&self) {
        for follower in &self.list.locked().followers {
            follower.service.request();
        }
    }

    /// The followers now, for the tests.
    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.list.locked().followers.len()
    }
}

/// The lease of a follower of the outputs (`PresentShared::follow_outputs`): dropped, its service
/// is no longer asked.
#[derive(Debug)]
#[must_use = "dropped, the outputs are no longer followed"]
pub struct OutputFollow {
    followers: Arc<Followers>,
    lease: u64,
}

impl Drop for OutputFollow {
    fn drop(&mut self) {
        self.followers
            .list
            .locked()
            .followers
            .retain(|follower| follower.lease != self.lease);
    }
}
