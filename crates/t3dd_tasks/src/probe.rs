//! The probe of allocation per task (`docs/design/ordonnanceur.md` §3.17, `core.md` §12), as
//! `task.probe.status` reads it.
//!
//! The probe itself is not built in this version: the option `allocation-probe` would make
//! `allocation-counter` a dependency of the crate, and that library installs its own allocator
//! of the process, which every program linked with the option — the tests of the workspace
//! built with every option among them — would take in place of the counting allocator of
//! `t3dd_alloc` that the tests of zero allocation install. The command says so, with the
//! reason, until the design gives the probe a way to count that does not replace the
//! allocator.

/// What `task.probe.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.probe_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeStatus {
    /// Whether the probe is built into this program.
    pub compiled: bool,
    /// Why it is not, when it is not.
    #[reflect(trusted)]
    pub reason: String,
}

/// The state of the probe in this program.
pub(crate) fn probe_status() -> ProbeStatus {
    ProbeStatus {
        compiled: false,
        reason: "the probe of allocation per task is not built in this version: its counter \
                 would replace the allocator of the process"
            .to_owned(),
    }
}
