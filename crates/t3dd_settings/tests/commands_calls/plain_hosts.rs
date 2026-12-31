//! The hosts the files of the calls start the same way, with one field of [`Start`] set, with
//! and without the feature `author-files`.

use crate::host::{Host, Start};

/// A host whose project file is `text`.
pub(crate) fn project_host(text: &'static str) -> Host {
    Host::new(Start {
        project: Some(text),
        ..Start::default()
    })
}

/// A host with a place for the file of the player.
pub(crate) fn player_host() -> Host {
    Host::new(Start {
        user_place: true,
        ..Start::default()
    })
}
