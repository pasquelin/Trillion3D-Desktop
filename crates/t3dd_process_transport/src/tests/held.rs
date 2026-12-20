//! The tests of a program held with its whole tree (`crate::held`), on real processes: a
//! stand-in leaves running a program whose parent ended, then goes on.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};

use super::{Outcome, STATE_LOOK, TrialDir, wait_until};
use crate::HeldTree;

/// Fixed (test): the variable that makes the test binary the launcher of a tree, and names its
/// folder.
const LAUNCHER_FOLDER: &str = "T3DD_HELD_TREE_LAUNCHER_FOLDER";

/// Fixed (test): how long the programs of the stand-in sleep, in seconds: far above any wait of
/// the tests, and bounded, so that a failed test leaves nothing for good.
const SLEEP_SECONDS: u32 = 600;

/// The stand-in: a shell of its own starts a program, says its number in `folder` (written whole,
/// then renamed) and ends, so that the program has no parent of the tree left; then the stand-in
/// goes on as a program of its own.
fn stand_in(folder: &Path) -> Command {
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(format!(
            "(sleep {SLEEP_SECONDS} & echo $! > \"$1.part\"; mv \"$1.part\" \"$1\"); \
             exec sleep {SLEEP_SECONDS}"
        ))
        .arg("stand-in")
        .arg(folder.join("orphan"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The program the stand-in of `folder` left without a parent, once said; killed when dropped if
/// it still runs, so that a failed test leaves nothing.
struct Orphan(Pid);

impl Orphan {
    fn said_in(folder: &Path) -> Outcome<Self> {
        let file = folder.join("orphan");
        wait_until("the stand-in says its orphan", || file.exists())?;
        let number: i32 = fs::read_to_string(&file)?.trim().parse()?;
        Pid::from_raw(number)
            .map(Self)
            .ok_or_else(|| "the number of a process".into())
    }

    fn runs(&self) -> bool {
        test_kill_process(self.0).is_ok()
    }
}

impl Drop for Orphan {
    fn drop(&mut self) {
        if self.runs() {
            let _killed = kill_process(self.0, Signal::KILL);
        }
    }
}

/// A program whose parent ended is ended with the tree it was started in. Fault seen failing: the
/// leader alone ended.
#[test]
fn the_end_of_a_tree_reaches_a_program_whose_parent_ended() -> Outcome {
    let folder = TrialDir::made()?;
    let mut tree = HeldTree::launch(stand_in(&folder.0))?;
    let orphan = Orphan::said_in(&folder.0)?;
    assert!(orphan.runs());
    assert!(tree.ender().end_all());
    tree.wait_unreaped(STATE_LOOK)?;
    assert!(!tree.take_back()?.success());
    wait_until("the orphan ends with its tree", || !orphan.runs())?;
    Ok(())
}

/// Once the leader is taken back, its group is held no longer: its number may be another's, and
/// what it left running goes on. Fault seen failing: a signal sent to a group not held (the end
/// said sent; the orphan killed, a zombie for a moment, cannot be seen ended at once).
#[test]
fn a_tree_taken_back_gets_no_signal() -> Outcome {
    let folder = TrialDir::made()?;
    let mut tree = HeldTree::launch(stand_in(&folder.0))?;
    let ender = tree.ender();
    let orphan = Orphan::said_in(&folder.0)?;
    let leader = i32::try_from(tree.id()).ok().and_then(Pid::from_raw);
    kill_process(leader.ok_or("the number of the leader")?, Signal::KILL)?;
    tree.take_back()?;
    assert!(!ender.end_all(), "no end goes to a group not held");
    drop(tree);
    assert!(orphan.runs(), "left running by its leader");
    Ok(())
}

/// The launcher stopped by a signal sent to it alone, as Ctrl-C in a terminal reaches its group
/// alone, ends the whole tree it holds, then ends by that signal. Fault seen failing: the tree, in
/// a group of its own, left running without its launcher.
#[test]
fn a_launcher_stopped_by_a_signal_ends_its_tree() -> Outcome {
    use std::os::unix::process::ExitStatusExt;
    if let Some(folder) = std::env::var_os(LAUNCHER_FOLDER) {
        let mut tree = HeldTree::launch(stand_in(Path::new(&folder)))?;
        tree.wait_unreaped(STATE_LOOK)?;
        tree.take_back()?;
        return Ok(());
    }
    for signal in [Signal::INT, Signal::TERM, Signal::HUP] {
        let folder = TrialDir::made()?;
        let mut launcher = Command::new(std::env::current_exe()?)
            .args([
                "tests::held::a_launcher_stopped_by_a_signal_ends_its_tree",
                "--exact",
                "--test-threads=1",
            ])
            .env(LAUNCHER_FOLDER, &folder.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let orphan = Orphan::said_in(&folder.0)?;
        kill_process(Pid::from_child(&launcher), signal)?;
        let status = launcher.wait()?;
        assert_eq!(status.signal(), Some(signal.as_raw()), "{status}");
        wait_until("the orphan ends with its launcher", || !orphan.runs())?;
    }
    Ok(())
}
