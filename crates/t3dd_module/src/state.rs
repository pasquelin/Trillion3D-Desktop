//! The state of a module in a host (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md` §3.6, §3.2): absent, off, on, in a
//! transition, or blocked by a capability the machine does not offer.

/// The state of a module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ModuleState {
    /// Known to the directory, not linked into this program.
    Absent,
    /// Present and off: nothing scheduled, nothing reserved.
    Off,
    /// Present and on.
    On,
    /// Switching on: asked on and not running yet — still off, preparing, or prepared and
    /// waiting for its installation.
    Starting,
    /// Switching off: no longer asked on, and not off yet — running until its stop, prepared
    /// or blocked until it is ended, or preparing, even after its start failed, until the
    /// outcome of its preparation.
    Stopping,
    /// Present, switched on, and missing what it needs to run: its preparation said so
    /// (`PrepareContext::blocked`) — no device good enough, for one. Its life stays; when one
    /// of its threads asks its service, its preparation runs again, and it goes on as any
    /// switch-on once that succeeds.
    Blocked {
        /// What is missing: the capability its preparation named.
        capability: &'static str,
    },
}

impl ModuleState {
    /// The text form, as the commands write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Off => "off",
            Self::On => "on",
            Self::Starting => "starting",
            Self::Stopping => "stopping",
            Self::Blocked { .. } => "blocked",
        }
    }
}

impl core::fmt::Display for ModuleState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}
