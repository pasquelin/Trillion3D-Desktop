//! The stop the system asks of the editor (`SIGTERM`, the end of a session, Ctrl+C): heard for the whole
//! life of the program, whether its engine runs, stopped or never started. The editor then closes in
//! order, asking nothing of a person who may not be there: the changes not saved go in a rescue copy,
//! offered at the next launch. `engine.stop` alone never closes it.

use t3dd_engine::ProgramStopWatch;
use t3dd_engine::settings::foundation::StopSettings;

use super::{App, Wake};
use crate::closing::Leaving;
use crate::desk::{LoopTurn, WakeSender};
use crate::engine_settings::EngineSettings;

/// The watch of the stop signals of the system, and whether one asked the editor to close.
#[derive(Debug)]
pub(super) struct SystemStop {
    /// None when `engine.stop.system_signals` is off, or when the system gives no signal.
    watch: Option<ProgramStopWatch>,
    settings: StopSettings,
    /// Whether the settings the host resolved were taken: like the host, the editor reads them once,
    /// and again for the host of each project opened.
    resolved: bool,
    proxy: WakeSender,
    asked: bool,
}

impl SystemStop {
    /// Listens as the declared defaults say, until the host resolved its own.
    pub(super) fn listening(proxy: WakeSender) -> Self {
        let mut stop = Self {
            watch: None,
            settings: StopSettings::default(),
            resolved: false,
            proxy,
            asked: false,
        };
        stop.listen();
        stop
    }

    /// Listens anew, before the watch held goes: no signal finds nobody.
    fn listen(&mut self) {
        let proxy = self.proxy.clone();
        let tell = Box::new(move || proxy.send(Wake::SystemStop));
        self.watch = ProgramStopWatch::start(&self.settings, tell);
    }

    /// Takes the settings the host resolved, once `settings` holds them.
    fn follow(&mut self, settings: &EngineSettings) {
        if self.resolved {
            return;
        }
        let Some(held) = stop_settings(settings) else {
            return;
        };
        self.resolved = true;
        if held != self.settings {
            self.settings = held;
            self.listen();
        }
    }

    /// Another host serves the editor: the settings it resolved are taken in place of those before.
    pub(super) fn follow_next_host(&mut self) {
        self.resolved = false;
    }

    /// Whether the system asked the editor to close.
    pub(super) const fn asked(&self) -> bool {
        self.asked
    }

    /// The system asks the editor to close.
    pub(super) fn ask(&mut self) {
        self.asked = true;
    }
}

/// What `settings` hold of `engine.stop.*`; none while the window has not read them.
fn stop_settings(settings: &EngineSettings) -> Option<StopSettings> {
    let whole = |name| u32::try_from(settings.whole(name)?).ok();
    Some(StopSettings {
        user_files_budget_ms: whole(StopSettings::USER_FILES_BUDGET_MS_NAME)?,
        system_signals: settings.switched_on(StopSettings::SYSTEM_SIGNALS_NAME)?,
        first_signal_exit_ms: whole(StopSettings::FIRST_SIGNAL_EXIT_MS_NAME)?,
        second_signal_exit_ms: whole(StopSettings::SECOND_SIGNAL_EXIT_MS_NAME)?,
        last_drain_ms: whole(StopSettings::LAST_DRAIN_MS_NAME)?,
    })
}

impl App {
    /// Closes the editor when the system asked it; whether the turn ends there. Its changes not saved,
    /// those of the projects not shown comprised, are kept in a rescue copy as it ends ([`App::finish`]). Without a folder for it, the person is
    /// asked, as for any close, rather than lose them without a word.
    pub(super) fn follow_system_stop(&mut self, turn: &LoopTurn<'_>) -> bool {
        if let Some(running) = self.running.as_ref() {
            self.system_stop.follow(&running.session.settings);
        }
        if !self.system_stop.asked() {
            return false;
        }
        let unattended = self.options.unattended();
        if let Some(running) = self.running.as_mut() {
            let editor = &running.session.editor;
            let kept = editor.rescue.folder.is_some() || unattended;
            if crate::tabs::unsaved_state(editor).is_some() && !kept {
                running.events.fact(format_args!(
                    "the system asks the editor to close: its changes have no rescue copy, the person is asked"
                ));
                running.quit_begins();
                if let Some(leaving) = running.ask_before_closing(Leaving::Quit) {
                    running.leave_now(leaving, false, crate::command::Source::Window);
                }
                // Asked again, the system is heard again: it never ends the editor meanwhile.
                self.system_stop.asked = false;
                self.system_stop.listen();
                return false;
            }
            running
                .events
                .fact(format_args!("the system asks the editor to close"));
        }
        turn.exit();
        true
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Arc;

    use crate::test_kit::{HostTestFolder, run_options};
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_platform::LoopWaker;

    use super::*;
    use crate::desk::Desk;
    use crate::engine_host::{EDITOR_PROGRAM, HostStart, HostWake, arguments};

    /// A loop nothing turns.
    struct Still;

    impl LoopWaker for Still {
        fn wake(&self) {}
    }

    /// The editor run with `options`, made before the turn of the test on the host, on the project of
    /// `folder`, its window not open yet.
    pub(in crate::app) fn unopened(options: crate::args::Options, folder: &HostTestFolder) -> App {
        let host = HostStart::begin(
            arguments(&folder.project(), &[], &folder.facts()),
            (TEST_WAIT_LIMIT, TEST_WAIT_LIMIT),
            &crate::engine_settings::FOLLOWED,
            (HostWake::new(), EDITOR_PROGRAM),
        );
        let (proxy, _wakes) = WakeSender::new(Arc::new(Still));
        let events = crate::events_log::EventsLog::off();
        let app = App::new(
            options,
            host,
            proxy,
            (events, crate::lines_out::LinesOut::default()),
        );
        assert!(app.running.is_none());
        app
    }

    /// The system asks the editor to close before its window opens: it opens none, and leaves at that
    /// turn. `engine.stop` asks nothing of it. Fault posed: the wake lost without a window, the editor
    /// opens and stays.
    #[test]
    fn the_editor_leaves_when_the_system_asks_it() {
        let options = run_options([]);
        let mut held = crate::test_kit::host_turn();
        let folder = held.alone();
        let mut app = unopened(options, &folder);
        let desk = Desk::default();
        let turn = LoopTurn::at_event(&desk);
        app.about_to_wait(&turn);
        assert!(!turn.end().0, "nothing asked");
        app.take_wake(Wake::SystemStop);
        let turn = LoopTurn::at_event(&desk);
        app.resumed(&turn);
        assert!(app.running.is_none() && app.failure.is_none(), "no window");
        app.about_to_wait(&turn);
        assert!(turn.end().0, "it leaves");
    }

    /// What the host resolved of `engine.stop.*` is read whole, and heard so from then on. Fault posed: a
    /// name its lines do not have, and the editor listens on the declared defaults for good.
    #[test]
    fn the_settings_of_the_host_are_followed() {
        let (_turn, _host, session, _link) = crate::test_kit::opened_on_host(0);
        let (proxy, _wakes) = WakeSender::new(Arc::new(Still));
        let mut stop = SystemStop {
            watch: None,
            settings: StopSettings {
                system_signals: false,
                ..StopSettings::default()
            },
            resolved: false,
            proxy,
            asked: false,
        };
        stop.listen();
        assert!(stop.watch.is_none(), "`engine.stop.system_signals` is off");
        stop.follow(&session.settings);
        assert_eq!(
            (stop.resolved, &stop.settings),
            (true, &StopSettings::default())
        );
        assert!(stop.watch.is_some(), "on for the host");
    }
}
