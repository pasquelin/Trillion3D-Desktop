//! The lines of the panel: one table, one entry per figure. A figure more is a field of [`Figures`]
//! and an entry of [`LINES`].

use t3dd_gpu::EXTENT_AXES;

use crate::meter::Rates;

/// Fixed (format): what stands for a figure that is not measured.
const ABSENT: &str = "--";
/// Fixed (structure): the rows of the panel: its lines, then its note.
pub(crate) const ROWS: u32 = 10;
/// Fixed (format): the letters of the name of a line, the spaces after it included.
pub(crate) const NAME_COLUMNS: usize = 11;
/// Fixed (format): the last line until two images followed each other: what the rates wait for. True
/// of a still window and of one that just opened. Blank from then on: a window that stops draws no
/// image, not even to say that it stopped.
const NEEDS_MOVEMENT: &str = "FPS: MEASURED IN MOVEMENT";

/// Fixed (math): the nanoseconds of a tenth of a millisecond.
const TENTH_OF_MS: u64 = 100_000;
/// Fixed (math): the bytes of a megabyte.
const MEGABYTE: u64 = 1_000_000;
/// Fixed (math): the tenths of a unit.
const TENTHS: u64 = 10;
/// Fixed (math): what a unit is divided by for its half, to round to the nearest.
const HALVES: u64 = 2;

/// What the panel says of one output; `None`, not measured.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Figures {
    pub(crate) rates: Rates,
    /// The images per second the screen of the window shows at most.
    pub(crate) screen_hz: Option<f64>,
    /// The share of it from which the images are at it (`debug_panel.screen_share_least`).
    pub(crate) screen_share_least: f64,
    /// The memory of the program the system holds in place.
    pub(crate) ram_bytes: Option<u64>,
    /// The memory of the graphics card the program uses.
    pub(crate) gpu_bytes: Option<u64>,
    /// The size of the image, in pixels.
    pub(crate) image: Option<[u32; EXTENT_AXES]>,
}

impl Figures {
    /// Whether the images come at the cadence of the screen: more cannot be shown.
    pub(crate) fn at_screen_rate(&self) -> bool {
        self.rates
            .fps
            .zip(self.screen_hz)
            .is_some_and(|(fps, screen)| fps >= screen * self.screen_share_least)
    }
}

/// One line: its name, and its figure in words.
struct Line {
    name: &'static str,
    figure: fn(&Figures) -> Option<String>,
}

/// The lines of the panel, from the top.
const LINES: [Line; (ROWS - 1) as usize] = [
    Line {
        name: "FPS",
        figure: fps,
    },
    Line {
        name: "FRAME",
        figure: |figures| Some(milliseconds(figures.rates.mean_ns?) + " MEAN"),
    },
    Line {
        name: "WORST",
        figure: |figures| figures.rates.worst_ns.map(milliseconds),
    },
    Line {
        name: "CPU",
        figure: |figures| figures.rates.cpu_work_ns.map(milliseconds),
    },
    Line {
        name: "CPU WAIT",
        figure: |figures| figures.rates.cpu_wait_ns.map(milliseconds),
    },
    Line {
        name: "GPU",
        figure: |figures| figures.rates.gpu_ns.map(milliseconds),
    },
    Line {
        name: "CPU RAM",
        figure: |figures| figures.ram_bytes.map(megabytes),
    },
    Line {
        name: "GPU MEMORY",
        figure: |figures| figures.gpu_bytes.map(megabytes),
    },
    Line {
        name: "IMAGE",
        figure: |figures| {
            let [width, height] = figures.image?;
            Some(format!("{width} X {height}"))
        },
    },
];

/// The images per second, and the cadence of the screen they are held to.
fn fps(figures: &Figures) -> Option<String> {
    let mut said = format!("{:.1}", figures.rates.fps?);
    if let Some(screen) = figures.screen_hz {
        said += &format!(" / {screen:.0} HZ");
        if figures.at_screen_rate() {
            said += " SCREEN";
        }
    }
    Some(said)
}

/// `ns` in milliseconds, to the tenth, the nearest.
fn milliseconds(ns: u64) -> String {
    let tenths = ns.saturating_add(TENTH_OF_MS / HALVES) / TENTH_OF_MS;
    format!("{}.{} MS", tenths / TENTHS, tenths % TENTHS)
}

/// `bytes` in megabytes, the nearest.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.saturating_add(MEGABYTE / HALVES) / MEGABYTE)
}

/// The lines of `figures`, as they are drawn.
pub(crate) fn lines_of(figures: &Figures) -> Vec<String> {
    let mut lines: Vec<String> = LINES
        .iter()
        .map(|line| {
            let figure = (line.figure)(figures).unwrap_or_else(|| ABSENT.to_owned());
            format!("{:<NAME_COLUMNS$}{figure}", line.name)
        })
        .collect();
    let note = if figures.rates.fps.is_some() {
        ""
    } else {
        NEEDS_MOVEMENT
    };
    lines.push(note.to_owned());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(fps: f64, screen: f64) -> Figures {
        Figures {
            rates: Rates {
                fps: Some(fps),
                ..Rates::default()
            },
            screen_hz: Some(screen),
            screen_share_least: 0.97,
            ..Figures::default()
        }
    }

    /// Every figure absent shows the sign of its absence, none a zero.
    #[test]
    fn an_absent_figure_is_never_a_zero() {
        let lines = lines_of(&Figures::default());
        assert_eq!(lines.len(), ROWS as usize);
        for line in &lines[..LINES.len()] {
            assert!(line.ends_with(ABSENT) && !line.contains('0'), "{line}");
        }
    }

    /// What the rates wait for is said before the first one, and never beside one.
    #[test]
    fn the_note_of_a_still_window_leaves_with_a_rate() {
        let note = |figures: &Figures| lines_of(figures).pop();
        assert_eq!(note(&Figures::default()).as_deref(), Some(NEEDS_MOVEMENT));
        assert_eq!(note(&at(60.0, 60.0)).as_deref(), Some(""));
    }

    /// The panel says when the screen holds the images back, and only then.
    #[test]
    fn the_cadence_of_the_screen_is_said() {
        assert_eq!(fps(&at(59.9, 60.0)).as_deref(), Some("59.9 / 60 HZ SCREEN"));
        assert_eq!(fps(&at(41.0, 60.0)).as_deref(), Some("41.0 / 60 HZ"));
        let lenient = Figures {
            screen_share_least: 0.5,
            ..at(41.0, 60.0)
        };
        assert_eq!(fps(&lenient).as_deref(), Some("41.0 / 60 HZ SCREEN"));
    }

    #[test]
    fn the_figures_are_rounded_to_the_nearest() {
        assert_eq!(milliseconds(16_666_667), "16.7 MS");
        assert_eq!(milliseconds(40_000), "0.0 MS");
        assert_eq!(megabytes(1_499_999), "1 MB");
        assert_eq!(megabytes(1_500_000), "2 MB");
    }

    /// The longest lines fit the panel, and the font holds their letters.
    #[test]
    fn every_line_fits_and_is_drawn() {
        let largest = Figures {
            rates: Rates {
                by_display: true,
                fps: Some(1_000.0),
                mean_ns: Some(10_000_000_000),
                worst_ns: Some(10_000_000_000),
                cpu_ns: Some(10_000_000_000),
                cpu_work_ns: Some(10_000_000_000),
                cpu_wait_ns: Some(10_000_000_000),
                gpu_ns: Some(10_000_000_000),
            },
            screen_hz: Some(1_000.0),
            screen_share_least: 0.97,
            ram_bytes: Some(9_999_999_999_999),
            gpu_bytes: Some(9_999_999_999_999),
            image: Some([16_384, 16_384]),
        };
        let columns = crate::settings::DebugPanelSettings::default().columns as usize;
        for line in lines_of(&largest)
            .into_iter()
            .chain(lines_of(&Figures::default()))
        {
            assert!(line.len() <= columns, "{line}");
            for letter in line.chars().filter(|letter| *letter != ' ') {
                assert_ne!(
                    crate::font::rows_of(letter),
                    crate::font::rows_of(' '),
                    "{letter}"
                );
            }
        }
    }
}
