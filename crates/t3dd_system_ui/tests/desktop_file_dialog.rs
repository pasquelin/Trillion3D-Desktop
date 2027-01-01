//! The boxes of files of the desktop of Linux, and the alerts of the program `zenity`, over a real window, X11 or Wayland, without the harness:
//! the test plays the portal of the desktop on the bus of the session, and the program `zenity`
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`).
//!
//! **Run only when asked**: it opens windows, and takes the name of the portal on the bus. To run it
//! without a screen, with a manager of windows:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 dbus-run-session -- xvfb-run --auto-servernum \
//!     sh -c 'xfwm4 & cargo test -p t3dd_system_ui --test desktop_file_dialog'
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "linux"))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, target_os = "linux"))]
#[path = "common/desktop_asked.rs"]
mod desktop_asked;

/// The name of the one test of the binary.
const NAME: &str = "desktop_file_dialog";

#[cfg(all(debug_assertions, target_os = "linux"))]
mod desktop {
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::collections::HashMap;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::{Arc, Mutex};

    use raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _};
    use t3dd_base::sync::MutexThroughPoison as _;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{ErrorCode, HostKind, HostSet, Nanos};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, WindowClient,
        WindowHeader, WindowId, WindowKeepAlive,
    };
    use t3dd_system_ui::{LinuxAlert, OsDialogSettings, codes};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
    use zbus::message::Header;
    use zbus::{OwnedObjectPath, OwnedVariant, Variant, fdo};

    use crate::desktop_asked::{Done, has, loop_goes_on, request_of, switched_off, until};
    use crate::hosted::{Hosted, client, run_loop};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    /// Fixed (test): the names of the portal.
    const SERVICE: &str = "org.freedesktop.portal.Desktop";
    const OBJECT: &str = "/org/freedesktop/portal/desktop";
    const REQUEST: &str = "org.freedesktop.portal.Request";

    /// Fixed (test): how the portal says an answer ended: chosen, given up, or something else.
    const CHOSEN: u32 = 0;
    const GIVEN_UP: u32 = 1;
    const OTHER: u32 = 2;

    /// Fixed (test): the variable that says where the programs of the test are, in the program run again
    /// with these programs alone.
    const PROGRAMS: &str = "T3DD_FILE_BOX_PROGRAMS";

    /// A box asked of the portal.
    struct Asked {
        method: &'static str,
        /// Who asked it, on the bus, and the request it waits on.
        sender: String,
        request: OwnedObjectPath,
        parent: String,
        title: String,
        options: HashMap<String, OwnedVariant>,
    }

    /// The portal of the files, played.
    #[derive(Clone, Default)]
    struct Portal {
        asked: Arc<Mutex<Vec<Asked>>>,
        /// Whether it takes a question and never answers.
        silent: Arc<AtomicBool>,
        /// Whether it refuses every question.
        refuses: Arc<AtomicBool>,
        version: Arc<AtomicU32>,
    }

    /// Fixed (test): the version of a portal that lets choose a folder, and of one too old for it.
    const NOW: u32 = 4;
    const BEFORE_FOLDERS: u32 = 2;

    impl Portal {
        async fn take(
            &self,
            method: &'static str,
            header: &Header<'_>,
            [parent, title]: [&str; 2],
            options: HashMap<String, OwnedVariant>,
        ) -> fdo::Result<OwnedObjectPath> {
            if self.silent.load(Ordering::Relaxed) {
                core::future::pending::<()>().await;
            }
            let failed = |why: &str| fdo::Error::Failed(why.to_owned());
            if self.refuses.load(Ordering::Relaxed) {
                return Err(fdo::Error::AccessDenied("refused".to_owned()));
            }
            let sender = header.sender().ok_or_else(|| failed("no sender"))?;
            let token = match options.get("handle_token").map(|token| &**token) {
                Some(Variant::Str(token)) => token.as_str(),
                _ => return Err(failed("no token")),
            };
            let of = sender.as_str().trim_start_matches(':').replace('.', "_");
            let request = OwnedObjectPath::try_from(format!("{OBJECT}/request/{of}/{token}"))
                .map_err(|error| failed(&error.to_string()))?;
            self.asked.locked().push(Asked {
                method,
                sender: sender.to_string(),
                request: request.clone(),
                parent: parent.to_owned(),
                title: title.to_owned(),
                options,
            });
            Ok(request)
        }

        /// The next box asked.
        fn next(&self) -> Done<Asked> {
            let mut next = None;
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                next = self.asked.locked().pop();
                next.is_some()
            });
            next.ok_or_else(|| "the portal is asked nothing".into())
        }
    }

    #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
    impl Portal {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            self.version.load(Ordering::Relaxed)
        }

        async fn open_file(
            &self,
            #[zbus(header)] header: Header<'_>,
            parent: &str,
            title: &str,
            options: HashMap<String, OwnedVariant>,
        ) -> fdo::Result<OwnedObjectPath> {
            self.take("open", &header, [parent, title], options).await
        }

        async fn save_file(
            &self,
            #[zbus(header)] header: Header<'_>,
            parent: &str,
            title: &str,
            options: HashMap<String, OwnedVariant>,
        ) -> fdo::Result<OwnedObjectPath> {
            self.take("save", &header, [parent, title], options).await
        }
    }

    /// `portal` on the bus of the session; served while the connection is held.
    fn served(portal: &Portal) -> Done<zbus::Connection> {
        let made = zbus::connection::Builder::session()
            .name(SERVICE)
            .serve_at(OBJECT, portal.clone())
            .build();
        Ok(zbus::block_on(made)?)
    }

    /// Ends the box `asked` by `code`, with `files` chosen.
    fn answers(bus: &zbus::Connection, asked: &Asked, code: u32, files: &[&str]) -> Done<()> {
        let mut chosen = HashMap::new();
        if !files.is_empty() {
            chosen.insert("uris", Variant::from(files.to_vec()));
        }
        let (to, on) = (Some(asked.sender.as_str()), asked.request.as_str());
        zbus::block_on(bus.emit_signal(to, on, REQUEST, "Response", &(code, chosen)))?;
        Ok(())
    }

    /// Waits until the one that asked `asked` left the bus: the portal then takes its box away.
    fn asker_leaves(bus: &zbus::Connection, asked: &Asked) -> Done<()> {
        let proxy = zbus::block_on(fdo::DBusProxy::new(bus))?;
        until("the box of the desktop closed", || {
            let name = asked.sender.as_str().try_into();
            name.is_ok_and(|name| {
                zbus::block_on(proxy.name_has_owner(name)).is_ok_and(|here| !here)
            })
        })
    }

    /// The program `zenity` of the test: it writes what it was asked, then does `body`.
    fn zenity(programs: &Path, body: &str) -> Done<()> {
        let (new, asked) = (programs.join("new"), programs.join("asked"));
        let asks = format!("printf '%s\\n' \"$@\" > '{}'", asked.display());
        std::fs::write(&new, format!("#!/bin/sh\n{asks}\n{body}\n"))?;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(new, programs.join("zenity"))?;
        Ok(())
    }

    /// Fixed (test): how a command says the way of a box.
    const BY_PORTAL: &str = "\"way\":\"portal\"";
    const BY_ZENITY: &str = "\"way\":\"zenity\"";

    /// The boxes asked of the module, over one window.
    struct Boxes {
        hosted: Hosted,
        window: WindowId,
    }

    impl Boxes {
        /// What the command answers to the box of `fields`.
        fn creates(&mut self, fields: &str) -> String {
            self.hosted.call(
                "system_ui.file_dialog.create",
                &format!("{{\"parent\":\"{}\"{fields}}}", self.window),
            )
        }

        /// Asks the box of `fields` by the command: the number of its request.
        fn asks(&mut self, fields: &str) -> Done<u64> {
            let said = self.creates(fields);
            has(&said, &["\"path\":\"system\""])?;
            request_of(&said)
        }

        /// How the box `request` ended, by the command, which has each of `words`.
        fn ends(&mut self, request: u64, words: &[&str]) -> Done<()> {
            let args = format!("{{\"request\":\"{request}\",\"timeout_ms\":1000}}");
            let mut said = String::new();
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                said = self.hosted.call("system_ui.file_dialog.wait", &args);
                !said.contains("\"pending\"")
            });
            eprintln!("{said}");
            has(&said, words)
        }

        /// The box `request` ended without a choice, by the system: `why`.
        fn lost(&mut self, request: u64, why: ErrorCode) -> Done<()> {
            let reason = format!("\"reason\":\"{}\"", why.as_str());
            self.ends(
                request,
                &["\"cancelled\"", "\"origin\":\"system\"", &reason],
            )
        }

        fn closes(&mut self, request: u64) {
            self.hosted.call(
                "system_ui.file_dialog.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
        }

        fn status_has(&mut self, words: &str) -> Done<()> {
            has(&self.hosted.call("system_ui.status", "{}"), &[words])
        }

        /// Waits until the status has `words`.
        fn status_becomes(&mut self, words: &str) -> Done<()> {
            until(words, || self.status_has(words).is_ok())
        }

        /// The loop of the windows goes on: another window opens, answers a command, and closes.
        fn loop_goes_on(&mut self) -> Done<()> {
            loop_goes_on(&mut self.hosted)
        }
    }

    /// What takes a hold of a window, as the box of files over it does.
    struct HoldLine {
        window: WindowId,
        says: std::sync::mpsc::Sender<Option<WindowKeepAlive>>,
    }

    impl HeaderLine for HoldLine {
        fn moment(&mut self, _: WindowId, _: HeaderMoment, _: &dyn HeaderWindow, _: Nanos) {}

        fn pointer(
            &mut self,
            _: WindowId,
            _: Option<[f64; 2]>,
            _: &dyn HeaderWindow,
        ) -> HeaderPress {
            HeaderPress::Passed
        }

        fn pressed(&mut self, _: WindowId, _: &dyn HeaderWindow) -> HeaderPress {
            HeaderPress::Passed
        }

        fn leave_full_screen(&mut self, _: WindowId, _: &dyn HeaderWindow, _: Nanos) -> bool {
            false
        }

        fn serve(&mut self, windows: &mut dyn HeaderWindows, _now: Nanos) {
            let window = windows.window(self.window);
            let _heard = self.says.send(window.and_then(HeaderWindow::keep_alive));
        }

        fn due(&self) -> Option<Nanos> {
            None
        }

        fn ended(&self) -> bool {
            true
        }
    }

    /// A hold of `window`, whose loop runs.
    fn held(client: &WindowClient, window: WindowId) -> Done<WindowKeepAlive> {
        let (says, heard) = std::sync::mpsc::channel();
        client
            .serve_headers(Box::new(move || Box::new(HoldLine { window, says })))
            .map_err(|error| error.to_string())?;
        let hold = heard.recv_timeout(TEST_WAIT_LIMIT)?;
        hold.ok_or_else(|| "no hold of the window".into())
    }

    /// The loop of the windows ended, a box still asked of the desktop: its thread names the window all
    /// the same, by the connection the window of winit keeps, then lets both go.
    /// Fault seen failing, under Wayland: the hold let go before the window is named.
    fn named_after_the_loop(hold: WindowKeepAlive) -> Result<(), String> {
        let names = std::thread::spawn(move || {
            let window = hold.window_handle().map(|handle| handle.as_raw());
            let display = hold.display_handle().map(|handle| handle.as_raw());
            let (Ok(window), Ok(display)) = (window, display) else {
                return None;
            };
            let named = ashpd::WindowIdentifier::from_raw_handle(&window, Some(&display));
            zbus::block_on(named).map(|named| named.to_string())
        });
        let named = names.join().ok().flatten();
        eprintln!("named after the loop: {named:?}");
        named
            .map(|_| ())
            .ok_or_else(|| "the window has no name after the loop".to_owned())
    }

    /// Whether `parent` is the window the manager of X11 lists.
    fn named_by_x11(parent: &str) -> Done<()> {
        let number = parent.strip_prefix("x11:").ok_or("no window of X11")?;
        let number = u32::from_str_radix(number, 16)?;
        let (x11, screen) = x11rb::connect(None)?;
        let root = x11.setup().roots[screen].root;
        let list = x11.intern_atom(false, b"_NET_CLIENT_LIST")?.reply()?.atom;
        until("the box is over the window", || {
            let read = x11.get_property(false, root, list, AtomEnum::ANY, 0, 1024);
            let read = read.ok().and_then(|asked| asked.reply().ok());
            read.is_some_and(|read| {
                read.value32()
                    .is_some_and(|mut listed| listed.any(|one| one == number))
            })
        })
    }

    /// Without a portal: nothing at all, then the program.
    fn without_a_portal(boxes: &mut Boxes, programs: &Path) -> Done<()> {
        boxes.status_becomes("\"file_dialog\":\"blocked\"")?;
        let reason = codes::FILE_DIALOG_NO_DESKTOP_BOX;
        let said = boxes.creates("");
        has(&said, &["\"path\":\"blocked\"", reason.as_str()])?;

        // Installed meanwhile: the box refused asks another look.
        zenity(programs, "printf '/a b/1.png///c/2.png\\n'")?;
        boxes.creates("");
        boxes.status_becomes("\"file_dialog\":\"system\"")?;
        let request = boxes.asks(",\"many\":true,\"title\":\"Images\"")?;
        boxes.ends(
            request,
            &[
                "\"answered\"",
                "/a b/1.png",
                "\"/c/2.png",
                "\"person\"",
                BY_ZENITY,
            ],
        )?;
        boxes.status_has("\"file_dialog_way\":\"zenity\"")?;
        let asked = std::fs::read_to_string(programs.join("asked"))?;
        has(
            &asked,
            &["--file-selection\n", "--multiple\n", "--title=Images\n"],
        )?;
        if asked.contains("--attach=") == wayland() {
            return Err(format!("the window of the box: {asked}").into());
        }

        zenity(programs, "exit \"$ZENITY_CANCEL\"")?;
        let request = boxes.asks("")?;
        boxes.ends(request, &["\"cancelled\"", "\"origin\":\"person\""])?;

        zenity(programs, "exit 3")?;
        let request = boxes.asks("")?;
        boxes.lost(request, codes::FILE_DIALOG_ZENITY_FAILED)?;

        // A name that is no text is said, never another path.
        zenity(programs, "printf '/a/\\377.png\\n'")?;
        let request = boxes.asks("")?;
        let not_text = codes::FILE_DIALOG_PATH_NOT_TEXT.as_str();
        boxes.ends(request, &["\"answered\"", "\"person\"", not_text])?;

        // Closed by a command: the program ends, with the one it started, which holds its words open.
        let pid = programs.join("pid");
        let writes = format!("echo $$ > '{}'; /bin/sleep 600; exit 0", pid.display());
        zenity(programs, &writes)?;
        let request = boxes.asks("")?;
        let mut runs = String::new();
        until("the program runs", || {
            runs = std::fs::read_to_string(&pid).unwrap_or_default();
            runs.ends_with('\n')
        })?;
        boxes.loop_goes_on()?;
        boxes.closes(request);
        boxes.ends(request, &["\"cancelled\"", "\"origin\":\"command\""])?;
        let runs = PathBuf::from(format!("/proc/{}", runs.trim()));
        until("the program ended", || !runs.exists())?;
        // Gone since the look: the box is asked, and says it.
        std::fs::remove_file(programs.join("zenity"))?;
        let request = boxes.asks("")?;
        boxes.lost(request, reason)
    }

    /// An alert asked by `fields`, chosen to be shown by the program: how it ended has each of `words`.
    fn alert_ends(boxes: &mut Boxes, fields: &str, words: &[&str]) -> Done<()> {
        let args = format!(
            "{{\"parent\":\"{}\",\"level\":\"warning\",\"title\":\"Close?\",\
             \"message\":\"C:\\\\n is not saved.\",\"buttons\":[\
             {{\"words\":\"Save_all\"}},{{\"words\":\"Leave\",\"role\":\"destructive\"}},\
             {{\"words\":\"Cancel\",\"role\":\"cancel\"}}]{fields}}}",
            boxes.window
        );
        let request = request_of(&boxes.hosted.call("system_ui.alert.create", &args))?;
        let args = format!("{{\"request\":\"{request}\",\"timeout_ms\":1000}}");
        let mut said = String::new();
        until("the alert ends", || {
            said = if words.contains(&LEFT) {
                boxes.hosted.call("system_ui.alert.list", "{}")
            } else {
                boxes.hosted.call("system_ui.alert.wait", &args)
            };
            has(&said, words).is_ok()
        })
        .map_err(|error| format!("{error}: {said}"))?;
        // One left to the interface waits for it, and holds the window.
        let args = format!("{{\"request\":\"{request}\"}}");
        boxes.hosted.call("system_ui.alert.destroy", &args);
        Ok(())
    }

    /// Fixed (test): how the list says an alert the interface shows.
    const LEFT: &str = "\"state\":\"absent\"";

    /// The alerts, shown by the program the person chose: each button, the box closed, a program that shows
    /// nothing; one a person alone answers is never given to it.
    fn alerts_by_the_program(boxes: &mut Boxes, programs: &Path) -> Done<()> {
        let person = "\"origin\":\"person\"";
        zenity(programs, "exit 0")?;
        alert_ends(boxes, "", &["\"answered\"", "\"button\":2", person])?;
        let asked = std::fs::read_to_string(programs.join("asked"))?;
        has(
            &asked,
            &[
                "--warning\n",
                "--no-markup\n",
                "--text=Close?\n\nC:\\n is not saved.\n",
                "--extra-button=Save__all\n",
                "--extra-button=Leave\n",
                "--ok-label=Cancel\n",
            ],
        )?;
        zenity(programs, "echo Save__all; exit 1")?;
        alert_ends(boxes, "", &["\"button\":0", person])?;
        zenity(programs, "echo Leave; exit 1")?;
        alert_ends(boxes, "", &["\"button\":1", person])?;
        zenity(programs, "exit \"$ZENITY_ESC\"")?;
        alert_ends(boxes, "", &["\"button\":2", person])?;
        zenity(programs, "exit 1")?;
        alert_ends(boxes, "", &[LEFT])?;

        std::fs::remove_file(programs.join("asked"))?;
        zenity(programs, "exit 0")?;
        alert_ends(boxes, ",\"person_only\":true", &[LEFT])?;
        if programs.join("asked").exists() {
            return Err("an alert for a person alone was given to the program".into());
        }
        std::fs::remove_file(programs.join("zenity"))?;
        alert_ends(boxes, "", &[LEFT])
    }

    /// A portal too old for the folders, then one that refuses: said, or the program shows the box.
    fn refused_by_the_portal(boxes: &mut Boxes, portal: &Portal, programs: &Path) -> Done<()> {
        portal.version.store(BEFORE_FOLDERS, Ordering::Relaxed);
        let refused = boxes.asks(",\"kind\":\"folder\"")?;
        boxes.lost(refused, codes::FILE_DIALOG_PORTAL_REFUSED)?;
        zenity(programs, "printf '/levels\\n'")?;
        let request = boxes.asks(",\"kind\":\"folder\"")?;
        boxes.ends(request, &["\"answered\"", "\"/levels\"", BY_ZENITY])?;
        // The way of a box stays its own, whatever the box after it took.
        boxes.ends(refused, &["\"cancelled\"", BY_PORTAL])?;
        std::fs::remove_file(programs.join("zenity"))?;
        portal.version.store(NOW, Ordering::Relaxed);
        if !portal.asked.locked().is_empty() {
            return Err("a portal too old is asked a folder".into());
        }

        portal.refuses.store(true, Ordering::Relaxed);
        let request = boxes.asks("")?;
        boxes.lost(request, codes::FILE_DIALOG_PORTAL_REFUSED)?;
        portal.refuses.store(false, Ordering::Relaxed);
        Ok(())
    }

    /// Whether the session of the test is one of Wayland.
    fn wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    }

    /// What the portal is asked, and each way it ends a box.
    fn by_the_portal(boxes: &mut Boxes, portal: &Portal, bus: &zbus::Connection) -> Done<()> {
        let request = boxes.asks(
            ",\"many\":true,\"title\":\"Images\",\"start_dir\":\"/levels\",\
             \"filters\":[{\"name\":\"Images\",\"extensions\":[\"png\"]}]",
        )?;
        let asked = portal.next()?;
        let options = format!("{:?}", asked.options);
        eprintln!("{} over {}: {options}", asked.method, asked.parent);
        has(&options, &["multiple", "*.[pP][nN][gG]", "current_folder"])?;
        if (asked.method, asked.title.as_str()) != ("open", "Images") {
            return Err(format!("{}: {}", asked.method, asked.title).into());
        }
        if !wayland() {
            named_by_x11(&asked.parent)?;
        } else if asked.parent.len() <= "wayland:".len() || !asked.parent.starts_with("wayland:") {
            return Err(format!("no window of Wayland: {:?}", asked.parent).into());
        }
        boxes.status_has("\"file_dialog_way\":\"portal\"")?;
        has(
            &boxes.hosted.call("system_ui.file_dialog.list", "{}"),
            &[BY_PORTAL],
        )?;
        answers(
            bus,
            &asked,
            CHOSEN,
            &["file:///a%20b/1.png", "file:///c/2.png"],
        )?;
        boxes.ends(
            request,
            &["\"answered\"", "/a b/1.png", "\"/c/2.png", "\"person\""],
        )?;

        let request = boxes.asks(",\"kind\":\"save\",\"name\":\"Forest.t3dd\"")?;
        let asked = portal.next()?;
        has(&format!("{:?}", asked.options), &["Forest.t3dd"])?;
        has(asked.method, &["save"])?;
        answers(bus, &asked, GIVEN_UP, &[])?;
        boxes.ends(request, &["\"cancelled\"", "\"origin\":\"person\""])?;

        let request = boxes.asks(",\"kind\":\"folder\"")?;
        let asked = portal.next()?;
        has(&format!("{:?}", asked.options), &["directory"])?;
        answers(bus, &asked, OTHER, &[])?;
        boxes.lost(request, codes::FILE_DIALOG_PORTAL_ENDED)?;

        // Closed by a command, the loop at work meanwhile.
        let request = boxes.asks("")?;
        let asked = portal.next()?;
        boxes.loop_goes_on()?;
        boxes.closes(request);
        boxes.ends(request, &["\"cancelled\"", "\"origin\":\"command\""])?;
        asker_leaves(bus, &asked)
    }

    /// Each box; gives back a hold of its window, which outlives the loop.
    fn drive(client: WindowClient, programs: &Path) -> Done<WindowKeepAlive> {
        let mut hosted = Hosted::new(
            &SYSTEM_UI,
            client.clone(),
            &[Box::new(OsDialogSettings {
                linux_alert: LinuxAlert::Zenity,
                ..OsDialogSettings::default()
            })],
        );
        let window = hosted.window(WindowHeader::System);
        let mut boxes = Boxes { hosted, window };
        without_a_portal(&mut boxes, programs)?;
        alerts_by_the_program(&mut boxes, programs)?;

        let portal = Portal::default();
        portal.version.store(NOW, Ordering::Relaxed);
        let bus = served(&portal)?;
        by_the_portal(&mut boxes, &portal, &bus)?;
        refused_by_the_portal(&mut boxes, &portal, programs)?;

        // Its window closes: the box goes with it.
        let first = boxes.window;
        boxes.window = boxes.hosted.window(WindowHeader::Own);
        let request = boxes.asks("")?;
        let asked = portal.next()?;
        client
            .request_destroy(boxes.window)
            .map_err(|error| error.to_string())?;
        boxes.ends(request, &["\"cancelled\"", "\"origin\":\"system\""])?;
        asker_leaves(&bus, &asked)?;
        let gone = boxes.window;
        until("the window closed", || client.window(gone).is_err())?;
        boxes.window = first;

        // The portal takes the question and never answers it: the loop goes on, the box is lost.
        portal.silent.store(true, Ordering::Relaxed);
        let request = boxes.asks("")?;
        boxes.loop_goes_on()?;
        boxes.lost(request, codes::FILE_DIALOG_PORTAL_SILENT)?;
        // Silent still, and the program is here: it shows the box.
        zenity(programs, "printf '/z\\n'")?;
        let request = boxes.asks("")?;
        boxes.ends(request, &["\"answered\"", "\"/z\""])?;
        std::fs::remove_file(programs.join("zenity"))?;
        portal.silent.store(false, Ordering::Relaxed);

        // The portal leaves while the box is open.
        let request = boxes.asks("")?;
        let _asked = portal.next()?;
        zbus::block_on(bus.close())?;
        boxes.lost(request, codes::FILE_DIALOG_PORTAL_ENDED)?;

        // The module off: the box it had open goes.
        let bus = served(&portal)?;
        let _request = boxes.asks("")?;
        let asked = portal.next()?;
        switched_off(&mut boxes.hosted)?;
        asker_leaves(&bus, &asked)?;
        held(&client, first)
    }

    /// Runs this program again, whose programs are those of `programs` alone.
    fn again(programs: &Path) -> Ran {
        let failed = |error: std::io::Error| error.to_string();
        std::fs::create_dir_all(programs).map_err(failed)?;
        let ended = Command::new(std::env::current_exe().map_err(failed)?)
            .env("PATH", programs)
            .env(PROGRAMS, programs)
            .status();
        std::fs::remove_dir_all(programs).map_err(failed)?;
        let ended = ended.map_err(failed)?;
        if ended.success() {
            Ok(None)
        } else {
            Err(format!("the boxes of files: {ended}"))
        }
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let Some(programs) = std::env::var_os(PROGRAMS).map(PathBuf::from) else {
            let name = format!("t3dd-file-box-{}", std::process::id());
            return again(&std::env::temp_dir().join(name));
        };
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver =
            std::thread::spawn(move || drive(driven, &programs).map_err(|error| error.to_string()));
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .and_then(named_after_the_loop)
            .map(|()| None)
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, target_os = "linux"),
    desktop::run
);
