//! The test of the example: it runs whole into a folder of its own, and the file it wrote is read
//! back.

use super::*;
use p2_image_d_essai::{Corner, TEXEL_BYTES, cleared_part};
use t3dd_tasks::{Family, ThreadKind};
use t3dd_topology::ThreadClass;

/// Fixed (structure): a test pattern small enough to run fast, its two sides apart, and of more
/// than one cell of the checker each.
const SIZE: [u32; 2] = [48, 32];

/// Fixed (structure): the bound of each wait of the test, the default of `gpu.wait.max_ms`: only
/// a hang reaches it.
const TEST_WAIT_MS: u64 = 10_000;

/// Fixed (format): `CLEAR_COLOUR` as `rgba8_unorm` writes it.
const CLEARED_TEXEL: [u8; 4] = [0, 0, 0, u8::MAX];

/// The texels the file holds: the test pattern of `size`, its middle part cleared.
fn expected(size: Extent) -> Vec<u8> {
    let mut texels = test_pattern_in(size, TextureFormat::Rgba8Unorm);
    let (Corner { x: left, y: top }, [width, height]) = cleared_part(size);
    for y in top..top + height {
        for x in left..left + width {
            let at = usize::try_from((y * size[0] + x) * TEXEL_BYTES).unwrap_or(usize::MAX);
            if let Some(texel) = texels.get_mut(at..at + CLEARED_TEXEL.len()) {
                texel.copy_from_slice(&CLEARED_TEXEL);
            }
        }
    }
    texels
}

#[test]
fn the_example_writes_its_test_pattern() -> Outcome {
    let project =
        std::env::temp_dir().join(format!("p2-image-d-essai-project-{}", std::process::id()));
    let options = Options {
        project: project.clone(),
        file: DEFAULT_FILE.to_owned(),
        size: SIZE,
        wait_ms: TEST_WAIT_MS,
        lease_attempts: DEFAULT_LEASE_ATTEMPTS,
        look_pause_ms: DEFAULT_LOOK_PAUSE_MS,
        prepare_warn_ms: DEFAULT_PREPARE_WARN_MS,
        backend: BackendChoice::Reference,
        window: None,
    };
    let report = run(&options);
    let file = std::fs::read(project.join(DEFAULT_FILE));
    // Nothing is left on the machine, whatever the outcome.
    let _ = std::fs::remove_dir_all(&project);
    let report = report?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(file?)).read_info()?;
    let mut image = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let frame = reader.next_frame(&mut image)?;
    image.truncate(frame.buffer_size());
    assert_eq!((frame.width, frame.height), (SIZE[0], SIZE[1]));
    assert!(image == expected(SIZE), "the file holds the test pattern");
    // The example let the device go before each service point it served, and after the stop of
    // the host the reference it took no longer upgrades.
    assert_eq!(report.most_owners_at_service, 1);
    assert!(report.closed_after_stop);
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
fn a_size_the_device_cannot_take_is_refused_before_the_pattern() {
    // A pattern of 4 × 4 texels takes 64 bytes.
    assert_eq!(size_fits([4, 4], 4, 64), Ok(()));
    assert!(size_fits([5, 1], 4, 64).is_err(), "a side past the texture");
    assert!(size_fits([4, 4], 4, 63).is_err(), "past the region");
    // Past what 64 bits count: refused, never wrapped.
    assert!(size_fits([u32::MAX, u32::MAX], u32::MAX, u64::MAX).is_err());
}

#[test]
fn the_service_of_the_example_is_never_left_idle() -> Outcome {
    let scheduler = start_scheduler(&read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES))?;
    let service: Vec<ThreadClass> = scheduler
        .thread_list()
        .iter()
        .filter(|record| record.kind == ThreadKind::Worker(Family::Service))
        .map(|record| record.requested)
        .collect();
    scheduler.stop();
    // The jobs the example waits for run there: the class of a tool, never the idle one.
    assert!(!service.is_empty(), "the scheduler has service workers");
    assert!(
        !service.contains(&ThreadClass::Idle),
        "the service workers of the example ask {service:?}"
    );
    Ok(())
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
    // repository; each value of the behaviour of the example at its default.
    assert_eq!(
        parsed(&[]).map(|options| options.map(|o| (
            o.project,
            o.lease_attempts,
            o.look_pause_ms,
            o.prepare_warn_ms
        ))),
        Ok(Some((
            default_project(),
            DEFAULT_LEASE_ATTEMPTS,
            DEFAULT_LOOK_PAUSE_MS,
            DEFAULT_PREPARE_WARN_MS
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
        Ok(Some((3, 2, 250)))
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

/// The test pattern in `bgra8_unorm` has its red and its blue in each other's place, and is the
/// same in `rgba8_unorm`. Fault posed: no swap, seen failing.
#[test]
fn the_pattern_follows_its_format() {
    let rgba = test_pattern_in(SIZE, TextureFormat::Rgba8Unorm);
    let bgra = test_pattern_in(SIZE, TextureFormat::Bgra8Unorm);
    let (texels, _) = rgba.as_chunks::<4>();
    let (swapped, _) = bgra.as_chunks::<4>();
    for (&[red, green, blue, alpha], to) in texels.iter().zip(swapped) {
        assert_eq!(&[blue, green, red, alpha], to);
    }
}

/// The textures the device holds, as `gpu.memory.status` says them.
fn textures_held(session: &mut Session) -> Outcome<u64> {
    let answer = session.call(
        "gpu.memory.status",
        "{}",
        Duration::from_millis(TEST_WAIT_MS),
    )?;
    let status: serde_json::Value = serde_json::from_str(&answer.to_json(&session.registry))?;
    status["result"]["textures"]
        .as_u64()
        .ok_or_else(|| format!("gpu.memory.status says its textures: {status}").into())
}

/// A drawing whose pass is refused after its textures are made gives them back: none is left
/// held. The refusal posed: a pattern longer than what a background region holds, which its
/// upload refuses once both textures are made. Fault posed: the textures not given back on a
/// refusal, seen failing (two textures more held).
#[test]
fn a_refused_drawing_gives_its_textures_back() -> Outcome {
    let project =
        std::env::temp_dir().join(format!("p2-image-d-essai-refused-{}", std::process::id()));
    let options = Options {
        project: project.clone(),
        file: DEFAULT_FILE.to_owned(),
        size: SIZE,
        wait_ms: TEST_WAIT_MS,
        lease_attempts: DEFAULT_LEASE_ATTEMPTS,
        look_pause_ms: DEFAULT_LOOK_PAUSE_MS,
        prepare_warn_ms: DEFAULT_PREPARE_WARN_MS,
        backend: BackendChoice::Reference,
        window: None,
    };
    let outcome = in_backup(|backup| -> Outcome<(u64, u64, bool)> {
        let mut session = Session::start(&options, backup)?;
        let before = textures_held(&mut session)?;
        let refused = {
            let device = session.device()?;
            let past_a_region = usize::try_from(device.upload_ring().region_bytes())?
                .saturating_add(usize::try_from(TEXEL_BYTES)?);
            let pattern = vec![0_u8; past_a_region];
            submit_test_pattern(&device, &pattern, (SIZE, TextureFormat::Rgba8Unorm)).is_err()
        };
        // The textures given back are freed at a service point.
        session.serve();
        session.serve();
        let after = textures_held(&mut session)?;
        session.stop();
        Ok((before, after, refused))
    });
    let _ = std::fs::remove_dir_all(&project);
    let (before, after, refused) = outcome?;
    assert!(refused, "a pattern past a region is refused");
    assert_eq!(after, before, "no texture of the refused drawing left held");
    Ok(())
}
