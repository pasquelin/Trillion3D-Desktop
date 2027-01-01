//! Where a person goes as a window closes
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! the main one closes its project and gives its place to the window of the projects; that one, no
//! project being open, quits the editor. What the settings change of it, and of another project that
//! opens, is read here too.

use super::*;
use crate::settings::{AfterLastClose, ProjectSettings};

/// What the button of the system asks of the main window, the editor up and followed by a person or
/// not (`quiet`): its project closes, the editor stays. None: the loop ends, a run nobody follows, or
/// an editor that is not up yet.
pub(super) fn closing_main(quiet: Option<bool>) -> Option<Action> {
    (quiet == Some(false)).then_some(Action::ProjectClose)
}

/// The command that closes the window `kind`: that of the projects quits an editor without a project
/// (`alone`), which has no other.
pub(super) fn closing_of(kind: WindowKind, alone: bool) -> Action {
    if kind == WindowKind::Projects && alone {
        Action::Quit
    } else {
        Action::Window(kind, false)
    }
}

/// What follows the last project closed, `kept` the choice kept (`editor.project.after_last_close`);
/// nothing at the launch, which nothing closed.
pub(super) fn after_last_close(kept: AfterLastClose, launch: bool) -> Option<Action> {
    (kept == AfterLastClose::Quit && !launch).then_some(Action::Quit)
}

/// Where another project opens, one being open, by `settings` (`editor.project.open_second`); none, the
/// person is asked. Nobody is in a run nobody follows (`quiet`): it takes the place of the one shown.
pub(super) fn second_opens(settings: &ProjectSettings, quiet: bool) -> Option<OpenSecond> {
    match settings.open_second {
        OpenSecond::Ask if quiet => Some(OpenSecond::Replace),
        OpenSecond::Ask => None,
        place => Some(place),
    }
}

/// Whether the window of the projects offers the one of example, by `settings`
/// (`editor.project.show_example`); never once the person hid it, the setting under way (`hidden`).
pub(super) fn offers_example(settings: &ProjectSettings, hidden: bool) -> bool {
    settings.show_example && !hidden
}

/// The question asked before the editor quits with nothing to lose, when the person wants it
/// (`editor.project.confirm_quit`, `asks`) and is there to answer.
pub(super) fn quit_question(asks: bool, quiet: bool, language: Language) -> Option<Question> {
    let words = |label: Label| label.text(language);
    (asks && !quiet).then(|| Question {
        title: words(Label::QuitTitle).to_owned(),
        message: words(Label::QuitMessage).to_owned(),
        confirm: words(Label::Quit),
        cancel: words(Label::SetCancel),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::{opened, opened_on_host, played, write_setting};
    use t3dd_command::Status;

    /// The button of the main window closes the project and shows the window of the projects, the
    /// editor going on; the button of that one then quits. While a project is open it closes that
    /// window alone. Played by the commands the two buttons call, without a window. Faults posed: the
    /// loop left at the first button → the editor quits; the window of the projects closed as any other
    /// → an editor without a window that never ends.
    #[test]
    fn the_main_window_closed_leads_to_the_projects_and_these_closed_quit() {
        let (mut host, mut session) = opened(0);
        session.editor.scene.in_project("/work/Castle".into());
        session
            .editor
            .change
            .serves("/work/Castle".to_owned(), false);
        let projects = WindowKind::Projects;
        assert_eq!(closing_of(projects, false), Action::Window(projects, false));

        let Some(closes) = closing_main(Some(false)) else {
            panic!("the editor stays");
        };
        assert_eq!(
            played(&mut host, &mut session, closes),
            Some(Status::Pending)
        );
        assert_eq!(session.editor.change.step(), ChangeStep::Closing);
        assert!(session.editor.close.is_none(), "the editor goes on");
        session.editor.change.engine_stopped();
        session.editor.change.close();
        let alone = session.editor.change.closed();
        assert!(alone, "no project is open");
        let shows = Action::Window(projects, true);
        assert!(played(&mut host, &mut session, shows).is_some());
        assert!(session.editor.kept().windows[projects.rank()]);

        let quits = closing_of(projects, alone);
        assert!(played(&mut host, &mut session, quits).is_some());
        assert!(session.editor.close.is_some(), "the editor quits");

        for ends in [None, Some(true)] {
            assert_eq!(closing_main(ends), None, "nobody follows it: {ends:?}");
        }
        assert_eq!(
            closing_of(WindowKind::Modules, true),
            Action::Window(WindowKind::Modules, false)
        );
    }

    /// The two settings of the way out act as they are written: the last project closed shows the
    /// projects, or quits; the editor quits without a word, or asks, Enter keeping it open. Neither
    /// acts at the launch nor in a run nobody follows. Faults posed: the choice kept not read → the
    /// editor stays; the launch counted as a close → an editor that quits as it opens.
    #[test]
    fn the_settings_of_the_way_out_quit_or_ask_as_they_are_written() {
        const AFTER: &str = "editor.project.after_last_close";
        const CONFIRM: &str = "editor.project.confirm_quit";
        let (_turn, _host, mut session, mut link) = opened_on_host(0);
        let read = |session: &Session| {
            let project = session.settings.followed().project.now();
            (project.after_last_close, project.confirm_quit)
        };
        let (after, asks) = read(&session);
        assert_eq!(after_last_close(after, false), None, "the projects show");
        assert_eq!(quit_question(asks, false, Language::English), None);

        // The window writes a choice by its rank.
        let quit = (AfterLastClose::Quit as usize).to_string();
        for (name, words) in [(AFTER, quit.as_str()), (CONFIRM, "true")] {
            let written = write_setting(&mut session, &mut link, name, Some(words));
            assert!(written.is_ok(), "{name}: {written:?}");
        }
        let (after, asks) = read(&session);
        assert_eq!(after_last_close(after, false), Some(Action::Quit));
        assert_eq!(after_last_close(after, true), None, "at the launch");
        let asked = quit_question(asks, false, Language::English);
        assert_eq!(
            asked.map(|asked| asked.confirm),
            Some(Label::Quit.text(Language::English))
        );
        assert_eq!(quit_question(asks, true, Language::English), None);
    }

    /// The settings of what opens act as they are written: another project asks where it goes, or goes
    /// where its line says; the example is offered, or not; the editor opens on the last project, or
    /// on the window of the projects. Fault posed: one of them not read → its line of the settings
    /// changes nothing.
    #[test]
    fn the_settings_of_what_opens_change_what_the_editor_opens() {
        use crate::settings::AtLaunch;
        let (_turn, _host, mut session, mut link) = opened_on_host(0);
        let second = |session: &Session, quiet| {
            second_opens(session.settings.followed().project.now(), quiet)
        };
        let example = |session: &Session, hidden| {
            offers_example(session.settings.followed().project.now(), hidden)
        };
        // Whether the editor opens without a project, one being known.
        let without = |settings: &crate::engine_settings::EngineSettings| {
            let project = settings.followed().project.now();
            let Ok(crate::args::Parsed::Run(mut options)) = crate::args::parse([]) else {
                panic!("an editor opened alone");
            };
            options.opens_on((project.at_launch, ""), || Some("/last".into()));
            options.no_project
        };
        assert_eq!(second(&session, false), None, "asked");
        assert_eq!(second(&session, true), Some(OpenSecond::Replace));
        assert!(example(&session, false) && !example(&session, true));
        assert!(!without(&session.settings), "the last project");

        let mut writes = |session: &mut Session, name, words: &str| {
            let written = write_setting(session, &mut link, name, Some(words));
            assert!(written.is_ok(), "{name}: {written:?}");
        };
        for place in [OpenSecond::Tab, OpenSecond::Replace, OpenSecond::Window] {
            // The window writes a choice by its rank.
            let rank = (place as usize).to_string();
            writes(&mut session, ProjectSettings::OPEN_SECOND_NAME, &rank);
            assert_eq!(second(&session, false), Some(place));
        }
        writes(&mut session, ProjectSettings::SHOW_EXAMPLE_NAME, "false");
        assert!(!example(&session, false));
        let window = (AtLaunch::ProjectsWindow as usize).to_string();
        writes(&mut session, ProjectSettings::AT_LAUNCH_NAME, &window);
        // It acts at the next launch, which reads what was written.
        assert!(!without(&session.settings), "nothing closes under the hand");
        let next = crate::engine_settings::EngineSettings::without_host_given(
            String::new(),
            &[(
                ProjectSettings::AT_LAUNCH_NAME,
                "projects_window".to_owned(),
            )],
        );
        assert!(without(&next), "the window of the projects");
    }
}
