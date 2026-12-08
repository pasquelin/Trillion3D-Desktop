//! The settings of the bench: each one a variable with a default and its bounds, but the head,
//! which a run must name; read and checked before the lock and the build (README.md,
//! « Réglages »). The machine side's own settings are `bench-runner`'s.

use bench_runner::pair::{self, Control, Session};
use bench_runner::{Stop, bench_folder, given_folder, known_names_in, setting_text, whole_setting};
use serde_json::{Value, json};
use std::path::Path;

use crate::copies::FRAME;

/// The revision of the build under test (bench.gpu_copies.head): no default, a run names it.
pub const HEAD: &str = "T3DD_GPU_COPIES_HEAD";
/// The revision of the reference (bench.gpu_copies.reference).
pub const REFERENCE: &str = "T3DD_GPU_COPIES_REFERENCE";
/// The branch the reference is read from (bench.gpu_copies.mainline).
pub const MAINLINE: &str = "T3DD_GPU_COPIES_MAINLINE";
/// The folder of the copies and their builds (bench.gpu_copies.work).
pub const WORK: &str = "T3DD_GPU_COPIES_WORK";
/// The result file of the control « A against A » of the session (bench.gpu_copies.control): no
/// default; read by a measure whose two builds hold different crates
/// (`bench_runner::pair::Control`).
pub const CONTROL: &str = "T3DD_GPU_COPIES_CONTROL";
/// The shapes played (bench.gpu_copies.shapes).
const SHAPES: &str = "T3DD_GPU_COPIES_SHAPES";
/// The bands of an image (bench.gpu_copies.bands).
const BANDS: &str = "T3DD_GPU_COPIES_BANDS";
/// N, the copies of a band (bench.gpu_copies.copies).
const COPIES: &str = "T3DD_GPU_COPIES_COPIES";
/// The parts an image is encoded in (bench.gpu_copies.parts).
const PARTS: &str = "T3DD_GPU_COPIES_PARTS";
/// The bytes of one copy of buffer (bench.gpu_copies.copy_bytes).
const COPY_BYTES: &str = "T3DD_GPU_COPIES_COPY_BYTES";
/// The texels of one row copied (bench.gpu_copies.row_texels).
const ROW_TEXELS: &str = "T3DD_GPU_COPIES_ROW_TEXELS";
/// R, the images of a lot (bench.gpu_copies.images).
const IMAGES: &str = "T3DD_GPU_COPIES_IMAGES";
/// T, the turns of a lot of the surface (bench.gpu_copies.turns).
const TURNS: &str = "T3DD_GPU_COPIES_TURNS";
/// The lots kept in a launch (bench.gpu_copies.lots).
pub const LOTS: &str = "T3DD_GPU_COPIES_LOTS";
/// The lots of warm-up (bench.gpu_copies.warmup_lots).
const WARMUP_LOTS: &str = "T3DD_GPU_COPIES_WARMUP_LOTS";
/// The launches of each build (bench.gpu_copies.executions).
pub const EXECUTIONS: &str = "T3DD_GPU_COPIES_EXECUTIONS";
/// The most the wait for the value of an image lasts (bench.gpu_copies.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_GPU_COPIES_WAIT_LIMIT_MS";
/// The side of the window of the surface, in pixels (bench.gpu_copies.side).
const SIDE: &str = "T3DD_GPU_COPIES_SIDE";
/// The rate asked of the display link, in hertz (bench.gpu_copies.rate_hz).
const RATE_HZ: &str = "T3DD_GPU_COPIES_RATE_HZ";
/// The latency of the display link, in images (bench.gpu_copies.link_latency).
const LINK_LATENCY: &str = "T3DD_GPU_COPIES_LINK_LATENCY";
/// The most the wait for an update of the display link lasts (bench.gpu_copies.update_limit_ms).
const UPDATE_LIMIT_MS: &str = "T3DD_GPU_COPIES_UPDATE_LIMIT_MS";
/// The most calls of `link_update` a turn may make before its lot is refused
/// (bench.gpu_copies.most_link_calls).
const MOST_LINK_CALLS: &str = "T3DD_GPU_COPIES_MOST_LINK_CALLS";
/// The bench's own folder in the work folder.
pub const WORK_FOLDER: &str = "t3dd-gpu-encodage-copies";
/// The shapes, in the order a launch plays them, each with its path: the names of the measured
/// program (`timed/src/encode.rs`, `timed/src/surface.rs`).
pub const SHAPE_PATHS: &[(&str, &str)] = &[
    ("buffer", "buffer-encode"),
    ("rows", "rows-encode"),
    ("surface", "surface-turn"),
];
/// The shapes whose path reads the encoding of a band: their values are per image, and the
/// result adds them per command.
pub const ENCODING_SHAPES: &[&str] = &["buffer", "rows"];

/// Setting default (bench.gpu_copies.mainline): the branch the lots of the engine start from and
/// merge into. The reference is the last commit of it the head took (their merge base).
pub const DEFAULT_MAINLINE: &str = "develop";
/// Setting default (bench.gpu_copies.bands): the bands of an image, 8: each its own pass of
/// copies, as the bands of the image the design names (« N copies par bande », docs/design/gpu.md
/// amendment 34, line 1 (f)).
pub const DEFAULT_BANDS: u64 = 8;
/// Setting bound (bench.gpu_copies.bands): one band at least.
pub const LEAST_BANDS: u64 = 1;
/// Setting default (bench.gpu_copies.copies): N, the copies of a band, 64: 512 commands an
/// image, so that a reading of the parts covers tens of microseconds, far past the step of the
/// clock.
pub const DEFAULT_COPIES: u64 = 64;
/// Setting bound (bench.gpu_copies.copies): one copy at least.
pub const LEAST_COPIES: u64 = 1;
/// Setting default (bench.gpu_copies.parts): the parts an image is encoded in, 1: the encoding of
/// every command on one thread, read without the threads of a machine; a default of the bench, no
/// trait of a machine (DEC-148). A run sets its own count; the measured program refuses more busy
/// threads than the units it reads.
pub const DEFAULT_PARTS: u64 = 1;
/// Setting bound (bench.gpu_copies.parts): one part at least.
pub const LEAST_PARTS: u64 = 1;
/// Setting default (bench.gpu_copies.copy_bytes): the bytes of one copy of buffer, 256: a small
/// copy, whose cost on the card stays far under its encoding.
pub const DEFAULT_COPY_BYTES: u64 = 256;
/// Setting bound (bench.gpu_copies.copy_bytes): one word of four bytes at least; a copy holds
/// whole words (`FILL_ALIGN` of `t3dd_gpu`, which the measured program checks again).
pub const LEAST_COPY_BYTES: u64 = 4;
/// Setting default (bench.gpu_copies.row_texels): the texels of one row copied, 64 (256 bytes of
/// `Rgba8Unorm`), the size of a copy of buffer.
pub const DEFAULT_ROW_TEXELS: u64 = 64;
/// Setting bound (bench.gpu_copies.row_texels): one texel at least.
pub const LEAST_ROW_TEXELS: u64 = 1;
/// Setting default (bench.gpu_copies.images): R, the images of a lot, 16: the value of a lot is
/// the mean of 16 images, so that the spread of one image to the next is divided down before the
/// lots are compared.
pub const DEFAULT_IMAGES: u64 = 16;
/// Setting bound (bench.gpu_copies.images): one image at least in a lot.
pub const LEAST_IMAGES: u64 = 1;
/// Setting default (bench.gpu_copies.turns): T, the turns of a lot of the surface, 2: a turn
/// waits for an update of the display link, so a lot of the surface lasts T updates of the
/// screen.
pub const DEFAULT_TURNS: u64 = 2;
/// Setting bound (bench.gpu_copies.turns): one turn at least in a lot.
pub const LEAST_TURNS: u64 = 1;
/// Setting default (bench.gpu_copies.lots): the lots kept in a launch, for each path, 200: the
/// 1 % slowest of a launch, which its 99th percentile reads, hold two lots; a launch of the
/// surface lasts 400 updates of the screen.
pub const DEFAULT_LOTS: u64 = 200;
/// Setting bound (bench.gpu_copies.lots): 100 lots kept at least in a launch of a measure, a bound
/// of structure: the 99th percentile is read in each launch, and a lot at least must lie past it.
pub const LEAST_LOTS: u64 = 100;
/// Setting default (bench.gpu_copies.warmup_lots): the lots played first and set aside, for each
/// shape of each launch, 20: a tenth of the lots kept; the objects, the reserves, the caches and
/// the display link are warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 20;
/// Setting bound (bench.gpu_copies.warmup_lots): one lot at least set aside in a measure.
pub const LEAST_WARMUP_LOTS: u64 = 1;
/// Setting default (bench.gpu_copies.executions): the launches of each build, 10: the same number
/// for both, in turn; the median of several runs (rule of measure 5).
pub const DEFAULT_EXECUTIONS: u64 = 10;
/// Setting bound (bench.gpu_copies.executions): four launches at least of each build in a
/// measure, a bound of structure: the 99th percentiles of the launches are compared by their
/// median and their interquartile range, whose quartiles fall between distinct values only from
/// four of them.
pub const LEAST_EXECUTIONS: u64 = 4;
/// Setting default (bench.gpu_copies.wait_limit_ms): the most the wait for the value of an image
/// or of a preparation lasts, 10 s: far past what the card takes for a few hundred small copies;
/// past it, the launch stops, never hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;
/// Setting bound (bench.gpu_copies.wait_limit_ms): one millisecond at least.
pub const LEAST_WAIT_LIMIT_MS: u64 = 1;
/// Setting default (bench.gpu_copies.side): the side of the window of the surface, 256 pixels: a
/// window every screen shows whole; the copy of a present is the card's, its encoding does not
/// grow with the side.
pub const DEFAULT_SIDE: u64 = 256;
/// Setting bound (bench.gpu_copies.side): one pixel at least.
pub const LEAST_SIDE: u64 = 1;
/// Setting default (bench.gpu_copies.rate_hz): the rate asked of the display link, 60 Hz: one every
/// screen the engine targets gives; a faster screen is asked its own rate by a run.
pub const DEFAULT_RATE_HZ: u64 = 60;
/// Setting bound (bench.gpu_copies.rate_hz): one hertz at least.
pub const LEAST_RATE_HZ: u64 = 1;
/// Setting bound (bench.gpu_copies.rate_hz): 1000 Hz at most, past any screen made.
pub const MOST_RATE_HZ: u64 = 1000;
/// Setting bound (bench.gpu_copies.bands, copies, row_texels, side, and the rows of the texture,
/// the bands times the copies): what a count of 32 bits holds, the type of these counts in the
/// layer (`TextureDesc`, `TextureRegion`) and in the measured program; past it, refused at the
/// reading, never cut later.
pub const MOST_COUNT: u64 = u32::MAX as u64;
/// Setting default (bench.gpu_copies.link_latency): the latency of the display link, 2 images: one
/// image on the screen and one being made, as the test of the surface on the card asks
/// (`crates/t3dd_gpu_metal/tests/surface_on_main.rs`).
pub const DEFAULT_LINK_LATENCY: u64 = 2;
/// Setting bound (bench.gpu_copies.link_latency): one image at least.
pub const LEAST_LINK_LATENCY: u64 = 1;
/// Setting bound (bench.gpu_copies.link_latency): the most a latency holds, a byte of the layer
/// (`DisplayLinkDesc::latency_frames`).
pub const MOST_LINK_LATENCY: u64 = 255;
/// Setting default (bench.gpu_copies.update_limit_ms): the most the wait for an update of the
/// display link lasts, 2 s: past it, the screen is asleep, locked or the window hidden, and the
/// launch stops, never hangs.
pub const DEFAULT_UPDATE_LIMIT_MS: u64 = 2_000;
/// Setting bound (bench.gpu_copies.update_limit_ms): one millisecond at least.
pub const LEAST_UPDATE_LIMIT_MS: u64 = 1;
/// Setting default (bench.gpu_copies.most_link_calls): the most calls of `link_update` a turn may
/// make, 4: the thread of presentation is woken by the link at its update, so a turn makes one
/// call, two after a wake that came just before it; past 4, a spurious wake, and its lot is
/// refused, so that it never widens the step of every value of the path.
pub const DEFAULT_MOST_LINK_CALLS: u64 = 4;
/// Setting bound (bench.gpu_copies.most_link_calls): one call at least, the one that finds the
/// update.
pub const LEAST_MOST_LINK_CALLS: u64 = 1;
/// Setting bound (bench.gpu_copies.most_link_calls): 1 000 at most, a step of the clock times as
/// many still far under a turn of a screen.
pub const MOST_MOST_LINK_CALLS: u64 = 1_000;

/// The settings, as read.
pub struct Settings {
    /// The bench's commit, the head, the reference and the work folder.
    pub session: Session,
    /// The launches of each build.
    pub executions: u64,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// The commands of an image of an encoding shape: the bands times the copies.
    pub commands_per_image: u64,
    /// The control of the session: this run, or the one a measure read.
    pub control: Control,
    /// What each launch of the measured program is given (`--params`), but the changes of the
    /// clock, which the machine side reads.
    pub params: Value,
    /// The result file's name beyond the published one (`bench_runner::pair::variant_parts`).
    pub variant: Vec<String>,
    written: Value,
}

/// The paths of `shapes`, in the order of the measured program.
pub fn paths_of(shapes: &[String]) -> Vec<String> {
    SHAPE_PATHS
        .iter()
        .filter(|(shape, _)| shapes.iter().any(|s| s == shape))
        .map(|(_, path)| (*path).to_owned())
        .collect()
}

/// Fixed (structure): the thread of the measured program, attached to its scheduler beside the
/// parts, busy while they run.
const PROGRAM_THREADS: u64 = 1;

/// Refuses parts that do not divide the bands, or more busy threads — the parts and the thread
/// of the measured program — than the units the system lets this process run on, `units`: the
/// plan shares equal bands in as many blocks as parts only when they divide them, and a thread
/// that waits for a core measures the system (DEC-148: the units read, never assumed). The
/// measured program checks the units again on the topology it reads at each launch.
fn parts_fit(bands: u64, parts: u64, units: u64) -> Result<(), Stop> {
    if !bands.is_multiple_of(parts) {
        return Err(Stop::Usage(format!(
            "{PARTS} ({parts}) must divide {BANDS} ({bands}): the plan shares equal bands in as \
             many blocks as parts only then, which each image of the bench checks"
        )));
    }
    let busy = parts.saturating_add(PROGRAM_THREADS);
    if busy > units {
        return Err(Stop::Usage(format!(
            "{PARTS} ({parts}): {busy} busy threads (the parts and the thread of the measured \
             program) on a machine that lets this process run on {units} units; lower it"
        )));
    }
    Ok(())
}

/// Refuses a whole setting `name` past `most`.
fn at_most(name: &str, value: u64, most: u64) -> Result<u64, Stop> {
    if value > most {
        return Err(Stop::Usage(format!(
            "{name} must be at most {most}, not {value}"
        )));
    }
    Ok(value)
}

/// A whole setting `name`, its default `default` when unset, from `least` to `most`.
fn bounded_setting(name: &str, default: u64, least: u64, most: u64) -> Result<u64, Stop> {
    at_most(name, whole_setting(name, default, least)?, most)
}

/// Refuses a destination of the shape `buffer`, the bytes of a copy times the bands times the
/// copies, past what 64 bits hold: its bytes are a count of the layer (`BufferDesc::bytes`).
fn bytes_fit(copy_bytes: u64, bands: u64, copies: u64) -> Result<(), Stop> {
    match copy_bytes
        .checked_mul(bands)
        .and_then(|bytes| bytes.checked_mul(copies))
    {
        Some(_) => Ok(()),
        None => Err(Stop::Usage(format!(
            "{COPY_BYTES} × {BANDS} × {COPIES} ({copy_bytes} × {bands} × {copies}) is past 64 \
             bits: the bytes of the destination of the shape buffer"
        ))),
    }
}

/// Refuses more commands in an image, the bands times the copies, than a count of 32 bits holds:
/// they are the rows of the texture of the shape `rows`.
fn rows_fit(bands: u64, copies: u64) -> Result<(), Stop> {
    match bands.checked_mul(copies) {
        Some(rows) if rows <= MOST_COUNT => Ok(()),
        _ => Err(Stop::Usage(format!(
            "{BANDS} × {COPIES} ({bands} × {copies}) must be at most {MOST_COUNT}: the rows of \
             the texture of the shape rows"
        ))),
    }
}

/// Fixed (format): a copy of buffer holds whole words of four bytes, as `t3dd_gpu` asks
/// (`FILL_ALIGN`; the measured program checks it again on the crate it is built against).
const WORD_BYTES: u64 = 4;

/// Refuses bytes of a copy that are not whole words.
fn whole_words(bytes: u64) -> Result<u64, Stop> {
    if !bytes.is_multiple_of(WORD_BYTES) {
        return Err(Stop::Usage(format!(
            "{COPY_BYTES} ({bytes}) must be a multiple of {WORD_BYTES}: a copy of buffer holds \
             whole words"
        )));
    }
    Ok(bytes)
}

/// The units the system lets this process run on, when it says them: otherwise the check at the
/// start is passed over, the measured program checking the units again on the topology it reads
/// at each launch.
fn units() -> Option<u64> {
    std::thread::available_parallelism()
        .ok()
        .map(|n| u64::try_from(n.get()).unwrap_or(u64::MAX))
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure.
pub fn read(root: &Path, trial: bool) -> Result<Settings, Stop> {
    let (head, reference, mainline) = pair::revisions(&FRAME, root, DEFAULT_MAINLINE)?;
    let work = bench_folder(root, WORK, &given_folder(WORK)?, WORK_FOLDER)?;
    let bench_commit = pair::bench_commit(root)?;

    let names: Vec<&str> = SHAPE_PATHS.iter().map(|(shape, _)| *shape).collect();
    let given = known_names_in(&setting_text, SHAPES, &names)?;
    // In the order of the measured program, each once.
    let shapes: Vec<String> = names
        .iter()
        .filter(|name| given.iter().any(|g| g == *name))
        .map(|name| (*name).to_owned())
        .collect();
    let bands = bounded_setting(BANDS, DEFAULT_BANDS, LEAST_BANDS, MOST_COUNT)?;
    let copies = bounded_setting(COPIES, DEFAULT_COPIES, LEAST_COPIES, MOST_COUNT)?;
    rows_fit(bands, copies)?;
    let parts = whole_setting(PARTS, DEFAULT_PARTS, LEAST_PARTS)?;
    parts_fit(bands, parts, units().unwrap_or(u64::MAX))?;
    let copy_bytes = whole_words(bounded_setting(
        COPY_BYTES,
        DEFAULT_COPY_BYTES,
        LEAST_COPY_BYTES,
        MOST_COUNT,
    )?)?;
    bytes_fit(copy_bytes, bands, copies)?;
    let row_texels = bounded_setting(ROW_TEXELS, DEFAULT_ROW_TEXELS, LEAST_ROW_TEXELS, MOST_COUNT)?;
    let images = whole_setting(IMAGES, DEFAULT_IMAGES, LEAST_IMAGES)?;
    let turns = whole_setting(TURNS, DEFAULT_TURNS, LEAST_TURNS)?;
    // The lots and the launches are bounded by `enough_for_a_tail` alone, with their true bound.
    let lots = whole_setting(LOTS, DEFAULT_LOTS, pair::CHECKED_BY_THE_TAIL)?;
    let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
    let warmup_lots = whole_setting(WARMUP_LOTS, DEFAULT_WARMUP_LOTS, warmup_least)?;
    let executions = whole_setting(EXECUTIONS, DEFAULT_EXECUTIONS, pair::CHECKED_BY_THE_TAIL)?;
    pair::enough_for_a_tail(
        &FRAME,
        (lots, executions),
        (LEAST_LOTS, LEAST_EXECUTIONS),
        trial,
    )?;
    let wait_limit_ms = whole_setting(WAIT_LIMIT_MS, DEFAULT_WAIT_LIMIT_MS, LEAST_WAIT_LIMIT_MS)?;
    let side = bounded_setting(SIDE, DEFAULT_SIDE, LEAST_SIDE, MOST_COUNT)?;
    let rate_hz = bounded_setting(RATE_HZ, DEFAULT_RATE_HZ, LEAST_RATE_HZ, MOST_RATE_HZ)?;
    let link_latency = bounded_setting(
        LINK_LATENCY,
        DEFAULT_LINK_LATENCY,
        LEAST_LINK_LATENCY,
        MOST_LINK_LATENCY,
    )?;
    let update_limit_ms = whole_setting(
        UPDATE_LIMIT_MS,
        DEFAULT_UPDATE_LIMIT_MS,
        LEAST_UPDATE_LIMIT_MS,
    )?;
    let most_link_calls = bounded_setting(
        MOST_LINK_CALLS,
        DEFAULT_MOST_LINK_CALLS,
        LEAST_MOST_LINK_CALLS,
        MOST_MOST_LINK_CALLS,
    )?;
    let control_named = setting_text(CONTROL)?;

    let same_crate = head.tree == reference.tree;
    let variant = pair::variant_parts(
        shapes.len() == names.len(),
        &shapes,
        &pair::differing(&[
            ("bands", bands, DEFAULT_BANDS),
            ("copies", copies, DEFAULT_COPIES),
            ("parts", parts, DEFAULT_PARTS),
            ("bytes", copy_bytes, DEFAULT_COPY_BYTES),
            ("texels", row_texels, DEFAULT_ROW_TEXELS),
            ("images", images, DEFAULT_IMAGES),
            ("turns", turns, DEFAULT_TURNS),
            ("lots", lots, DEFAULT_LOTS),
            ("warmup", warmup_lots, DEFAULT_WARMUP_LOTS),
            ("executions", executions, DEFAULT_EXECUTIONS),
            ("side", side, DEFAULT_SIDE),
            ("hz", rate_hz, DEFAULT_RATE_HZ),
            ("latency", link_latency, DEFAULT_LINK_LATENCY),
            ("linkcalls", most_link_calls, DEFAULT_MOST_LINK_CALLS),
        ]),
        same_crate,
    );
    let params = json!({
        "shapes": shapes,
        "bands": bands,
        "copies": copies,
        "parts": parts,
        "copy_bytes": copy_bytes,
        "row_texels": row_texels,
        "images": images,
        "turns": turns,
        "lots": lots,
        "warmup_lots": warmup_lots,
        "wait_limit_ms": wait_limit_ms,
        "side": side,
        "rate_hz": rate_hz,
        "link_latency": link_latency,
        "update_limit_ms": update_limit_ms,
        "most_link_calls": most_link_calls,
    });
    // Every setting of the bench by its variable, as in force: what a control of the session
    // must share with its measure, but the reference and the control's file.
    let by_variable = json!({
        HEAD: head.commit,
        REFERENCE: reference.commit,
        MAINLINE: mainline,
        WORK: work.folder.display().to_string(),
        CONTROL: control_named,
        SHAPES: shapes.join(","),
        BANDS: bands,
        COPIES: copies,
        PARTS: parts,
        COPY_BYTES: copy_bytes,
        ROW_TEXELS: row_texels,
        IMAGES: images,
        TURNS: turns,
        LOTS: lots,
        WARMUP_LOTS: warmup_lots,
        EXECUTIONS: executions,
        WAIT_LIMIT_MS: wait_limit_ms,
        SIDE: side,
        RATE_HZ: rate_hz,
        LINK_LATENCY: link_latency,
        UPDATE_LIMIT_MS: update_limit_ms,
        MOST_LINK_CALLS: most_link_calls,
    });
    let control = pair::control::of_the_run(
        &FRAME,
        same_crate,
        control_named.as_deref(),
        &bench_commit,
        &by_variable,
    )?;
    let written = json!({
        "head": head.written(&FRAME),
        "reference": reference.written(&FRAME),
        "mainline": mainline,
        "same_crate_both_sides": same_crate,
        "control": control.written(),
        "settings_by_variable": by_variable,
        "work_folder": WORK,
        "executions_per_build": executions,
        "params": params,
        "defaults": {
            "mainline": DEFAULT_MAINLINE,
            "shapes": names,
            "bands": DEFAULT_BANDS,
            "copies": DEFAULT_COPIES,
            "parts": DEFAULT_PARTS,
            "copy_bytes": DEFAULT_COPY_BYTES,
            "row_texels": DEFAULT_ROW_TEXELS,
            "images": DEFAULT_IMAGES,
            "turns": DEFAULT_TURNS,
            "lots": DEFAULT_LOTS,
            "warmup_lots": DEFAULT_WARMUP_LOTS,
            "executions": DEFAULT_EXECUTIONS,
            "wait_limit_ms": DEFAULT_WAIT_LIMIT_MS,
            "side": DEFAULT_SIDE,
            "rate_hz": DEFAULT_RATE_HZ,
            "link_latency": DEFAULT_LINK_LATENCY,
            "update_limit_ms": DEFAULT_UPDATE_LIMIT_MS,
            "most_link_calls": DEFAULT_MOST_LINK_CALLS,
        },
    });
    Ok(Settings {
        session: Session {
            bench_commit,
            head,
            reference,
            work,
        },
        executions,
        paths: paths_of(&shapes),
        commands_per_image: bands.saturating_mul(copies),
        params,
        control,
        variant,
        written,
    })
}

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        self.written.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parts that do not divide the bands, or more busy threads than units, are refused.
    #[test]
    fn parts_that_do_not_fit_are_refused() {
        assert!(parts_fit(8, 1, 2).is_ok());
        assert!(matches!(parts_fit(8, 3, 12), Err(Stop::Usage(_))));
        assert!(matches!(parts_fit(8, 8, 8), Err(Stop::Usage(_))));
        assert!(parts_fit(8, 8, 9).is_ok());
    }

    /// A copy of buffer holds whole words; a bound past its most is refused.
    #[test]
    fn copies_of_part_of_a_word_and_settings_past_their_most_are_refused() {
        assert!(whole_words(256).is_ok());
        assert!(matches!(whole_words(6), Err(Stop::Usage(_))));
        assert!(at_most(LINK_LATENCY, MOST_LINK_LATENCY, MOST_LINK_LATENCY).is_ok());
        assert!(rows_fit(8, 64).is_ok());
        assert!(rows_fit(1, MOST_COUNT).is_ok());
        assert!(matches!(rows_fit(2, MOST_COUNT), Err(Stop::Usage(_))));
        assert!(matches!(rows_fit(u64::MAX, 2), Err(Stop::Usage(_))));
        assert!(bytes_fit(256, 8, 64).is_ok());
        assert!(matches!(
            bytes_fit(MOST_COUNT, MOST_COUNT, MOST_COUNT),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(
            at_most(LINK_LATENCY, MOST_LINK_LATENCY + 1, MOST_LINK_LATENCY),
            Err(Stop::Usage(_))
        ));
    }

    /// Each shape gives its path, in the order of the measured program, whatever the order
    /// given.
    #[test]
    fn each_shape_gives_its_path_in_order() {
        let shapes = vec!["surface".to_owned(), "buffer".to_owned()];
        assert_eq!(paths_of(&shapes), vec!["buffer-encode", "surface-turn"]);
        for shape in ENCODING_SHAPES {
            assert!(SHAPE_PATHS.iter().any(|(s, _)| s == shape), "{shape}");
        }
    }
}
