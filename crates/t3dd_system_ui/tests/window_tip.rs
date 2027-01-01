//! The bubble of help of the system over a real window, without the harness: it lives on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md`).
//!
//! **Run only when asked**: it opens a window, puts the pointer on it, and closes it itself. Leave the
//! mouse and the keyboard alone meanwhile. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_tip
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "window_tip";

/// What AppKit shows, and the pointer over it.
#[cfg(all(debug_assertions, target_os = "macos"))]
mod system {
    use std::sync::mpsc;

    use dispatch2::DispatchQueue;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSScreen, NSWindow};
    use objc2_core_graphics::{CGError, CGWarpMouseCursorPosition};
    use objc2_foundation::NSPoint;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    /// What `act` answers on the main thread, which the loop holds.
    fn on_main<T: Send + 'static>(
        act: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (give, given) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            if let Some(main) = MainThreadMarker::new() {
                let _heard = give.send(act(main));
            }
        });
        given
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|error| format!("the main thread: {error}"))
    }

    fn shown(main: MainThreadMarker) -> Vec<Retained<NSWindow>> {
        let mut windows = NSApplication::sharedApplication(main).windows().to_vec();
        windows.retain(|window| window.isVisible());
        windows
    }

    /// The text AppKit keeps on the view of our window, if it has one.
    fn text_kept() -> Result<Option<String>, String> {
        on_main(|main| {
            shown(main)
                .iter()
                .filter_map(|window| window.contentView()?.toolTip())
                .map(|text| text.to_string())
                .next()
        })
    }

    /// Whether AppKit shows a bubble.
    pub(crate) fn bubble() -> Result<bool, String> {
        on_main(|main| {
            shown(main).iter().any(|window| {
                let class = window.class().name().to_string_lossy();
                class.contains("ToolTip")
            })
        })
    }

    /// Whether the view keeps `words`.
    pub(crate) fn words_kept(words: Option<&str>) -> Result<(), String> {
        let kept = text_kept()?;
        if kept.as_deref() == words {
            return Ok(());
        }
        Err(format!("the view keeps {kept:?}"))
    }

    /// Puts the pointer at the middle of the window.
    pub(crate) fn puts_pointer() -> Result<(), String> {
        let put = on_main(|main| {
            // AppKit counts from the bottom of the first screen, the pointer from its top.
            let screen = NSScreen::screens(main).to_vec().first()?.frame();
            let frame = shown(main).first()?.frame();
            let middle = NSPoint::new(
                frame.origin.x + frame.size.width / 2.0,
                screen.size.height - frame.origin.y - frame.size.height / 2.0,
            );
            Some(CGWarpMouseCursorPosition(middle) == CGError::Success)
        })?;
        (put == Some(true))
            .then_some(())
            .ok_or_else(|| "the pointer was not put on the window".to_owned())
    }
}

/// What Windows shows, and the pointer over it.
#[cfg(all(debug_assertions, windows))]
mod system {
    use t3dd_win32_bridge::test_support::{Hand, bubble_shown};

    /// Whether Windows shows a bubble, with words of the test.
    pub(crate) fn bubble() -> Result<bool, String> {
        match bubble_shown() {
            Some(words) if words.starts_with("Save the level") => Ok(true),
            Some(words) => Err(format!("the bubble says {words:?}")),
            None => Ok(false),
        }
    }

    /// The words are read on the bubble itself, by [`bubble`].
    pub(crate) fn words_kept(_words: Option<&str>) -> Result<(), String> {
        Ok(())
    }

    /// Puts the pointer in the window, uncovered.
    pub(crate) fn puts_pointer() -> Result<(), String> {
        /// Fixed (test): a point well inside the window, in pixels.
        const INSIDE: [f64; 2] = [120.0, 90.0];
        let hand = Hand::over_title("header").ok_or("no window has the title of the test")?;
        hand.uncovers();
        hand.moves(INSIDE)
            .then_some(())
            .ok_or_else(|| "the pointer was not put on the window".to_owned())
    }
}

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod tried {
    use std::time::Duration;

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_math::Rect;
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId};
    use t3dd_system_ui::{SystemUi, TipState, system_ui};

    use crate::hosted::{Hosted, args, client, run_loop};
    use crate::system::{bubble, puts_pointer, words_kept};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    const WORDS: &str = "Save the level";
    /// Fixed (test): how often the words of the bubble change, well under the delay of the system.
    const WORDS_EVERY: Duration = Duration::from_millis(250);
    /// Fixed (test): how many times a bubble comes back as soon as it went. The system loses one in five
    /// of those given once.
    const COMES_BACK: usize = 15;
    /// Past every edge of the window: the pointer is on it wherever it is.
    const ALL: Rect = Rect::of([-1.0e4, -1.0e4, 3.0e4, 3.0e4]);

    fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    /// A window, the pointer put at its middle.
    fn under_the_pointer(hosted: &mut Hosted, client: &WindowClient) -> Result<WindowId, String> {
        let window = hosted.window(WindowHeader::System);
        until("the window shows", || {
            client.window(window).is_ok_and(|view| view.visible)
        })?;
        puts_pointer()?;
        Ok(window)
    }

    fn state(ui: &SystemUi) -> Option<TipState> {
        ui.tips().first().map(|tip| tip.state)
    }

    /// Asks the bubble over the whole window, and waits until the system has it.
    fn given(ui: &SystemUi, window: WindowId) -> Result<(), String> {
        ui.set_tip(window, ALL, WORDS)
            .map_err(|error| format!("{error:?}"))?;
        until("the system has the bubble", || {
            state(ui) == Some(TipState::Given)
        })?;
        words_kept(Some(WORDS))
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = under_the_pointer(&mut hosted, &client)?;
        given(&ui, window)?;
        // Words that change under the pointer (a measure said by the bubble) do not hold it back.
        let mut changes = 0;
        until("the system shows the bubble, its words changing", || {
            changes += 1;
            std::thread::sleep(WORDS_EVERY);
            let words = format!("{WORDS} {changes}");
            ui.set_tip(window, ALL, &words).is_ok() && bubble() == Ok(true)
        })?;
        eprintln!("shown after {changes} changes of its words, each {WORDS_EVERY:?}");
        eprintln!("{}", hosted.call("system_ui.tooltip.list", "{}"));

        // Its part becomes the first pixel, the pointer in the middle: the system lets the bubble go, and its
        // text. Fault seen failing: the text left on the view. Asked again as soon as it went, the pointer
        // still, it comes back each time. Fault seen failing: the text given once to AppKit.
        let corner = ",\"rect_px\":[0.0,0.0,1.0,1.0],\"text\":\"Save the level\"";
        for _ in 0..COMES_BACK {
            hosted.call("system_ui.tooltip.set", &args(window, corner));
            until("the bubble goes as its part leaves the pointer", || {
                state(&ui) == Some(TipState::Waiting)
                    && words_kept(None).is_ok()
                    && bubble() == Ok(false)
            })?;
            given(&ui, window)?;
            until("the system shows the bubble again", || bubble() == Ok(true))?;
        }

        // Shown as its window goes.
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        until("the bubble goes with its window", || {
            ui.tips().is_empty() && bubble() == Ok(false)
        })?;

        // Still held as the loop is asked to leave: it holds nothing back.
        let other = under_the_pointer(&mut hosted, &client)?;
        given(&ui, other)
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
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
    tried::run
);
