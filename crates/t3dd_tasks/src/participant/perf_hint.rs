//! The conseil de performance to the system (§3.23 point 3, T-CPU-18): a session for the
//! frame family and the conductor, the period aimed at, the real duration of each lot, so
//! that the system raises the frequency in time. Empty by default everywhere (`NoPerfHint`):
//! then nothing is called, one test per lot.

/// The id of a thread given to the system's session: under Linux the id of the system;
/// elsewhere the engine's number of the thread, until a sink of the platform (Android, in
/// P2 or P7) asks for its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct OsThreadId(pub u64);

/// What the system said of the session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PerfHintState {
    /// No session: the empty sink, or `task.perf_hint` off.
    Absent,
    /// A session runs.
    Active,
    /// The system refused it.
    Refused,
}

impl PerfHintState {
    /// Its stored value.
    pub(crate) const fn to_u8(self) -> u8 {
        match self {
            Self::Absent => 0,
            Self::Active => 1,
            Self::Refused => 2,
        }
    }

    /// From its stored value.
    pub(crate) const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Active,
            2 => Self::Refused,
            _ => Self::Absent,
        }
    }

    /// Its name, as `task.status` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Active => "active",
            Self::Refused => "refused",
        }
    }
}

/// Where the scheduler sends the conseil de performance.
pub trait PerfHintSink: Send {
    /// Opens a session for `threads`, with the duration aimed at.
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState;
    /// The real duration of one lot.
    fn report_actual(&mut self, work_ns: u64);
    /// A new duration aimed at.
    fn set_target(&mut self, target_ns: u64);
    /// Closes the session.
    fn close(&mut self);
}

/// The empty sink: no session.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPerfHint;

impl PerfHintSink for NoPerfHint {
    fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
        PerfHintState::Absent
    }

    fn report_actual(&mut self, _work_ns: u64) {}

    fn set_target(&mut self, _target_ns: u64) {}

    fn close(&mut self) {}
}

/// The session in force: kept in a queue of one place, taken out to be called and put
/// back (a sink is `Send`, not `Sync`: it is never shared).
pub(crate) struct PerfHintSession {
    /// The sink.
    pub(crate) sink: Box<dyn PerfHintSink>,
}

impl PerfHintSession {
    /// The empty session.
    pub(crate) fn empty() -> Self {
        Self {
            sink: Box::new(NoPerfHint),
        }
    }
}
