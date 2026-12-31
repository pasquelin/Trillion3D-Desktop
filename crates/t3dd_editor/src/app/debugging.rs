//! The debugging of the engine in the window ([`crate::debug`]): when it reads, what its pieces
//! play, and its pill over the view.

use std::time::{Duration, Instant};

use t3dd_controls::widgets;

use super::{Drag, EngineWindow, Running, within_click};
use crate::ask_again::AskAgain;
use crate::command::{DebugSetArgs, LogLevel, LogTopic, SettingsOpenArgs, Source, commands};
use crate::debug::reader::{Ended, Pace, Reader, Said};
use crate::debug::rows::{self, Row, Section};
use crate::debug::view::{DebugHit, Dropped};
use crate::debug::{Cause, Debug, Shown};
use crate::session::PanelId;
use crate::ui::Hit;
use crate::view_tools::Bar;

/// Fixed (structure): the most pieces that lie over the view beside the pill: its bars, the mark of
/// the axes, its readout, and the notice of a view the engine does not draw.
const OVER_VIEW: usize = Bar::ALL.len() + widgets::AxisMark::PARTS + 1;

/// What the window keeps of the debugging.
#[derive(Debug, Default)]
pub(super) struct Debugging {
    /// Its reader, while it shows.
    reader: Option<Reader>,
    /// What the host refused of its source: asked again after a while, as it is shown anew, or as the
    /// engine serves again.
    asking: AskAgain,
    /// Whether the engine stopped: nothing is asked until it serves again.
    stopped: bool,
    pub(super) pill: crate::debug::view::Pill,
    /// The size it was last shown at, and what of it was last painted.
    shown: Option<Shown>,
    painted: u64,
    /// The version of its settings last shown.
    settings: u64,
}

impl Debugging {
    /// An image of a movement is being drawn, or a command played: a reading follows it.
    pub(super) fn image(&mut self, period: Duration) {
        if let Some(reader) = self.reader.as_mut() {
            reader.image(Instant::now(), period);
        }
    }

    /// The engine may give a source again: asked at the next turn.
    pub(super) fn try_again(&mut self) {
        self.stopped = false;
        self.asking.granted();
    }

    /// The rectangle its pill draws in, its shadow with it.
    pub(super) fn reach(&self, look: &widgets::Look) -> Option<widgets::Rect> {
        self.pill.parts.map(|parts| parts.reach(look))
    }
}

impl Running {
    /// The size the debugging shows at.
    pub(super) fn debug_shown(&self) -> Shown {
        self.session.debug_shown()
    }

    /// The time between two readings of the engine.
    pub(super) fn debug_period(&self) -> Duration {
        let millis = self.session.settings.followed().debug.now().refresh_ms;
        Duration::from_secs_f64(millis / crate::readout::MILLI)
    }

    /// Follows the size the debugging shows at and sends a reading when one is due; when the loop
    /// wakes for the next. Nothing is read while neither its pill nor its panel shows.
    pub(super) fn debug_turn(&mut self, seen: bool) -> Option<Instant> {
        let shown = self.debug_shown();
        if self.debugging.shown != Some(shown) {
            // The pill came or went: the bars of the view are drawn again.
            self.debugging.shown = Some(shown);
            if self.session.debug.cause != Cause::Stopped {
                self.debugging.try_again();
            }
            if shown != Shown::Closed {
                self.session.debug.want();
            }
            self.overlays_stale = true;
            self.woken = true;
            self.stale_panel(PanelId::Debug);
        }
        if shown == Shown::Closed {
            if let Some(mut reader) = self.debugging.reader.take() {
                reader.rest();
            }
            return None;
        }
        let version = self.session.settings.followed().debug.version();
        if std::mem::replace(&mut self.debugging.settings, version) != version {
            self.overlays_stale = true;
            self.woken = true;
            self.stale_panel(PanelId::Debug);
        }
        let due = !self.debugging.stopped && self.debugging.asking.is_due(Instant::now());
        if self.debugging.reader.is_none() && due {
            // No engine at all: said, never taken for measures that are missing.
            let Some(link) = self.host_link.as_ref() else {
                self.debug_stopped();
                return None;
            };
            match link.source_beside() {
                Ok(source) => {
                    self.debugging.reader = Some(Reader::new(source));
                    self.debugging.asking.granted();
                }
                Err(why) => {
                    let after = self.ask_again_after();
                    if self.debugging.asking.refused(why, after) {
                        let why = self.debugging.asking.why().unwrap_or_default().to_owned();
                        self.engine_refused(&why);
                    }
                }
            }
            self.session.debug.refuse(self.debugging.asking.why());
        }
        self.session.debug.speak(self.language);
        // The window of the editor, among those the engine measures.
        let window = self.engine_window.as_ref().and_then(EngineWindow::id);
        let period = self.debug_period();
        if let Some(reader) = self.debugging.reader.as_mut() {
            reader.follow(&mut self.session.debug, window, (Instant::now(), period));
        }
        self.session.debug.hide(!seen);
        if !seen {
            // Said to a program, and in a panel shown in a window of its own; nothing is read.
            self.follow_debug();
            return self.debugging.asking.at();
        }
        let settings = self.session.settings.followed().debug.now();
        let (images, readings) = (settings.images, settings.readings);
        let unit = settings.image_unit;
        let millis = self
            .session
            .settings
            .whole(t3dd_debug_panel::DebugPanelSettings::REFRESH_MS_NAME);
        let pace = Pace {
            period,
            figures: Duration::from_millis(millis.unwrap_or_default()),
            steps: settings.step_images,
            card: settings.card_readings,
            waits: self.movement.waits(),
        };
        self.session.debug.page = self
            .session
            .settings
            .whole(t3dd_frame::settings::FrameHistorySettings::READ_LIMIT_NAME)
            .and_then(|page| usize::try_from(page).ok());
        self.session.debug.keep(images, readings);
        self.session.debug.show_images_in(unit);
        self.follow_debug();
        let Some(reader) = self.debugging.reader.as_mut() else {
            return self.debugging.asking.at();
        };
        reader.read(&mut self.session.debug, Instant::now(), pace);
        // What was answered at once is shown with the rest, and may ask the next reading.
        self.debug_answers();
        self.debugging.reader.as_ref()?.due
    }

    /// Reads the answers that came: once those of a reading are all there, the panel and the pill
    /// are drawn again if what they show changed; the answer a person asked is written in the log.
    pub(super) fn debug_answers(&mut self) {
        let period = self.debug_period();
        let open = self.debug_shown() == Shown::Open;
        let Some(reader) = self.debugging.reader.as_mut() else {
            return;
        };
        let mut told = Vec::new();
        reader.answers(&mut self.session.debug, |said| told.push(said));
        if reader.settled() {
            // The panel opened without the pill: the engine measures for it all the same. The pill
            // alone leaves hidden what a command hid, and goes with it.
            if !self.session.debug.unmeasured {
                reader.measured();
            } else if self.session.debug.to_measure(open) {
                reader.measure(Instant::now(), period);
            }
            if let Some(ended) = reader.ended() {
                self.session.debug.end();
                reader.follow_card(&self.session.debug, Instant::now(), period);
                if let Ended::Whole(spent) = ended {
                    // The panel put away is painted no more: its last painting costs nothing now.
                    let drawing = if open {
                        self.session.debug.drawing
                    } else {
                        Duration::ZERO
                    };
                    let cost = spent + drawing;
                    self.session.debug.cost(super::millis(cost));
                }
            }
            self.follow_debug();
        }
        for said in told {
            self.debug_said(said);
        }
    }

    /// The engine stopped under the editor, or there is none: the reader goes with it, and the panel and
    /// the pill say so.
    pub(super) fn debug_stopped(&mut self) {
        self.debugging.reader = None;
        // Asked again once the engine serves again.
        self.debugging.stopped = true;
        self.debugging.asking.granted();
        self.session.debug.stop();
        self.follow_debug();
    }

    /// The panel and the pill are drawn again when what they show changed.
    fn follow_debug(&mut self) {
        if self.session.debug.version == self.debugging.painted {
            return;
        }
        self.debugging.painted = self.session.debug.version;
        self.stale_panel(PanelId::Debug);
        if self.debug_shown() == Shown::Pill {
            self.overlays_stale = true;
            self.woken = true;
        }
    }

    /// Writes in the log the command a person asked by a line and its answer, cut to
    /// `editor.debug.answer_characters`.
    fn debug_said(&mut self, said: Said) {
        let settings = self.session.settings.followed().debug.now();
        let most = usize::try_from(settings.answer_characters).unwrap_or(usize::MAX);
        let mut answer = said.answer;
        if let Some((end, _)) = answer.char_indices().nth(most) {
            answer.truncate(end);
            answer.push('…');
        }
        let level = if said.refused {
            LogLevel::Error
        } else {
            LogLevel::Info
        };
        self.log.noted(
            [said.command, &said.args, &answer],
            (level, LogTopic::Shell),
        );
        self.woken = true;
    }

    /// Plays by the reader what a person asked, said in the log, shown if it is not: the answer
    /// comes there.
    fn debug_ask(&mut self, ask: impl FnOnce(&mut Reader, &Debug) -> Option<Said>) {
        if !self.session.editor.open(PanelId::Log) {
            self.call(
                crate::command::Action::Panel(PanelId::Log, true),
                Source::Button,
            );
        }
        let said = match self.debugging.reader.as_mut() {
            Some(reader) => ask(reader, &self.session.debug),
            None => Some(Said::no_engine(self.language)),
        };
        if let Some(said) = said {
            self.debug_said(said);
        }
    }

    /// Reads by `command` the detail of a line, for a person.
    fn debug_detail(&mut self, command: &'static str) {
        self.debug_ask(|reader, debug| {
            let args = rows::args_of(command, debug.history_at(), debug.output());
            reader.ask(command, &args)
        });
    }

    /// Asks the debugging shown at `shown`, on `section`, the lines to watch alone or not.
    fn debug_show(&mut self, shown: Shown, section: Option<Section>, only: Option<bool>) {
        let args = DebugSetArgs {
            size: Some(shown.key().to_owned()),
            section: section.map(|section| section.key().to_owned()),
            line: None,
            only_problems: only,
        };
        let name = commands::DebugSetCommand::REF.name;
        self.send(name, &args, Source::Button);
        self.woken = true;
    }

    /// Plays the piece `hit` of the debugging.
    pub(super) fn play_debug(&mut self, hit: DebugHit) {
        match hit {
            DebugHit::Pill => self.debug_show(Shown::Open, None, None),
            DebugHit::PillClose => self.debug_show(Shown::Closed, None, None),
            DebugHit::Sentence => {
                let section = self.session.debug.section();
                self.debug_show(Shown::Open, Some(section), None);
            }
            DebugHit::OnlyProblems => {
                let only = !self.session.debug.only_problems;
                self.debug_show(Shown::Open, None, Some(only));
            }
            DebugHit::Line { row, .. } => {
                if let Some(spec) = Row::of_rank(row) {
                    self.debug_detail(spec.command);
                }
            }
            DebugHit::Step(_) => self.debug_detail(rows::TIMING),
            DebugHit::Capture => self.debug_ask(Reader::capture),
            DebugHit::Setting(row) => {
                if let Some(setting) = Row::of_rank(row).and_then(|spec| spec.setting) {
                    let args = SettingsOpenArgs {
                        name: Some(setting.to_owned()),
                        ..SettingsOpenArgs::default()
                    };
                    let name = commands::SettingsOpenCommand::REF.name;
                    self.send(name, &args, Source::Button);
                    self.woken = true;
                }
            }
            DebugHit::Chart(_) => {}
        }
    }

    /// Lays the pill over the view, off its bars and off `marks`, `inset` from the edges of the
    /// view; nowhere while it does not show.
    pub(super) fn lay_debug_pill(&mut self, marks: &[widgets::Rect], inset: i64) {
        if self.debug_shown() != Shown::Pill || self.session.debug.unmeasured {
            self.debugging.pill.parts = None;
            return;
        }
        let look = &self.inputs.look;
        // The bars, the mark of the axes, its readout and the notice; an empty place takes no room.
        let mut taken = [widgets::Rect::default(); OVER_VIEW];
        let over = self
            .tools
            .reaches(look)
            .chain(marks.iter().copied())
            .chain(self.view_notice.reach());
        for (place, reach) in taken.iter_mut().zip(over) {
            *place = reach;
        }
        self.debugging.pill.lay(
            (
                &self.session.debug,
                self.session.settings.followed().debug.now(),
            ),
            (&self.text, look),
            (self.zones.view, inset),
            &taken,
        );
    }

    /// Draws the pill where it was laid.
    pub(super) fn draw_debug_pill(&mut self) {
        let settings = self.session.settings.followed().debug.now();
        self.debugging.pill.draw(
            &mut self.frame,
            (&self.session.debug, settings),
            (&self.text, &self.inputs.look),
            self.ui.hovered,
        );
    }

    /// The pointer is at `at`, over `under`: the sample of the chart under it is said under it.
    pub(super) fn point_chart(&mut self, under: Option<Hit>, at: (f64, f64)) {
        let pointed = match under {
            Some(hit @ Hit::Debug(DebugHit::Chart(chart))) => self
                .ui
                .rect_of(hit)
                .and_then(|rect| {
                    // A place in the window, in pixels.
                    self.session.debug.chart(chart).at(rect, at.0 as i64)
                })
                .map(|sample| (chart, sample)),
            _ => None,
        };
        if self.session.debug.point(pointed) {
            self.stale_panel(PanelId::Debug);
            self.woken = true;
        }
    }

    /// The pill is pressed at `at`: held, it is a click until the pointer carries it away.
    pub(super) fn take_pill(&self, at: (f64, f64)) -> Option<Drag> {
        let card = self.debugging.pill.parts?.card;
        // Places in the window, in pixels.
        let grab = (at.0 as i64 - card.x, at.1 as i64 - card.y);
        Some(Drag::Pill { grab, from: at })
    }

    /// The pill held by `grab` since `from` follows the pointer at `at`.
    pub(super) fn carry_pill(&mut self, grab: (i64, i64), from: (f64, f64), at: (f64, f64)) {
        let held = self.debugging.pill.carried.is_none();
        if held && within_click(from, at, self.click_slop()) {
            return;
        }
        let corner = (at.0 as i64 - grab.0, at.1 as i64 - grab.1);
        self.debugging.pill.carried = Some(corner);
        self.overlays_stale = true;
        self.woken = true;
    }

    /// The pill is let go: where it was carried is kept by its settings; not carried, it was a
    /// click. Whether it was carried.
    pub(super) fn drop_pill(&mut self) -> bool {
        if self.debugging.pill.carried.take().is_none() {
            return false;
        }
        let inset = crate::theme::px(crate::theme::chart().inset, self.scale());
        if let Some((x, y)) = self.debugging.pill.shares(self.zones.view, inset) {
            let kept = self.session.settings.followed().debug.now();
            let from = (kept.pill_x, kept.pill_y);
            let mut held = true;
            for (name, share) in [("editor.debug.pill_x", x), ("editor.debug.pill_y", y)] {
                let sent = self.session.settings.keep_now(name, &share.to_string());
                held &= sent.is_ok();
                self.sent_settings(name, sent);
            }
            self.debugging.pill.dropped = held.then_some(Dropped { from, to: (x, y) });
        }
        self.overlays_stale = true;
        self.woken = true;
        true
    }
}
