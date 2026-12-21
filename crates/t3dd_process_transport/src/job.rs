//! The launch of a program in a job object of its own under Windows, written once for the tree of
//! a call (`crate::tree`) and for the tree held (`crate::held`).

use std::any::Any;
use std::io;
use std::process::Command;

use process_wrap::std::{CommandWrap, JobObject, JobObjectChild, KillOnDrop};

/// Fixed (structure): the exit code each process of a tree stopped receives: not nil, read by no
/// caller, the outcome saying the stop already.
pub(crate) const TREE_STOPPED_EXIT_CODE: u32 = 1;

/// Launches `command` in a job object of its own, which kills its processes when its last handle
/// closes.
///
/// # Errors
///
/// The launch refused by the system (the program missing), or a child that is not held by its
/// job, killed then.
pub(crate) fn launched_in_a_job(command: Command) -> io::Result<Box<JobObjectChild>> {
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(KillOnDrop).wrap(JobObject);
    let mut child = wrapped.spawn()?;
    if !(child.as_ref() as &dyn Any).is::<JobObjectChild>() {
        // Without a job, nothing runs: no program runs whose tree could not be stopped whole.
        let _killed = child.kill();
        return Err(io::Error::other(
            "the child was launched outside a job object: its tree could not be stopped",
        ));
    }
    (child as Box<dyn Any>)
        .downcast::<JobObjectChild>()
        .map_err(|_| io::Error::other("the child was launched outside a job object"))
}
