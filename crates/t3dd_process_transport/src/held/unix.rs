//! The tree held under Unix: a group of processes, and the signals that stop the launcher.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard};

use rustix::process::{Pid, Signal, kill_process_group};
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP};
use signal_hook::iterator::Signals;

/// Fixed (standard): the signals by which a terminal or a system stops or freezes a program, sent
/// to the group of the launcher, which the groups held are not.
const LAUNCHER_SIGNALS: [i32; 5] = [SIGINT, SIGTERM, SIGHUP, SIGQUIT, SIGTSTP];

/// Fixed (format): the name of the thread that waits for the signals of the launcher.
const SIGNALS_THREAD: &str = "held-tree-signals";

/// The groups held by this process.
static HELD: Mutex<Held> = Mutex::new(Held {
    groups: Vec::new(),
    listening: false,
});

/// The groups held, when a panic did not leave them half changed. A poisoned lock is never taken
/// through: a group it may still list could have been taken back, its number given again. From
/// then on, no tree is launched and no group gets a signal: the safe side (no process of another
/// is aimed at), never reached by the code under the lock, which does not panic.
fn held() -> Option<MutexGuard<'static, Held>> {
    HELD.lock().ok()
}

/// The groups whose leader is not taken back, and whether the signals of the launcher are
/// listened to.
struct Held {
    /// The number of a group is here exactly while its leader, a child of this process, is not
    /// taken back: the system gives it to no other process, so that a signal sent to it under the
    /// lock aims at that group only.
    groups: Vec<Pid>,
    listening: bool,
}

impl Held {
    /// Sends `signal` to every group held. No one left in a group is no fault.
    fn signal_all(&self, signal: Signal) {
        for &group in &self.groups {
            let _sent = kill_process_group(group, signal);
        }
    }

    /// Listens to the signals of the launcher, once for the life of the process: the default
    /// action of each, played by the listening thread, is the one the process had.
    ///
    /// # Errors
    ///
    /// The refusal of the system to say a disposition, to register, or to start the thread.
    fn listen(&mut self) -> io::Result<()> {
        if self.listening {
            return Ok(());
        }
        let mut listened = Vec::new();
        for signal in LAUNCHER_SIGNALS {
            // One its own launcher ignores (`nohup`) stays ignored, here and in the tree.
            if !t3dd_unix_signal_disposition::is_ignored(signal)? {
                listened.push(signal);
            }
        }
        if !listened.is_empty() {
            let mut signals = Signals::new(&listened)?;
            std::thread::Builder::new()
                .name(SIGNALS_THREAD.to_owned())
                .spawn(move || {
                    for signal in signals.forever() {
                        pass_on(signal);
                    }
                })?;
        }
        self.listening = true;
        Ok(())
    }
}

/// Gives `signal`, sent to this process, to every group held, then to this process as its default
/// action. The lock is kept throughout: no tree is launched nor taken back meanwhile.
fn pass_on(signal: i32) {
    let held = held();
    let frozen = signal == SIGTSTP;
    if let Some(held) = &held {
        held.signal_all(if frozen { Signal::STOP } else { Signal::KILL });
    }
    // Ends this process, or stops it until it is resumed. A signal without a default action known
    // is none of those listened to.
    let _played = signal_hook::low_level::emulate_default_handler(signal);
    if let (true, Some(held)) = (frozen, &held) {
        held.signal_all(Signal::CONT);
    }
}

/// Launches `command` as the leader of a group of its own, listed among the groups held: under the
/// lock from before the launch, so that a signal that comes meanwhile waits, then finds the group.
///
/// # Errors
///
/// The launch refused by the system, or the signals of the launcher not listened to.
pub(crate) fn spawn_relayed(mut command: Command) -> io::Result<Child> {
    let mut held = held().ok_or_else(|| {
        io::Error::other("the groups held were left by a panic: no tree is launched")
    })?;
    held.listen()?;
    let leader = command.process_group(0).spawn()?;
    held.groups.push(Pid::from_child(&leader));
    Ok(leader)
}

/// Lists `group` no longer among the groups held: no signal goes to its number any more.
pub(crate) fn let_go(group: Pid) {
    if let Some(mut held) = held() {
        held.groups.retain(|listed| *listed != group);
    }
}

/// Ends the whole group of a [`crate::TreeHeld`] launched held.
#[derive(Clone, Copy, Debug)]
pub struct TreeEnder {
    group: Pid,
}

impl TreeEnder {
    /// What ends the group `group`.
    pub(crate) fn of(group: Pid) -> Self {
        Self { group }
    }

    /// Ends every process of the group at once, those whose parent ended included, while its
    /// leader is not taken back; nothing after. Whether the end was sent to the group.
    pub fn end_all(&self) -> bool {
        held().is_some_and(|held| {
            held.groups.contains(&self.group)
                && kill_process_group(self.group, Signal::KILL).is_ok()
        })
    }
}
