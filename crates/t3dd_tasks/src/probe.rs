//! The probe of allocation per task (`docs/design/ordonnanceur.md` §3.17, `core.md` §12;
//! amendment 25 point 11), as `task.probe.status` reads it.
//!
//! Under the option `allocation-probe`, the probe reads the count of the bytes the process
//! asked of the heap — the counting allocator of `t3dd_alloc` (option `counting`), which the
//! program installs and gives the scheduler by `install_allocation_probe` — before and after
//! each task, and names the task whose count moved. It writes no `unsafe` and installs no
//! allocator of its own. The probed graph is played on one participant: a thread that
//! allocates during the task of another is counted for it — the limit `task.probe.status`
//! says. A tool of diagnosis, never the path of a frame of a shipped game. Without the
//! option, nothing of it is compiled and the command says so.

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
mod built {
    use std::sync::{Mutex, OnceLock, PoisonError};

    use t3dd_alloc::counting::CountingAllocator;

    use super::ProbedTask;

    /// The counting allocator of the program, given once.
    static ALLOCATOR: OnceLock<&'static CountingAllocator> = OnceLock::new();

    /// The tasks seen allocating: written only when a task allocated, on that path of
    /// diagnosis; read by the command.
    static SEEN: Mutex<Vec<ProbedTask>> = Mutex::new(Vec::new());

    /// Gives the probe the counting allocator the program installed
    /// (`t3dd_alloc::install_counting_allocator!`). Whether it was the first: a second is
    /// refused, the first stays.
    pub fn install_allocation_probe(allocator: &'static CountingAllocator) -> bool {
        ALLOCATOR.set(allocator).is_ok()
    }

    /// The count before a task, when the probe counts.
    #[inline]
    pub(crate) fn open() -> Option<usize> {
        ALLOCATOR.get().map(|allocator| allocator.total_allocated())
    }

    /// The count after the task `name`: when it moved, the task is named, with its bytes.
    #[inline]
    pub(crate) fn close(before: Option<usize>, name: &'static str) {
        let (Some(before), Some(allocator)) = (before, ALLOCATOR.get()) else {
            return;
        };
        let bytes = allocator.total_allocated().saturating_sub(before);
        if bytes > 0 {
            record(name, u64::try_from(bytes).unwrap_or(u64::MAX));
        }
    }

    /// Notes that `name` allocated `bytes`.
    fn record(name: &'static str, bytes: u64) {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        match seen.iter_mut().find(|entry| entry.task == name) {
            Some(entry) => {
                entry.runs = entry.runs.saturating_add(1);
                entry.bytes = entry.bytes.saturating_add(bytes);
            }
            None => seen.push(ProbedTask {
                task: name.to_owned(),
                runs: 1,
                bytes,
            }),
        }
    }

    /// Whether the probe counts, and the tasks seen.
    pub(crate) fn seen() -> (bool, Vec<ProbedTask>) {
        (
            ALLOCATOR.get().is_some(),
            SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        )
    }
}

#[cfg(feature = "allocation-probe")]
pub use built::install_allocation_probe;
#[cfg(feature = "allocation-probe")]
pub(crate) use built::{close, open};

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
