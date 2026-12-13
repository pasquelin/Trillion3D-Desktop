//! The hosts the tool finds and launches (docs/design/commandes.md §3.1, §3.9.1, §9.1 `host.*`):
//! each host announces itself by a file of the private folder of the person (`link.socket_dir`);
//! the tool reads every announcement there, says which host answers, chooses the one a call goes
//! to, and launches a host as its child, waiting for its announcement.

use std::ffi::OsString;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use t3dd_base::{BuiltDetail, MessageTemplate};
use t3dd_command::CommandError;
use t3dd_link::{AnnouncedTransport, HostAnnouncement};

use crate::codes::{HOST_AMBIGUOUS, HOST_NONE, HOST_UNREACHABLE};

/// Fixed (format): the extension of the file of an announcement, as a host writes it.
const ANNOUNCEMENT_EXTENSION: &str = "json";

/// A host announced in the private folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnouncedHost {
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
pub fn announced_hosts(dir: &Path) -> io::Result<Vec<AnnouncedHost>> {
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
        if file.extension().and_then(|extension| extension.to_str()) != Some(ANNOUNCEMENT_EXTENSION)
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

/// Whether the socket or the port of a host takes a connection; nothing is sent, the host closes
/// a connection that never greets.
fn answers(transport: &AnnouncedTransport) -> bool {
    match transport {
        #[cfg(unix)]
        AnnouncedTransport::Unix(path) => std::os::unix::net::UnixStream::connect(path).is_ok(),
        #[cfg(not(unix))]
        AnnouncedTransport::Unix(_) => false,
        AnnouncedTransport::Tcp(port) => {
            TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, *port))).is_ok()
        }
    }
}

/// The refusal of a call when no host answers.
static NO_HOST: MessageTemplate = MessageTemplate::checked(
    "no host answers in the private folder {dir}",
    &["dir"],
    Some("launch one with `t3dd launch <program>`, or see the hosts announced with `t3dd hosts`"),
    Some("host.list"),
);

/// The refusal of a call when several hosts answer and none is named.
static SEVERAL_HOSTS: MessageTemplate = MessageTemplate::checked(
    "{count} hosts answer: name the one to reach",
    &["count"],
    Some("give `--attach <pid>` or `--attach <announcement file>`; `t3dd hosts` lists them"),
    Some("host.list"),
);

/// The refusal of a host named and not reached.
pub(crate) static NOT_REACHED: MessageTemplate = MessageTemplate::checked(
    "the host {host} is not reached",
    &["host"],
    Some("`t3dd hosts` lists the hosts announced and says which answer"),
    Some("host.list"),
);

/// The error of `code` whose message is `template`, each mark `{name}` replaced by its value,
/// each value a detail too.
pub(crate) fn refusal(
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
    values: &[(&'static str, String)],
) -> CommandError {
    let text = values
        .iter()
        .fold(template.text.to_owned(), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        });
    let details = values
        .iter()
        .map(|(name, value)| (*name, BuiltDetail::Text(value.clone())))
        .collect();
    CommandError::built(code, template, text, details)
}

/// The host a call goes to, among `hosts` (announced in `dir`): the one `asked` names — its
/// process number, or the path of its announcement —, else the only one that answers.
///
/// # Errors
///
/// `host.unreachable` when the host named is not announced or does not answer; `host.none` when
/// none answers; `host.ambiguous` when several do and none is named.
pub fn choose_host(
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
        (Some(_), more) => Err(refusal(
            HOST_AMBIGUOUS,
            &SEVERAL_HOSTS,
            &[("count", (more + 1).to_string())],
        )),
        (None, _) => Err(refusal(
            HOST_NONE,
            &NO_HOST,
            &[("dir", dir.to_string_lossy().into_owned())],
        )),
    }
}

/// The refusal of the host `asked`, not reached.
fn not_reached(asked: &str) -> CommandError {
    refusal(
        HOST_UNREACHABLE,
        &NOT_REACHED,
        &[("host", asked.to_owned())],
    )
}

/// A host launched as a child of the tool, and its announcement.
#[derive(Debug)]
pub struct LaunchedHost {
    /// The process of the host.
    pub child: Child,
    /// What it announced.
    pub announcement: HostAnnouncement,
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
    Some("host.list"),
);

/// Launches `program` with `arguments` as a child of the tool, its standard input closed and
/// its standard output sent to the error stream of the tool (which a server of MCP keeps for its
/// channel), and waits for its announcement in `dir`, looking every `look` until `wait` has
/// passed. A host that ends or does not announce itself in time is stopped.
///
/// # Errors
///
/// `host.unreachable`: the program could not be launched, it ended, or it did not announce itself
/// in time.
pub fn launch_host(
    program: &Path,
    arguments: &[OsString],
    dir: &Path,
    wait: Duration,
    look: Duration,
) -> Result<LaunchedHost, CommandError> {
    let shown = program.to_string_lossy().into_owned();
    let not_launched = |why: String| {
        refusal(
            HOST_UNREACHABLE,
            &NOT_LAUNCHED,
            &[("program", shown.clone()), ("why", why)],
        )
    };
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::from(io::stderr()))
        .spawn()
        .map_err(|error| not_launched(error.to_string()))?;
    let pid = child.id();
    let started = Instant::now();
    loop {
        let found = announced_hosts_where(dir, |_, announcement| announcement.pid == pid)
            .ok()
            .and_then(|hosts| hosts.into_iter().find(|host| host.reachable));
        if let Some(host) = found {
            return Ok(LaunchedHost {
                child,
                announcement: host.announcement,
            });
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(not_launched(format!(
                "it ended before it announced itself ({status})"
            )));
        }
        if started.elapsed() >= wait {
            // Stopped and awaited: no host is left behind without an announcement.
            let _stopped = child.kill();
            let _awaited = child.wait();
            return Err(refusal(
                HOST_UNREACHABLE,
                &NOT_ANNOUNCED,
                &[
                    ("program", shown),
                    ("dir", dir.to_string_lossy().into_owned()),
                    ("wait_ms", wait.as_millis().to_string()),
                ],
            ));
        }
        std::thread::sleep(look);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TestFolder};
    use t3dd_command::codes;

    use super::*;

    /// An announcement of the process `pid` reached at `transport`, its token in `dir`.
    fn announcement(pid: u32, transport: AnnouncedTransport, dir: &Path) -> HostAnnouncement {
        HostAnnouncement {
            wire: "t3dd.link.v1".to_owned(),
            pid,
            host: "game".to_owned(),
            project: "demo".to_owned(),
            transport,
            token_file: dir.join(format!("h{pid}.token")),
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
        let closed = {
            let gone = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            gone.local_addr()?.port()
        };
        let write = |pid: u32, port: u16| -> io::Result<()> {
            let text = format!(
                r#"{{"wire":"t3dd.link.v1","pid":{pid},"host":"game","project":"demo","transport":"tcp","port":{port},"token_file":"t","max_message_bytes":65536}}"#
            );
            std::fs::write(dir.join(format!("h{pid}.json")), text)
        };
        write(20, closed)?;
        write(10, open)?;
        std::fs::write(dir.join("notes.json"), b"[1]")?;
        std::fs::write(dir.join("h30.token"), b"secret")?;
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
            file: dir.join(format!("h{pid}.json")),
            reachable: true,
        };
        let none = choose_host(&[], None, dir).err();
        assert_eq!(none.as_ref().map(CommandError::code), Some(HOST_NONE));
        assert_eq!(
            none.map(|error| error.0.message.template().hint_command),
            Some(Some("host.list"))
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
            Duration::from_secs(1),
            Duration::from_millis(5),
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
            Duration::from_secs(30),
            Duration::from_millis(5),
        );
        assert_eq!(ended.err().map(|e| e.code()), Some(HOST_UNREACHABLE));
        Ok(())
    }
}
