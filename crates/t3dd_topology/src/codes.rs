//! The error codes this crate gives. They belong to the domain `task` of the scheduler
//! (docs/design/ordonnanceur.md §4, a closed list): this crate, under it, declares the
//! two it returns, once, and the scheduler's crate lists them with the rest of its domain.

use t3dd_base::ErrorCode;

t3dd_base::error_code!(
    /// A topology that cannot describe a machine: no level, no unit the process may use,
    /// a count past its bound, levels out of order, a domain over unknown units.
    pub TOPOLOGY_INVALID = "task.topology_invalid"
);
t3dd_base::error_code!(
    /// A class of thread the system refused, or one that cannot be posed here: the error
    /// says why. The engine goes on with what the system took.
    pub CLASS_REFUSED = "task.class_refused"
);

/// Every code this crate declares.
pub static ALL: &[&ErrorCode] = &[&TOPOLOGY_INVALID, &CLASS_REFUSED];

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn topology_codes_are_distinct_and_in_the_domain_of_the_scheduler() {
        for (at, code) in ALL.iter().enumerate() {
            assert_eq!(code.domain(), "task");
            assert!(
                ALL[at + 1..].iter().all(|other| other != code),
                "{code} twice"
            );
        }
    }
}
