//! What a call of `pump` gives, read in one form whatever the crate `t3dd_tasks` this program is
//! built against (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/, amendment 34, point 10 (2) and point 30 (c)). The
//! reference's crate gives a `PumpReport`; the head's crate, which refuses a pump from inside a
//! task, gives a `Result<PumpReport, TaskError>`. Both types exist in both crates, so the same
//! source compiles as it is against either: each build uses the implementation of its own form.
//! An error is given back to the caller, which refuses it: never swallowed. This is the one
//! adaptation between the two builds; there is no option that would choose a body.

use t3dd_tasks::{PumpReport, TaskError};

/// The return of `pump`, in either form.
pub(crate) trait PumpOutcome {
    /// The report, or the error the scheduler gave.
    fn checked(self) -> Result<PumpReport, TaskError>;
}

impl PumpOutcome for PumpReport {
    fn checked(self) -> Result<PumpReport, TaskError> {
        Ok(self)
    }
}

impl PumpOutcome for Result<PumpReport, TaskError> {
    fn checked(self) -> Result<PumpReport, TaskError> {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both forms of the return of `pump` compile against the crate this program is built with,
    /// and read alike: a report is kept, an error is given back, never replaced.
    #[test]
    fn both_forms_of_the_return_of_pump_read_alike() {
        let report = PumpReport { ran: 1, idle: true };
        assert_eq!(report.checked(), Ok(report));
        assert_eq!(Ok::<_, TaskError>(report).checked(), Ok(report));
        assert_eq!(
            Err::<PumpReport, _>(TaskError::Stopping).checked(),
            Err(TaskError::Stopping)
        );
    }
}
