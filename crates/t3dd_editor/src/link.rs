//! The entry point of the host the editor carries (docs/design/editeur.md, step 3; core.md
//! amendment 68, point 7): a terminal, MCP and UTCP reach the commands of the editor and those of
//! the engine through it, one registry, one gate, one catalogue. The bridge of the editor opens it
//! on the thread of the host once the window holds the main track (the first call of a client finds
//! that track open), on a dedicated thread of the scheduler of the host (`ServedBy::spawn_dedicated`),
//! as a host without a window opens its server; it stops with the bridge.
//!
//! The settings `link.*` it opens with are the host's, as its start resolved them; those that take
//! effect without a restart follow their changes. Nothing here runs on the thread of the window.

use std::sync::Arc;

use t3dd_engine::ServedBy;
use t3dd_link::{Endpoint, EndpointHandle, HostDescription, LinkDoorbell, LinkSettings};
use t3dd_reflect::value_as;

use crate::engine_host::HostWake;

/// The entry point open and served on its thread: stopped when it goes, the thread then ends and
/// the host joins it with its other dedicated threads.
pub(crate) struct LinkServing {
    handle: EndpointHandle,
}

impl LinkServing {
    /// Opens the entry point of the host `served` and serves it on a dedicated thread: its doorbell
    /// installed in the registry, its private folder, its token, its socket and its announcement
    /// made; the values of `link.*` the host holds now, and their changes followed; whether it
    /// serves told to the window by `state`, which it wakes. Off the images: it touches files and
    /// starts a thread. Why it did not open, otherwise.
    pub(crate) fn open(served: &ServedBy, state: &Arc<HostWake>) -> Result<Self, String> {
        let registry = served.commands();
        let settings = served
            .resolved(LinkSettings::DECL)
            .and_then(value_as::<LinkSettings>)
            .cloned()
            .ok_or("the host holds no values of the settings link.*")?;
        let doorbell =
            Arc::new(LinkDoorbell::new().map_err(|error| format!("its doorbell: {error}"))?);
        doorbell
            .install_in(&registry)
            .map_err(|error| format!("its doorbell in the registry: {error}"))?;
        let host = HostDescription {
            kind: registry.host().kind.as_str().to_owned(),
            project: registry.project().to_owned(),
        };
        let endpoint = Endpoint::open(Arc::clone(&registry), &settings, &host, &doorbell)
            .map_err(|error| format!("its socket: {error}"))?;
        let handle = endpoint.handle();
        // The values that take effect without a restart reach the loop of the entry point as the
        // host changes them; the others wait for the next opening, as the declaration says.
        let live = handle.clone();
        let _followed = served.follow(
            LinkSettings::DECL,
            Box::new(move |values| {
                if let Some(settings) = value_as::<LinkSettings>(values) {
                    live.set_live(settings);
                }
            }),
        );
        // The doorbell lives as long as the thread that serves: the loop it lent goes back to it.
        let kept = Arc::clone(&doorbell);
        // Said open before its thread starts, said cut when its loop ends: a loop that ends at once
        // never leaves the window saying it serves.
        state.set_link_open(true);
        let told = Arc::clone(state);
        served
            .spawn_dedicated(
                t3dd_link::THREAD_NAME,
                Box::new(move || {
                    let _doorbell = kept;
                    if let Err(error) = endpoint.serve() {
                        eprintln!("t3dd-editor: the entry point of the host stopped: {error}");
                    }
                    told.set_link_open(false);
                }),
            )
            .map_err(|error| {
                state.set_link_open(false);
                format!("its thread: {}", t3dd_engine::error_text(&error))
            })?;
        Ok(Self { handle })
    }
}

impl Drop for LinkServing {
    /// The entry point stops: every connection closed, its files removed, its thread ended.
    fn drop(&mut self) {
        self.handle.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::Value;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};
    use t3dd_link::{ClientCall, ClientIdentity, HostAnnouncement, LinkClient};

    use crate::engine_host::{EDITOR_PROGRAM, HostStart, HostWake, arguments};
    use crate::session::{Host, PanelId, Session, StepRate};

    /// Fixed (structure): the rate the steps of the session of the test are numbered at.
    const RATE_HZ: u32 = 120;

    /// The announcement of the host of this process under `runtime`, once its entry point wrote it.
    fn announcement_under(runtime: &Path) -> Option<PathBuf> {
        let name = t3dd_link::announcement_file_name(std::process::id());
        let mut folders = vec![runtime.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).ok()?.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name().is_some_and(|file| *file == *name) {
                    return Some(path);
                }
            }
        }
        None
    }

    /// The envelope `bytes` a client read, as JSON.
    fn said(bytes: &[u8]) -> Value {
        match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(error) => panic!("an envelope of the link is JSON: {error}"),
        }
    }

    /// What a terminal reads through the link, on its own thread: the commands of the domain
    /// `editor` the catalogue lists, whether it describes `setting.set`, the state of the editor,
    /// and the answer of a panel opened from the terminal.
    struct Read {
        listed: Vec<String>,
        setting_set: Value,
        state: Value,
        opened: Value,
    }

    /// A terminal attached to the host of `announcement` reads [`Read`].
    fn terminal_reads(announcement: &Path) -> Result<Read, String> {
        let announcement =
            HostAnnouncement::read(announcement).map_err(|error| format!("{error}"))?;
        let token = announcement
            .read_token()
            .map_err(|error| format!("{error}"))?;
        let identity = ClientIdentity {
            client: String::from("terminal of the test"),
            terminal: true,
            ..ClientIdentity::default()
        };
        let mut client = LinkClient::attach_as(&announcement, &token, &identity)
            .map_err(|error| format!("{error}"))?;
        let mut call = |name: &str, args: &str| {
            client
                .call(&ClientCall::new(name, args))
                .map(|envelope| said(&envelope))
                .map_err(|error| format!("{name}: {error}"))
        };
        let mut listed = Vec::new();
        let mut cursor = 0_u64;
        loop {
            let page = call(
                "command.list",
                &serde_json::json!({ "domain": "editor", "cursor": cursor }).to_string(),
            )?;
            for entry in page["result"]["commands"].as_array().into_iter().flatten() {
                listed.extend(entry["name"].as_str().map(str::to_owned));
            }
            cursor = page["result"]["next_cursor"].as_u64().unwrap_or(0);
            if cursor == 0 {
                break;
            }
        }
        let setting_set = call("command.describe", r#"{"name":"setting.set"}"#)?;
        let state = call("editor.state.get", "{}")?;
        let log = PanelId::Log.rank();
        let opened = call(
            "editor.panel.set",
            &serde_json::json!({ "panel": log, "open": true }).to_string(),
        )?;
        Ok(Read {
            listed,
            setting_set,
            state,
            opened,
        })
    }

    /// Plays the boundary of the main track the session holds, as the loop of the window does when
    /// a call wakes it, until `done`.
    fn play_until(host: &mut Host, session: &mut Session, done: &dyn Fn() -> bool) {
        let deadline = std::time::Instant::now() + TEST_WAIT_LIMIT;
        while !done() && std::time::Instant::now() < deadline {
            host.boundary(session);
            while let Some(answer) = host.answer() {
                host.give_back(answer);
            }
            std::thread::sleep(TEST_PAUSE);
        }
    }

    /// One registry in the process, reached by one link (docs/design/editeur.md, step 3; T-PIL-3,
    /// C-8): the window takes the main track of the host and the entry point opens; a terminal
    /// attached to it lists every command of the editor in the one catalogue, with `setting.set`,
    /// reads `editor.state.get` and opens a panel the session then shows open; the session calls
    /// the registry of the host itself; the state the status bar shows is cut before the track is
    /// held, open while the entry point serves, cut once it stopped. Faults caught: the editor's own
    /// registry beside the host's (a command of the editor unknown to the terminal, or a registry
    /// that is not the host's); the entry point never opened; a call of the terminal never played
    /// by the window; a status bar that says the link open when it is not, or cut when it serves.
    #[test]
    fn a_terminal_reaches_the_editor_and_the_host_by_one_link() {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let wake = HostWake::new();
        let started = HostStart::begin(
            arguments(&folder.project(), &[], &folder.facts_with_runtime()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (Arc::clone(&wake), EDITOR_PROGRAM),
        )
        .join(TEST_WAIT_LIMIT);
        let (link, mut served) = match started {
            Ok(joined) => joined,
            Err(absent) => panic!("the host starts: {}", absent.why),
        };
        let Some(opener) = served.track.take() else {
            panic!("the editor holds the main track of its host");
        };
        let registry = Arc::clone(&served.commands);
        let settings = crate::engine_settings::EngineSettings::of_host(served.follows);
        let swarm = match crate::swarm::Swarm::new(crate::swarm::BASE_ENTITIES, Some(RATE_HZ)) {
            Ok(swarm) => swarm,
            Err(error) => panic!("a world: {error}"),
        };
        let rate = StepRate {
            hz: RATE_HZ,
            follows_assumed: false,
        };
        assert!(
            !wake.link_open(),
            "the status bar says the link cut until the window holds the track"
        );
        let (mut host, mut session) = match Host::open(swarm, (rate, settings), Some(opener), &wake)
        {
            Ok(opened) => opened,
            Err(error) => panic!("the session takes the track: {error}"),
        };
        assert!(
            std::ptr::eq(host.registry(), &*registry),
            "the session calls the registry of the host: one registry in the process"
        );
        let runtime = folder.runtime();
        let mut announced = None;
        let seen = crate::test_kit::until(|| {
            announced = announcement_under(&runtime);
            announced.is_some()
        });
        let Some(announcement) = announced.filter(|_| seen) else {
            panic!("the entry point of the host announced itself");
        };
        assert!(
            crate::test_kit::until(|| wake.link_open()),
            "the status bar says the link open while it serves"
        );
        let terminal = std::thread::spawn(move || terminal_reads(&announcement));
        play_until(&mut host, &mut session, &|| terminal.is_finished());
        let read = match terminal.join() {
            Ok(Ok(read)) => read,
            Ok(Err(why)) => panic!("the terminal reads: {why}"),
            Err(_) => panic!("the thread of the terminal ends"),
        };
        let mut declared: Vec<&str> = crate::command::commands::SET
            .commands
            .iter()
            .map(|decl| decl.name)
            .collect();
        declared.sort_unstable();
        let mut listed: Vec<&str> = read.listed.iter().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(listed, declared, "every command of the editor, by the link");
        assert_eq!(
            read.setting_set["status"], "done",
            "setting.set by the same link: {}",
            read.setting_set
        );
        assert_eq!(read.state["status"], "done", "{}", read.state);
        assert_eq!(read.state["result"]["tool"], "move", "{}", read.state);
        assert_eq!(read.opened["status"], "done", "{}", read.opened);
        assert!(
            session.editor.open(PanelId::Log),
            "the panel the terminal opened is open"
        );
        drop((host, session));
        link.stop();
        assert!(
            crate::test_kit::until(|| !wake.link_open()),
            "the status bar says the link cut once its loop ended"
        );
    }
}
