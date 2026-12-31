//! The tests of the programs of the test images, time 1 and 2 (`011-affichage-a-l-ecran-et-latence`,
//! A1.12): each launches a program of its own, a short script that does what the program of the
//! test image does (writes a PNG file at `--project`/`--file`) or fails as it may, and says the
//! fault it catches.

use super::*;
use crate::labels::Language;
use crate::test_kit::lock_tries;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;
use t3dd_base::test_support::{TestFolder, until_within};
use t3dd_controls::canvas::{Pixel, rgb};

/// Fixed (structure): the bound of a wait of a test for a program of a few lines of shell, on a
/// machine under load: past it, a fault.
const BOUND: Duration = Duration::from_secs(20);

/// The bytes of what a program said quoted at most: the default of its setting
/// (`editor.calibrator.said_bytes`).
fn said_bytes() -> usize {
    usize::try_from(crate::settings::CalibratorSettings::default().said_bytes).unwrap_or(usize::MAX)
}

/// Fixed (structure): the launches and stops timed by the test of the waits, an odd count whose
/// median a stall of one cannot move.
const WAIT_RUNS: usize = 5;

/// Fixed (format): the file a program of the test writes in its folder of launch once it runs.
const RUNNING: &str = "running";

/// Fixed (structure): the pause between two looks of such a wait.
const PAUSE: Duration = Duration::from_millis(5);

/// A program of the test written in `folder`, `body` its lines of shell: `$2` is the folder of the
/// project, `$4` the file, `$6` the backend, as [`Children::launch`] gives them.
fn script(folder: &Path, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);
    if let Err(error) = std::fs::write(&path, format!("#!/bin/sh\n{body}\n")) {
        panic!("the program of the test is written: {error}");
    }
    if let Err(error) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)) {
        panic!("the program of the test runs: {error}");
    }
    path
}

/// The launches of `program`, writing under `folder`, whose wakes are counted.
fn children(program: PathBuf, folder: &Path) -> (Children, Arc<std::sync::atomic::AtomicU32>) {
    let woken = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let count = Arc::clone(&woken);
    let setup = ChildSetup {
        program,
        folder: folder.join("images"),
    };
    let wake = Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    (Children::new(setup, wake), woken)
}

/// The launch `at` (view, launch) of `children` on `backend`, in a pane of the tests: never refused.
fn launch_at(children: &mut Children, at: (u32, u32), backend: BackendChoice) {
    assert_eq!(
        children.launch(at, (backend, said_bytes(), lock_tries()), pane()),
        Ok(())
    );
}

/// The launches of `program`, writing under `folder`, whose wakes are counted; the first launch
/// of the first view made, on the reference backend.
fn launched_once(program: PathBuf, folder: &Path) -> (Children, Arc<std::sync::atomic::AtomicU32>) {
    let (mut children, woken) = children(program, folder);
    launch_at(&mut children, (1, 1), BackendChoice::Reference);
    (children, woken)
}

/// A pane of 300 by 200 pixels, and the look of the editor at one pixel a point.
fn pane() -> (Look, Rect) {
    (crate::test_kit::look(1.0), Rect::new(0, 0, 300, 200))
}

/// What the launches delivered, once one came within [`BOUND`].
fn delivered(children: &mut Children) -> Vec<Delivered> {
    let mut came = Vec::new();
    let arrived = until_within(BOUND, PAUSE, &mut || {
        children.take(|one| came.push(one));
        !came.is_empty()
    });
    assert!(arrived, "a program delivers within its bound");
    came
}

/// A PNG of `width` by `height` whose pixels are all different (red the column, green the row,
/// blue and alpha fixed), written at `path`: a row shifted or two channels swapped show.
fn fixture(path: &Path, (width, height): (u32, u32)) -> Vec<u8> {
    let mut rgba = Vec::new();
    for row in 0..height {
        for column in 0..width {
            let byte = |value: u32| u8::try_from(value % 256).unwrap_or(0);
            rgba.extend([byte(column * 7 + 1), byte(row * 11 + 3), 200, 255]);
        }
    }
    let file = std::fs::File::create(path).unwrap_or_else(|error| panic!("the fixture: {error}"));
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgba));
    if let Err(error) = written {
        panic!("the fixture is written: {error}");
    }
    rgba
}

/// The fault: the image shown is not the file the program wrote (a row shifted, two channels
/// swapped). The program writes a PNG; its image comes back to the loop in a pane, and drawn at
/// its own size it lands pixel for pixel, each the colour of the file.
#[test]
fn the_test_image_shown_is_the_file_the_example_wrote() {
    let folder = TestFolder::new("calibrator-image");
    let (width, height) = (29, 17);
    let file = folder.path().join("written.png");
    let rgba = fixture(&file, (width, height));
    let body = format!("cp '{}' \"$2/$4\"", file.display());
    let program = script(folder.path(), "image", &body);
    let (mut children, woken) = launched_once(program, folder.path());
    let came = delivered(&mut children);
    assert!(woken.load(Ordering::Relaxed) >= 1, "the loop is woken");
    let [one] = came.as_slice() else {
        panic!("one image");
    };
    assert!(
        one.image.is_ok(),
        "an image: {:?}",
        one.image.as_ref().err()
    );
    assert_eq!((one.view, one.launch), (1, 1));
    // Drawn at its own size, at the corner of a canvas of its size.
    let mut shown = ImagePane::new();
    let decoded = read_image(&file).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(decoded.0, (width, height));
    assert_eq!(decoded.1, rgba, "the file read as written");
    if let Err(error) = shown.show(decoded.0, &decoded.1) {
        panic!("{error}");
    }
    let (look, text) = (crate::test_kit::look(1.0), crate::test_kit::text(1.0));
    let side = (i64::from(width), i64::from(height));
    let mut canvas = t3dd_controls::widgets::test_kit::canvas(width, height);
    shown.draw(
        &mut canvas,
        (&text, &look),
        Rect::new(0, 0, side.0, side.1),
        (t3dd_controls::icons::Icon::Picture, ""),
    );
    let pixels = canvas.pixels_of((0, 0, side.0, side.1));
    // Column by column, as the canvas gives them back.
    let rows: &[[u8; 4]] = rgba.as_chunks::<4>().0;
    let expected: Vec<Option<Pixel>> = (0..width)
        .flat_map(|column| (0..height).map(move |row| (column, row)))
        .map(|(column, row)| {
            let pixel = rows[usize::try_from(row * width + column).unwrap_or(0)];
            Some(rgb(pixel[0], pixel[1], pixel[2]))
        })
        .collect();
    assert_eq!(pixels, expected, "pixel for pixel");
    // The pane delivered holds that image: drawn the same.
    let mut delivered = t3dd_controls::widgets::test_kit::canvas(width, height);
    if let Some(Ok(mut image)) = came.into_iter().next().map(|one| one.image) {
        image.draw(
            &mut delivered,
            (&text, &look),
            Rect::new(0, 0, side.0, side.1),
            (t3dd_controls::icons::Icon::Picture, ""),
        );
    }
    assert_eq!(delivered.pixels_of((0, 0, side.0, side.1)), expected);
}

/// The fault: a program that fails leaving its pane mute, or stopping the editor. Its failure
/// comes back with the end of what it said; a program that cannot start says the way to build
/// it; the editor goes on launching.
#[test]
fn a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on() {
    let folder = TestFolder::new("calibrator-fails");
    let program = script(
        folder.path(),
        "fails",
        "echo 'the device would not open' >&2\nexit 3",
    );
    let (mut children, _) = launched_once(program, folder.path());
    let came = delivered(&mut children);
    let Some(why) = came.first().and_then(|one| one.image.as_ref().err()) else {
        panic!("the launch failed");
    };
    assert_eq!(why.what, Failed::Ended);
    assert!(why.said.contains("the device would not open"), "{why:?}");
    // Said in the language of the window, what the program said kept as it said it.
    let french = why.words(Language::French);
    assert!(
        french.starts_with("le programme s’est terminé en échec"),
        "{french}"
    );
    assert!(french.contains("the device would not open"), "{french}");
    // A program that is not there: its pane says how to build it.
    let missing = ChildSetup {
        program: folder.path().join("no-such-program"),
        folder: folder.path().join("images"),
    };
    let mut lost = Children::new(missing, Arc::new(|| {}));
    launch_at(&mut lost, (2, 1), BackendChoice::Reference);
    let refused = delivered(&mut lost)
        .first()
        .and_then(|one| one.image.as_ref().err())
        .map(|why| why.words(Language::English))
        .unwrap_or_default();
    assert!(
        refused.contains("cargo build -p p2-image-d-essai"),
        "{refused}"
    );
    // The editor goes on: another launch delivers.
    launch_at(&mut children, (3, 1), BackendChoice::Reference);
    assert_eq!(delivered(&mut children).len(), 1);
}

/// The fault: a file of a test image left on the disk. The folder of a launch is removed once its
/// image is read, and once its program is stopped while it runs; the folder of the editor's images
/// goes with the editor.
#[test]
fn closing_the_test_image_removes_its_file() {
    let folder = TestFolder::new("calibrator-files");
    let file = folder.path().join("written.png");
    fixture(&file, (4, 4));
    let body = format!("cp '{}' \"$2/$4\"\nexec sleep 30", file.display());
    let program = script(folder.path(), "slow", &body);
    let (mut children, _) = launched_once(program, folder.path());
    let launch = folder.path().join("images").join("1-1");
    let written = until_within(BOUND, PAUSE, &mut || launch.join(IMAGE_FILE).exists());
    assert!(written, "the program wrote its file");
    children.stop_where(|view| view == 1);
    let removed = until_within(BOUND, PAUSE, &mut || !launch.exists());
    assert!(removed, "the folder of a program stopped is removed");
    // Read, the file of a launch goes at once.
    let quick = script(
        folder.path(),
        "quick",
        &format!("cp '{}' \"$2/$4\"", file.display()),
    );
    let (mut children, _) = self::children(quick, folder.path());
    launch_at(&mut children, (2, 1), BackendChoice::Reference);
    delivered(&mut children);
    assert!(!folder.path().join("images").join("2-1").exists());
    let ended = children.end().wait(std::time::Instant::now() + BOUND);
    assert_eq!(ended, Ok(()));
    assert!(
        !folder.path().join("images").exists(),
        "the folder of the images goes"
    );
}

/// The disk of the folder of the images answers no more: the close waits no longer than its limit,
/// and names the folder that stays. The fault: the folder was removed on the thread that closes,
/// held for ever.
#[test]
fn a_folder_the_disk_does_not_remove_is_named_at_the_limit() {
    let folder = TestFolder::new("calibrator-silent");
    // Never told: the thread that removes is held by its disk.
    let (held, removed) = channel();
    let end = FolderEnd {
        folder: folder.path().to_path_buf(),
        removed,
    };
    let (closed, close) = channel();
    std::thread::spawn(move || {
        let _ = closed.send(end.wait(std::time::Instant::now() + Duration::from_millis(50)));
    });
    let Ok(Err(why)) = close.recv_timeout(BOUND) else {
        panic!("the close waited for the disk");
    };
    assert!(why.contains(&folder.path().display().to_string()), "{why}");
    drop(held);
}

/// Whether the process numbered `pid` is still there (alive, or ended and not reaped).
fn there(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The fault: a program still running after the editor that launched it closed, or launched with
/// a window that would keep it running. Each program is launched to make one image and end (no
/// `--window`); the editor closing stops it, and it is gone.
#[test]
fn no_child_outlives_the_editor() {
    let folder = TestFolder::new("calibrator-outlive");
    let pid = folder.path().join("pid");
    let args = folder.path().join("args");
    // Its number written whole beside, then named: the file named is never seen empty.
    let body = format!(
        "echo \"$@\" > '{}'\necho $$ > '{pid}.part'\nmv '{pid}.part' '{pid}'\nexec sleep 30",
        args.display(),
        pid = pid.display()
    );
    let program = script(folder.path(), "long", &body);
    let (mut children, _) = children(program, folder.path());
    launch_at(&mut children, (1, 1), BackendChoice::Metal);
    let started = until_within(BOUND, PAUSE, &mut || pid.exists() && args.exists());
    assert!(started, "the program started");
    let pid = std::fs::read_to_string(&pid).unwrap_or_default();
    let pid = pid.trim();
    let said = std::fs::read_to_string(&args).unwrap_or_default();
    assert!(!said.contains("--window"), "one image, no window: {said}");
    assert!(said.contains("--backend metal"), "{said}");
    assert!(there(pid), "it runs");
    drop(children);
    let gone = until_within(BOUND, PAUSE, &mut || !there(pid));
    assert!(gone, "the program {pid} is gone with the editor");
}

/// The fault: the editor waiting on a program (its launch, its stop, the reading of its image on
/// the loop). Launching a program that takes long and stopping it return long before it would
/// end; taking an image that came reads no file and decodes nothing on the loop: it allocates
/// nothing.
#[test]
fn the_editor_never_waits_on_a_child() {
    let folder = TestFolder::new("calibrator-wait");
    // The program says it runs (a file of its own in its folder of launch), then lasts.
    let program = script(
        folder.path(),
        "long",
        &format!("echo $$ > \"$2/{RUNNING}\"\nexec sleep 30"),
    );
    let (mut children, _) = children(program, folder.path());
    // The bound: one image of the editor, at the rate it assumes of a screen that says none.
    let period = Duration::from_secs_f32(
        crate::presenter::period_at(crate::settings::PresentSettings::default().assumed_rate_hz)
            / 1000.0,
    );
    // Each time a launch and a stop of a program that runs, timed apart; the median of the
    // launches and of the stops held to an image: a machine under load that stalls one of them
    // does not fail it, an editor that waits for its program (30 s) fails every time.
    let mut launches = [Duration::ZERO; WAIT_RUNS];
    let mut stops = [Duration::ZERO; WAIT_RUNS];
    for (run, (launched, stopped)) in launches.iter_mut().zip(&mut stops).enumerate() {
        let view = u32::try_from(run).unwrap_or(u32::MAX);
        let started = std::time::Instant::now();
        launch_at(&mut children, (view, 1), BackendChoice::Reference);
        *launched = started.elapsed();
        let running = folder
            .path()
            .join("images")
            .join(format!("{view}-1"))
            .join(RUNNING);
        let ran = until_within(BOUND, PAUSE, &mut || running.exists());
        assert!(ran, "the program {view} started");
        children.take(|_| {});
        // Stopped while it runs: the lock and the kill, never a wait for its end.
        let started = std::time::Instant::now();
        children.stop_where(|stopping| stopping == view);
        *stopped = started.elapsed();
    }
    launches.sort_unstable();
    stops.sort_unstable();
    let (launched, stopped) = (launches[WAIT_RUNS / 2], stops[WAIT_RUNS / 2]);
    assert!(
        launched < period,
        "launched in {launched:?} (median of {launches:?}), more than an image ({period:?}): \
         its thread made off the loop"
    );
    assert!(
        stopped < period,
        "stopped in {stopped:?} (median of {stops:?}), more than an image ({period:?}): never \
         waited for its end"
    );
    // A large image decoded and scaled on its thread: the loop only takes the pane.
    let file = folder.path().join("large.png");
    fixture(&file, (1600, 1200));
    let quick = script(
        folder.path(),
        "large",
        &format!("cp '{}' \"$2/$4\"", file.display()),
    );
    let (mut children, _) = self::children(quick, folder.path());
    launch_at(&mut children, (2, 1), BackendChoice::Reference);
    let mut came = None;
    let arrived = until_within(BOUND, PAUSE, &mut || {
        let counted = allocation_counter::measure(|| {
            children.take(|one| came = Some(one));
        });
        assert_eq!(counted.count_total, 0, "taking what came allocates nothing");
        came.is_some()
    });
    assert!(arrived, "the image came");
    assert!(came.is_some_and(|one| one.image.is_ok()));
}

/// The fault: the test images of two backends opened in one view, or with the same backend. The
/// reference and Metal each launch their program with their own backend, side by side.
#[test]
fn the_reference_and_metal_test_images_open_side_by_side() {
    let folder = TestFolder::new("calibrator-backends");
    let said = folder.path().join("said");
    std::fs::create_dir_all(&said).unwrap_or_else(|error| panic!("{error}"));
    let body = format!("echo \"$6\" > '{}/'\"$6\"", said.display());
    let program = script(folder.path(), "backends", &body);
    let (mut children, _) = children(program, folder.path());
    let mut kept = crate::calibrator::CalibratorKept::new();
    let views = [BackendChoice::Reference, BackendChoice::Metal]
        .map(|backend| kept.open(crate::calibrator::Subject::TestImage(backend), None));
    assert_eq!(
        kept.layout(),
        t3dd_controls::widgets::PaneLayout::SideBySide
    );
    for view in kept.views() {
        let Some(backend) = view.subject.backend() else {
            panic!("a test image");
        };
        assert!(view.plays(), "{backend:?} plays here");
        launch_at(&mut children, (view.id, view.launches), backend);
    }
    assert!(views[0] != views[1]);
    let both = until_within(BOUND, PAUSE, &mut || {
        said.join("reference").exists() && said.join("metal").exists()
    });
    assert!(both, "each program got its own backend");
}

/// The fault: a PNG file cut or tampered with, whose header says sides far larger than the file
/// holds, making the thread ask the memory for them (and the editor stop when it cannot). It is
/// refused before anything is allocated for its image, saying why; so is a PNG of another kind
/// than the program writes.
#[test]
fn a_png_whose_sides_its_file_cannot_hold_is_refused() {
    let folder = TestFolder::new("calibrator-huge");
    let path = folder.path().join("huge.png");
    // A file of one pixel whose header says 60 000 by 60 000: its sides and their check rewritten.
    fixture(&path, (1, 1));
    let mut bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("the file: {error}"));
    let side = 60_000_u32.to_be_bytes();
    bytes[HEADER_SIDES..HEADER_SIDES + 4].copy_from_slice(&side);
    bytes[HEADER_SIDES + 4..HEADER_SIDES + 8].copy_from_slice(&side);
    let check = crc(&bytes[HEADER_KIND..HEADER_CHECK]).to_be_bytes();
    bytes[HEADER_CHECK..HEADER_CHECK + 4].copy_from_slice(&check);
    std::fs::write(&path, &bytes).unwrap_or_else(|error| panic!("the file: {error}"));
    let refused = read_image(&path);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.what == Failed::TooLarge),
        "{:?}",
        refused.map(|(size, _)| size)
    );
    // Another kind: grey, which the program never writes.
    let grey = folder.path().join("grey.png");
    let file = std::fs::File::create(&grey).unwrap_or_else(|error| panic!("the file: {error}"));
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 2, 2);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&[0, 1, 2, 3]));
    assert!(written.is_ok(), "the grey file is written");
    let refused = read_image(&grey);
    assert!(
        refused.is_err_and(|why| why.what == Failed::NotRgba && why.said.contains("Grayscale"))
    );
}

/// Fixed (format): where the header of a PNG file has its kind (past the eight bytes of the
/// signature and the four of its length), its sides, and its check, which covers its kind and its
/// thirteen bytes.
const HEADER_KIND: usize = 12;
/// Fixed (format): see [`HEADER_KIND`].
const HEADER_SIDES: usize = 16;
/// Fixed (format): see [`HEADER_KIND`].
const HEADER_CHECK: usize = 29;

/// The check of a chunk of a PNG file over `bytes` (CRC-32, ISO 3309), bit by bit.
fn crc(bytes: &[u8]) -> u32 {
    let mut check = u32::MAX;
    for byte in bytes {
        check ^= u32::from(*byte);
        for _ in 0..8 {
            let low = check & 1;
            check = (check >> 1) ^ (0xEDB8_8320 & low.wrapping_neg());
        }
    }
    !check
}

/// The fault: a program that ends what it says with many blank lines shows a pane that says
/// nothing of why it failed. The blanks at the end are passed over; the words before them are read,
/// within the bound of the end read.
#[test]
fn the_words_a_program_said_are_read_past_the_blanks_at_its_end() {
    let folder = TestFolder::new("calibrator-said");
    let path = folder.path().join("said.txt");
    let words = "the device is lost";
    let blanks = "\n \t".repeat(said_bytes());
    let said = format!("{}{words}{blanks}", "x".repeat(said_bytes()));
    if let Err(error) = std::fs::write(&path, said) {
        panic!("the words of the test are written: {error}");
    }
    let tail = said_tail(&path, said_bytes());
    assert!(tail.ends_with(words), "{tail:?}");
    assert!(tail.len() <= said_bytes(), "{} bytes", tail.len());
    // Blanks alone: nothing said.
    if let Err(error) = std::fs::write(&path, blanks) {
        panic!("the blanks of the test are written: {error}");
    }
    assert_eq!(said_tail(&path, said_bytes()), "");
}

/// The fault: a program that ended in failure saying nothing, quoted with a colon and nothing
/// after it; a sign of a language not its own. Its status alone; what it said after its status,
/// behind the sign of the language (a space before the colon in French).
#[test]
fn a_program_that_said_nothing_is_quoted_by_its_status_alone() {
    let alone = Failure::about(Failed::Ended, "exit status: 1", "");
    assert_eq!(
        alone.words(Language::English),
        "the program ended with a failure (exit status: 1)"
    );
    let said = Failure::about(Failed::Ended, "exit status: 1", "the device would not open");
    assert_eq!(
        said.words(Language::English),
        "the program ended with a failure (exit status: 1: the device would not open)"
    );
    assert_eq!(
        said.words(Language::French),
        "le programme s’est terminé en échec (exit status: 1 : the device would not open)"
    );
}

/// The fault: an editor killed while it made a test image left the folder of its images, a PNG and
/// a journal, in the temporary folder for ever; nothing swept it. The first launch of the next
/// editor takes the lock of its own folder, then removes the folders and locks left by editors no
/// longer alive, never those of an editor that lives; its lock goes as it closes.
#[test]
fn the_first_launch_sweeps_the_folders_dead_editors_left() {
    let folder = TestFolder::new("calibrator-sweep");
    let named = |rest: &str| folder.path().join(format!("{FOLDER_PREFIX}{rest}"));
    let make = |path: &Path| {
        if let Err(error) = std::fs::create_dir_all(path) {
            panic!("a folder of the test: {error}");
        }
        if let Err(error) = std::fs::write(path.join(IMAGE_FILE), b"left") {
            panic!("a file of the test: {error}");
        }
    };
    // An editor killed: its folder, its lock let go.
    let dead = named("101");
    make(&dead);
    let dead_lock = lock_beside(&dead);
    if let Err(error) = std::fs::write(&dead_lock, b"") {
        panic!("a lock of the test: {error}");
    }
    // An editor killed before the lock was written beside its folder: the folder alone.
    let older = named("102");
    make(&older);
    // An editor that lives: its lock held.
    let alive = named("103");
    make(&alive);
    let Ok(Some(alive_held)) = take_lock(&lock_beside(&alive), lock_tries()) else {
        panic!("the lock of the editor that lives is taken");
    };
    // An editor killed once its lock was made, its folder not: the lock alone, older than the
    // editor that sweeps. Never taken here: a program another test spawns at that moment would
    // hold it an instant more.
    let an_hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let alone = lock_beside(&named("105"));
    let aged = std::fs::File::create(&alone).and_then(|lock| lock.set_modified(an_hour_ago));
    assert!(aged.is_ok(), "a lock of the test: {aged:?}");
    // The same, held by an editor that lives.
    let alone_held = lock_beside(&named("106"));
    let Ok(Some(alone_alive)) = take_lock(&alone_held, lock_tries()) else {
        panic!("a lock of the test is taken");
    };
    assert!(alone_alive.set_modified(an_hour_ago).is_ok());
    let program = script(folder.path(), "image", "exit 1");
    let (mut children, _) = children(program, folder.path());
    // An editor at its first launch: its lock made, not taken yet, its folder not made.
    let starting_lock = lock_beside(&named("104"));
    // Dated past the opening by hand: the clock of the files of a system may lag behind the one
    // the editor reads.
    let in_an_hour = std::time::SystemTime::now() + Duration::from_secs(3600);
    let started =
        std::fs::File::create(&starting_lock).and_then(|lock| lock.set_modified(in_an_hour));
    assert!(started.is_ok(), "a lock of the test: {started:?}");
    launch_at(&mut children, (1, 1), BackendChoice::Reference);
    let _came = delivered(&mut children);
    assert!(!alone.exists(), "a lock left alone by a dead editor stays");
    assert!(
        alone_held.exists(),
        "the lock of an editor that lives is removed"
    );
    let own_lock = lock_beside(&folder.path().join("images"));
    assert!(own_lock.exists(), "the lock of its own folder is held");
    assert!(
        !dead.exists() && !dead_lock.exists(),
        "the folder of a dead editor is left"
    );
    assert!(!older.exists(), "a folder without its lock is left");
    assert!(
        alive.exists(),
        "the folder of an editor that lives is removed"
    );
    assert!(lock_beside(&alive).exists());
    assert!(
        starting_lock.exists(),
        "the lock of an editor that starts is removed"
    );
    let ended = children.end().wait(std::time::Instant::now() + BOUND);
    assert_eq!(ended, Ok(()));
    assert!(!own_lock.exists(), "its lock outlives the editor");
    drop((alive_held, alone_alive));
}

/// The fault: the first launch could not make the lock of the folder of its images, and the editor
/// kept that failure for its whole life: its folder stood without a lock, for the next editor to
/// sweep while it worked. The next launch takes the lock again, then sweeps.
#[test]
fn a_lock_not_taken_by_the_first_launch_is_taken_by_the_next() {
    let folder = TestFolder::new("calibrator-lock-again");
    let own_lock = lock_beside(&folder.path().join("images"));
    let dead = folder.path().join(format!("{FOLDER_PREFIX}101"));
    // A folder stands where the lock goes: it cannot be made.
    for made in [&own_lock, &dead] {
        if let Err(error) = std::fs::create_dir_all(made) {
            panic!("a folder of the test: {error}");
        }
    }
    let program = script(folder.path(), "image", "exit 1");
    let (mut children, _) = launched_once(program, folder.path());
    let _came = delivered(&mut children);
    assert!(dead.exists(), "swept without its lock");
    if let Err(error) = std::fs::remove_dir(&own_lock) {
        panic!("the folder in the way of the lock: {error}");
    }
    launch_at(&mut children, (1, 2), BackendChoice::Reference);
    let _came = delivered(&mut children);
    assert!(!dead.exists(), "the next launch took the lock and swept");
    assert!(own_lock.is_file(), "the lock of its own folder is held");
}

/// A taking of the lock at a path of `folder` whose check of the path answers `answers` at each
/// call, counted; answered false, the lock was removed: its file is, as a sweep does. A copy of
/// each lock taken stays held until the taking ends, as a program another test spawns at that
/// moment holds it an instant more: the lock made again is a file of its own, which no such copy
/// holds. The test fails past the bound of the takings (`editor.lock_tries_most`), so that a
/// taking without end stops there. The answer, and the calls of the check.
fn taken_with(
    folder: &TestFolder,
    answers: impl Fn(u32) -> std::io::Result<bool>,
) -> (std::io::Result<Option<std::fs::File>>, u32) {
    let lock = folder.path().join("held");
    let asked = std::cell::Cell::new(0_u32);
    let copies = Mutex::new(Vec::new());
    let taken = take_lock_by(&lock, lock_tries(), |held, path| {
        asked.set(asked.get() + 1);
        assert!(
            asked.get() <= lock_tries(),
            "the lock is taken again past the bound of its takings"
        );
        copies.locked().push(held.try_clone()?);
        let named = answers(asked.get())?;
        if !named {
            std::fs::remove_file(path)?;
        }
        Ok(named)
    });
    (taken, asked.get())
}

/// The fault (request 65): a system that could not say whether the path still named the lock taken
/// held `take_lock` in a loop without end. Its error comes back at the first taking.
#[test]
fn a_lock_whose_path_the_system_cannot_read_is_refused_at_once() {
    let folder = TestFolder::new("lock-unread");
    let (taken, asked) = taken_with(&folder, |_| {
        Err(std::io::Error::other("the disk does not answer"))
    });
    assert!(
        taken.is_err_and(|error| error.to_string() == "the disk does not answer"),
        "the error of the system is given back"
    );
    assert_eq!(asked, 1);
}

/// The fault (request 65): a lock removed under each of its takings was made and taken again
/// without end. Past the bound of its takings, the taking is refused and names the setting.
#[test]
fn a_lock_removed_under_each_taking_is_refused_past_its_bound() {
    let folder = TestFolder::new("lock-removed");
    let (taken, asked) = taken_with(&folder, |_| Ok(false));
    assert!(
        taken.is_err_and(|error| error.to_string().contains("editor.lock_tries_most")),
        "the refusal names the setting of its bound"
    );
    assert_eq!(asked, lock_tries());
}

/// A lock removed under two takings, then kept, is taken at the third: the bound stops only a
/// taking that never ends.
#[test]
fn a_lock_removed_under_a_few_takings_is_taken_after_them() {
    let folder = TestFolder::new("lock-removed-twice");
    let (taken, asked) = taken_with(&folder, |asked| Ok(asked > 2));
    assert!(matches!(taken, Ok(Some(_))), "the lock is taken: {taken:?}");
    assert_eq!(asked, 3);
}

/// A lock another program tries to remove as it is taken is, once taken, the file its path names:
/// on Unix the removal is seen and the lock taken again; on Windows the removal is refused. The
/// fault (request 77): on Windows the removal passed unseen, and the lock taken was of no place.
#[test]
fn a_lock_removed_during_its_taking_is_never_believed_held() {
    let folder = TestFolder::new("lock-removed-as-taken");
    let lock = folder.path().join("held");
    let asked = std::cell::Cell::new(0_u32);
    let taken = take_lock_by(&lock, lock_tries(), |held, path| {
        if asked.replace(asked.get() + 1) == 0 {
            // Refused or not, the path is asked next.
            let _ = std::fs::remove_file(path);
        }
        t3dd_base::still_names(held, path)
    });
    let Ok(Some(held)) = taken else {
        panic!("the lock is taken: {taken:?}");
    };
    assert!(lock.exists(), "the lock taken is of no place");
    assert!(matches!(take_lock(&lock, lock_tries()), Ok(None)), "held");
    let_go(held, &lock);
    assert!(!lock.exists(), "let go, its file is removed");
}

/// A lock that the disk does not keep (a network share without its service of locks) is told by
/// its error, its file removed when the taking made it, kept when it was there; one that another
/// program holds is none, its file kept. The fault (request 70): both were none, so a rescue copy on
/// such a disk was taken for another editor's, never told.
#[test]
fn a_disk_without_locks_is_told_from_a_lock_held() {
    let folder = TestFolder::new("lock-not-kept");
    let lock = folder.path().join("held");
    let not_kept = || {
        let unsupported = std::io::Error::from(std::io::ErrorKind::Unsupported);
        std::fs::TryLockError::Error(unsupported)
    };
    for (made, kept) in [(true, false), (false, true)] {
        assert!(std::fs::write(&lock, "").is_ok());
        let told = refused(&lock, made, not_kept());
        assert!(
            told.as_ref().is_err_and(t3dd_base::keeps_no_lock),
            "told: {told:?}"
        );
        assert_eq!(lock.exists(), kept, "made by the taking: {made}");
    }
    assert!(std::fs::write(&lock, "").is_ok());
    let held = refused(&lock, true, std::fs::TryLockError::WouldBlock);
    assert!(matches!(held, Ok(None)), "held by another: {held:?}");
    assert!(lock.exists(), "another's lock kept");
}

/// The file of a lock the system had none to give for is left, though this taking made it: another
/// editor may have taken it since, the want passed. The fault (request 80): its lock was removed
/// under it.
#[cfg(unix)]
#[test]
fn the_file_of_a_lock_wanted_for_a_moment_is_left() {
    let folder = TestFolder::new("lock-wanted");
    let lock = folder.path().join("held");
    let Ok(Some(_theirs)) = take_lock(&lock, lock_tries()) else {
        panic!("the lock is taken by the other editor");
    };
    let want = std::io::Error::from_raw_os_error(t3dd_base::NO_LOCK_ERRORS[0]);
    let told = refused(&lock, true, std::fs::TryLockError::Error(want));
    assert!(told.as_ref().is_err_and(t3dd_base::keeps_no_lock));
    assert!(lock.is_file(), "the other editor's lock stays");
}
