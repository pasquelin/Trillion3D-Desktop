//! The generic hook of the settings (`docs/design/frame.md` §3.15, DEC-136): a point the
//! options of the crate plug into (frame-L9) without changing the service lot; without one
//! placed, it costs the read of an empty `Option`. The hook of the boundary is
//! `t3dd_command`'s (amendment 12 point 57).

use t3dd_base::{TickIndex, TrackId};
use t3dd_settings::SettingsVersion;

/// Called at the end of node S2 for each track the version of the settings has a buffer for,
/// with the step the buffer is dated at.
pub trait SettingsFanout: Send {
    /// The version `version` was deposited for `track`, at the boundary of step `at`.
    fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex);
}
