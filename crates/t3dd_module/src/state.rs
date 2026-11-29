//! The state of a module in a host (`docs/design/core.md` §3.6, §3.2): absent, off, on, in a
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
    /// Switching on: preparing, or prepared and waiting for its installation.
    Starting,
    /// Switching off: waiting for its stop at the next service point.
    Stopping,
    /// Present, and missing a fact it needs: it cannot be switched on until the fact appears.
    Blocked {
        /// The fact that is missing.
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
