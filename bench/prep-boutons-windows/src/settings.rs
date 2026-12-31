//! The settings of the bench, each an environment variable read once before anything runs; a
//! setting not understood stops the run (exit status 2). The table is in README.md.

use crate::cases::{FORMS, PACES, SIZES};
use bench_runner::{
    Stop, known_names_in, least_samples, mode_setting, setting_text, whole_setting,
};
use serde_json::{Value, json};

/// The forms compared, among those of `cases.rs` (all by default).
const FORMS_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_FORMS";
/// The paces of present (all by default).
const PACES_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_PACES";
/// The sizes of the window (all by default).
const SIZES_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_SIZES";
/// The rounds, each running every case once.
const ROUNDS_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_ROUNDS";
/// The images kept in one run of a case.
const IMAGES_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_IMAGES";
/// The images presented first and left out.
const WARMUP_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_WARMUP_IMAGES";
/// The images looked for on the screen itself after those.
const LOOKED_FOR_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_LOOKED_FOR_IMAGES";
/// The images of the swap chain.
const BUFFERS_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_BUFFERS";
/// The images the system may hold.
const LATENCY_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_FRAME_LATENCY";
/// Whether the system may throw away an image shown (1) or keeps it (0).
const DISCARD_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_DISCARD";
/// The width of the window that does not cover the screen.
const WIDTH_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_WIDTH";
/// The height of the window that does not cover the screen.
const HEIGHT_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_HEIGHT";
/// The distance of that window from the left and the top of the screen.
const PLACE_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_PLACE";
/// The height of the header.
const HEADER_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_HEADER_HEIGHT";
/// The width of one drawn button.
const BUTTON_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_BUTTON_WIDTH";
/// The longest wait for the system.
const WAIT_VAR: &str = "T3DD_PREP_BOUTONS_WINDOWS_WAIT_LIMIT_MS";

/// Setting default (prep_boutons_windows.rounds): the rounds of a measure, past the least of a
/// measure (ten), so that the interquartile range between rounds reads on fifteen values.
pub const DEFAULT_ROUNDS: u64 = 15;
/// Setting default (prep_boutons_windows.rounds): the rounds of a trial, which measures nothing.
pub const DEFAULT_TRIAL_ROUNDS: u64 = 1;
/// Setting default (prep_boutons_windows.images): four seconds at 60 images per second.
pub const DEFAULT_IMAGES: u64 = 240;
/// Setting default (prep_boutons_windows.warmup_images): one second at 60 images per second, the
/// time the system takes to choose how it shows a new window.
pub const DEFAULT_WARMUP: u64 = 60;
/// Setting default (prep_boutons_windows.looked_for_images): one second at 60 images per second.
pub const DEFAULT_LOOKED_FOR: u64 = 60;
/// Setting default (prep_boutons_windows.buffers): the least a flip swap chain takes.
pub const DEFAULT_BUFFERS: u64 = 2;
/// Setting default (prep_boutons_windows.frame_latency): one image, the lowest delay.
pub const DEFAULT_LATENCY: u64 = 1;
/// Setting default (prep_boutons_windows.discard): the image kept (`FLIP_SEQUENTIAL`), the one
/// effect the documentation admits for a swap chain of a visual: every form takes the same.
pub const DEFAULT_DISCARD: u64 = 0;
/// Setting default (prep_boutons_windows.width): a window of the size of a panel, that every screen holds, in pixels.
pub const DEFAULT_WIDTH: u64 = 960;
/// Setting default (prep_boutons_windows.height): as the width, in pixels.
pub const DEFAULT_HEIGHT: u64 = 600;
/// Setting default (prep_boutons_windows.place): the window away from the edges of the screen, in pixels.
pub const DEFAULT_PLACE: u64 = 40;
/// Setting default (prep_boutons_windows.header_height): the header of the editor, in pixels.
pub const DEFAULT_HEADER: u64 = 40;
/// Setting default (prep_boutons_windows.button_width): the width of a button of Windows, in pixels.
pub const DEFAULT_BUTTON: u64 = 46;
/// Setting default (prep_boutons_windows.wait_limit_ms): past it, the system no longer shows.
pub const DEFAULT_WAIT_MS: u64 = 2000;

/// The settings of one run, read once.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The forms, in the order of `FORMS`.
    pub forms: Vec<&'static str>,
    /// The paces, in the order of `PACES`.
    pub paces: Vec<&'static str>,
    /// The sizes, in the order of `SIZES`.
    pub sizes: Vec<&'static str>,
    /// The rounds.
    pub rounds: u64,
    /// The rounds under which a comparison says nothing.
    pub least_rounds: usize,
    /// The images kept in one run.
    pub images: u32,
    /// The images left out first.
    pub warmup: u32,
    /// The images looked for on the screen itself.
    pub looked_for: u32,
    /// The images of the swap chain.
    pub buffers: u32,
    /// The images the system may hold.
    pub frame_latency: u32,
    /// Whether an image shown may be thrown away.
    pub discard: bool,
    /// The width of the window.
    pub width: u32,
    /// The height of the window.
    pub height: u32,
    /// The distance from the left and the top of the screen.
    pub place: i32,
    /// The height of the header.
    pub header_height: u32,
    /// The width of one drawn button.
    pub button_width: u32,
    /// The longest wait, in milliseconds.
    pub wait_limit_ms: u32,
}

/// Reads every setting; `trial` gives the defaults of a trial.
pub fn read(trial: bool) -> Result<Settings, Stop> {
    let place = length(PLACE_VAR, DEFAULT_PLACE, 0)?;
    let height = length(HEIGHT_VAR, DEFAULT_HEIGHT, 1)?;
    let header_height = length(HEADER_VAR, DEFAULT_HEADER, 1)?;
    // The look at the screen reads the middle of the window, which the header must not cover.
    if height.saturating_sub(header_height) < header_height {
        return Err(Stop::Usage(format!(
            "{HEADER_VAR} must be half of {HEIGHT_VAR} at most"
        )));
    }
    Ok(Settings {
        forms: known_names_in(&setting_text, FORMS_VAR, &FORMS.map(|form| form.name))?,
        paces: known_names_in(&setting_text, PACES_VAR, &PACES)?,
        sizes: known_names_in(&setting_text, SIZES_VAR, &SIZES)?,
        rounds: mode_setting(
            ROUNDS_VAR,
            trial,
            DEFAULT_ROUNDS,
            DEFAULT_TRIAL_ROUNDS,
            least_samples(trial),
        )?,
        least_rounds: usize::try_from(least_samples(trial)).unwrap_or(usize::MAX),
        images: length(IMAGES_VAR, DEFAULT_IMAGES, 1)?,
        warmup: length(WARMUP_VAR, DEFAULT_WARMUP, 0)?,
        looked_for: length(LOOKED_FOR_VAR, DEFAULT_LOOKED_FOR, 0)?,
        buffers: length(BUFFERS_VAR, DEFAULT_BUFFERS, DEFAULT_BUFFERS)?,
        frame_latency: length(LATENCY_VAR, DEFAULT_LATENCY, 1)?,
        discard: length(DISCARD_VAR, DEFAULT_DISCARD, 0)? != 0,
        width: length(WIDTH_VAR, DEFAULT_WIDTH, 1)?,
        height,
        place: i32::try_from(place).map_err(|_| too_large(PLACE_VAR))?,
        header_height,
        button_width: length(BUTTON_VAR, DEFAULT_BUTTON, 1)?,
        wait_limit_ms: length(WAIT_VAR, DEFAULT_WAIT_MS, 1)?,
    })
}

/// A whole setting the system takes on 32 bits.
fn length(name: &str, default: u64, least: u64) -> Result<u32, Stop> {
    u32::try_from(whole_setting(name, default, least)?).map_err(|_| too_large(name))
}

/// The refusal of a setting past what the system takes.
fn too_large(name: &str) -> Stop {
    Stop::Usage(format!("{name} is too large"))
}

impl Settings {
    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "forms": self.forms,
            "paces": self.paces,
            "sizes": self.sizes,
            "rounds": self.rounds,
            "images": self.images,
            "warmup_images": self.warmup,
            "looked_for_images": self.looked_for,
            "buffers": self.buffers,
            "frame_latency": self.frame_latency,
            "discard": self.discard,
            "width": self.width,
            "height": self.height,
            "place": self.place,
            "header_height": self.header_height,
            "button_width": self.button_width,
            "wait_limit_ms": self.wait_limit_ms,
        })
    }
}
