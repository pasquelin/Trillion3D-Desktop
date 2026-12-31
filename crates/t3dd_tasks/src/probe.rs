//! The probe of allocation per task (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/006-ordonnanceur-suivre-le-materiel-en-marche-de.md` §3.17, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12),
//! as `task.probe.status` reads it.
//!
//! Under the option `allocation-probe`, each task runs inside a measure of the bytes its own
//! thread asks of the heap — `allocation-counter`, which the program links and gives the
//! scheduler by `install_allocation_probe` — and the probe names the task that asked for some.
//! It writes no `unsafe` and links no allocator of its own. An allocation of another thread
//! during a task is never counted for it, whatever the number of participants; what a task
//! makes another thread allocate is not either — the limit `task.probe.status` says. A task
//! run on the spot inside another (every queue full) has its measure inside the other's: what
//! it allocates is its own, never the outer task's. A tool of diagnosis, never the path of a
//! frame of a shipped game. Without the option, nothing of it is compiled and the command
//! says so.

/// The limit of the probe, said by `task.probe.status`.
const LIMIT: &str = "the probe counts what a task asks of the heap on the thread that runs it: \
                     what the task makes another thread allocate is not counted for it";

/// A task the probe saw allocate.
#[t3dd_command::command_result]
#[reflect(name = "task.probed_task", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbedTask {
    /// The name of its node or of its kind; `boxed` for a boxed task.
    #[reflect(trusted)]
    pub task: String,
    /// The runs of it that allocated.
    pub runs: u64,
    /// The bytes they asked of the heap.
    pub bytes: u64,
}

/// What `task.probe.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "task.probe_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProbeStatus {
    /// Whether the probe is built into this program.
    pub compiled: bool,
    /// Whether the program gave the probe its measure: the probe counts only then.
    pub counting: bool,
    /// What the probe cannot tell, or why it is not built.
    #[reflect(trusted)]
    pub limit: String,
    /// The tasks that allocated, by name.
    pub tasks: Vec<ProbedTask>,
    /// Whether the table of the probe is full: a task it has not named yet is then only counted.
    pub full: bool,
    /// The runs that allocated of the tasks the full table has not named.
    pub left_out: u64,
}

#[cfg(feature = "allocation-probe")]
mod built;

#[cfg(feature = "allocation-probe")]
pub use built::{ThreadMeasure, install_allocation_probe};
#[cfg(feature = "allocation-probe")]
pub(crate) use built::{outside, probed};

/// Runs `body`: without the probe, nothing more.
#[cfg(not(feature = "allocation-probe"))]
#[inline]
pub(crate) fn outside<T>(body: impl FnOnce() -> T) -> T {
    body()
}

/// Runs `body`, the task `_name`: without the probe, nothing more.
#[cfg(not(feature = "allocation-probe"))]
#[inline]
pub(crate) fn probed<T>(_name: &'static str, body: impl FnOnce() -> T) -> T {
    body()
}

/// The state of the probe in this program.
pub(crate) fn probe_status() -> ProbeStatus {
    #[cfg(feature = "allocation-probe")]
    {
        let seen = built::seen();
        ProbeStatus {
            compiled: true,
            counting: seen.counting,
            limit: LIMIT.to_owned(),
            tasks: seen.tasks,
            full: seen.full,
            left_out: seen.left_out,
        }
    }
    #[cfg(not(feature = "allocation-probe"))]
    {
        ProbeStatus {
            compiled: false,
            counting: false,
            limit: format!(
                "not built into this program: build it with the option `allocation-probe`; {LIMIT}"
            ),
            tasks: Vec::new(),
            full: false,
            left_out: 0,
        }
    }
}
