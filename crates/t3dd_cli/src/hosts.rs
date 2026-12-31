//! The hosts the tool finds and launches (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1, §3.9.1, §9.1 `host.*`):
//! each host announces itself by a file of the private folder of the person (`link.socket_dir`);
//! the tool reads every announcement there, says which host answers, chooses the one a call goes
//! to, and launches a host as its child, waiting for its announcement.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use t3dd_base::MessageTemplate;
use t3dd_command::grammar::TOOL_NAME;
use t3dd_command::{CommandError, codes};
use t3dd_link::{HostAnnouncement, answers};
use t3dd_settings::commands::commands::SetCommand;
use t3dd_utcp::refusal_of;

use crate::codes::{HOST_AMBIGUOUS, HOST_NONE, HOST_UNREACHABLE};
use crate::commands::tool_commands::HostListCommand;

/// A host announced in the private folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AnnouncedHost {
    /// What it announces.
    pub announcement: HostAnnouncement,
    /// The file of its announcement.
    pub file: PathBuf,
    /// Whether it answers: its socket or its port takes a connection. A host stopped without
    /// removing its files (killed) does not.
    pub reachable: bool,
}

/// Every host announced in `dir`, in the order of their processes, each said reachable or not;
/// a file that is not an announcement is skipped. A folder missing holds none.
///
/// # Errors
///
/// The folder cannot be read.
pub(crate) fn announced_hosts(dir: &Path) -> io::Result<Vec<AnnouncedHost>> {
    announced_hosts_where(dir, |_, _| true)
}

/// The hosts announced in `dir` that `kept` keeps by their file and their announcement, as
/// [`announced_hosts`] gives them: only they are tried, so a running host is not knocked on for
/// nothing.
///
/// # Errors
///
/// The folder cannot be read.
pub(crate) fn announced_hosts_where(
    dir: &Path,
    kept: impl Fn(&Path, &HostAnnouncement) -> bool,
) -> io::Result<Vec<AnnouncedHost>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut hosts = Vec::new();
    for entry in entries {
        let file = entry?.path();
        if file.extension().and_then(|extension| extension.to_str())
            != Some(t3dd_base::JSON_EXTENSION_NAME)
        {
            continue;
        }
        let Ok(announcement) = HostAnnouncement::read(&file) else {
            continue;
        };
        if !kept(&file, &announcement) {
            continue;
        }
        let reachable = answers(&announcement.transport);
        hosts.push(AnnouncedHost {
            announcement,
            file,
            reachable,
        });
    }
    hosts.sort_by_key(|host| host.announcement.pid);
    Ok(hosts)
}

/// The refusal of a call when no host answers.
static NO_HOST: MessageTemplate = MessageTemplate::checked(
    "no host answers in the private folder {dir}",
    &["dir"],
    Some(t3dd_base::joined_text!(
        "launch one with `",
        TOOL_NAME,
        " launch <program>`, or see the hosts announced with `",
        TOOL_NAME,
        " hosts`"
    )),
    Some(HostListCommand::NAME),
);

/// The refusal of a call when several hosts answer and none is named.
static SEVERAL_HOSTS: MessageTemplate = MessageTemplate::checked(
    "{count} hosts answer: name the one to reach",
    &["count"],
    Some(t3dd_base::joined_text!(
        "give `--attach <folder of the project>`, `--attach <pid>` or `--attach <announcement file>`; `",
        TOOL_NAME,
        " hosts` lists them"
    )),
    Some(HostListCommand::NAME),
);

/// The refusal of a host named and not reached.
static NOT_REACHED: MessageTemplate = MessageTemplate::checked(
    "the host {host} is not reached",
    &["host"],
    Some(t3dd_base::joined_text!(
        "`",
        TOOL_NAME,
        " hosts` lists the hosts announced and says which answer"
    )),
    Some(HostListCommand::NAME),
);

/// The refusal of a private folder that cannot be read.
static UNREADABLE: MessageTemplate = MessageTemplate::checked(
    "the private folder {folder} cannot be read: {why}",
    &["folder", "why"],
    Some("check the rights of the folder, or set link.socket_dir"),
    Some(SetCommand::NAME),
);

/// The refusal of the private folder `dir`, which cannot be read.
pub(crate) fn unreadable(dir: &Path, error: &io::Error) -> CommandError {
    refusal_of(
        codes::IO_FAILED,
        &UNREADABLE,
        vec![
            ("folder", dir.to_string_lossy().into_owned()),
            ("why", error.to_string()),
        ],
    )
}

/// Whether the text `asked` names the host of `announcement`, announced in `file`: by its process
/// number, by that file, or by its project, its folder or its name.
pub(crate) fn names(asked: &str, file: &Path, announcement: &HostAnnouncement) -> bool {
    asked.parse() == Ok(announcement.pid)
        || file == Path::new(asked)
        || (!asked.is_empty() && announcement.project == asked)
        || in_folder(asked, announcement)
}

/// Whether `asked` is the folder of the project of `announcement`.
fn in_folder(asked: &str, announcement: &HostAnnouncement) -> bool {
    let folder = &announcement.project_folder;
    !folder.is_empty() && t3dd_base::same_folder(Path::new(asked), Path::new(folder))
}

/// What names the host of `announcement` to a client that comes back later: the folder of its
/// project, the same after a restart and that of no other project; the name of its project when it
/// says no folder; its process number when it has none.
pub(crate) fn lasting_name(announcement: &HostAnnouncement) -> String {
    [&announcement.project_folder, &announcement.project]
        .into_iter()
        .find(|name| !name.is_empty())
        .map_or_else(|| announcement.pid.to_string(), String::clone)
}

/// The host of the project `asked`, its folder or its name, that answers, among `hosts`: the only
/// one, else its only editor; `None` when none answers.
///
/// # Errors
///
/// `host.ambiguous` when several answer and no single editor among them, or when they are of
/// several projects of the same name: none is taken for another.
fn of_project<'h>(
    hosts: &'h [AnnouncedHost],
    asked: &str,
) -> Result<Option<&'h AnnouncedHost>, CommandError> {
    let of = |wanted: &dyn Fn(&HostAnnouncement) -> bool| -> Vec<&'h AnnouncedHost> {
        let answering = hosts.iter().filter(|host| host.reachable);
        answering
            .filter(|host| wanted(&host.announcement))
            .collect()
    };
    let mut named = of(&|host| in_folder(asked, host));
    if named.is_empty() {
        named = of(&|host| host.project == asked);
    }
    let Some(first) = named.first().copied() else {
        return Ok(None);
    };
    if named.len() == 1 {
        return Ok(Some(first));
    }
    let folder = Path::new(&first.announcement.project_folder);
    let one_project = named
        .iter()
        .all(|host| t3dd_base::same_folder(Path::new(&host.announcement.project_folder), folder));
    let mut editors = named
        .iter()
        .filter(|host| host.announcement.host == t3dd_base::HostKind::Editor.as_str());
    match (one_project, editors.next(), editors.next()) {
        (true, Some(editor), None) => Ok(Some(*editor)),
        _ => Err(refusal_of(
            HOST_AMBIGUOUS,
            &SEVERAL_HOSTS,
            vec![("count", named.len().to_string())],
        )),
    }
}

/// The host a call goes to, among `hosts` (announced in `dir`): the one `asked` names — its
/// process number, the path of its announcement, or its project, by its folder or its name (its
/// editor first) —, else the
/// only one that answers.
///
/// # Errors
///
/// `host.unreachable` when the host named is not announced or does not answer; `host.none` when
/// none answers; `host.ambiguous` when several do and none is named, or several of the project
/// named.
pub(crate) fn choose_host(
    hosts: &[AnnouncedHost],
    asked: Option<&str>,
    dir: &Path,
) -> Result<HostAnnouncement, CommandError> {
    if let Some(asked) = asked {
        let pid = asked.parse::<u32>().ok();
        let path = Path::new(asked);
        let found = hosts
            .iter()
            .find(|host| Some(host.announcement.pid) == pid || host.file.as_path() == path);
        let found = match found {
            Some(host) => Some(host),
            None => of_project(hosts, asked)?,
        };
        return match found {
            Some(host) if host.reachable => Ok(host.announcement.clone()),
            // An announcement given by its path outside the folder is read as it is.
            None if pid.is_none() && path.is_file() => HostAnnouncement::read(path)
                .ok()
                .filter(|announcement| answers(&announcement.transport))
                .ok_or_else(|| not_reached(asked)),
            _ => Err(not_reached(asked)),
        };
    }
    let mut reachable = hosts.iter().filter(|host| host.reachable);
    match (reachable.next(), reachable.count()) {
        (Some(host), 0) => Ok(host.announcement.clone()),
        (Some(_), more) => Err(refusal_of(
            HOST_AMBIGUOUS,
            &SEVERAL_HOSTS,
            vec![("count", (more + 1).to_string())],
        )),
        (None, _) => Err(refusal_of(
            HOST_NONE,
            &NO_HOST,
            vec![("dir", dir.to_string_lossy().into_owned())],
        )),
    }
}

/// The refusal of the host `asked`, not reached.
pub(crate) fn not_reached(asked: &str) -> CommandError {
    refusal_of(
        HOST_UNREACHABLE,
        &NOT_REACHED,
        vec![("host", asked.to_owned())],
    )
}

/// A host launched as a child of the tool, and its announcement. The child is the program
/// launched, in a group of its own under Unix: the host itself, or a launcher (`cargo run`)
/// whose child the host is, in the same group.
#[derive(Debug)]
pub(crate) struct LaunchedHost {
    /// The process launched: the host, or its launcher.
    pub child: Child,
    /// What the host announced.
    pub announcement: HostAnnouncement,
}

impl LaunchedHost {
    /// Stops the host and whatever launched it: the whole group of the child under Unix, the
    /// child elsewhere; then waits for the end of the child.
    pub(crate) fn stop(mut self) {
        stop_tree(&mut self.child);
    }
}

/// Stops `child` and its group (Unix: the group the child leads, while the child is not reaped,
/// so that its number aims at no other process), then reaps it: its status, when the system gave
/// it.
fn stop_tree(child: &mut Child) -> Option<std::process::ExitStatus> {
    #[cfg(unix)]
    {
        // `ESRCH`, no one left in the group, changes nothing: the child is reaped below.
        let _sent = rustix::process::kill_process_group(
            rustix::process::Pid::from_child(child),
            rustix::process::Signal::KILL,
        );
    }
    let _stopped = child.kill();
    child.wait().ok()
}

/// Whether `child` ended. Under Unix it is not reaped: its number, and the number of the group it
/// leads, stay its own until [`stop_tree`] stops that group and reaps it. Elsewhere, where no
/// group outlives it, it is reaped here when it ended.
fn ended(child: &mut Child) -> bool {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        matches!(
            waitid(
                WaitId::Pid(Pid::from_child(child)),
                WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
            ),
            Ok(Some(_))
        )
    }
    #[cfg(not(unix))]
    matches!(child.try_wait(), Ok(Some(_)))
}

/// Whether the process `pid` of an announcement is the host `child` launched: the child itself,
/// or, under Unix, a process of the group the child leads (a host started by a launcher).
fn launched_by(pid: u32, child: u32) -> bool {
    pid == child || in_group_of(pid, child)
}

/// Whether the process `pid` is of the group the process `leader` leads.
#[cfg(unix)]
fn in_group_of(pid: u32, leader: u32) -> bool {
    let group = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
        .and_then(|pid| rustix::process::getpgid(Some(pid)).ok());
    group.is_some_and(|group| u32::try_from(group.as_raw_nonzero().get()).ok() == Some(leader))
}

/// Never: the other systems keep no group of processes.
#[cfg(not(unix))]
fn in_group_of(_pid: u32, _leader: u32) -> bool {
    false
}

/// The refusal of a program that could not be launched.
static NOT_LAUNCHED: MessageTemplate = MessageTemplate::checked(
    "the program {program} could not be launched: {why}",
    &["program", "why"],
    Some("give the path of a host built with the module link, or its name on the PATH"),
    None,
);

/// The refusal of a host that did not announce itself in time.
static NOT_ANNOUNCED: MessageTemplate = MessageTemplate::checked(
    "the host {program} did not announce itself in {dir} within {wait_ms} ms",
    &["program", "dir", "wait_ms"],
    Some("a host announces itself when its module link is on: launch a build for development"),
    Some(HostListCommand::NAME),
);

/// Launches `program` with `arguments` as a child of the tool, its standard input closed and
/// its standard output sent to the error stream of the tool (which a server of MCP keeps for its
/// channel), and waits for its announcement in `dir`, looking every `look` until `wait` has
/// passed. Under Unix the child leads a group of its own: a host it launches in turn (`cargo
/// run …`) is in that group, and is recognised by it. A host that ends or does not announce
/// itself in time is stopped, with its group; a private folder that cannot be read stops it at
/// once.
///
/// # Errors
///
/// `host.unreachable`: the program could not be launched, it ended, or it did not announce itself
/// in time; `command.io_failed`: the private folder cannot be read.
pub(crate) fn launch_host(
    program: &Path,
    arguments: &[OsString],
    dir: &Path,
    (wait, look): (Duration, Duration),
    stopped: &dyn Fn() -> bool,
) -> Result<LaunchedHost, CommandError> {
    let mut launching = Launching::start(program, arguments, dir, wait)?;
    loop {
        if let Some(launched) = launching.look()? {
            return Ok(launched);
        }
        // The tool stops (Ctrl-C): the launch given up stops the program, with its group, as the
        // drop of `launching` does.
        if stopped() {
            return Err(crate::commands::stopping());
        }
        std::thread::sleep(look);
    }
}

/// A host launched that has not announced itself yet: what [`launch_host`] waits for, and what
/// the job of `host.launch` looks at once per step, the registry never held meanwhile.
#[derive(Debug)]
pub(crate) struct Launching {
    /// The program launched; `None` once given or stopped.
    child: Option<Child>,
    /// The program, as a refusal shows it.
    shown: String,
    /// The private folder where it announces itself.
    dir: PathBuf,
    /// When it was launched, and how long it may take to announce itself.
    started: Instant,
    wait: Duration,
}

impl Launching {
    /// Launches `program` with `arguments`, its standard input closed and its standard output sent
    /// to the error stream of the tool; under Unix, in a group of its own.
    ///
    /// # Errors
    ///
    /// `host.unreachable`: the program could not be launched.
    pub(crate) fn start(
        program: &Path,
        arguments: &[OsString],
        dir: &Path,
        wait: Duration,
    ) -> Result<Self, CommandError> {
        let shown = program.to_string_lossy().into_owned();
        let mut command = Command::new(program);
        command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::from(io::stderr()));
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let child = command
            .spawn()
            .map_err(|error| not_launched(&shown, error.to_string()))?;
        Ok(Self {
            child: Some(child),
            shown,
            dir: dir.to_path_buf(),
            started: Instant::now(),
            wait,
        })
    }

    /// Looks once for the announcement of the host: the host launched once it announced itself;
    /// `None` while it may still. A host that ends, or does not announce itself in time, is
    /// stopped with its group (`stop_tree`): none is left behind without an announcement.
    ///
    /// # Errors
    ///
    /// `host.unreachable`: it ended, or did not announce itself in time; `command.io_failed`: the
    /// private folder cannot be read.
    pub(crate) fn look(&mut self) -> Result<Option<LaunchedHost>, CommandError> {
        let Some(pid) = self.child.as_ref().map(Child::id) else {
            return Err(not_launched(&self.shown, "it was stopped".to_owned()));
        };
        // Read before the announcements: a host that announced itself before its launcher ended is
        // found below, not taken for one that never did.
        let launcher_ended = self.child.as_mut().is_some_and(ended);
        let found = match announced_hosts_where(&self.dir, |_, announcement| {
            launched_by(announcement.pid, pid)
        }) {
            Ok(hosts) => hosts.into_iter().find(|host| host.reachable),
            Err(error) => {
                self.stop();
                return Err(unreadable(&self.dir, &error));
            }
        };
        if let Some(host) = found
            && let Some(child) = self.child.take()
        {
            return Ok(Some(LaunchedHost {
                child,
                announcement: host.announcement,
            }));
        }
        if launcher_ended && let Some(mut child) = self.child.take() {
            // A launcher that ended may leave the host it started in its group: the group is
            // stopped, the child not reaped yet keeping its number, then the child is reaped.
            let status = stop_tree(&mut child).map(|status| format!(" ({status})"));
            let why = format!(
                "it ended before it announced itself{}",
                status.unwrap_or_default()
            );
            return Err(not_launched(&self.shown, why));
        }
        if self.started.elapsed() >= self.wait {
            self.stop();
            return Err(refusal_of(
                HOST_UNREACHABLE,
                &NOT_ANNOUNCED,
                vec![
                    ("program", self.shown.clone()),
                    ("dir", self.dir.to_string_lossy().into_owned()),
                    ("wait_ms", self.wait.as_millis().to_string()),
                ],
            ));
        }
        Ok(None)
    }

    /// Stops the program launched with its group, and reaps it.
    pub(crate) fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            stop_tree(&mut child);
        }
    }
}

impl Drop for Launching {
    /// A launch given up (its job cancelled, the tool stopping) leaves no host behind.
    fn drop(&mut self) {
        self.stop();
    }
}

/// The refusal of the program `shown`, not launched for `why`.
fn not_launched(shown: &str, why: String) -> CommandError {
    refusal_of(
        HOST_UNREACHABLE,
        &NOT_LAUNCHED,
        vec![("program", shown.to_owned()), ("why", why)],
    )
}

/// Fixed (format): the name of the thread that waits for the end of a host the tool launched.
const REAP_THREAD: &str = "t3dd-cli-reap";

/// Leaves `child`, a host launched, to run on: a thread of its own waits for its end, so that no
/// ended host stays a process of the tool's (B3). A thread that does not start leaves the child
/// to the system when the tool ends.
pub(crate) fn reap_when_it_ends(mut child: Child) {
    let _spawned = std::thread::Builder::new()
        .name(REAP_THREAD.to_owned())
        .spawn(move || {
            let _ended = child.wait();
        });
}

#[cfg(all(test, unix))]
#[path = "../tests/support/host_program.rs"]
mod host_program;

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use t3dd_base::test_support::{Outcome, TestFolder};
    use t3dd_link::AnnouncedTransport;

    use super::*;

    /// An announcement of the process `pid` reached at `transport`, its token in `dir`.
    fn announcement(pid: u32, transport: AnnouncedTransport, dir: &Path) -> HostAnnouncement {
        HostAnnouncement {
            wire: "t3dd.link.v1".to_owned(),
            pid,
            host: "game".to_owned(),
            project: "demo".to_owned(),
            project_folder: "/work/demo".to_owned(),
            transport,
            token_file: dir.join(t3dd_link::token_file_name(pid)),
            max_message_bytes: 65_536,
        }
    }

    /// A host announced with a port nobody listens on does not answer; one whose port takes a
    /// connection does; a file that is no announcement is skipped.
    #[test]
    fn the_hosts_announced_are_read_and_said_reachable_or_not() -> Outcome {
        let folder = TestFolder::new("cli-hosts");
        let dir = folder.path();
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let open = listener.local_addr()?.port();
        // The port 0 is never listened on: no connection to it is ever taken.
        let closed = 0;
        let write = |pid: u32, port: u16| -> io::Result<()> {
            let text = format!(
                r#"{{"wire":"t3dd.link.v1","pid":{pid},"host":"game","project":"demo","transport":"tcp","port":{port},"token_file":"t","max_message_bytes":65536}}"#
            );
            std::fs::write(dir.join(t3dd_link::announcement_file_name(pid)), text)
        };
        write(20, closed)?;
        write(10, open)?;
        std::fs::write(dir.join("notes.json"), b"[1]")?;
        std::fs::write(dir.join(t3dd_link::token_file_name(30)), b"secret")?;
        let hosts = announced_hosts(dir)?;
        let read: Vec<(u32, bool)> = hosts
            .iter()
            .map(|host| (host.announcement.pid, host.reachable))
            .collect();
        assert_eq!(read, vec![(10, true), (20, false)]);
        assert_eq!(
            choose_host(&hosts, None, dir)?.pid,
            10,
            "the only host that answers is chosen"
        );
        assert_eq!(
            choose_host(&hosts, Some("20"), dir).err().map(|e| e.code()),
            Some(HOST_UNREACHABLE)
        );
        drop(listener);
        Ok(())
    }

    /// No host: `host.none`, which says how to launch one; several: `host.ambiguous`.
    #[test]
    fn the_choice_of_a_host_is_refused_when_none_or_several_answer() {
        let dir = Path::new("/nowhere");
        let row = |pid| AnnouncedHost {
            announcement: announcement(pid, AnnouncedTransport::Tcp(1), dir),
            file: dir.join(t3dd_link::announcement_file_name(pid)),
            reachable: true,
        };
        let none = choose_host(&[], None, dir).err();
        assert_eq!(none.as_ref().map(CommandError::code), Some(HOST_NONE));
        assert_eq!(
            none.map(|error| error.0.message.template().hint_command),
            Some(Some(HostListCommand::NAME))
        );
        assert_eq!(
            choose_host(&[row(1), row(2)], None, dir)
                .err()
                .map(|e| e.code()),
            Some(HOST_AMBIGUOUS)
        );
        assert_eq!(
            choose_host(&[row(1), row(2)], Some("2"), dir)
                .ok()
                .map(|a| a.pid),
            Some(2)
        );
        assert_ne!(HOST_NONE, codes::UNAVAILABLE);
    }

    /// A project names its host, its editor before its game; its game alone too; two editors of it
    /// are refused `host.ambiguous`, and another project names none of them.
    /// Fault seen: the first host of the project taken, the game.
    #[test]
    fn a_project_names_its_editor() {
        let dir = Path::new("/nowhere");
        let row = |pid, kind: &str| {
            let mut announcement = announcement(pid, AnnouncedTransport::Tcp(1), dir);
            announcement.host = kind.to_owned();
            AnnouncedHost {
                announcement,
                file: dir.join(t3dd_link::announcement_file_name(pid)),
                reachable: true,
            }
        };
        let chosen = |hosts: &[AnnouncedHost], asked: &str| {
            choose_host(hosts, Some(asked), dir)
                .map(|announcement| announcement.pid)
                .map_err(|error| error.code())
        };
        let both = [row(1, "game"), row(2, "editor")];
        assert_eq!(chosen(&both, "demo"), Ok(2));
        assert_eq!(chosen(&both[..1], "demo"), Ok(1));
        let editors = [row(1, "editor"), row(2, "editor")];
        assert_eq!(chosen(&editors, "demo"), Err(HOST_AMBIGUOUS));
        assert_eq!(chosen(&both, "other"), Err(HOST_UNREACHABLE));
        assert_eq!(lasting_name(&both[1].announcement), "/work/demo");
    }

    /// Two projects whose folders have the same name are never taken for each other: each is named by
    /// its folder, the one that lasts; their common name names neither when both answer. A folder
    /// written through a link is the same. Faults this test is made to see: the project known by its
    /// name alone → the other one reached; the editor of one taken for the game of the other.
    #[test]
    fn two_projects_of_the_same_name_are_told_apart() -> Outcome {
        let scratch = TestFolder::new("cli-same-name");
        let folder = |of: &str| scratch.path().join(of).join("demo");
        let row = |pid, kind: &str, of: &str| {
            let mut announcement = announcement(pid, AnnouncedTransport::Tcp(1), scratch.path());
            announcement.host = kind.to_owned();
            announcement.project_folder = folder(of).to_string_lossy().into_owned();
            AnnouncedHost {
                file: scratch.path().join(t3dd_link::announcement_file_name(pid)),
                announcement,
                reachable: true,
            }
        };
        for of in ["one", "two"] {
            std::fs::create_dir_all(folder(of))?;
        }
        let chosen = |hosts: &[AnnouncedHost], asked: &str| {
            choose_host(hosts, Some(asked), scratch.path())
                .map(|announcement| announcement.pid)
                .map_err(|error| error.code())
        };
        let hosts = [row(1, "game", "one"), row(2, "editor", "two")];
        let named = hosts
            .each_ref()
            .map(|host| lasting_name(&host.announcement));
        assert_eq!(chosen(&hosts, &named[0]), Ok(1));
        assert_eq!(chosen(&hosts, &named[1]), Ok(2));
        assert_eq!(chosen(&hosts, "demo"), Err(HOST_AMBIGUOUS));
        // The first one closed: the other is not taken for it.
        assert_eq!(chosen(&hosts[1..], &named[0]), Err(HOST_UNREACHABLE));
        let around = scratch.path().join("one/../two/demo");
        assert_eq!(chosen(&hosts, &around.to_string_lossy()), Ok(2));
        // Started again, under another number.
        assert_eq!(chosen(&[row(9, "game", "one")], &named[0]), Ok(9));
        // The game and the editor of one project, its folder written two ways: its editor.
        let mut game = row(3, "game", "two");
        game.announcement.project_folder = around.to_string_lossy().into_owned();
        let one_project = [game, row(2, "editor", "two")];
        assert_eq!(chosen(&one_project, &named[1]), Ok(2));
        assert_eq!(chosen(&one_project, "demo"), Ok(2));
        for (host, named) in hosts.iter().zip(&named) {
            assert!(names(named, Path::new("x"), &host.announcement));
        }
        assert!(!names(&named[0], Path::new("x"), &hosts[1].announcement));
        Ok(())
    }

    /// A folder missing holds no host.
    #[test]
    fn a_folder_missing_holds_no_host() -> io::Result<()> {
        assert!(announced_hosts(Path::new("/nowhere/at/all"))?.is_empty());
        Ok(())
    }

    /// A program that cannot be launched, or that ends without announcing itself, is refused
    /// `host.unreachable`, and leaves nothing behind.
    #[test]
    fn a_program_that_never_announces_is_refused() -> Outcome {
        let folder = TestFolder::new("cli-launch");
        let missing = launch_host(
            Path::new("/nowhere/no-such-host"),
            &[],
            folder.path(),
            (Duration::from_secs(1), Duration::from_millis(5)),
            &|| false,
        );
        assert_eq!(missing.err().map(|e| e.code()), Some(HOST_UNREACHABLE));
        // The test binary itself, asked to list nothing: it ends at once, never announced.
        let program = std::env::current_exe()?;
        let ended = launch_host(
            &program,
            &[
                OsString::from("--list"),
                OsString::from("--exact"),
                OsString::from("nothing"),
            ],
            folder.path(),
            (Duration::from_secs(30), Duration::from_millis(5)),
            &|| false,
        );
        assert_eq!(ended.err().map(|e| e.code()), Some(HOST_UNREACHABLE));
        Ok(())
    }

    /// A host started by a launcher — here a shell that runs it as its child, as `cargo run` does —
    /// is recognised by the group of the launcher, and stopped with that group: no process of the
    /// host lives after (B5).
    #[cfg(unix)]
    #[test]
    fn a_host_launched_by_a_launcher_is_found_and_stopped_with_its_group() -> Outcome {
        use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
        let folder = TestFolder::new("cli-host-launcher");
        let runtime = folder.path().join("run");
        std::fs::create_dir_all(&runtime)?;
        let fact = format!("--fact=os.user_runtime_dir={}", runtime.display());
        let mut words = vec![
            OsString::from("-c"),
            // Not the last command of the shell: it runs the host as its child, never in its
            // place.
            OsString::from(r#""$0" "$@"; exit $?"#),
            super::host_program::host_program(folder.path())?.into_os_string(),
        ];
        words.extend(
            t3dd_engine::test_support::launch_arguments(
                folder.path(),
                &folder.path().join("project"),
                &[&fact],
            )
            .into_iter()
            .map(OsString::from),
        );
        let launched = launch_host(
            Path::new("/bin/sh"),
            &words,
            &runtime.join(t3dd_user_folders::ENGINE_USER_FOLDER),
            (TEST_WAIT_LIMIT, Duration::from_millis(10)),
            &|| false,
        )?;
        assert_ne!(
            launched.announcement.pid,
            launched.child.id(),
            "the host is the child of the launcher"
        );
        let transport = launched.announcement.transport.clone();
        assert!(answers(&transport));
        launched.stop();
        let gone = until_within(TEST_WAIT_LIMIT, Duration::from_millis(10), &mut || {
            !answers(&transport)
        });
        assert!(
            gone,
            "the host still answers once its launcher's group is stopped"
        );
        Ok(())
    }

    /// A launcher that ends before the host announced itself, leaving a child in its group, is
    /// refused, and its group stopped: the child it left does not live after (B5).
    #[cfg(unix)]
    #[test]
    fn a_launcher_ended_before_the_announcement_leaves_no_child() -> Outcome {
        use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
        let folder = TestFolder::new("cli-host-launcher-ended");
        let left = folder.path().join("left.pid");
        let words = [
            OsString::from("-c"),
            // A child left in the group of the shell, its number written, then the shell ends.
            OsString::from(r#"sleep 600 & echo $! > "$0"; exit 0"#),
            left.clone().into_os_string(),
        ];
        let refused = launch_host(
            Path::new("/bin/sh"),
            &words,
            folder.path(),
            (TEST_WAIT_LIMIT, Duration::from_millis(1)),
            &|| false,
        );
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.code() == HOST_UNREACHABLE),
            "{refused:?}"
        );
        let pid = std::fs::read_to_string(&left)?
            .trim()
            .parse::<i32>()
            .ok()
            .and_then(rustix::process::Pid::from_raw)
            .ok_or("the number of the child left")?;
        let gone = until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), &mut || {
            rustix::process::test_kill_process(pid).is_err()
        });
        if !gone {
            // Never left behind by the test itself.
            let _stopped = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
        }
        assert!(gone, "the child the launcher left still lives");
        Ok(())
    }
}
