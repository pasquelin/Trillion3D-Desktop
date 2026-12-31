//! A menu of the system open over a window the engine presents on: the menu holds the main thread,
//! and the images go on (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//!
//! The facade runs a game with the modules `gpu`, `input`, `window`, `render_graph`, `present` and
//! `system_ui`: a real window, a real menu, the thread of `present` that presents.
//! A module of the test gives the output of the window the test pattern again and again, as a game
//! that draws does, and reads the images `present` counts as presented: before the menu, then while
//! it is open.
//!
//! On a Mac whose card meets the floor of the engine, the images reach the screen by Metal. On
//! another one, as the machines of the check, and under Windows, the reference backend takes them:
//! the conductor, the graph and the thread that presents are the same, but nothing reaches the
//! screen. The test says which one ran.
//!
//! **Run only when asked**: it opens a window, and a menu it closes itself. Leave the mouse and the
//! keyboard alone meanwhile. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p p2-fenetre --test menu_keeps_presenting
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../../crates/t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "an_open_menu_keeps_the_images_presented";

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod real_window {
    use std::sync::{Arc, Mutex, Weak};
    use std::time::{Duration, Instant};

    use p2_image_d_essai::{Extent, GPU, PatternSubmitted, submit_test_pattern, test_pattern_in};
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, TestFolder, until_within};
    use t3dd_base::{
        EngineError, HostKind, HostProfile, HostSet, ModuleName, NO_MODULES, NanoDuration, Nanos,
    };
    use t3dd_command::{CallRequest, CallSource, Grants, Registry};
    use t3dd_engine::test_support::launch_arguments;
    use t3dd_engine::{EngineBuilder, ExitCause, error_text};
    use t3dd_gpu::{
        BackgroundState, BackgroundSubmit, DeviceObject, GpuDevice, TextureFormat, TextureId,
        module_device,
    };
    use t3dd_math::Rect;
    use t3dd_module::{
        BuildMark, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule, PresentModule,
        RunningModule, ServiceContext,
    };
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{
        WINDOW_LOOP_NOT_ASKED, end_if_main_thread_stays_held, window_loop_tests_asked,
    };
    use t3dd_platform::{
        WindowClient, WindowHeader, WindowMode, WindowPlacement, WindowSpec, window_client,
    };
    use t3dd_present::{OutputCounters, OutputShared, PresentShared, present_outputs};
    use t3dd_system_ui::{ContextMenuState, MenuRow, SystemUi, system_ui};

    use super::NAME;

    /// Fixed (test): how long the images are counted, the menu shut and then open.
    const COUNTED_FOR: Duration = Duration::from_secs(2);
    /// Fixed (test): the longest time without an image presented, the menu open: far above a pause
    /// of a machine that others share (176 ms seen), far below the time the menu holds the main thread.
    const IMAGE_GAP_MAX: Duration = Duration::from_millis(500);
    /// Fixed (test): how often the image is given again.
    const IMAGE_EVERY: Duration = Duration::from_millis(4);
    /// Fixed (test): the longest wait for the card.
    const CARD_WAIT: NanoDuration = NanoDuration::from_millis(5_000);
    /// An instant of service already passed.
    const PASSED: Nanos = Nanos(0);

    /// The image an output shows: its texture, its size, its format.
    type Shown = (TextureId, Extent, TextureFormat);

    static INPUT: PresentModule = PresentModule::new(
        t3dd_input::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_input::MODULE,
    );
    static WINDOW: PresentModule = PresentModule::new(
        t3dd_platform::MODULE_NAME,
        &[t3dd_input::MODULE_NAME.0],
        HostSet::of(&[HostKind::Game]),
        &t3dd_platform::MODULE,
    );
    static RENDER_GRAPH: PresentModule = PresentModule::new(
        t3dd_render_graph::MODULE_NAME,
        &[t3dd_gpu::MODULE_NAME.0],
        HostSet::of(&[HostKind::Game]),
        &t3dd_render_graph::MODULE,
    );
    static PRESENT: PresentModule = PresentModule::new(
        t3dd_present::MODULE_NAME,
        &[t3dd_gpu::MODULE_NAME.0, t3dd_render_graph::MODULE_NAME.0],
        HostSet::of(&[HostKind::Game]),
        &t3dd_present::MODULE,
    );
    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[t3dd_platform::MODULE_NAME.0],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );
    static DRIVER_ENTRY: PresentModule = PresentModule::new(
        ModuleName("driver"),
        &[],
        HostSet::of(&[HostKind::Game]),
        &DRIVER,
    );
    static MODULES: [&PresentModule; 7] = [
        &GPU,
        &INPUT,
        &WINDOW,
        &RENDER_GRAPH,
        &PRESENT,
        &SYSTEM_UI,
        &DRIVER_ENTRY,
    ];

    /// How the test ended, written before the engine is asked to stop.
    static ENDED: Mutex<Option<Result<(), String>>> = Mutex::new(None);

    /// The module of the test: it takes what the other modules publish, then lets a thread of the
    /// test lead.
    struct Driver;
    static DRIVER: Driver = Driver;

    impl ModuleDefinition for Driver {
        t3dd_module::declares_nothing!();

        fn prepare(
            &self,
            context: &mut PrepareContext<'_>,
        ) -> Result<Box<dyn PreparedModule>, EngineError> {
            context.opener().request_service();
            Ok(Box::new(Driving {
                opener: context.opener().clone(),
                commands: context.shared_commands(),
                since: Instant::now(),
                led: false,
            }))
        }
    }

    struct Driving {
        opener: ModuleOpener,
        commands: Arc<Registry>,
        since: Instant,
        /// Whether the thread of the test leads, or the test ended without it.
        led: bool,
    }

    /// What the thread of the test reads and asks.
    struct Handles {
        windows: WindowClient,
        ui: SystemUi,
        present: Arc<PresentShared>,
        device: Weak<GpuDevice>,
    }

    impl PreparedModule for Driving {
        t3dd_module::installs_as_is!();
    }

    impl RunningModule for Driving {
        t3dd_module::trims_nothing!();

        fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
            if self.led {
                return;
            }
            let world = &*ctx.world;
            let commands = Arc::clone(&self.commands);
            if let (Some(windows), Some(ui), Some(present), Some(device)) = (
                window_client(world),
                system_ui(world),
                present_outputs(world),
                module_device(world),
            ) {
                self.led = true;
                let handles = Handles {
                    windows,
                    ui,
                    present,
                    device,
                };
                std::thread::spawn(move || {
                    // On a thread of its own: a panic ends the test, never leaves the engine running.
                    let led = std::thread::spawn(move || lead(&handles)).join();
                    end(
                        &commands,
                        led.unwrap_or_else(|_| Err("the thread of the test panicked".to_owned())),
                    );
                });
            } else if self.since.elapsed() > TEST_WAIT_LIMIT {
                self.led = true;
                end(
                    &commands,
                    Err("a module of the engine publishes nothing".to_owned()),
                );
            } else {
                self.opener.request_service();
            }
        }

        fn service_due(&self) -> Option<Nanos> {
            (!self.led).then_some(PASSED)
        }

        t3dd_module::stops_nothing!();
    }

    /// Keeps how the test ended, then stops the engine as a person would.
    fn end(commands: &Registry, ended: Result<(), String>) {
        // Said now: the main thread, if it stays held, never says it.
        if let Err(why) = &ended {
            eprintln!("{NAME}: {why}");
        }
        *ENDED.locked() = Some(ended);
        let mut source = CallSource::interface(u32::MAX);
        source.set_grants(Grants::interface().grant_all());
        let _ = commands.call(&mut source, CallRequest::json("engine.stop", "{}"));
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    /// The test pattern of `size` in `format`, drawn and the card past it.
    fn pattern(device: &GpuDevice, size: Extent, format: TextureFormat) -> Result<Shown, String> {
        let texels = test_pattern_in(size, format);
        let mut made = None;
        until("a region of the upload ring", || {
            made = submit_test_pattern(device, &texels, (size, format))
                .map_err(|error| error.to_string())
                .transpose();
            made.is_some()
        })?;
        let PatternSubmitted {
            image,
            cleared,
            submitted,
        } = made.ok_or("the test pattern")??;
        let mut point = None;
        until("the test pattern leaves for the card", || {
            point = match submitted {
                BackgroundSubmit::Submitted(point) => Some(point),
                BackgroundSubmit::Queued(ticket) => match device.background_state(ticket) {
                    Ok(BackgroundState::Submitted(point)) => Some(point),
                    _ => None,
                },
            };
            point.is_some()
        })?;
        device
            .wait_until(point.ok_or("a submission")?, CARD_WAIT)
            .map_err(|error| error.to_string())?;
        give_back(device, cleared)?;
        Ok((image, size, format))
    }

    fn give_back(device: &GpuDevice, texture: TextureId) -> Result<(), String> {
        device
            .destroy(DeviceObject::Texture(texture))
            .map_err(|error| error.to_string())
    }

    /// Gives `image` to the output again and again for `COUNTED_FOR`: the images presented meanwhile,
    /// and the longest time without one.
    fn presented(output: &OutputShared, image: Shown) -> (u64, Duration) {
        let count = || OutputCounters::read(&output.counters.presented);
        let (start, first) = (Instant::now(), count());
        let (mut last, mut seen, mut longest) = (start, first, Duration::ZERO);
        while start.elapsed() < COUNTED_FOR {
            output.show(Some(image));
            std::thread::sleep(IMAGE_EVERY);
            let now = count();
            if now != seen {
                longest = longest.max(last.elapsed());
                (last, seen) = (Instant::now(), now);
            }
        }
        (seen - first, longest.max(last.elapsed()))
    }

    fn lead(handles: &Handles) -> Result<(), String> {
        let Handles {
            windows,
            ui,
            present,
            device,
        } = handles;
        let window = windows
            .request_create(&WindowSpec {
                title: NAME.into(),
                // Its test pattern fits a region of the upload ring.
                size_px: Some([320, 240]),
                mode: WindowMode::Windowed,
                decorations: true,
                header: WindowHeader::System,
                ime: false,
                placement: WindowPlacement::default(),
            })
            .map_err(|error| error.to_string())?;
        let mut found = None;
        until("the window gets an output", || {
            found = present
                .outputs()
                .iter()
                .find(|record| record.window == window)
                .map(|record| Arc::clone(&record.shared))
                .and_then(|output| {
                    let (_, size) = output.output()?;
                    let format = output.output_format()?;
                    Some((output, size, format))
                });
            found.is_some()
        })?;
        let (output, size, format) = found.ok_or("an output")?;
        let device = device.upgrade().ok_or("the device closed")?;
        eprintln!("the card: {:?}", device.identity());
        let image = pattern(&device, size, format)?;

        until("a first image is presented", || {
            output.show(Some(image));
            OutputCounters::read(&output.counters.presented) > 0
        })?;
        // `present` rests while nobody can see the window: images missing then are no fault of the menu.
        let (count, gap) = presented(&output, image);
        let hidden_before = windows.window(window).is_ok_and(|view| view.occluded);
        eprintln!(
            "the menu shut: {count} images presented, the longest time without one {gap:?}, the window hidden: {hidden_before}"
        );

        let row = MenuRow {
            id: 1,
            words: "Copy".into(),
            ..MenuRow::default()
        };
        let request = ui
            .open_context_menu(
                window,
                Rect {
                    left: 80.0,
                    top: 80.0,
                    width: 0.0,
                    height: 0.0,
                },
                vec![row],
            )
            .map_err(|error| format!("{error:?}"))?;
        until("the menu opens", || {
            ui.context_menu(request) == Some(ContextMenuState::Open)
        })?;
        let (count, gap) = presented(&output, image);
        eprintln!("the menu open: {count} images presented, the longest time without one {gap:?}");
        let still = ui.context_menu(request);
        ui.close_context_menu(request)
            .map_err(|error| format!("{error:?}"))?;
        output.show(None);
        give_back(&device, image.0)?;
        if still != Some(ContextMenuState::Open) {
            return Err(format!("the menu did not stay open: {still:?}"));
        }
        if count == 0 || gap > IMAGE_GAP_MAX {
            return Err(format!(
                "the images waited for the menu: {count} presented, {gap:?} without one, the window hidden before it: {hidden_before}"
            ));
        }
        Ok(())
    }

    /// Whether a card of this machine takes the images to the screen.
    #[cfg(target_os = "macos")]
    fn reaches_the_screen() -> Result<bool, String> {
        match t3dd_gpu::conformance::auto_adapter(&t3dd_gpu_metal::REALIZATION) {
            Ok(_) => Ok(true),
            Err(t3dd_gpu::GpuError::NoUsableAdapter { .. }) => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    }

    /// No backend of the engine draws under Windows yet.
    #[cfg(windows)]
    fn reaches_the_screen() -> Result<bool, String> {
        Ok(false)
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        end_if_main_thread_stays_held(NAME);
        let backend: &[&str] = if reaches_the_screen()? {
            eprintln!("the images go to the screen, by Metal");
            &[]
        } else {
            eprintln!("no card at the floor: the images go to the reference, not to the screen");
            &["--set", "gpu.backend=reference"]
        };
        let folder = TestFolder::new(NAME);
        let arguments = launch_arguments(folder.path(), &folder.path().join("project"), backend);
        let mut engine = EngineBuilder::new(HostKind::Game, HostProfile::Development)
            .arguments(arguments)
            .modules(&MODULES, NO_MODULES, BuildMark(""))
            .start()
            .map_err(|error| error_text(&error))?;
        let run = engine.run().map_err(|error| error_text(&error))?;
        engine.stop();
        if run.cause != ExitCause::Asked {
            return Err(format!("the engine stopped by itself: {:?}", run.cause));
        }
        ENDED
            .locked()
            .take()
            .unwrap_or_else(|| Err("the test did not lead".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, any(target_os = "macos", windows)),
    real_window::run
);
