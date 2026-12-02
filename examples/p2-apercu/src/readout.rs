//! The readout of the engine, what a developer reads to know the power left. In the header: the
//! images a second the program could make (one second over the work of an image, without the wait
//! for the screen), the time of that work and its share of the budget of the screen (its period),
//! and the memory, in the colour of a warning near the budget and of a refusal past it. Its bubble:
//! where that time goes (the view, the interface, the copy of the layer, the presentation) and the
//! budget. In the status bar: the images shown a second against the rate of the screen, and those
//! late. Every figure is smoothed over a declared window (`--readout-period`); the words are
//! written again only when a figure as written changes, and nothing is allocated once their room
//! is made.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::canvas::Pixel;
use crate::labels::{self, Label, Language};
use crate::shell::ReadoutPlace;
use crate::theme;
use crate::widgets;

/// The time of each part of the work of an image: the view, the interface (the frame, the panels,
/// the bars over the view), the copy of the layer into the image, the presentation.
pub(crate) type Parts = [Duration; 4];

/// The words of each part, in the order of [`Parts`].
const PARTS: [Label; 4] = [
    Label::PartView,
    Label::PartInterface,
    Label::PartCopy,
    Label::PartPresent,
];

/// Fixed (unit): the bytes of a kibibyte, and each unit of a size so many of the one before.
const KIBI: f64 = 1024.0;

/// Fixed (unit): milliseconds in a second, tenths in one, hundredths in one.
const MILLI: f64 = 1000.0;
const TENTHS: f64 = 10.0;
const PERCENT: f64 = 100.0;

/// The words of a size: those of `units` of the web editor.
const UNITS: [Label; 4] = [
    Label::UnitByte,
    Label::UnitKibibyte,
    Label::UnitMebibyte,
    Label::UnitGibibyte,
];

/// A size as written: its unit (a place of [`UNITS`]) and its value in tenths of that unit, one
/// decimal below ten, none above (then a whole number of tenths).
fn size_shown(bytes: u64) -> (usize, u64) {
    let mut value = bytes as f64;
    let mut unit = 0;
    while unit + 1 < UNITS.len() && value >= KIBI {
        value /= KIBI;
        unit += 1;
    }
    let tenths = if value < TENTHS && unit > 0 {
        (value * TENTHS).round()
    } else {
        value.round() * TENTHS
    };
    (unit, tenths as u64)
}

/// Writes a size as written (see [`size_shown`]) into `out` as the web editor writes one in
/// `language`: in the largest unit up to the gibibyte under which it is one at least, one decimal
/// below ten, none above, the unit after a space that does not break.
fn write_size(out: &mut String, (unit, tenths): (usize, u64), language: Language) {
    let digits = usize::from(tenths < 100 && unit > 0);
    let _ = widgets::write_number(out, tenths as f64 / TENTHS, digits, labels::decimal_sign());
    let _ = write!(out, "\u{a0}{}", UNITS[unit].text(language));
}

/// Writes a time of `tenths` of a millisecond, one decimal, and its unit.
fn write_millis(out: &mut String, tenths: u32) {
    let _ = widgets::write_number(out, f64::from(tenths) / TENTHS, 1, labels::decimal_sign());
    out.push_str("\u{a0}ms");
}

/// The figures shown, at the precision they are written: two that are equal write the same words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Figures {
    /// The images a second the work of an image allows, the time of that work in tenths of a
    /// millisecond, and its share of the budget of the screen in hundredths; none until an image
    /// drew the view (an image of the interface alone tells nothing of the power left).
    work: Option<(u32, u32, u32)>,
    /// The time of each part of that work, in tenths of a millisecond.
    parts: [u32; 4],
    /// The period of the screen in tenths of a millisecond, and its rate a second.
    screen: (u32, u32),
    /// The images presented a second over the window, and those late in it; none at rest (the
    /// editor draws nothing then).
    shown: Option<(u32, u32)>,
    /// The memory the program holds, as written (see [`size_shown`]), when the system says it.
    memory: Option<(usize, u64)>,
}

/// The words the readout writes: in the header, in its bubble, in the status bar.
#[derive(Debug, Default)]
pub(crate) struct Words {
    pub(crate) header: String,
    pub(crate) bubble: String,
    pub(crate) status: String,
}

impl Words {
    /// Its room made once for words of `bytes` each.
    pub(crate) fn with_room(bytes: usize) -> Self {
        Self {
            header: String::with_capacity(bytes),
            bubble: String::with_capacity(bytes),
            status: String::with_capacity(bytes),
        }
    }

    /// Writes `figures` in `language`.
    fn write(&mut self, figures: &Figures, language: Language) {
        let (header, bubble, status) = (&mut self.header, &mut self.bubble, &mut self.status);
        header.clear();
        bubble.clear();
        status.clear();
        if let Some((possible, tenths, share)) = figures.work {
            let _ = write!(
                header,
                "{possible} {} {} · ",
                Label::PerSecond.text(language),
                Label::ReadoutPossible.text(language)
            );
            write_millis(header, tenths);
            let _ = write!(header, " · {share}\u{a0}%");
            for (index, (label, part)) in PARTS.iter().zip(figures.parts).enumerate() {
                if index > 0 {
                    bubble.push_str(" · ");
                }
                let _ = write!(bubble, "{} ", label.text(language));
                write_millis(bubble, part);
            }
            let _ = write!(bubble, " · {} ", Label::ReadoutBudget.text(language));
            write_millis(bubble, figures.screen.0);
            let _ = write!(bubble, " ({}\u{a0}Hz)", figures.screen.1);
        }
        if let Some(size) = figures.memory {
            if !header.is_empty() {
                header.push_str(" · ");
            }
            let _ = write!(header, "{} ", Label::ReadoutMemory.text(language));
            write_size(header, size, language);
        }
        if let Some((shown, late)) = figures.shown {
            let _ = write!(
                status,
                "{shown} / {} {} · {late} {}",
                figures.screen.1,
                Label::PerSecond.text(language),
                Label::ReadoutLate.text(language)
            );
        }
    }
}

/// The readout: what the images of a window of time measured, the figures it shows, and where.
#[derive(Debug)]
pub(crate) struct Readout {
    /// The window the figures are smoothed over; a time longer than it between two images is a
    /// pause, not the time of an image (`--readout-period`).
    pub(crate) period: Duration,
    /// When the window under way began, if images were made since the last figures.
    window: Option<Instant>,
    /// The images of the window that drew the view, the sum of their work and of its parts.
    measured: u32,
    parts: Parts,
    /// The images of the window presented, those late, and when the last was presented.
    presented: u32,
    late: u32,
    last_presented: Option<Instant>,
    /// The figures shown, and whether the memory was ever read.
    shown: Figures,
    read: bool,
    /// The words changed since an image last drew them.
    pub(crate) changed: bool,
    /// The next image is asked only to write the figures of a window ended: it is not measured.
    pub(crate) refresh: bool,
    /// Where its words are written over each image: in the header, in the status bar.
    pub(crate) place: ReadoutPlace,
    pub(crate) status_place: ReadoutPlace,
    /// Where its words in the header start, as last drawn: its bubble shows over them.
    pub(crate) start: i64,
    /// The facts of the machine its memory is read with.
    facts: t3dd_alloc::MachineMemoryFacts,
}

impl Readout {
    /// Nothing measured yet; the window `period` long.
    pub(crate) fn new(period: Duration) -> Self {
        Self {
            period,
            window: None,
            measured: 0,
            parts: [Duration::ZERO; 4],
            presented: 0,
            late: 0,
            last_presented: None,
            shown: Figures::default(),
            read: false,
            changed: true,
            refresh: false,
            place: ReadoutPlace::default(),
            status_place: ReadoutPlace::default(),
            start: 0,
            facts: t3dd_alloc::read_machine_memory_facts(
                t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES,
            ),
        }
    }

    /// When an image must be asked though nothing else asks one: at the end of the window under
    /// way, to write its figures; never at rest, once a window without an image was written.
    pub(crate) fn wake_at(&self) -> Option<Instant> {
        self.window.map(|start| start + self.period)
    }

    /// An image ended at `at`, its work timed by `parts`: measured if it drew the view, counted as
    /// shown if it was presented, late if the screen waited for it more than
    /// [`theme::READOUT_LATE_PERIODS`] of its `period_ms` after the image before it (a pause left
    /// out). No allocation.
    pub(crate) fn measure(
        &mut self,
        at: Instant,
        parts: Parts,
        (drew_view, presented): (bool, bool),
        period_ms: f32,
    ) {
        self.window.get_or_insert(at);
        if drew_view {
            self.measured += 1;
            for (sum, part) in self.parts.iter_mut().zip(parts) {
                *sum += part;
            }
        }
        if presented {
            self.presented += 1;
            let late = f64::from(period_ms) * theme::READOUT_LATE_PERIODS / MILLI;
            if let Some(gap) = self
                .last_presented
                .replace(at)
                .map(|last| at.saturating_duration_since(last))
                .filter(|gap| *gap <= self.period)
                && gap.as_secs_f64() > late
            {
                self.late += 1;
            }
        }
    }

    /// Before an image composed at `now`, the screen's period `period_ms`: once the window under
    /// way ended (or at the first image), its figures are made, the memory read again (one call
    /// into the kernel), and the words written into `words` in `language` if a figure as written
    /// changed. Whether the memory was read. No allocation once the room of the words is made.
    pub(crate) fn follow(
        &mut self,
        words: &mut Words,
        now: Instant,
        period_ms: f32,
        language: Language,
    ) -> bool {
        let elapsed = self
            .window
            .map(|start| now.saturating_duration_since(start));
        let ended = elapsed.is_some_and(|elapsed| elapsed >= self.period);
        if !ended && self.read {
            return false;
        }
        let mut figures = self.shown;
        let seconds = elapsed.unwrap_or(self.period).as_secs_f64();
        if self.measured > 0 {
            let work: Duration = self.parts.iter().sum::<Duration>() / self.measured;
            let millis = work.as_secs_f64() * MILLI;
            let possible = if millis > 0.0 { MILLI / millis } else { 0.0 };
            let share = millis / f64::from(period_ms).max(f64::MIN_POSITIVE);
            figures.work = Some((
                possible.round() as u32,
                (millis * TENTHS).round() as u32,
                (share * PERCENT).round() as u32,
            ));
            figures.parts = self
                .parts
                .map(|part| ((part / self.measured).as_secs_f64() * MILLI * TENTHS).round() as u32);
        }
        figures.screen = (
            (f64::from(period_ms) * TENTHS).round() as u32,
            (MILLI / f64::from(period_ms)).round() as u32,
        );
        figures.shown = (self.presented > 0).then(|| {
            (
                (f64::from(self.presented) / seconds).round() as u32,
                self.late,
            )
        });
        figures.memory = t3dd_alloc::memory_status(&self.facts)
            .resident_bytes
            .map(size_shown);
        self.read = true;
        // A window with images: the next one starts now. One without: at rest, nothing wakes.
        let busy = self.measured > 0 || self.presented > 0;
        self.window = (ended && busy).then_some(now);
        (self.measured, self.presented, self.late) = (0, 0, 0);
        self.parts = [Duration::ZERO; 4];
        if figures != self.shown {
            self.shown = figures;
            words.write(&figures, language);
            self.changed = true;
        }
        true
    }

    /// Where its words in the header lie, as last drawn.
    pub(crate) fn rect(&self) -> crate::ui::Rect {
        let at = self.place;
        crate::ui::Rect::new(self.start, at.y, (at.right - self.start).max(0), at.height)
    }

    /// The colour of the readout of the header: that of the text, of a warning once the work of an
    /// image takes [`theme::READOUT_NEAR_BUDGET`] of the budget of the screen, of a refusal past
    /// [`theme::READOUT_OVER_BUDGET`].
    pub(crate) fn ink(&self, look: &widgets::Look) -> Pixel {
        let share = self
            .shown
            .work
            .map_or(0.0, |(_, _, share)| f64::from(share) / PERCENT);
        if share > theme::READOUT_OVER_BUDGET {
            look.danger
        } else if share >= theme::READOUT_NEAR_BUDGET {
            look.warning
        } else {
            look.text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN_MS: f32 = 1000.0 / 120.0;

    /// One image every `gap`, `count` of them from `start`, each drawing the view in `work` (its
    /// parts in the order of [`Parts`]), presented: the words written before each.
    fn images(
        (readout, words): (&mut Readout, &mut Words),
        (start, gap, count): (Instant, Duration, u32),
        work: Parts,
    ) -> Instant {
        let mut at = start;
        for _ in 0..count {
            readout.follow(words, at, SCREEN_MS, Language::French);
            readout.measure(at, work, (true, true), SCREEN_MS);
            at += gap;
        }
        at
    }

    fn ms(tenths: u64) -> Duration {
        Duration::from_micros(tenths * 100)
    }

    #[test]
    fn the_header_says_the_rate_the_work_allows_not_the_rate_of_the_screen() {
        // Images every 8.3 ms (the screen), each made in 2.4 ms: 417 images a second possible,
        // 29 % of the budget, whatever the screen shows.
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(256);
        let work = [ms(12), ms(6), ms(3), ms(3)];
        let start = Instant::now();
        let at = images(
            (&mut readout, &mut words),
            (start, Duration::from_micros(8_333), 60),
            work,
        );
        assert!(
            words
                .header
                .starts_with("417 FPS possibles · 2,4\u{a0}ms · 29\u{a0}%"),
            "{}",
            words.header
        );
        assert_eq!(
            &words.bubble[..words.bubble.find(" · Budget").unwrap_or(0)],
            "Vue 3D 1,2\u{a0}ms · Interface 0,6\u{a0}ms · Copie 0,3\u{a0}ms · Présentation 0,3\u{a0}ms"
        );
        assert!(
            words
                .bubble
                .ends_with("Budget de l'écran 8,3\u{a0}ms (120\u{a0}Hz)")
        );
        assert_eq!(
            words.status, "120 / 120 FPS · 0 en retard",
            "{}",
            words.status
        );
        assert_eq!(readout.ink(&widgets::Look::chart(1.0)), theme::TEXT);
        // The work grows past the budget: the screen waits; the readout says it in the colour of
        // a refusal, and the images shown fall behind the screen, half of them late.
        let slow = [ms(90), ms(10), ms(3), ms(3)];
        let at = images(
            (&mut readout, &mut words),
            (at, Duration::from_micros(16_666), 30),
            slow,
        );
        readout.follow(&mut words, at, SCREEN_MS, Language::French);
        assert!(
            words
                .header
                .starts_with("94 FPS possibles · 10,6\u{a0}ms · 127"),
            "{}",
            words.header
        );
        assert_eq!(readout.ink(&widgets::Look::chart(1.0)), theme::DANGER);
        assert!(
            words.status.starts_with("60 / 120 FPS · "),
            "{}",
            words.status
        );
        assert!(!words.status.ends_with(" 0 en retard"), "{}", words.status);
    }

    #[test]
    fn the_figures_are_smoothed_over_the_window_and_the_words_written_only_when_they_change() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(256);
        let start = Instant::now();
        // Works of 2 and 3 ms in turn: one figure, their mean, never one then the other.
        let mut at = start;
        let mut seen = Vec::new();
        for index in 0..240_u64 {
            readout.follow(&mut words, at, SCREEN_MS, Language::French);
            let work = if index % 2 == 0 { ms(20) } else { ms(30) };
            readout.measure(at, [work, ms(0), ms(0), ms(0)], (true, true), SCREEN_MS);
            if readout.changed {
                readout.changed = false;
                seen.push(words.header.clone());
            }
            at += Duration::from_micros(8_333);
        }
        let works: Vec<&str> = seen
            .iter()
            .filter_map(|header| header.split(" · ").nth(1))
            .collect();
        assert!(!works.is_empty());
        assert!(works.iter().all(|work| *work == "2,5\u{a0}ms"), "{works:?}");
        // The same work at every image: written once, then never again (the memory aside, which
        // may move between two reads, the program's other tests running beside this one).
        seen.clear();
        for _ in 0..240 {
            readout.follow(&mut words, at, SCREEN_MS, Language::French);
            readout.measure(at, [ms(25), ms(0), ms(0), ms(0)], (true, true), SCREEN_MS);
            if std::mem::take(&mut readout.changed) {
                seen.push(words.header.clone());
            }
            at += Duration::from_micros(8_333);
        }
        assert!((1..=3).contains(&seen.len()), "{seen:?}");
        // Its words are written in their room, never grown nor moved, and nothing is allocated.
        let room = (words.header.as_ptr(), words.header.capacity());
        let counted = allocation_counter::measure(|| {
            for index in 0..240_u64 {
                readout.follow(&mut words, at, SCREEN_MS, Language::French);
                let work = if index % 3 == 0 { ms(40) } else { ms(25) };
                readout.measure(at, [work, ms(1), ms(1), ms(1)], (true, true), SCREEN_MS);
                at += Duration::from_micros(8_333);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert_eq!((words.header.as_ptr(), words.header.capacity()), room);
    }

    #[test]
    fn an_image_of_the_interface_alone_tells_nothing_of_the_power_left_and_rest_wakes_nothing() {
        let mut readout = Readout::new(Duration::from_millis(200));
        let mut words = Words::with_room(256);
        let start = Instant::now();
        // At rest from the start: the memory alone, nothing to wake for.
        readout.follow(&mut words, start, SCREEN_MS, Language::French);
        assert!(!words.header.contains("FPS"), "{}", words.header);
        assert_eq!(readout.wake_at(), None);
        // Hovers in a panel: images of the interface alone, presented: no rate the work allows.
        let mut at = start;
        for _ in 0..40 {
            at += Duration::from_millis(10);
            readout.follow(&mut words, at, SCREEN_MS, Language::French);
            readout.measure(at, [ms(0), ms(5), ms(1), ms(1)], (false, true), SCREEN_MS);
        }
        assert!(!words.header.contains("FPS"), "{}", words.header);
        assert!(
            words.status.starts_with("100 / 120 FPS"),
            "{}",
            words.status
        );
        // Then nothing: the window under way is written at its end, then one without an image,
        // and nothing wakes any more; the status bar empty at rest.
        for _ in 0..2 {
            let due = readout.wake_at().unwrap_or(at);
            readout.follow(&mut words, due, SCREEN_MS, Language::French);
            at = due;
        }
        assert_eq!(readout.wake_at(), None);
        assert!(words.status.is_empty(), "{}", words.status);
    }

    #[test]
    fn a_size_is_written_as_the_web_editor_writes_one() {
        let mut out = String::new();
        write_size(&mut out, size_shown(222 * 1024 * 1024), Language::French);
        assert_eq!(out, "222\u{a0}Mio");
        out.clear();
        write_size(&mut out, size_shown(2_254_857_830), Language::English);
        assert!(out.ends_with("\u{a0}GiB") && out.starts_with('2'), "{out}");
        out.clear();
        write_size(&mut out, size_shown(512), Language::French);
        assert_eq!(out, "512\u{a0}o");
        // Two sizes that write the same words are the same size as written.
        assert_eq!(size_shown(222 << 20), size_shown((222 << 20) + 4096));
    }
}
