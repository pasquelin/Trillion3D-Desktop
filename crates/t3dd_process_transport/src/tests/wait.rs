//! The wait without reaping, the one the tooling shares (`001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md`, point 5).

use std::process::{Command, Stdio};

use t3dd_command::grammar::{ARGS_OPTION, CALL_ENTRY};

use super::roles::{SEVEN, TRIAL_COMMAND, args_of, lead};
use super::{Outcome, STOPPED_LOOK, TrialDir};
use crate::wait_for_end_unreaped;

#[test]
fn the_end_is_awaited_with_the_number_held() -> Outcome {
    let dir = TrialDir::made()?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(lead("plain"))
        .args([CALL_ENTRY, TRIAL_COMMAND, ARGS_OPTION])
        .arg(args_of("exit7", &dir.0, "child"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let waited = wait_for_end_unreaped(&child, STOPPED_LOOK);
    assert!(waited.is_ok(), "{waited:?}");
    // Ended, not reaped: the system still holds it under its number.
    let number = rustix::process::Pid::from_child(&child);
    assert!(rustix::process::test_kill_process(number).is_ok());
    let status = child.wait()?;
    assert_eq!(status.code(), Some(SEVEN));
    Ok(())
}
