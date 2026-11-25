//! The probe of allocation per task (`docs/design/ordonnanceur.md` §3.17, `core.md` §12), as
//! `task.probe.status` reads it.
//!
//! The probe itself is not built in this version. It reads a counter of the allocations of
//! the calling thread kept by the counting allocator of `t3dd_alloc` (amendment 25 point 3);
//! that allocator is the library `cap`, which counts for the whole process only, and a counter
//! per thread asks an allocator of our own — an `unsafe` implementation of the trait of the
//! global allocator, admitted only in a crate at the border (DEC-083, DEC-086) — or another
//! library. The command says so, with the reason, until one of the two is chosen.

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
        reason: "the probe of allocation per task is not built in this version: the counting \
                 allocator counts for the whole process, not per thread"
            .to_owned(),
    }
}
