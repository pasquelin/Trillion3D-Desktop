//! A menu of the right click over a real window, without the harness: the menus of the system live
//! on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//!
//! **Run only when asked**: it opens two windows, and menus it closes itself; under Windows it presses
//! two keys in one of them. Leave the mouse and the keyboard alone meanwhile. To run it, under macOS or
//! Windows, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test context_menu
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, windows))]
#[path = "common/powershell.rs"]
mod powershell;

/// The name of the one test of the binary.
const NAME: &str = "context_menu_keeps_presenting";

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod real_window {
    use std::time::{Duration, Instant};

    use t3dd_base::test_support::{TEST_PAUSE, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{
        WINDOW_LOOP_NOT_ASKED, end_if_main_thread_stays_held, window_loop_tests_asked,
    };
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId};
    use t3dd_system_ui::{ContextMenuState, MenuChoice, MenuFrom, MenuOrigin, SystemUi, system_ui};

    use crate::NAME;
    use crate::hosted::{Hosted, args, ask_window, client, run_loop};
    #[cfg(windows)]
    use crate::powershell::powershell;

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    /// Fixed (test): how long the menu stays open, how often the thread of the images asks the
    /// windows meanwhile, and the longest it may take between two times: far above a pause of a machine
    /// that others share (138 ms seen), far below the time the menu holds the main thread.
    const OPEN_FOR: Duration = Duration::from_secs(1);
    const IMAGE_EVERY: Duration = Duration::from_millis(16);
    const IMAGE_GAP_MAX: Duration = Duration::from_millis(300);

    /// Fixed (test): the longest wait for one step, short: a fault is said while its cause is near.
    const STEP_MAX: Duration = Duration::from_secs(15);

    /// Fixed (test): how many menus are closed at the very moment they open.
    const CLOSED_AT_ONCE: u64 = 20;

    /// The arguments of the menu asked, after the window.
    const MENU: &str = ",\"left_px\":80,\"top_px\":80,\"rows\":[\
        {\"id\":1,\"words\":\"Copy\"},{\"id\":2,\"words\":\"Grid\",\"kind\":\"tick\",\"on\":true}]";

    fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(STEP_MAX, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    /// Opens the menu by its command, `request` the number it is to have.
    fn open(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
        request: u64,
    ) -> Result<(), String> {
        let opened = hosted.call("system_ui.context_menu.create", &args(window, MENU));
        eprintln!("{opened}");
        until("the menu opens", || {
            ui.context_menu(request) == Some(ContextMenuState::Open)
        })
    }

    /// The longest time between two images for `OPEN_FOR`, each reading the window as an image does.
    fn longest_gap(client: &WindowClient, window: WindowId) -> Duration {
        let (start, mut last, mut longest) = (Instant::now(), Instant::now(), Duration::ZERO);
        while start.elapsed() < OPEN_FOR {
            let _view = client.window(window);
            std::thread::sleep(IMAGE_EVERY);
            longest = longest.max(last.elapsed());
            last = Instant::now();
        }
        longest
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let led = lead(&mut hosted, &ui, &client);
        // Said now: the main thread, if it stays held, never says it.
        if let Err(why) = &led {
            eprintln!("{NAME}: {why}");
        }
        // A menu left open by a failure would hold the main thread, and the test, for ever.
        if let Some(menu) = ui.waiting_context_menu() {
            ui.close_context_menu(menu.request)
                .map_err(|error| format!("{error:?}"))?;
        }
        led
    }

    fn lead(hosted: &mut Hosted, ui: &SystemUi, client: &WindowClient) -> Result<(), String> {
        let window = hosted.window(WindowHeader::System);
        let shut = longest_gap(client, window);
        eprintln!("the longest time between two images, the menu shut: {shut:?}");

        open(hosted, ui, window, 1)?;
        // The menu holds the main thread: a window asked now waits, the images do not.
        let second = ask_window(client, WindowHeader::System);
        let made = || client.window(second).is_ok_and(|view| view.created);
        let gap = longest_gap(client, window);
        eprintln!("the longest time between two images, the menu open: {gap:?}");
        if ui.context_menu(1) != Some(ContextMenuState::Open) || made() {
            return Err(
                "the menu did not hold the main thread for the time of the test".to_owned(),
            );
        }
        if gap > IMAGE_GAP_MAX {
            return Err(format!("the images waited for the menu: {gap:?}"));
        }
        let closed = hosted.call("system_ui.context_menu.destroy", "{\"request\":\"1\"}");
        let waited = hosted.call(
            "system_ui.context_menu.wait",
            "{\"request\":\"1\",\"timeout_ms\":1000}",
        );
        if !waited.contains("\"state\":\"dismissed\"") {
            return Err(format!("{closed} then {waited}"));
        }
        until("the second window opens once the menu is closed", made)?;
        close(client, second)?;
        eprintln!("{}", hosted.call("system_ui.status", "{}"));

        open(hosted, ui, window, 2)?;
        hosted.call("system_ui.menu.simulate", "{\"request\":\"2\",\"row\":2}");
        let wanted = MenuChoice {
            from: MenuFrom::Context(2),
            row: 2,
            origin: MenuOrigin::Command,
        };
        let came = ui.next_menu_choice();
        if came != Some(wanted) {
            return Err(format!("{came:?} instead of {wanted:?}"));
        }
        let first = 3;
        for request in first..first + CLOSED_AT_ONCE {
            // The one before is closed, for this one opens; its closing never closes this one.
            open(hosted, ui, window, request)?;
            hosted.call(
                "system_ui.context_menu.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
        }
        #[cfg(windows)]
        {
            let next = first + CLOSED_AT_ONCE;
            a_person_chooses(hosted, ui, window, next)?;
            a_paint_asked_under_a_menu_lets_the_main_thread_rest(hosted, ui, window, next + 1)?;
        }
        // The main thread closes the window only once the menu closed let it go.
        close(client, window)
    }

    fn close(client: &WindowClient, window: WindowId) -> Result<(), String> {
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        until("the window closes", || client.window(window).is_err())
    }

    /// Fixed (format): the message of a key pressed, and the keys, by the numbers of Windows.
    #[cfg(windows)]
    const KEY: u32 = 0x0100;
    #[cfg(windows)]
    const DOWN: u32 = 0x28;
    #[cfg(windows)]
    const ENTER: u32 = 0x0D;

    /// What `script` writes, `$window` the window of the test.
    #[cfg(windows)]
    fn on_the_window(script: &str) -> Result<String, String> {
        powershell(&format!(
            "Add-Type -Namespace Test -Name User32 -MemberDefinition '\
             [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] \
             public static extern IntPtr FindWindow(string kind, string title); \
             [DllImport(\"user32.dll\")] public static extern \
             bool PostMessage(IntPtr window, uint message, IntPtr key, IntPtr from); \
             [DllImport(\"user32.dll\")] \
             public static extern bool InvalidateRect(IntPtr window, IntPtr part, bool erase);'; \
             $window = [Test.User32]::FindWindow([NullString]::Value, 'header'); \
             if ($window -eq 0) {{ exit 1 }}; {script}"
        ))
    }

    /// The keys of a person choose the first row, by the system alone: what `muda` names comes back as
    /// the choice of a person. Handed to the window: the machines of GitHub give the keys of a real
    /// keyboard to another window at times.
    #[cfg(windows)]
    fn a_person_chooses(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
        request: u64,
    ) -> Result<(), String> {
        open(hosted, ui, window, request)?;
        let pressed = on_the_window(&format!(
            "[Test.User32]::PostMessage($window, {KEY}, {DOWN}, 0) -and \
             [Test.User32]::PostMessage($window, {KEY}, {ENTER}, 0)"
        ))?;
        if pressed != "True" {
            return Err(format!("the window takes no key: {pressed}"));
        }
        until("the keys choose the first row", || {
            ui.context_menu(request) == Some(ContextMenuState::Chosen(1))
        })?;
        let wanted = MenuChoice {
            from: MenuFrom::Context(request),
            row: 1,
            origin: MenuOrigin::Person,
        };
        let came = ui.next_menu_choice();
        if came != Some(wanted) {
            return Err(format!("{came:?} instead of {wanted:?}"));
        }
        Ok(())
    }

    /// Fixed (test): the most a second of an open menu may take of the processor, in milliseconds: a
    /// loop that never rests takes the whole second.
    #[cfg(windows)]
    const MENU_CPU_MAX_MS: u32 = 500;

    /// Windows asks the window to paint while the menu is open: `winit` asks the paint again each time it
    /// cannot hand it over, and the main thread rests all the same.
    #[cfg(windows)]
    fn a_paint_asked_under_a_menu_lets_the_main_thread_rest(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
        request: u64,
    ) -> Result<(), String> {
        open(hosted, ui, window, request)?;
        let said = on_the_window(&format!(
            "if (-not [Test.User32]::InvalidateRect($window, 0, $false)) {{ exit 1 }}; \
             $test = Get-Process -Id {}; $before = $test.TotalProcessorTime; \
             Start-Sleep -Seconds 1; $test.Refresh(); \
             [int]($test.TotalProcessorTime - $before).TotalMilliseconds",
            std::process::id()
        ))?;
        let still = ui.context_menu(request);
        ui.close_context_menu(request)
            .map_err(|error| format!("{error:?}"))?;
        eprintln!("the processor in a second, a paint asked under the menu: {said} ms");
        if still != Some(ContextMenuState::Open) {
            return Err(format!("the menu did not stay open: {still:?}"));
        }
        let spent: u32 = said.parse().map_err(|_| format!("the processor: {said}"))?;
        (spent <= MENU_CPU_MAX_MS)
            .then_some(())
            .ok_or_else(|| format!("the menu took {spent} ms of the processor in a second"))
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        end_if_main_thread_stays_held(NAME);
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver = std::thread::spawn(move || drive(driven));
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, any(target_os = "macos", windows)),
    real_window::run
);
