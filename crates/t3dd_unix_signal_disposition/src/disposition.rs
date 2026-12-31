//! The action in force for a signal, read without changing it.

use std::io;

/// Whether `signal` is ignored by the process now (its action is `SIG_IGN`): read before any
/// handler of the engine is installed, it says what the launcher asked.
///
/// # Errors
///
/// The system refuses the reading: a number that is no signal (`EINVAL`).
pub fn is_ignored(signal: i32) -> io::Result<bool> {
    // SAFETY: `libc::sigaction` is a plain structure of the C library (a handler address, a mask
    // of signals, flags, and under Linux a restorer that is an `Option` of a function): all its
    // bits at zero are a valid value of each field (`SIG_DFL`, an empty mask, no flag, `None`),
    // which the reading below overwrites whole. Not every system gives it `Default`.
    let mut in_force: libc::sigaction = unsafe { core::mem::zeroed() };
    // SAFETY: `sigaction` with a null new action only writes the action in force into
    // `in_force`, a whole `sigaction` this frame owns and that outlives the call; it installs
    // nothing and touches no other memory (POSIX `sigaction`, "If act is a null pointer, signal
    // handling is unchanged").
    let read = unsafe { libc::sigaction(signal, std::ptr::null(), &raw mut in_force) };
    if read != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(in_force.sa_sigaction == libc::SIG_IGN)
}

#[cfg(test)]
mod tests {
    use super::is_ignored;

    /// A test process ignores neither `SIGTERM` nor `SIGHUP` unless its launcher asked it; a
    /// number that is no signal is refused.
    #[test]
    fn reads_the_disposition_and_refuses_a_number_that_is_no_signal() {
        assert!(is_ignored(libc::SIGTERM).is_ok());
        assert!(is_ignored(-1).is_err(), "no signal has a negative number");
    }

    /// A child launched with `SIGHUP` ignored, as `nohup` does, reads it ignored. The test runs
    /// itself again under `nohup` and reads what the child says.
    #[test]
    fn a_signal_ignored_by_the_launcher_reads_ignored() {
        if std::env::var_os(CHILD).is_some() {
            println!(
                "SIGHUP ignored: {}",
                is_ignored(libc::SIGHUP).unwrap_or(false)
            );
            return;
        }
        let Ok(program) = std::env::current_exe() else {
            panic!("the test binary is known");
        };
        let output = std::process::Command::new("nohup")
            .arg(program)
            .args([
                "disposition::tests::a_signal_ignored_by_the_launcher_reads_ignored",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .stdin(std::process::Stdio::null())
            .output();
        let Ok(output) = output else {
            panic!("nohup runs the test binary");
        };
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            said.contains("SIGHUP ignored: true"),
            "the child reads SIGHUP ignored: {said}"
        );
    }

    /// Fixed (test): the variable that makes the test binary the child.
    const CHILD: &str = "T3DD_SIGNAL_DISPOSITION_CHILD";
}
