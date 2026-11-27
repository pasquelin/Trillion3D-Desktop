//! The inbox of the settings of a server (docs/design/commandes.md, amendment 33 point 12 (a)):
//! the host posts the new copy of `mcp.*` while the server serves, the server takes it at its
//! next request.
//!
//! A request pays one atomic word read, where the server already reads the generation of the
//! catalogue: no lock. The copy is taken, under the short lock of the inbox, only when that word
//! changed; two copies posted between two requests, the last one wins.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::settings::McpSettings;

/// What a server and the host that posts to it share.
#[derive(Default)]
pub(crate) struct Posted {
    /// The copies posted so far: the word a request reads.
    posts: AtomicU64,
    /// The last copy posted, not yet taken.
    copy: Mutex<Option<McpSettings>>,
}

impl Posted {
    /// The copies posted so far.
    pub(crate) fn posts(&self) -> u64 {
        self.posts.load(Ordering::Acquire)
    }

    /// The last copy posted, taken: `None` when it was taken already.
    pub(crate) fn take(&self) -> Option<McpSettings> {
        self.copy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// The inbox of the settings of a server, given by `McpServer::settings_inbox` before it
/// serves; shared by every handle. The host posts here the copy of `mcp.*` the registry of
/// settings published; the server applies it (`McpServer::apply_settings`) at its next
/// request.
#[derive(Clone)]
pub struct SettingsInbox(pub(crate) Arc<Posted>);

impl SettingsInbox {
    /// Posts `settings`, the new copy of `mcp.*`: it replaces a copy posted and not yet taken.
    pub fn post(&self, settings: &McpSettings) {
        *self.0.copy.lock().unwrap_or_else(PoisonError::into_inner) = Some(settings.clone());
        // Counted once the copy is in place: a request that sees the word finds it.
        self.0.posts.fetch_add(1, Ordering::AcqRel);
    }
}
