//! The probe of allocation per task (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/006-ordonnanceur-suivre-le-materiel-en-marche-de.md` §3.17, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12;
//! amendment 25 point 11), as `task.probe.status` reads it.
//!
//! Under the option `allocation-probe`, the probe reads the count of the bytes the process
//! asked of the heap — the counting allocator of `t3dd_alloc` (option `counting`), which the
//! program installs and gives the scheduler by `install_allocation_probe` — before and after
//! each task, and names the task whose count moved. It writes no `unsafe` and installs no
//! allocator of its own. The probed graph is played on one participant: a thread that
//! allocates during the task of another is counted for it — the limit `task.probe.status`
//! says. A task run on the spot inside another (every queue full) has its window inside the
//! other's: what it allocates is its own, never the outer task's. A tool of diagnosis, never
//! the path of a frame of a shipped game. Without the option, nothing of it is compiled and
//! the command says so.

/// The limit of the probe, said by `task.probe.status`.
const LIMIT: &str = "the probe reads the count of the whole process: play the probed graph on \
                     one participant, or an allocation of another thread during a task is \
                     counted for that task";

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
    /// Whether the program gave the probe its counting allocator: the probe counts only then.
    pub counting: bool,
    /// What the probe cannot tell, or why it is not built.
    #[reflect(trusted)]
    pub limit: String,
    /// The tasks that allocated, by name.
    pub tasks: Vec<ProbedTask>,
}

#[cfg(feature = "allocation-probe")]
mod built;

#[cfg(feature = "allocation-probe")]
pub use built::install_allocation_probe;
#[cfg(feature = "allocation-probe")]
pub(crate) use built::{close, open, outside};

/// Runs `body`: without the probe, nothing more.
#[cfg(not(feature = "allocation-probe"))]
#[inline]
pub(crate) fn outside<T>(body: impl FnOnce() -> T) -> T {
    body()
}

/// The state of the probe in this program.
pub(crate) fn probe_status() -> ProbeStatus {
    #[cfg(feature = "allocation-probe")]
    {
        let (counting, tasks) = built::seen();
        ProbeStatus {
            compiled: true,
            counting,
            limit: LIMIT.to_owned(),
            tasks,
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
        }
    }
}
