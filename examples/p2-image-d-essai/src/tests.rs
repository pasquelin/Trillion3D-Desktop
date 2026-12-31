//! The test of the example: it runs whole into a folder of its own, and the file it wrote is read
//! back.

use super::*;
use p2_image_d_essai::{Corner, cleared_part};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{TestFolder, until_within};
use t3dd_engine::test_support::launch_arguments;
use t3dd_gpu::QueueRole;
use t3dd_gpu::conformance::{open_reference, service_point};
use t3dd_gpu::reference::ReferenceDevice;

/// Held by each test that starts the engine: one host runs at a time in a process.
static ONE_ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The turn of a test that starts the engine; a test that panicked holding it leaves it usable.
fn engine_turn() -> std::sync::MutexGuard<'static, ()> {
    ONE_ENGINE.locked()
}

/// Fixed (structure): a test pattern small enough to run fast, its two sides apart, and of more
/// than one cell of the checker each.
const SIZE: [u32; 2] = [48, 32];

/// A submission told queued, the token of its queue held as it is made, is waited for until it
/// leaves, and the test pattern is drawn (request 410): a service point of the conductor may drain the
/// queue at that instant. Fault posed: the submission queued taken for a failure, the test pattern
/// never lent.
#[test]
fn a_submission_told_queued_is_waited_for() -> Outcome {
    let device = open_reference()?;
    // The background regions open at a service point.
    service_point(&device)?;
    let options = options_into(PathBuf::new())?;
    let (wait, pause) = (options.wait(), options.look_pause());
    let (told, _hear) = channel();
    let order = options.order(SIZE, FILE_FORMAT, Then::Export(String::new()), told);
    let pattern = test_pattern_in(SIZE, FILE_FORMAT);
    let reference = device
        .realization()
        .downcast_ref::<ReferenceDevice>()
        .ok_or("the device of the reference")?;
    let main = device.queues().native(QueueRole::Main);
    let queued = || {
        device
            .queue_report()
            .iter()
            .any(|queue| queue.background_pending > 0)
    };
    reference.hold_token(main, true);
    let (seen, served, drawn) = std::thread::scope(|scope| {
        let (device, pattern) = (&device, &pattern);
        // The order goes to the thread, as that of the module does.
        let drawer = scope
            .spawn(move || draw_step(device, pattern, &order).map_err(|error| error.to_string()));
        let seen = until_within(wait, pause, &mut || queued() || drawer.is_finished());
        reference.hold_token(main, false);
        let served = service_point(device);
        (seen, served, drawer.join())
    });
    assert!(seen, "the submission was queued within the wait");
    served?;
    let image = drawn.map_err(|_| "the drawing stopped on a panic")??;
    give_back(&device, image.ok_or("a background region was free")?)?;
    Ok(())
}

/// The options of a run of the test into `project`: the test pattern of `SIZE`, each other value
/// at its default, but the bound of each wait, the default of `gpu.wait.max_ms`: only a hang
/// reaches it.
fn options_into(project: PathBuf) -> Outcome<Options> {
    let drawing = TestPatternSettings::default();
    let most = WatchOptions::default().wait_max_ms()?;
    Ok(Options {
        project,
        file: DEFAULT_FILE.to_owned(),
        size: SIZE,
        wait_ms: u64::from(most),
        lease_attempts: DEFAULT_LEASE_ATTEMPTS,
        look_pause_ms: u64::from(drawing.look_pause_ms),
        prepare_warn_ms: None,
        backend: BackendChoice::Reference,
        window: None,
    })
}

/// A project of a test in a folder of its own named `name`, removed whatever ends the test: the
/// folder, the project in it, the options of a run into it (`options_into`) and the arguments of
/// its launch.
fn test_project(name: &str) -> Outcome<(TestFolder, PathBuf, Options, Vec<String>)> {
    let folder = TestFolder::new(name);
    let project = folder.path().join("project");
    let options = options_into(project.clone())?;
    let arguments = launch_arguments(folder.path(), &project, &[]);
    Ok((folder, project, options, arguments))
}

/// The engine of the example run on a thread of its own, launched with `launch`, the order
/// of the test pattern of `SIZE` told to `told`, which lends it until the sender given back is
/// sent to or dropped: that sender, and the thread of the engine.
fn engine_lending(
    options: &Options,
    launch: Vec<String>,
    told: Sender<Told>,
) -> (Sender<()>, std::thread::JoinHandle<Result<(), String>>) {
    let (done, back) = channel();
    let order = options.order(
        SIZE,
        FILE_FORMAT,
        Then::Lend(back, Some(done.clone())),
        told,
    );
    let arguments = options.engine_arguments(launch);
    let engine = std::thread::spawn(move || run_engine(arguments, MODULES, order));
    (done, engine)
}

/// Fixed (format): `CLEAR_COLOUR` as `rgba8_unorm` writes it.
const CLEARED_TEXEL: [u8; 4] = [0, 0, 0, u8::MAX];

/// The texels the file holds: the test pattern of `size`, its middle part cleared.
fn expected(size: Extent) -> Vec<u8> {
    let mut texels = test_pattern_in(size, TextureFormat::Rgba8Unorm);
    let (Corner { x: left, y: top }, [width, height]) = cleared_part(size);
    for y in top..top + height {
        for x in left..left + width {
            let at = usize::try_from(u64::from(y * size[0] + x) * FILE_FORMAT.texel_bytes())
                .unwrap_or(usize::MAX);
            if let Some(texel) = texels.get_mut(at..at + CLEARED_TEXEL.len()) {
                texel.copy_from_slice(&CLEARED_TEXEL);
            }
        }
    }
    texels
}

#[test]
fn the_example_writes_its_test_pattern() -> Outcome {
    let _turn = engine_turn();
    // Removed whatever ends the test; nothing of the person running it is read or written.
    let (_folder, project, options, launch) = test_project("p2-image-d-essai-project")?;
    let report = run(&options, launch, MODULES);
    let file = std::fs::read(project.join(DEFAULT_FILE));
    let report = report?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(file?)).read_info()?;
    let mut image = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let frame = reader.next_frame(&mut image)?;
    image.truncate(frame.buffer_size());
    assert_eq!((frame.width, frame.height), (SIZE[0], SIZE[1]));
    assert!(image == expected(SIZE), "the file holds the test pattern");
    // After the stop of the engine, the reference to the device the module held no longer
    // upgrades.
    assert!(report.closed_after_stop);
    Ok(())
}

/// The backend of the reference without its adapter: the module `gpu` over it stays blocked.
fn lists_no_adapter(
    _: &t3dd_gpu::BackendOptions,
) -> Result<Box<dyn t3dd_gpu::GpuBackend>, t3dd_gpu::GpuError> {
    Ok(Box::new(t3dd_gpu::reference::ReferenceBackend::new(
        Vec::new(),
    )))
}

/// The module `gpu` over a reference that lists no adapter.
static GPU_WITHOUT_ADAPTER: t3dd_gpu::GpuModule = t3dd_gpu::GpuModule::new(
    &[],
    Some(t3dd_gpu::Realization {
        backend: BackendChoice::Reference,
        make: lists_no_adapter,
    }),
);

/// Its entry in the list of the test.
static GPU_WITHOUT_ADAPTER_ENTRY: PresentModule = PresentModule {
    module: &GPU_WITHOUT_ADAPTER,
    ..GPU
};

/// The modules of the test, the module `gpu` without an adapter.
static WITHOUT_ADAPTER: &[&PresentModule] = &[&GPU_WITHOUT_ADAPTER_ENTRY, &DRAWING_ENTRY];

/// Fixed (structure): the wait of the test without an adapter, short: the module gives up at
/// its end.
const BLOCKED_WAIT_MS: u64 = 200;

/// A module `gpu` blocked without an adapter: the module of the example is served all the same,
/// says that no device opened within the wait, and stops the engine; the run ends on that error.
/// Fault posed: the module of the example requiring `gpu`, never served, nothing said and the
/// engine left running until something else ends it (seen failing, after 85 seconds).
#[test]
fn a_module_gpu_without_an_adapter_stops_the_example() -> Outcome {
    let _turn = engine_turn();
    let (_folder, _, options, launch) = test_project("p2-image-d-essai-blocked")?;
    let options = Options {
        wait_ms: BLOCKED_WAIT_MS,
        ..options
    };
    let ran = run(&options, launch, WITHOUT_ADAPTER);
    let said = ran.err().map(|error| error.to_string());
    assert_eq!(
        said.as_deref(),
        Some("the module gpu opened no device within the wait")
    );
    Ok(())
}

/// The modules of the example as `module.list` gives them, in the order of the start, its answer
/// written in JSON.
fn module_list(registry: &Registry) -> Outcome<String> {
    let mut source = caller(registry).ok_or("no number of source is left for the test")?;
    match registry.call(&mut source, CallRequest::json("module.list", "{}")) {
        CallTicket::Ready(envelope) => Ok(envelope.to_json(registry)),
        CallTicket::Queued(_) => Err("module.list answers at once".into()),
    }
}

/// The module of the example starts after `gpu`, so it stops before it, whoever asks the stop:
/// it may hold the device until its stop. Both requiring nothing, the order goes by name.
/// Fault posed: the module named `drawing`, before `gpu` by its name, stopped after it, the
/// device closed under the texture it held.
#[test]
fn the_module_of_the_example_stops_before_gpu() -> Outcome {
    let _turn = engine_turn();
    let (_folder, _, options, launch) = test_project("p2-image-d-essai-order")?;
    let (told, hear) = channel();
    let (done, engine) = engine_lending(&options, launch, told);
    let listed = match hear.recv_timeout(options.wait()) {
        Ok(Told::Commands(registry)) => module_list(&registry),
        _ => Err("the module of the example gave no registry".into()),
    };
    // Whatever was listed, the test pattern is given back and the engine stopped.
    let _ = done.send(());
    let ran = engine
        .join()
        .map_err(|_| "the thread of the engine stopped on a panic")?;
    let listed = listed?;
    ran?;
    let at = |name: &str| listed.find(&format!("\"{name}\""));
    let (gpu, example) = (at(t3dd_gpu::MODULE_NAME.0), at(MODULE_NAME));
    assert!(
        gpu.is_some() && example.is_some() && gpu < example,
        "gpu listed before the module of the example: {listed}"
    );
    Ok(())
}

/// A stop asked from outside (`engine.stop` from a terminal or from MCP) while the test pattern
/// is lent: the module stops and wakes its thread, never waiting for it (a stop never waits),
/// then `gpu` stops at once. The texture is given back all the same, nothing failed, and the
/// device closes once the thread let it go. Fault posed: the device reached again by its weak
/// reference to give the texture back, closed by then, the end said in error (seen failing 13
/// times in 15).
#[test]
fn a_stop_from_outside_while_lent_gives_the_texture_back() -> Outcome {
    let _turn = engine_turn();
    let (_folder, _, options, launch) = test_project("p2-image-d-essai-outside-stop")?;
    let (told, hear) = channel();
    // Kept until the engine ended: only the stop of the module wakes the thread that lends.
    let (done, engine) = engine_lending(&options, launch, told);
    let mut registry = None;
    let mut lent = false;
    let mut failure = None;
    while !lent {
        match hear.recv_timeout(options.wait()) {
            Ok(Told::Commands(commands)) => registry = Some(commands),
            Ok(Told::Drawn(..)) => lent = true,
            Ok(Told::Failed(why)) => {
                failure = Some(why);
                break;
            }
            Ok(Told::Exported(..) | Told::Over(_)) | Err(_) => break,
        }
    }
    // The registry, the first word of the module, waited for one wait more when it did not come:
    // without it the engine cannot be stopped, and the test fails rather than wait for it.
    if registry.is_none()
        && let Ok(Told::Commands(commands)) = hear.recv_timeout(options.wait())
    {
        registry = Some(commands);
    }
    let commands = registry.ok_or("the module gave no registry: the engine cannot be stopped")?;
    // Asked from outside, as a terminal would: whatever was heard, the engine stops.
    ask_stop(&commands);
    drop(commands);
    let ran = engine
        .join()
        .map_err(|_| "the thread of the engine stopped on a panic")?;
    drop(done);
    let mut over = None;
    hear_until_over(&hear, options.wait(), |word| match word {
        Told::Failed(why) => {
            failure.get_or_insert(why);
        }
        Told::Over(device) => over = Some(device),
        Told::Drawn(..) | Told::Exported(..) | Told::Commands(_) => {}
    });
    ran?;
    // The failure first: it says why nothing was lent.
    assert_eq!(failure, None, "nothing failed");
    assert!(lent, "the test pattern was lent");
    let device = over.ok_or("the thread of drawing did not end")?;
    // Held by the thread a while longer, the device still closed once it let go.
    assert!(closed_within(&device, options.wait(), options.look_pause()));
    Ok(())
}

#[test]
fn a_path_is_one_string_of_the_arguments() {
    assert_eq!(json_text("captures/a.png"), "captures/a.png");
    assert_eq!(
        json_text("a\\b\"c\nd"),
        "a\\\\b\\\"c\\u000ad",
        "a backslash, a quote and a line break escaped"
    );
}

#[test]
fn the_default_folder_is_the_one_of_the_person() {
    let temporary = std::env::temp_dir();
    // Named after the person, the same at each launch: a second launch writes over the first.
    assert_eq!(
        project_of(Some("ana")),
        temporary.join(format!("{DEFAULT_PROJECT}-ana"))
    );
    assert_eq!(default_project(), default_project());
    assert!(default_project().starts_with(&temporary));
    assert_ne!(
        default_project(),
        temporary.join(format!("{DEFAULT_PROJECT}-{}", std::process::id())),
        "never a folder of the launch alone"
    );
    // Without a name it can use, the fixed name.
    let fixed = temporary.join(DEFAULT_PROJECT);
    assert_eq!(project_of(None), fixed);
    assert_eq!(project_of(Some("")), fixed);
    assert_eq!(project_of(Some("../ana")), fixed);
}

#[test]
fn the_options_are_read_and_refused_by_name() {
    let parsed = |line: &[&str]| Options::parse(line.iter().map(|word| (*word).to_owned()));
    assert_eq!(
        parsed(&["--size", "3x2", "--file", "a.png"])
            .map(|options| options.map(|options| (options.size, options.file))),
        Ok(Some(([3, 2], "a.png".to_owned())))
    );
    assert_eq!(parsed(&["--help"]), Ok(None));
    // By default, the folder of the person in the temporary folder of the system, never the
    // repository; each value of the behaviour of the example at its default, the size, the wait
    // and the pause those the declaration of the settings of a drawing gives.
    let drawing = TestPatternSettings::default();
    assert_eq!(
        parsed(&[]).map(|options| options.map(|o| (
            o.project,
            o.size,
            o.wait_ms,
            o.lease_attempts,
            o.look_pause_ms,
            o.prepare_warn_ms
        ))),
        Ok(Some((
            default_project(),
            [drawing.headless_width, drawing.headless_height],
            u64::from(drawing.wait_ms),
            DEFAULT_LEASE_ATTEMPTS,
            u64::from(drawing.look_pause_ms),
            None
        )))
    );
    assert!(parsed(&["--size", "0x2"]).is_err());
    assert!(parsed(&["--wait-ms"]).is_err());
    // A wait the device would refuse is refused here, before any work.
    let most = WatchOptions::default().wait_max_ms().unwrap_or(0);
    let past = (u64::from(most) + 1).to_string();
    assert_eq!(
        parsed(&["--wait-ms", &most.to_string()]).map(|options| options.map(|o| o.wait_ms)),
        Ok(Some(u64::from(most)))
    );
    assert!(parsed(&["--wait-ms", &past]).is_err());
    assert!(parsed(&["--colour", "red"]).is_err());
    // The values of the behaviour of the example, each an option.
    assert_eq!(
        parsed(&[
            "--lease-attempts",
            "3",
            "--look-pause-ms",
            "2",
            "--prepare-warn-ms",
            "250"
        ])
        .map(|options| options.map(|o| (
            o.lease_attempts,
            o.look_pause_ms,
            o.prepare_warn_ms
        ))),
        Ok(Some((3, 2, Some(250))))
    );
    assert!(parsed(&["--lease-attempts", "many"]).is_err());
    // Zero is refused by name: no region asked, or a core turned during the waits.
    let refused = |option: &str| {
        parsed(&[option, "0"])
            .err()
            .is_some_and(|text| text.starts_with(option))
    };
    assert!(refused("--lease-attempts"));
    assert!(refused("--look-pause-ms"));
    // The bounds of `engine.module_prepare_warn_ms`, read from their declaration.
    assert!(refused("--prepare-warn-ms"));
    let past = (PREPARE_WARN_MS_HIGHEST + 1).to_string();
    assert!(
        parsed(&["--prepare-warn-ms", &past])
            .err()
            .is_some_and(|text| text.starts_with("--prepare-warn-ms"))
    );
    assert_eq!(
        parsed(&["--prepare-warn-ms", &PREPARE_WARN_MS_HIGHEST.to_string()])
            .map(|options| options.and_then(|o| o.prepare_warn_ms)),
        Ok(Some(PREPARE_WARN_MS_HIGHEST))
    );
}

/// A window is asked under Metal only, its making small and how long it stays small with a window
/// only, and how long it stays small with its making small only; the backend is read by its name.
/// Faults posed, seen failing: `--window` taken under the reference; `--minimized-ms` taken without
/// a window, ignored; `--minimized-ms` taken without `--minimize-at-ms`, ignored.
#[test]
fn a_window_is_asked_under_metal() {
    let parsed = |line: &[&str]| Options::parse(line.iter().map(|word| (*word).to_owned()));
    assert_eq!(
        parsed(&[
            "--backend",
            "metal",
            "--window",
            "3000",
            "--minimize-at-ms",
            "1000"
        ])
        .map(|options| options.and_then(|options| options.window)),
        Ok(Some(WindowRun {
            shown_ms: 3000,
            minimize_at_ms: Some(1000),
            minimized_ms: DEFAULT_MINIMIZED_MS,
            fallback_rate_hz: DEFAULT_FALLBACK_RATE_HZ,
        }))
    );
    assert_eq!(
        parsed(&[
            "--backend",
            "metal",
            "--window",
            "3000",
            "--fallback-rate-hz",
            "120"
        ])
        .map(|options| options
            .and_then(|options| options.window)
            .map(|run| run.fallback_rate_hz)),
        Ok(Some(120))
    );
    assert!(
        parsed(&["--fallback-rate-hz", "120"]).is_err(),
        "a fallback rate without a window"
    );
    assert!(
        parsed(&[
            "--backend",
            "metal",
            "--window",
            "3000",
            "--fallback-rate-hz",
            "0"
        ])
        .is_err(),
        "a rate of zero"
    );
    assert!(
        parsed(&["--window", "3000"]).is_err(),
        "a window needs Metal"
    );
    assert!(
        parsed(&["--minimize-at-ms", "10"]).is_err(),
        "made small without a window"
    );
    assert!(
        parsed(&["--minimized-ms", "10"]).is_err(),
        "kept small without a window"
    );
    assert_eq!(
        parsed(&[
            "--backend",
            "metal",
            "--window",
            "3000",
            "--minimized-ms",
            "10"
        ]),
        Err("--minimized-ms takes --minimize-at-ms".to_owned()),
        "kept small without being made small"
    );
    assert!(parsed(&["--backend", "vulkan"]).is_err());
}

/// What the command line asks of the engine is given it as its settings: the backend of `gpu`, a
/// device off screen, and the preparation said slow past `--prepare-warn-ms` when it is given,
/// after the arguments of the launch. Fault posed: the backend left out, seen failing.
#[test]
fn the_engine_is_given_what_it_reads() {
    let parsed = |line: &[&str]| {
        Options::parse(line.iter().map(|word| (*word).to_owned()))
            .ok()
            .flatten()
            .map(|options| options.engine_arguments(vec!["--project".to_owned(), "p".to_owned()]))
    };
    assert_eq!(
        parsed(&["--backend", "metal", "--prepare-warn-ms", "250"]),
        Some(
            [
                "--project",
                "p",
                "--set",
                "gpu.backend=metal",
                "--set",
                "gpu.headless=offscreen",
                "--set",
                "engine.module_prepare_warn_ms=250"
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
    assert_eq!(
        parsed(&[]),
        Some(
            [
                "--project",
                "p",
                "--set",
                "gpu.backend=reference",
                "--set",
                "gpu.headless=offscreen"
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
}
