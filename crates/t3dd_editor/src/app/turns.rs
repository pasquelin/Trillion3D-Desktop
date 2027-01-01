//! Whose turn it is to run
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! one project at a time among all the windows of the editor, the one chosen last; a project nobody
//! sees pauses; one seen without the focus draws fewer images a second, its world at its own step.
//!
//! A window is another process of the editor. The one a person chooses writes its number in a small
//! file of the preferences; the others read it, while something of theirs moves, off the loop. It
//! holds a lock beside that file, which the system lets go with its process: one that crashed
//! pauses nobody.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use super::*;
use crate::session::Runs;
use crate::settings::ProjectSettings;

/// Fixed (format): the file that holds the number of the process of the editor chosen last.
pub(super) const TURN_FILE: &str = "project_that_runs";

/// Fixed (format): the name of the work that reads or writes that file.
const TURN_WORK: &str = "project-turn";

/// What says how a project runs, read at each turn of the loop.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// Whether a window of this editor has the focus.
    active: bool,
    /// Whether the main window shows anything.
    showing: bool,
    /// Whether another editor was chosen since.
    elsewhere: bool,
    /// Whether a project out of sight pauses (`editor.project.pause_out_of_sight`).
    pauses: bool,
    /// Whether the images are limited without the focus (`editor.project.unfocused_rate_hz`).
    limited: bool,
}

/// How a project seen so runs.
fn runs(seen: Seen) -> Runs {
    if seen.elsewhere && !seen.active {
        Runs::PausedElsewhere
    } else if !seen.showing && seen.pauses {
        Runs::PausedUnseen
    } else if !seen.active && seen.limited {
        Runs::Limited
    } else {
        Runs::Whole
    }
}

/// How a project runs by `settings`: a window of its editor has the focus or not (`active`), shows
/// something (`showing`), and another editor was chosen since (`elsewhere`).
fn runs_by(settings: &ProjectSettings, (active, showing, elsewhere): (bool, bool, bool)) -> Runs {
    runs(Seen {
        active,
        showing,
        elsewhere: settings.one_at_a_time && elsewhere,
        pauses: settings.pause_out_of_sight,
        limited: settings.unfocused_rate_hz > 0,
    })
}

/// How a project that runs as `runs` does while the journal of the events records (`recording`): the
/// images are not limited, which would falsify what it says; a pause stays.
fn recorded(runs: Runs, recording: bool) -> Runs {
    if recording && runs == Runs::Limited {
        Runs::Whole
    } else {
        runs
    }
}

/// The time between two images without the focus, by `settings`.
fn unfocused_period(settings: &ProjectSettings) -> Duration {
    Duration::from_secs(1) / settings.unfocused_rate_hz.max(1)
}

/// What the file of the turn says, read off the loop.
#[derive(Debug)]
enum Work {
    /// It was read: the process chosen last, none without a file.
    Read(Option<u32>),
    /// This process was written in it, with the lock that says it lives, if it was taken now.
    Taken(Option<std::fs::File>),
}

/// The turn of this editor among those open.
#[derive(Debug)]
pub(super) struct Turns {
    /// The file of the turn; none for a run nobody follows, which always runs.
    file: Option<PathBuf>,
    own: u32,
    work: Option<(Receiver<Work>, ())>,
    /// Whether this process was written in the file since a window of it has the focus.
    held: bool,
    /// The lock that says this process lives, held from its first turn to its close.
    lives: Option<std::fs::File>,
    elsewhere: bool,
    /// When the file is read next.
    due: Instant,
    /// When the last image without the focus was drawn, or its steps played without one.
    last: Option<Instant>,
    /// The steps the world still owes to the clock; under zero, those it played ahead.
    owed: f64,
}

impl Turns {
    /// The turn of this process, by the file `file`.
    pub(super) fn new(file: Option<PathBuf>) -> Self {
        Self::of(file, std::process::id())
    }

    fn of(file: Option<PathBuf>, own: u32) -> Self {
        Self {
            file,
            own,
            work: None,
            held: false,
            lives: None,
            elsewhere: false,
            due: Instant::now(),
            last: None,
            owed: 0.0,
        }
    }

    /// Follows the file: written once this editor is chosen (`active`), read every `every` while
    /// something of its project moves (`moves`) without the focus. Never waited for. A lock is taken
    /// within `lock_tries` takings (`editor.lock_tries_most`).
    fn follow(
        &mut self,
        (active, moves): (bool, bool),
        (every, lock_tries): (Duration, u32),
        now: Instant,
    ) {
        if let Some((Ok(work), ())) = crate::answering::taken(&mut self.work) {
            match work {
                // Chosen while it was read: what it read is of before.
                Work::Read(_) if active => {}
                Work::Read(chosen) => {
                    self.elsewhere = chosen.is_some_and(|chosen| chosen != self.own);
                }
                Work::Taken(lives) => self.lives = lives.or(self.lives.take()),
            }
        }
        if active {
            self.elsewhere = false;
        } else {
            // Another editor may take the turn unseen: the next focus writes this one again.
            self.held = false;
        }
        let takes = active && !self.held;
        let reads = !active && moves && now >= self.due;
        if reads {
            self.due = now + every;
        }
        let Some(file) = self.file.clone().filter(|_| self.work.is_none()) else {
            return;
        };
        if !takes && !reads {
            return;
        }
        self.held |= takes;
        let (own, lives) = (self.own, self.lives.is_some());
        let work = move || {
            if takes {
                Work::Taken(take_turn(&file, own, (!lives).then_some(lock_tries)))
            } else {
                let chosen = turn_of(&file);
                Work::Read(
                    chosen.filter(|chosen| *chosen == own || lives_on(&file, *chosen, lock_tries)),
                )
            }
        };
        match crate::answering::start(TURN_WORK, || (), work) {
            Ok(answered) => self.work = Some((answered, ())),
            Err(error) => t3dd_base::say_error!("t3dd-editor: the turn of the project: {error}"),
        }
    }

    /// Lets go of the turn, as the editor closes: the other editors run again. Waits for the disk.
    pub(super) fn let_go(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        if turn_of(file) == Some(self.own)
            && let Err(error) = std::fs::remove_file(file)
        {
            t3dd_base::say_error!("t3dd-editor: the turn of the project: {error}");
        }
        if let Some(lives) = self.lives.take() {
            crate::child::let_go(lives, &lock_of(file, self.own));
        }
    }

    /// The project runs another way from now on: the images before count no more.
    fn runs_anew(&mut self) {
        (self.last, self.owed) = (None, 0.0);
    }

    /// Whether what moves asks an image at `now`, its project running as `runs`, and when it asks the
    /// next one at the latest ([`Running::live_turn`]); `making`, a world is being made; `showing`, the
    /// window shows something; `period`, the time between two images without the focus.
    fn image(
        &self,
        runs: Runs,
        (making, showing): (bool, bool),
        (period, now): (Duration, Instant),
    ) -> (bool, Option<Instant>) {
        match runs {
            // A work asked goes to its end, the project paused or not.
            _ if making => (showing, None),
            Runs::Whole => (showing, None),
            Runs::PausedElsewhere => (false, Some(self.due.max(now))),
            Runs::PausedUnseen => (false, None),
            Runs::Limited => {
                let next = self.next_after(period, now);
                (next.is_none(), next)
            }
        }
    }

    /// When the next image comes, `period` after the last one; none when it is due at `now`.
    fn next_after(&self, period: Duration, now: Instant) -> Option<Instant> {
        let next = self.last.map(|last| last + period);
        next.filter(|next| *next > now)
    }

    /// The steps the world plays now for its time to follow the clock, `period` a step: one an
    /// image at the rate of the screen, several when the images are fewer; at least `least`, which
    /// the image drawn plays. Never more than those of `most`: a machine put to sleep does not catch
    /// up.
    fn steps(&mut self, now: Instant, period: Duration, (least, most): (u32, Duration)) -> u32 {
        let before = self.last.replace(now).unwrap_or(now);
        let passed = now.saturating_duration_since(before).min(most);
        let owed = self.owed + passed.as_secs_f64() / period.as_secs_f64().max(f64::EPSILON);
        let played = owed.floor().max(f64::from(least)) as u32;
        self.owed = owed - f64::from(played);
        played
    }
}

/// The process the file `file` says chosen last.
fn turn_of(file: &Path) -> Option<u32> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

/// The lock beside `file` that the process `process` holds while it lives.
fn lock_of(file: &Path, process: u32) -> PathBuf {
    crate::kept_files::with_end(file, &format!(".{process}"))
}

/// Writes in `file` that the process `own` is the one chosen, its lock taken before, within
/// `lock_tries` takings, when it is not held yet: that lock.
fn take_turn(file: &Path, own: u32, lock_tries: Option<u32>) -> Option<std::fs::File> {
    let made = file.parent().map_or(Ok(()), std::fs::create_dir_all);
    let lives = lock_tries.and_then(|tries| {
        // A disk that keeps no lock: the others take this process for a living one all the same.
        crate::child::take_lock(&lock_of(file, own), tries)
            .ok()
            .flatten()
    });
    if let Err(error) = made.and_then(|()| std::fs::write(file, own.to_string())) {
        t3dd_base::say_error!("t3dd-editor: the turn of the project: {error}");
    }
    lives
}

/// Whether the process `process`, written in `file`, still lives: another holds its lock, or the
/// disk keeps none. The lock of one that ended without a word is removed.
fn lives_on(file: &Path, process: u32, lock_tries: u32) -> bool {
    let lock = lock_of(file, process);
    match crate::child::take_lock_where_kept(&lock, lock_tries) {
        Ok(Some(free)) => {
            crate::child::let_go(free, &lock);
            false
        }
        Ok(None) | Err(_) => true,
    }
}

impl Running {
    /// Follows whose turn it is to run, at `now`: said by the window, by its title and to a program;
    /// a run told to turn or to measure (`whole`) keeps every image.
    pub(super) fn follow_turns(&mut self, whole: bool, now: Instant) {
        let settings = self.session.settings.followed().project.now();
        let every = Duration::from_millis(u64::from(settings.turn_look_ms));
        let lock_tries = self.session.settings.editor().lock_tries_most;
        let active = self.active();
        let runs = if whole || self.quiet {
            Runs::Whole
        } else {
            let moves = settings.one_at_a_time && self.live_reason().is_some();
            self.turns.follow((active, moves), (every, lock_tries), now);
            let runs = runs_by(settings, (active, self.showing(), self.turns.elsewhere));
            recorded(runs, self.events.on())
        };
        // Told at each turn: a world made since is another one.
        self.session.swarm.hold(runs.said().is_some());
        if self.session.editor.runs == runs {
            return;
        }
        self.session.editor.runs = runs;
        self.turns.runs_anew();
        self.say_title();
        self.say_paused(runs == Runs::PausedElsewhere);
        self.session.debug.draw_less(runs == Runs::Limited);
        self.layer_stale = true;
        self.woken = true;
    }

    /// Writes the title of the main window: the program, its project, and that it is paused, which
    /// the system shows where the window itself is not seen.
    pub(super) fn say_title(&self) {
        let program = TITLE.text(self.language);
        let paused = self.session.editor.runs.said().filter(|_| !self.alone);
        let title = match paused {
            Some(label) => format!(
                "{program} – {} ({})",
                self.project.name,
                label.text(self.language)
            ),
            None => program.to_owned(),
        };
        self.window.set_title(&title);
    }

    /// Whether what moves asks an image now, and when it asks the next one at the latest: at once at
    /// the whole rate; never for a project paused; at the rate without the focus otherwise.
    pub(super) fn live_turn(&self, now: Instant) -> (bool, Option<Instant>) {
        if self.live_reason().is_none() {
            return (false, None);
        }
        self.turns.image(
            self.session.editor.runs,
            (self.making.is_some(), self.showing()),
            (self.unfocused_period(), now),
        )
    }

    /// The time between two images without the focus.
    fn unfocused_period(&self) -> Duration {
        unfocused_period(self.session.settings.followed().project.now())
    }

    /// Plays the steps of the world the images without the focus leave out, as an image is drawn at
    /// `now`: all but the one the image plays.
    pub(super) fn play_steps_left_out(&mut self, now: Instant) {
        if self.session.editor.runs == Runs::Limited {
            self.play_steps(now, 1);
        }
    }

    /// Plays the steps of the world of a window nobody sees whose project goes on all the same
    /// (`editor.project.pause_out_of_sight`), without an image; when the next ones are due, none when
    /// it pauses or nothing moves.
    pub(super) fn play_unseen(&mut self, now: Instant) -> Option<Instant> {
        let pauses = self
            .session
            .settings
            .followed()
            .project
            .now()
            .pause_out_of_sight;
        let rests = pauses || self.quiet || self.alone || self.showing();
        let elsewhere = self.session.editor.runs == Runs::PausedElsewhere;
        if rests || elsewhere || !self.session.swarm.moving() {
            return None;
        }
        let period = self.unfocused_period();
        let next = self.turns.next_after(period, now);
        if next.is_some() {
            return next;
        }
        self.play_steps(now, 0);
        Some(now + period)
    }

    /// Plays the steps the world owes to the clock at `now`, less the `drawn` ones an image plays.
    fn play_steps(&mut self, now: Instant, drawn: u32) {
        let period =
            Duration::from_secs_f64((f64::from(self.period_ms) / crate::readout::MILLI).max(0.0));
        let steps = self.turns.steps(now, period, (drawn, MOST_CAUGHT_UP));
        for _ in drawn..steps {
            if let Err(error) = self.session.swarm.step_and_draw(|_| Ok(())) {
                t3dd_base::say_error!("t3dd-editor: {error}");
                return;
            }
        }
    }
}

/// The most time a world without the focus catches up at once. Not a setting: a stop of the machine,
/// not a pace; past it the world goes on from where it stood.
const MOST_CAUGHT_UP: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use std::sync::Weak;

    use t3dd_command::Registry;

    use super::super::engine_change::tests::{Told, in_a_loop, serves};
    use super::*;
    use crate::test_kit::until;

    /// Fixed (test): the rate of the screen the images are counted on.
    const SCREEN_HZ: u32 = 120;

    /// The images the window of `turns` asks in the second after `start`, its project running as
    /// `runs`, limited to `limit` a second without the focus.
    fn images_of(turns: &mut Turns, runs: Runs, limit: u32, start: Instant) -> u32 {
        let (step, period) = (
            Duration::from_secs(1) / SCREEN_HZ,
            Duration::from_secs(1) / limit,
        );
        turns.runs_anew();
        let mut images = 0;
        for turn in 0..SCREEN_HZ {
            let now = start + Duration::from_secs(1) * turn / SCREEN_HZ;
            if turns.image(runs, (false, true), (period, now)).0 {
                images += 1;
                turns.steps(now, step, (1, MOST_CAUGHT_UP));
            }
        }
        images
    }

    /// The settings of the turns act as they are written: a hidden project pauses, or goes on; the
    /// images without the focus are thirty a second, as many as asked, or all; another project chosen
    /// pauses this one, or both run. Fault posed: one of them not read → its line of the settings
    /// changes nothing.
    #[test]
    fn the_settings_of_the_turns_change_how_a_project_runs() {
        let (_turn, _host, mut session, mut link) = crate::test_kit::opened_on_host(0);
        let (hidden, beside) = ((false, false, false), (false, true, false));
        let chosen_elsewhere = (false, true, true);
        let now = |session: &crate::session::Session, seen| {
            let settings = session.settings.followed().project.now();
            (runs_by(settings, seen), unfocused_period(settings))
        };
        let second = Duration::from_secs(1);
        assert_eq!(now(&session, hidden).0, Runs::PausedUnseen);
        assert_eq!(now(&session, beside), (Runs::Limited, second / 30));
        assert_eq!(now(&session, chosen_elsewhere).0, Runs::PausedElsewhere);

        let mut writes = |session: &mut _, name, words| {
            let written = crate::test_kit::write_setting(session, &mut link, name, Some(words));
            assert!(written.is_ok(), "{name}: {written:?}");
        };
        writes(
            &mut session,
            ProjectSettings::PAUSE_OUT_OF_SIGHT_NAME,
            "false",
        );
        assert_eq!(now(&session, hidden).0, Runs::Limited, "it goes on");
        writes(&mut session, ProjectSettings::UNFOCUSED_RATE_HZ_NAME, "24");
        assert_eq!(now(&session, beside), (Runs::Limited, second / 24));
        writes(&mut session, ProjectSettings::ONE_AT_A_TIME_NAME, "false");
        assert_eq!(now(&session, chosen_elsewhere).0, Runs::Limited, "both run");
        writes(&mut session, ProjectSettings::UNFOCUSED_RATE_HZ_NAME, "0");
        assert_eq!(now(&session, beside).0, Runs::Whole, "no limit");
    }

    /// The focus given back, the very next image is due at once, then one at each image of the screen:
    /// none is lost to the wait of the limit. Fault posed: the rule of the limit read whatever the
    /// focus → the images go on at the limit under the hand of the person.
    #[test]
    fn the_focus_given_back_asks_an_image_at_once_at_the_whole_rate() {
        const LIMIT: u32 = 30;
        let seen = |active| {
            runs(Seen {
                active,
                showing: true,
                elsewhere: false,
                pauses: true,
                limited: true,
            })
        };
        let (screen, start) = (Duration::from_secs(1) / SCREEN_HZ, Instant::now());
        let period = Duration::from_secs(1) / LIMIT;
        let mut turns = Turns::of(None, 1);
        let _played = turns.steps(start, screen, (1, MOST_CAUGHT_UP));
        let at =
            |turns: &Turns, active, now| turns.image(seen(active), (false, true), (period, now));
        let next = start + screen;
        assert_eq!(
            at(&turns, false, next),
            (false, Some(start + period)),
            "it waits"
        );
        turns.runs_anew();
        assert_eq!(
            at(&turns, true, next),
            (true, None),
            "the next image, at once"
        );
        assert_eq!(images_of(&mut turns, seen(true), LIMIT, next), SCREEN_HZ);
        assert_eq!(images_of(&mut turns, seen(false), LIMIT, next), LIMIT);
    }

    /// Two projects in the tabs of a window, a third and a fourth each in a window of its own: whatever
    /// window is chosen, and whatever tab it shows, one project alone asks images, as many as if it
    /// were open alone; the window with tabs has one engine, that of the tab shown. The window with
    /// tabs is the loop of the editor with its engines; the others, processes of their own in the
    /// editor, are here their turn alone. Faults posed: the turn of another window not looked at → two
    /// projects draw; the engine of the tab left kept → two engines in one window.
    #[test]
    fn projects_in_tabs_and_in_windows_have_one_engine_that_draws() {
        const LIMIT: u32 = 30;
        let folder = t3dd_base::test_support::TestFolder::new("turns-mixed");
        let file = folder.path().join(TURN_FILE);
        let mut windows = [1, 2, 3].map(|own| Turns::of(Some(file.clone()), own));
        // The images each window asks in a second, the one of the rank `chosen` chosen last, a window
        // of the editor having the focus or not.
        let mut images = |chosen: usize, focus: bool| {
            let settled = until(|| {
                for (rank, turns) in windows.iter_mut().enumerate() {
                    let bounds = (Duration::ZERO, crate::test_kit::lock_tries());
                    turns.follow((focus && rank == chosen, true), bounds, Instant::now());
                }
                let mut ranks = windows.iter().enumerate();
                turn_of(&file) == Some(windows[chosen].own)
                    && ranks.all(|(rank, turns)| turns.elsewhere == (rank != chosen))
            });
            assert!(settled, "each window knows the one chosen");
            let mut rank = 0;
            windows.each_mut().map(|turns| {
                let runs = runs(Seen {
                    active: focus && rank == chosen,
                    showing: true,
                    elsewhere: turns.elsewhere,
                    pauses: true,
                    limited: true,
                });
                rank += 1;
                images_of(turns, runs, LIMIT, Instant::now())
            })
        };

        let mut host = crate::test_kit::host_turn();
        let tabs = [host.alone(), host.alone()];
        let (kept, _) = in_a_loop(|tell, said| {
            let mut before: Option<Weak<Registry>> = None;
            let mut shows = |tab: usize| {
                let (project, facts) = (tabs[tab].project(), tabs[tab].facts_with_runtime());
                let _told = tell.send(Told::Tab(project, facts, true));
                if let Some(left) = before.replace(serves(said)) {
                    assert!(
                        until(|| left.strong_count() == 0),
                        "one engine in the window"
                    );
                }
            };
            shows(0);
            assert_eq!(images(0, true), [SCREEN_HZ, 0, 0]);
            shows(1);
            assert_eq!(images(0, true), [SCREEN_HZ, 0, 0], "the other tab");
            assert_eq!(images(1, true), [0, SCREEN_HZ, 0]);
            assert_eq!(
                images(1, false),
                [0, LIMIT, 0],
                "another program has the focus"
            );
            assert_eq!(images(2, true), [0, 0, SCREEN_HZ]);
            shows(0);
            assert_eq!(images(0, true), [SCREEN_HZ, 0, 0], "chosen again");
        });
        assert!(kept, "the first project as it was left");
    }

    /// A journal that records keeps the whole rate without the focus, and never ends a pause. Fault
    /// posed: the images limited under a journal, a project nobody sees drawn for it.
    #[test]
    fn a_journal_that_records_keeps_the_whole_rate_and_no_pause_ends_for_it() {
        assert_eq!(recorded(Runs::Limited, true), Runs::Whole);
        assert_eq!(recorded(Runs::Limited, false), Runs::Limited);
        for paused in [Runs::PausedUnseen, Runs::PausedElsewhere] {
            assert_eq!(recorded(paused, true), paused);
        }
    }

    /// The project chosen last runs whole; the others pause, seen or not; one nobody sees pauses,
    /// one seen without the focus is limited, unless its settings say otherwise. Faults posed: the
    /// place of two rules exchanged → two projects run at once; the limit kept with the focus.
    #[test]
    fn one_project_runs_whole_and_the_others_pause_or_slow_down() {
        let front = Seen {
            active: true,
            showing: true,
            elsewhere: false,
            pauses: true,
            limited: true,
        };
        let behind = Seen {
            active: false,
            ..front
        };
        let hidden = Seen {
            showing: false,
            ..behind
        };
        for (seen, expected) in [
            (front, Runs::Whole),
            (behind, Runs::Limited),
            (hidden, Runs::PausedUnseen),
            (
                Seen {
                    limited: false,
                    ..behind
                },
                Runs::Whole,
            ),
            (
                Seen {
                    pauses: false,
                    ..hidden
                },
                Runs::Limited,
            ),
            (
                Seen {
                    elsewhere: true,
                    ..behind
                },
                Runs::PausedElsewhere,
            ),
            (
                Seen {
                    elsewhere: true,
                    ..hidden
                },
                Runs::PausedElsewhere,
            ),
            (
                Seen {
                    elsewhere: true,
                    ..front
                },
                Runs::Whole,
            ),
        ] {
            assert_eq!(runs(seen), expected, "{seen:?}");
        }
    }

    /// Two editors: the one chosen takes the turn, the other learns it and pauses, and runs again
    /// once the first closed. Fault posed: the turn never let go → an editor alone paused for ever.
    #[test]
    fn the_editor_chosen_takes_the_turn_and_gives_it_back_as_it_closes() {
        let folder = t3dd_base::test_support::TestFolder::new("turns");
        let file = folder.path().join("deeper").join(TURN_FILE);
        let (mut one, mut two) = (
            Turns::of(Some(file.clone()), 1),
            Turns::of(Some(file.clone()), 2),
        );
        let follow = |turns: &mut Turns, active: bool| {
            let bounds = (Duration::ZERO, crate::test_kit::lock_tries());
            turns.follow((active, true), bounds, Instant::now());
        };
        assert!(until(|| {
            follow(&mut one, true);
            turn_of(&file) == Some(1)
        }));
        assert!(until(|| {
            follow(&mut two, true);
            turn_of(&file) == Some(2)
        }));
        assert!(until(|| {
            follow(&mut one, false);
            one.elsewhere
        }));
        assert!(!two.elsewhere);
        one.let_go();
        assert_eq!(turn_of(&file), Some(2), "only its own turn is let go");
        two.let_go();
        assert!(until(|| {
            follow(&mut one, false);
            !one.elsewhere
        }));
    }

    /// The turn is written again at each return of the focus, though the other editor took it unseen;
    /// and an editor that crashed, its number left in the file, pauses nobody. Faults posed: the turn
    /// believed held through the loss of the focus → two engines run whole; the number read without
    /// its lock → an editor paused by a dead one.
    #[test]
    fn the_focus_takes_the_turn_again_and_a_dead_editor_holds_it_no_more() {
        let folder = t3dd_base::test_support::TestFolder::new("turns-again");
        let file = folder.path().join(TURN_FILE);
        let (mut one, mut two) = (
            Turns::of(Some(file.clone()), 1),
            Turns::of(Some(file.clone()), 2),
        );
        let follow = |turns: &mut Turns, (active, moves): (bool, bool)| {
            let bounds = (Duration::ZERO, crate::test_kit::lock_tries());
            turns.follow((active, moves), bounds, Instant::now());
        };
        let front = (true, true);
        let takes = |turns: &mut Turns| {
            let own = turns.own;
            until(|| {
                follow(turns, front);
                turn_of(&file) == Some(own) && turns.lives.is_some()
            })
        };
        assert!(takes(&mut one));
        // Nothing of it moves: it reads nothing while the other is chosen.
        follow(&mut one, (false, false));
        assert!(takes(&mut two));
        assert!(!one.elsewhere, "not known");
        assert!(takes(&mut one), "chosen again");
        assert!(until(|| {
            follow(&mut two, (false, true));
            two.elsewhere
        }));
        // The system lets its lock go with the process: no word, its number left.
        drop(one);
        assert_eq!(turn_of(&file), Some(1));
        assert!(until(|| {
            follow(&mut two, (false, true));
            !two.elsewhere
        }));
        assert!(!lock_of(&file, 1).exists(), "nothing of it is left");
    }

    /// What the card is given in a second of a window seen without the focus, on a screen of 120 images
    /// a second: the images of the limit, each worth one of the focus, so a quarter of the work at 30
    /// images a second; the world plays the steps of the whole second. Faults posed: the time of the
    /// last image not looked at → every image drawn; the steps left out not played → a slow world.
    #[test]
    fn without_the_focus_the_card_gets_the_images_of_the_limit_and_the_world_every_step() {
        let start = Instant::now();
        let step = Duration::from_secs(1) / SCREEN_HZ;
        for limit in [30, 24, 10] {
            let mut turns = Turns::of(None, 1);
            let period = Duration::from_secs(1) / limit;
            let (mut images, mut steps) = (0, 0);
            for turn in 0..SCREEN_HZ {
                let now = start + Duration::from_secs(1) * turn / SCREEN_HZ;
                if turns.next_after(period, now).is_none() {
                    images += 1;
                    steps += turns.steps(now, step, (1, MOST_CAUGHT_UP));
                }
            }
            println!("limit {limit}: {images} images for the card, {SCREEN_HZ} with the focus");
            assert!(images <= limit && images + 1 >= limit, "{images}, {limit}");
            let left = SCREEN_HZ / limit;
            assert!((SCREEN_HZ - left..=SCREEN_HZ).contains(&steps), "{steps}");
        }
    }

    /// At a third of the images, the world plays three steps an image: its time follows the clock,
    /// the parts of a step kept. Fault posed: one step an image → a world three times slower.
    #[test]
    fn the_world_keeps_its_step_whatever_the_images() {
        let mut turns = Turns::of(None, 1);
        let start = Instant::now();
        // Times a sum of floating-point numbers holds whole: a step every 1/32 s.
        let period = Duration::from_micros(31_250);
        let bounds = (0, MOST_CAUGHT_UP);
        assert_eq!(turns.steps(start, period, bounds), 0);
        let mut played = 0;
        for image in 1..=30 {
            played += turns.steps(start + period * 3 / 2 * image, period, bounds);
        }
        assert_eq!(played, 45, "a step and a half an image");
        let late = start + Duration::from_secs(60);
        assert_eq!(turns.steps(late, period, bounds), 32, "no long catch-up");
        // Images faster than the steps, each playing one: what they played ahead is given back.
        for image in 1..=4 {
            let now = late + period / 2 * image;
            assert_eq!(turns.steps(now, period, (1, MOST_CAUGHT_UP)), 1);
        }
        assert_eq!(turns.steps(late + period * 5, period, bounds), 1);
    }
}
