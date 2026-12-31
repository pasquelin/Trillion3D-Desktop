//! The notifications of the desktop of Linux over a real loop of the windows, that of X11, without the
//! harness: the test plays the service of notifications of the desktop and its portal on the bus of the
//! session
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! **Run only when asked**: it opens windows, and takes the names of the desktop on the bus. To run it
//! without a screen, with a manager of windows:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 dbus-run-session -- xvfb-run --auto-servernum \
//!     sh -c 'xfwm4 & cargo test -p t3dd_system_ui --test desktop_notification'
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
const NAME: &str = "desktop_notification";

#[cfg(all(debug_assertions, target_os = "linux"))]
mod desktop {
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::collections::HashMap;
    use std::process::Command;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use t3dd_base::sync::MutexThroughPoison as _;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{ErrorCode, HostKind, HostProfile, HostSet, NO_MODULES};
    use t3dd_module::{PresentModule, ServeLent, ServiceContext};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader};
    use t3dd_settings::commands::SettingsService;
    use t3dd_settings::test_support::{TEST_SAVES_SOURCE, test_settings_service, write_in_session};
    use t3dd_settings::{SettingSetValue, SettingValue, SettingsBuilder};
    use t3dd_system_ui::{LinuxNotifier, NotificationSettings, OsDialogSettings, codes};
    use zbus::OwnedVariant;

    use crate::desktop_asked::{Done, has, loop_goes_on, request_of, switched_off, until};
    use crate::hosted::{Hosted, client, run_loop};

    static KNOWN: t3dd_system_ui::SystemUiModule =
        t3dd_system_ui::SystemUiModule::new(|_| {}).known_as("a.test", "The tests");

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &KNOWN,
    );

    /// Fixed (test): the variable that names the case, in the program run again for it alone: a program has
    /// one loop of windows, and the module takes its settings as it starts.
    const CASE: &str = "T3DD_NOTIFICATION_CASE";

    /// Fixed (test): the names of the service, and of the portal.
    const SERVICE: &str = "org.freedesktop.Notifications";
    const SERVICE_OBJECT: &str = "/org/freedesktop/Notifications";
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_OBJECT: &str = "/org/freedesktop/portal/desktop";
    const PORTAL_PART: &str = "org.freedesktop.portal.Notification";

    /// How long the desktop has to answer in the test.
    const ANSWERS_WITHIN_MS: u32 = 3000;
    /// How long it has once the person lowered it.
    const ANSWERS_SOON_MS: u32 = 300;
    /// How long the loop takes at most to end while the desktop is silent, and a question to fail once the
    /// delay is lowered: above the wait of each, below the time of one question before.
    const STOPS_WITHIN: Duration = Duration::from_millis(ANSWERS_WITHIN_MS as u64 * 9 / 10);

    /// A notification the desktop was asked.
    #[derive(Debug)]
    struct Asked {
        /// Its number for the service; 0 for the portal.
        id: u32,
        /// Its name for the portal.
        called: String,
        /// The number it takes the place of.
        replaces: u32,
        program: String,
        title: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
    }

    /// The service of notifications, or the portal, played.
    #[derive(Clone, Default)]
    struct Desktop {
        asked: Arc<Mutex<Vec<Asked>>>,
        /// Those taken away by a call.
        closed: Arc<Mutex<Vec<String>>>,
        /// Whether it takes a question and never answers.
        silent: Arc<AtomicBool>,
        /// The questions it holds without an answer.
        held: Arc<AtomicU32>,
        /// Whether the person refuses the notifications of the program.
        refuses: Arc<AtomicBool>,
        /// Whether it is slow to number a notification.
        slow: Arc<AtomicBool>,
        last: Arc<AtomicU32>,
    }

    impl Desktop {
        async fn answers(&self) {
            if self.silent.load(Ordering::Relaxed) {
                self.held.fetch_add(1, Ordering::Relaxed);
                core::future::pending::<()>().await;
            }
        }

        /// The next notification asked.
        fn next(&self) -> Done<Asked> {
            let mut next = None;
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                next = self.asked.locked().pop();
                next.is_some()
            });
            eprintln!("{next:?}");
            next.ok_or_else(|| "the desktop is asked nothing".into())
        }

        /// Waits until `one` was taken away.
        fn loses(&self, one: &str) -> Done<()> {
            until("the notification is taken away", || {
                self.closed.locked().iter().any(|closed| closed == one)
            })
        }
    }

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Desktop {
        async fn get_capabilities(&self) -> Vec<String> {
            self.answers().await;
            ["body", "body-markup", "actions"]
                .map(str::to_owned)
                .to_vec()
        }

        #[expect(clippy::too_many_arguments, reason = "the call of the desktop")]
        async fn notify(
            &self,
            program: &str,
            replaces: u32,
            _icon: &str,
            title: &str,
            body: &str,
            actions: Vec<String>,
            hints: HashMap<String, OwnedVariant>,
            _time: i32,
        ) -> u32 {
            self.answers().await;
            while self.slow.load(Ordering::Relaxed) {
                self.held.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(TEST_PAUSE);
            }
            let id = if replaces == 0 {
                self.last.fetch_add(1, Ordering::Relaxed) + 1
            } else {
                replaces
            };
            self.asked.locked().push(Asked {
                id,
                called: String::new(),
                replaces,
                program: program.to_owned(),
                title: title.to_owned(),
                body: body.to_owned(),
                actions,
                hints,
            });
            id
        }

        async fn close_notification(&self, id: u32) {
            self.answers().await;
            self.closed.locked().push(id.to_string());
        }
    }

    /// The portal, over the same record.
    struct Portal(Desktop);

    /// How the portal says that the person refuses.
    #[derive(Debug, zbus::DBusError)]
    #[zbus(prefix = "org.freedesktop.portal.Error")]
    enum PortalRefusal {
        #[zbus(error)]
        ZBus(zbus::Error),
        NotAllowed(String),
    }

    #[zbus::interface(name = "org.freedesktop.portal.Notification")]
    impl Portal {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            2
        }

        async fn add_notification(
            &self,
            called: &str,
            words: HashMap<String, OwnedVariant>,
        ) -> Result<(), PortalRefusal> {
            if self.0.refuses.load(Ordering::Relaxed) {
                return Err(PortalRefusal::NotAllowed("refused".to_owned()));
            }
            self.0.asked.locked().push(Asked {
                id: 0,
                called: called.to_owned(),
                replaces: 0,
                program: String::new(),
                title: String::new(),
                body: String::new(),
                actions: Vec::new(),
                hints: words,
            });
            // Taken, and said too late.
            self.0.answers().await;
            Ok(())
        }

        async fn remove_notification(&self, called: &str) {
            self.0.closed.locked().push(called.to_owned());
        }
    }

    /// `desktop` as the service, on the bus of the session; served while the connection is held.
    fn served(desktop: &Desktop) -> Done<zbus::Connection> {
        let made = zbus::connection::Builder::session()
            .name(SERVICE)
            .serve_at(SERVICE_OBJECT, desktop.clone())
            .build();
        Ok(zbus::block_on(made)?)
    }

    /// The service tells `word` of the notification `id`.
    fn tells<T: zbus::export::serde::Serialize + zbus::wire::DynamicType>(
        bus: &zbus::Connection,
        word: &str,
        body: &T,
    ) -> Done<()> {
        let to = None::<&str>;
        zbus::block_on(bus.emit_signal(to, SERVICE_OBJECT, SERVICE, word, body))?;
        Ok(())
    }

    /// What the module is asked.
    struct Program {
        hosted: Hosted,
        /// The settings, as a person changes them while the program runs.
        settings: SettingsService,
    }

    impl Program {
        fn new(client: WindowClient, settings: &[Box<dyn SettingSetValue>]) -> Done<Self> {
            let hosted = Hosted::new(&SYSTEM_UI, client, settings);
            let profile = HostProfile::Development;
            let mut builder = SettingsBuilder::new(NO_MODULES, HostKind::Game, profile);
            for (module, declared) in hosted.host.declarations() {
                for set in declared.setting_sets() {
                    builder
                        .add_set(module, set)
                        .map_err(|error| error.to_string())?;
                }
            }
            let (registry, _) = builder.freeze().map_err(|error| error.to_string())?;
            let settings = test_settings_service(registry, TEST_SAVES_SOURCE);
            Ok(Self { hosted, settings })
        }

        /// The person gives the desktop `within_ms` to answer, while the module runs.
        fn lets_answer(&mut self, within_ms: u32) -> Done<()> {
            let name = OsDialogSettings::PORTAL_ANSWER_MS_NAME;
            self.changes(name, SettingValue::Unsigned(u64::from(within_ms)))
        }

        /// The person gives `value` to the setting `name`, while the module runs.
        fn changes(&mut self, name: &str, value: SettingValue) -> Done<()> {
            write_in_session(&mut self.settings, &self.hosted.commands, name, value)?;
            let mut context = ServiceContext::main(&mut self.hosted.world);
            let lent = ServeLent {
                settings: Some(&mut self.settings),
                budget: None,
            };
            if self.hosted.host.serve(&mut context, lent).settings_told == 0 {
                return Err("the module is told no setting".into());
            }
            Ok(())
        }

        /// Asks the notification of `fields`: the number of its request.
        fn asks(&mut self, fields: &str) -> Done<u64> {
            let args = format!("{{\"title\":\"The import is done\"{fields}}}");
            let said = self.hosted.call("system_ui.notification.create", &args);
            request_of(&said)
        }

        /// How `request` ended, by the command, which has each of `words`.
        fn ends(&mut self, request: u64, words: &[&str]) -> Done<()> {
            let args = format!("{{\"request\":\"{request}\",\"timeout_ms\":1000}}");
            let mut said = String::new();
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                said = self.hosted.call("system_ui.notification.wait", &args);
                !said.contains("\"pending\"")
            });
            eprintln!("{said}");
            has(&said, words)
        }

        /// `request` was never shown: `why`.
        fn refused(&mut self, request: u64, why: ErrorCode) -> Done<()> {
            let reason = format!("\"reason\":\"{}\"", why.as_str());
            self.ends(
                request,
                &["\"refused\"", "\"origin\":\"system\"", &reason, "\"hint\""],
            )
        }

        /// Waits until the desktop took one: the list says it.
        fn shown(&mut self, way: &str) -> Done<()> {
            let way = format!("\"way\":\"{way}\"");
            until("the notification is shown", || {
                let said = self.hosted.call("system_ui.notification.list", "{}");
                has(&said, &["\"state\":\"shown\"", &way]).is_ok()
            })
        }

        /// Waits until the status has `words`.
        fn status_becomes(&mut self, words: &[&str]) -> Done<()> {
            until(&words.join(" "), || {
                let said = self.hosted.call("system_ui.notification.status", "{}");
                has(&said, words).is_ok()
            })
        }

        fn closes(&mut self, request: u64) {
            self.hosted.call(
                "system_ui.notification.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
        }
    }

    /// A hint of `asked` as the bus carries it.
    fn hint(asked: &Asked, name: &str) -> String {
        format!("{:?}", asked.hints.get(name).map(|hint| &**hint))
    }

    fn same<T: PartialEq + core::fmt::Debug>(what: &str, got: T, wanted: T) -> Done<()> {
        if got == wanted {
            return Ok(());
        }
        Err(format!("{what}: {got:?} instead of {wanted:?}").into())
    }

    /// No service at all: refused with its reason, before a notification is asked too.
    fn without_a_service(program: &mut Program) -> Done<()> {
        let none = codes::NOTIFICATION_NO_SERVICE;
        program.status_becomes(&["\"path\":\"refused\"", none.as_str()])?;
        let request = program.asks("")?;
        program.refused(request, none)
    }

    /// What the service is asked, and each way a person or the desktop ends a notification.
    fn by_the_service(
        program: &mut Program,
        desktop: &Desktop,
        bus: &zbus::Connection,
    ) -> Done<()> {
        program.status_becomes(&["\"path\":\"system\"", "\"bundle\":\"a.test\""])?;
        let request = program.asks(",\"body\":\"<b>A & B</b>\",\"action\":\"Show\"")?;
        let asked = desktop.next()?;
        same("the title", &*asked.title, "The import is done")?;
        same("the program", &*asked.program, "The tests")?;
        let body = "&lt;b&gt;A &amp; B&lt;/b&gt;";
        same("the words are words", &*asked.body, body)?;
        let actions = asked.actions.join("|");
        same(
            "the actions",
            &*actions,
            "default|The tests|t3dd.action|Show",
        )?;
        has(&hint(&asked, "suppress-sound"), &["true"])?;
        has(&hint(&asked, "desktop-entry"), &["a.test"])?;
        has(&hint(&asked, "urgency"), &["U8(1)"])?;
        program.shown("service")?;
        // A word of another program ends nothing of ours.
        tells(bus, "ActionInvoked", &(asked.id + 100, "default"))?;
        tells(bus, "ActionInvoked", &(asked.id, "another"))?;
        tells(bus, "ActionInvoked", &(asked.id, "t3dd.action"))?;
        program.ends(
            request,
            &[
                "\"activated\"",
                "\"by_action\":true",
                "\"origin\":\"person\"",
                "\"way\":\"service\"",
            ],
        )?;
        desktop.loses(&asked.id.to_string())?;

        for (word, why, wanted) in [
            ("ActionInvoked", None, ["\"by_action\":false", "\"person\""]),
            (
                "NotificationClosed",
                Some(1_u32),
                ["\"dismissed\"", "\"system\""],
            ),
            (
                "NotificationClosed",
                Some(2),
                ["\"dismissed\"", "\"person\""],
            ),
        ] {
            let request = program.asks("")?;
            let id = desktop.next()?.id;
            // What is told before the answer to the call speaks of another notification.
            program.shown("service")?;
            match why {
                None => tells(bus, word, &(id, "default"))?,
                Some(why) => tells(bus, word, &(id, why))?,
            }
            program.ends(request, &wanted)?;
        }

        // The new one takes the place of the other, which is never closed: the desktop has it no more.
        let first = program.asks("")?;
        let before = desktop.next()?.id;
        program.shown("service")?;
        let second = program.asks(&format!(",\"replaces\":\"{first}\""))?;
        let asked = desktop.next()?;
        same("the place", [asked.replaces, asked.id], [before, before])?;
        program.ends(first, &["\"dismissed\"", "\"origin\":\"command\""])?;
        loop_goes_on(&mut program.hosted)?;
        if desktop.closed.locked().contains(&before.to_string()) {
            return Err("the one that took the place is closed".into());
        }
        program.closes(second);
        program.ends(second, &["\"dismissed\"", "\"origin\":\"command\""])?;
        desktop.loses(&before.to_string())?;

        // The new one is closed while the service gives it the place of the other: both are gone.
        // Fault seen failing: the other one listed as shown for ever.
        let first = program.asks("")?;
        desktop.next()?;
        program.shown("service")?;
        desktop.held.store(0, Ordering::Relaxed);
        desktop.slow.store(true, Ordering::Relaxed);
        let second = program.asks(&format!(",\"replaces\":\"{first}\""))?;
        until("the service numbers it", || {
            desktop.held.load(Ordering::Relaxed) > 0
        })?;
        program.closes(second);
        desktop.slow.store(false, Ordering::Relaxed);
        desktop.next()?;
        program.ends(first, &["\"dismissed\"", "\"origin\":\"command\""])
    }

    /// Another service takes the place of the one that showed a notification, and gives its number to one of
    /// its own, before the thread knows it: what it says of that one ends nothing of ours.
    /// Faults seen failing: the numbers read whoever says them; ours closed at the other service, which had
    /// given its number to another program.
    fn another_service_speaks_of_its_own(
        program: &mut Program,
        desktop: &Desktop,
        bus: &zbus::Connection,
    ) -> Done<()> {
        let request = program.asks("")?;
        let id = desktop.next()?.id;
        program.shown("service")?;
        let mine = program.asks("")?;
        desktop.next()?;
        until("both are shown", || {
            let said = program.hosted.call("system_ui.notification.list", "{}");
            said.matches("\"state\":\"shown\"").count() == 2
        })?;
        desktop.held.store(0, Ordering::Relaxed);
        desktop.silent.store(true, Ordering::Relaxed);
        let held = program.asks("")?;
        until("the service holds a question", || {
            desktop.held.load(Ordering::Relaxed) > 0
        })?;
        zbus::block_on(bus.release_name(SERVICE))?;
        let theirs = Desktop::default();
        let other = served(&theirs)?;
        program.closes(mine);
        tells(&other, "NotificationClosed", &(id, 2_u32))?;
        program.ends(request, &["\"dismissed\"", "\"origin\":\"system\""])?;
        program.refused(held, codes::NOTIFICATION_SILENT)?;
        desktop.silent.store(false, Ordering::Relaxed);
        // Once this one is shown, what was asked before is done.
        let after = program.asks("")?;
        theirs.next()?;
        program.shown("service")?;
        if !theirs.closed.locked().is_empty() {
            return Err("a notification of another program is closed".into());
        }
        program.closes(after);
        program.ends(after, &["\"dismissed\"", "\"origin\":\"command\""])?;
        zbus::block_on(other.release_name(SERVICE))?;
        zbus::block_on(bus.request_name(SERVICE))?;
        Ok(())
    }

    /// A service that does not answer, one that leaves, and the stop of the module.
    fn a_service_in_trouble(
        mut program: Program,
        desktop: &Desktop,
        bus: zbus::Connection,
    ) -> Done<Left> {
        desktop.silent.store(true, Ordering::Relaxed);
        let request = program.asks("")?;
        loop_goes_on(&mut program.hosted)?;
        let silent = codes::NOTIFICATION_SILENT;
        program.refused(request, silent)?;

        // The delay a person changes is that of the next one: the hint of the refusal says to raise it.
        // Fault seen failing: the delay of the first connection kept.
        program.lets_answer(ANSWERS_SOON_MS)?;
        let asked = Instant::now();
        let request = program.asks("")?;
        program.refused(request, silent)?;
        let took = asked.elapsed();
        if took > STOPS_WITHIN {
            return Err(format!("the delay changed is not taken: {took:?}").into());
        }
        program.lets_answer(ANSWERS_WITHIN_MS)?;
        desktop.silent.store(false, Ordering::Relaxed);

        // It leaves with the notification it showed, and another one comes.
        let request = program.asks("")?;
        desktop.next()?;
        program.shown("service")?;
        zbus::block_on(bus.close())?;
        program.ends(request, &["\"dismissed\"", "\"origin\":\"system\""])?;
        let bus = served(desktop)?;
        desktop.closed.locked().clear();
        let request = program.asks("")?;
        let asked = desktop.next()?;
        program.shown("service")?;

        // Closed while the service is silent: the command answers all the same, and the module stops.
        program.asks("")?;
        desktop.next()?;
        until("both are shown", || {
            let said = program.hosted.call("system_ui.notification.list", "{}");
            said.matches("\"state\":\"shown\"").count() == 2
        })?;
        program.closes(request);
        program.ends(request, &["\"dismissed\"", "\"origin\":\"command\""])?;
        desktop.loses(&asked.id.to_string())?;
        desktop.silent.store(true, Ordering::Relaxed);
        switched_off(&mut program.hosted)?;
        Ok(Some(bus))
    }

    fn service_case(client: WindowClient) -> Done<Left> {
        let mut program = Program::new(client, &[answers_within()])?;
        without_a_service(&mut program)?;
        let desktop = Desktop::default();
        let bus = served(&desktop)?;
        by_the_service(&mut program, &desktop, &bus)?;
        another_service_speaks_of_its_own(&mut program, &desktop, &bus)?;
        a_service_in_trouble(program, &desktop, bus)
    }

    /// The sound asked, and silence while a window of the program is in front; the module takes away what it
    /// leaves.
    fn quiet_case(client: WindowClient) -> Done<Left> {
        let quiet = NotificationSettings {
            sound: true,
            while_in_front: false,
            ..NotificationSettings::default()
        };
        let settings: [Box<dyn SettingSetValue>; 2] = [answers_within(), Box::new(quiet)];
        let mut program = Program::new(client, &settings)?;
        let desktop = Desktop::default();
        let _bus = served(&desktop)?;
        program.asks("")?;
        let behind = desktop.next()?;
        has(&hint(&behind, "suppress-sound"), &["false"])?;
        has(&hint(&behind, "sound-name"), &["message"])?;
        has(&hint(&behind, "urgency"), &["U8(1)"])?;

        let window = program.hosted.window(WindowHeader::System);
        let client = program.hosted.client.clone();
        until("the program is in front", || {
            client.window(window).is_ok_and(|view| view.focused)
        })?;
        program.asks("")?;
        let front = desktop.next()?;
        has(&hint(&front, "suppress-sound"), &["true"])?;
        has(&hint(&front, "urgency"), &["U8(0)"])?;
        switched_off(&mut program.hosted)?;
        for one in [behind, front] {
            desktop.loses(&one.id.to_string())?;
        }
        Ok(None)
    }

    /// The portal, as in a sandbox.
    fn portal_case(client: WindowClient) -> Done<Left> {
        let by_portal = NotificationSettings {
            linux_way: LinuxNotifier::Portal,
            ..NotificationSettings::default()
        };
        let settings: [Box<dyn SettingSetValue>; 2] = [answers_within(), Box::new(by_portal)];
        let mut program = Program::new(client, &settings)?;
        let desktop = Desktop::default();
        // The service is there, and the person chose the portal alone.
        let _service = served(&desktop)?;
        without_a_service(&mut program)?;
        let made = zbus::connection::Builder::session()
            .name(PORTAL)
            .serve_at(PORTAL_OBJECT, Portal(desktop.clone()))
            .build();
        let bus = zbus::block_on(made)?;
        let request = program.asks(",\"body\":\"<42 files>\",\"action\":\"Show\"")?;
        let asked = desktop.next()?;
        for (name, words) in [
            ("title", "The import is done"),
            ("body", "<42 files>"),
            ("sound", "silent"),
            ("default-action", "t3dd.body"),
            ("buttons", "t3dd.action"),
        ] {
            has(&hint(&asked, name), &[words])?;
        }
        program.shown("portal")?;
        let none = Vec::<OwnedVariant>::new();
        let pressed = (&*asked.called, "t3dd.action", none);
        let to = None::<&str>;
        zbus::block_on(bus.emit_signal(to, PORTAL_OBJECT, PORTAL_PART, "ActionInvoked", &pressed))?;
        program.ends(
            request,
            &["\"activated\"", "\"by_action\":true", "\"way\":\"portal\""],
        )?;
        desktop.loses(&asked.called)?;

        // One it takes and answers too late is refused, and may show: it is taken away.
        // Fault seen failing: a late one left there.
        desktop.silent.store(true, Ordering::Relaxed);
        let request = program.asks("")?;
        let late = desktop.next()?;
        program.refused(request, codes::NOTIFICATION_SILENT)?;
        desktop.loses(&late.called)?;
        desktop.silent.store(false, Ordering::Relaxed);

        desktop.refuses.store(true, Ordering::Relaxed);
        let request = program.asks("")?;
        program.refused(request, codes::NOTIFICATION_DENIED)?;
        program.status_becomes(&["\"path\":\"refused\"", "\"authorization\":\"denied\""])?;
        desktop.refuses.store(false, Ordering::Relaxed);
        // The refusal is that of the portal: the service was not asked. Fault seen failing: the status
        // refused for ever once the person chose the service.
        let ways = NotificationSettings::LINUX_WAY_NAME;
        program.changes(ways, SettingValue::Choice(LinuxNotifier::Service as u16))?;
        program.status_becomes(&["\"path\":\"system\"", "\"authorization\":\"unknown\""])?;
        program.changes(ways, SettingValue::Choice(LinuxNotifier::Portal as u16))?;

        // The portal leaves: the end is said.
        let request = program.asks("")?;
        desktop.next()?;
        program.shown("portal")?;
        zbus::block_on(bus.close())?;
        program.ends(request, &["\"dismissed\"", "\"origin\":\"system\""])?;
        Ok(None)
    }

    /// The program ends with a notification on the screen. The desktop is played by the program that runs
    /// the cases, which outlives this one and looks that nothing stays there.
    fn end_case(client: WindowClient) -> Done<Left> {
        let mut program = Program::new(client, &[answers_within()])?;
        program.asks("")?;
        program.shown("service")?;
        Ok(None)
    }

    /// Runs `end_case`, and looks that the notification left with its program.
    fn ends_clean(name: &str) -> Done<()> {
        let desktop = Desktop::default();
        let _bus = served(&desktop)?;
        again(name)?;
        let id = desktop.next()?.id;
        desktop.loses(&id.to_string())
    }

    fn answers_within() -> Box<dyn SettingSetValue> {
        Box::new(OsDialogSettings {
            portal_answer_ms: ANSWERS_WITHIN_MS,
            ..OsDialogSettings::default()
        })
    }

    /// The case whose desktop is played by the program that runs the cases.
    const END: &str = "end";

    /// A case: its name, and what it does over the windows.
    type Case = (&'static str, fn(WindowClient) -> Done<Left>);

    /// The desktop a case leaves on the bus, silent, while the loop of its windows ends.
    type Left = Option<zbus::Connection>;

    /// The cases, each in a program of its own.
    const CASES: [Case; 4] = [
        ("service", service_case),
        ("quiet", quiet_case),
        ("portal", portal_case),
        (END, end_case),
    ];

    /// Runs this program again for the case `name`.
    fn again(name: &str) -> Result<(), String> {
        eprintln!("== {name}");
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        let ended = Command::new(program).env(CASE, name).status();
        let ended = ended.map_err(|error| error.to_string())?;
        if ended.success() {
            Ok(())
        } else {
            Err(format!("the case {name}: {ended}"))
        }
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let Ok(name) = std::env::var(CASE) else {
            for (name, _) in CASES {
                if name == END {
                    ends_clean(name).map_err(|error| error.to_string())?;
                } else {
                    again(name)?;
                }
            }
            return Ok(None);
        };
        let case = CASES.iter().find(|(of, _)| *of == name);
        let &(_, case) = case.ok_or("no such case")?;
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver = std::thread::spawn(move || {
            let left = case(driven).map_err(|error| error.to_string());
            (left, Instant::now())
        });
        run_loop(&client, Box::new(backend));
        let ended = Instant::now();
        let Ok((left, asked)) = driver.join() else {
            return Err("the driver panicked".to_owned());
        };
        let _left = left?;
        let took = ended.saturating_duration_since(asked);
        eprintln!("the loop ended in {took:?}");
        if took > STOPS_WITHIN {
            return Err(format!("the loop waits for the desktop: {took:?}"));
        }
        Ok(None)
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, target_os = "linux"),
    desktop::run
);
