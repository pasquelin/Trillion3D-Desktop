//! The generic hook of the settings (`docs/design/frame.md` §3.15, DEC-136): a point the
//! options of the crate plug into (frame-L9) without changing the service lot. Declared here;
//! frame-L3b keeps it in the state of the service of the main track and calls it at the end of
//! node S2 (amendment 12 point 55), where none placed costs the read of an empty `Option`. The
//! hook of the boundary is `t3dd_command`'s (amendment 12 point 57).

use t3dd_base::{TickIndex, TrackId};
use t3dd_settings::SettingsVersion;

/// To be called at the end of node S2 for each track the version of the settings has a buffer
/// for, with the step the buffer is dated at.
pub trait SettingsFanout: Send {
    /// The version `version` was deposited for `track`, at the boundary of step `at`.
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex);
}
