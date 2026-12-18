//! The settings of the bench: each one a variable with a default and its bounds, but the head,
//! which a run must name; read and checked before the lock and the build (README.md,
//! « Réglages »). The machine side's own settings are `bench-runner`'s.

use crate::fields;
use bench_runner::pair::{self, Counts, PairSettings, Session};
use bench_runner::{Stop, bounded_whole_setting, known_names_in, setting_text, whole_setting};
use serde_json::json;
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
pub(crate) const PARTS: &str = "T3DD_GPU_COPIES_PARTS";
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
pub const WARMUP_LOTS: &str = "T3DD_GPU_COPIES_WARMUP_LOTS";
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
/// The shapes, in the order a launch plays them, each with its path: the names of the measured
/// program (`timed/src/encode.rs`, `timed/src/surface.rs`).
pub const SHAPE_PATHS: &[(&str, &str)] = &[
    (fields::BUFFER, fields::BUFFER_ENCODE),
    (fields::ROWS, fields::ROWS_ENCODE),
    (fields::SURFACE, fields::SURFACE_TURN),
];
/// The shapes whose path reads the encoding of a band: their values are per image, and the
/// result adds them per command.
pub const ENCODING_SHAPES: &[&str] = &[fields::BUFFER, fields::ROWS];

/// Setting default (bench.gpu_copies.bands): the bands of an image, 8: each its own pass of
/// copies, as the bands of the image the design names (« N copies par bande », docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/
/// amendment 34, line 1 (f)).
pub const DEFAULT_BANDS: u64 = 8;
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
/// Setting default (bench.gpu_copies.copy_bytes): the bytes of one copy of buffer, 256: a small
/// copy, whose cost on the card stays far under its encoding.
pub const DEFAULT_COPY_BYTES: u64 = 256;
/// Setting bound (bench.gpu_copies.copy_bytes): one word at least, four bytes; a copy holds
/// whole words (`bench_runner::WORD_BYTES`, which a test of `bench/timed-gpu` holds equal
/// to `FILL_ALIGN` of `t3dd_gpu`).
pub const LEAST_COPY_BYTES: u64 = bench_runner::WORD_BYTES;
/// Setting default (bench.gpu_copies.row_texels): the texels of one row copied, 64 (256 bytes of
/// `Rgba8Unorm`), the size of a copy of buffer.
pub const DEFAULT_ROW_TEXELS: u64 = 64;
/// Setting bound (bench.gpu_copies.row_texels): one texel at least.
pub const LEAST_ROW_TEXELS: u64 = 1;
/// Setting default (bench.gpu_copies.images): R, the images of a lot, 16: the value of a lot is
/// the mean of 16 images, so that the spread of one image to the next is divided down before the
/// lots are compared.
pub const DEFAULT_IMAGES: u64 = 16;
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
/// Setting default (bench.gpu_copies.warmup_lots): the lots played first and set aside, for each
/// shape of each launch, 20: a tenth of the lots kept; the objects, the reserves, the caches and
/// the display link are warm well before.
pub const DEFAULT_WARMUP_LOTS: u64 = 20;
/// Setting default (bench.gpu_copies.wait_limit_ms): the most the wait for the value of an image
/// or of a preparation lasts, 10 s: far past what the card takes for a few hundred small copies;
/// past it, the launch stops, never hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;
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

/// The settings, as read: those the frame uses, and the commands of an image.
pub struct Settings {
    /// What the frame uses.
    pub common: PairSettings,
    /// The commands of an image of an encoding shape: the bands times the copies.
    pub commands_per_image: u64,
}

/// The paths of `shapes`, in the order of the measured program.
fn paths_of(shapes: &[String]) -> Vec<String> {
    SHAPE_PATHS
        .iter()
        .filter(|(shape, _)| shapes.iter().any(|s| s == shape))
        .map(|(_, path)| (*path).to_owned())
        .collect()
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

/// Refuses bytes of a copy that are not whole words.
fn whole_words(bytes: u64) -> Result<u64, Stop> {
    if !bytes.is_multiple_of(bench_runner::WORD_BYTES) {
        return Err(Stop::Usage(format!(
            "{COPY_BYTES} ({bytes}) must be a multiple of {}: a copy of buffer holds \
             whole words",
            bench_runner::WORD_BYTES
        )));
    }
    Ok(bytes)
}

/// Every setting of the bench, its default when unset; a trial lowers the least counts of a
/// measure.
pub fn read(root: &Path, trial: bool) -> Result<Settings, Stop> {
    let session = Session::open(&FRAME, root)?;

    let names: Vec<&str> = SHAPE_PATHS.iter().map(|(shape, _)| *shape).collect();
    // In the order of the measured program, each once.
    let shapes: Vec<String> = known_names_in(&setting_text, SHAPES, &names)?
        .into_iter()
        .map(str::to_owned)
        .collect();
    let bands = bounded_whole_setting(BANDS, DEFAULT_BANDS, pair::LEAST_BANDS, MOST_COUNT)?;
    let copies = bounded_whole_setting(COPIES, DEFAULT_COPIES, LEAST_COPIES, MOST_COUNT)?;
    rows_fit(bands, copies)?;
    let parts = whole_setting(PARTS, DEFAULT_PARTS, pair::LEAST_PARTS)?;
    pair::parts_fit((BANDS, bands), (PARTS, parts))?;
    let copy_bytes = whole_words(bounded_whole_setting(
        COPY_BYTES,
        DEFAULT_COPY_BYTES,
        LEAST_COPY_BYTES,
        MOST_COUNT,
    )?)?;
    bytes_fit(copy_bytes, bands, copies)?;
    let row_texels =
        bounded_whole_setting(ROW_TEXELS, DEFAULT_ROW_TEXELS, LEAST_ROW_TEXELS, MOST_COUNT)?;
    let images = whole_setting(IMAGES, DEFAULT_IMAGES, pair::LEAST_IMAGES)?;
    let turns = whole_setting(TURNS, DEFAULT_TURNS, LEAST_TURNS)?;
    let counts = Counts::read(&FRAME, (DEFAULT_LOTS, DEFAULT_WARMUP_LOTS), trial)?;
    let wait_limit_ms = whole_setting(
        WAIT_LIMIT_MS,
        DEFAULT_WAIT_LIMIT_MS,
        pair::LEAST_WAIT_LIMIT_MS,
    )?;
    let side = bounded_whole_setting(SIDE, DEFAULT_SIDE, LEAST_SIDE, MOST_COUNT)?;
    let rate_hz = bounded_whole_setting(RATE_HZ, DEFAULT_RATE_HZ, LEAST_RATE_HZ, MOST_RATE_HZ)?;
    let link_latency = bounded_whole_setting(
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
    let most_link_calls = bounded_whole_setting(
        MOST_LINK_CALLS,
        DEFAULT_MOST_LINK_CALLS,
        LEAST_MOST_LINK_CALLS,
        MOST_MOST_LINK_CALLS,
    )?;
    let control_named = setting_text(CONTROL)?;
    // The settings written after the counts, each by its key, its variable, its value and its
    // default: one list for the parameters, the variables and the defaults, in their order.
    let after_counts = [
        (
            fields::WAIT_LIMIT_MS,
            WAIT_LIMIT_MS,
            wait_limit_ms,
            DEFAULT_WAIT_LIMIT_MS,
        ),
        (fields::SIDE, SIDE, side, DEFAULT_SIDE),
        (fields::RATE_HZ, RATE_HZ, rate_hz, DEFAULT_RATE_HZ),
        (
            fields::LINK_LATENCY,
            LINK_LATENCY,
            link_latency,
            DEFAULT_LINK_LATENCY,
        ),
        (
            fields::UPDATE_LIMIT_MS,
            UPDATE_LIMIT_MS,
            update_limit_ms,
            DEFAULT_UPDATE_LIMIT_MS,
        ),
        (
            fields::MOST_LINK_CALLS,
            MOST_LINK_CALLS,
            most_link_calls,
            DEFAULT_MOST_LINK_CALLS,
        ),
    ];

    let same_crate = session.same_crate();
    let mut differing = pair::differing(&[
        (fields::BANDS, bands, DEFAULT_BANDS),
        (fields::COPIES, copies, DEFAULT_COPIES),
        (fields::PARTS, parts, DEFAULT_PARTS),
        ("bytes", copy_bytes, DEFAULT_COPY_BYTES),
        ("texels", row_texels, DEFAULT_ROW_TEXELS),
        ("images", images, DEFAULT_IMAGES),
        (fields::TURNS, turns, DEFAULT_TURNS),
    ]);
    differing.extend(pair::differing(&counts.differing()));
    differing.extend(pair::differing(&[
        (fields::SIDE, side, DEFAULT_SIDE),
        ("hz", rate_hz, DEFAULT_RATE_HZ),
        ("latency", link_latency, DEFAULT_LINK_LATENCY),
        ("linkcalls", most_link_calls, DEFAULT_MOST_LINK_CALLS),
    ]));
    let variant = pair::variant_parts(shapes.len() == names.len(), &shapes, &differing, same_crate);
    let mut params = json!({
        fields::SHAPES: shapes,
        fields::BANDS: bands,
        fields::COPIES: copies,
        fields::PARTS: parts,
        fields::COPY_BYTES: copy_bytes,
        fields::ROW_TEXELS: row_texels,
        "images": images,
        fields::TURNS: turns,
    });
    counts.write_params(&mut params);
    for (key, _, value, _) in after_counts {
        params[key] = json!(value);
    }
    // Every setting of the bench by its variable, as in force: what a control of the session
    // must share with its measure, but the reference and the control's file.
    let mut by_variable = session.by_variable(&FRAME, control_named.as_deref());
    for (variable, value) in [
        (SHAPES, json!(shapes.join(bench_runner::LIST_SEPARATOR))),
        (BANDS, json!(bands)),
        (COPIES, json!(copies)),
        (PARTS, json!(parts)),
        (COPY_BYTES, json!(copy_bytes)),
        (ROW_TEXELS, json!(row_texels)),
        (IMAGES, json!(images)),
        (TURNS, json!(turns)),
    ] {
        by_variable[variable] = value;
    }
    counts.write_by_variable(&FRAME, &mut by_variable);
    for (_, variable, value, _) in after_counts {
        by_variable[variable] = json!(value);
    }
    let control = session.control(&FRAME, control_named.as_deref(), &by_variable)?;
    let mut written = session.written(&FRAME, &control, &by_variable, counts.executions);
    written["params"] = params.clone();
    let mut defaults = json!({
        "mainline": pair::DEFAULT_MAINLINE,
        fields::SHAPES: names,
        fields::BANDS: DEFAULT_BANDS,
        fields::COPIES: DEFAULT_COPIES,
        fields::PARTS: DEFAULT_PARTS,
        fields::COPY_BYTES: DEFAULT_COPY_BYTES,
        fields::ROW_TEXELS: DEFAULT_ROW_TEXELS,
        "images": DEFAULT_IMAGES,
        fields::TURNS: DEFAULT_TURNS,
    });
    counts.write_defaults(&mut defaults);
    for (key, _, _, default) in after_counts {
        defaults[key] = json!(default);
    }
    written["defaults"] = defaults;
    Ok(Settings {
        common: PairSettings {
            session,
            executions: counts.executions,
            paths: paths_of(&shapes),
            params,
            control,
            variant,
            written,
        },
        commands_per_image: bands.saturating_mul(copies),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of buffer holds whole words; a bound past its most is refused.
    #[test]
    fn copies_of_part_of_a_word_and_settings_past_their_most_are_refused() {
        assert!(whole_words(256).is_ok());
        assert!(matches!(whole_words(6), Err(Stop::Usage(_))));
        assert!(rows_fit(8, 64).is_ok());
        assert!(rows_fit(1, MOST_COUNT).is_ok());
        assert!(matches!(rows_fit(2, MOST_COUNT), Err(Stop::Usage(_))));
        assert!(matches!(rows_fit(u64::MAX, 2), Err(Stop::Usage(_))));
        assert!(bytes_fit(256, 8, 64).is_ok());
        assert!(matches!(
            bytes_fit(MOST_COUNT, MOST_COUNT, MOST_COUNT),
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
