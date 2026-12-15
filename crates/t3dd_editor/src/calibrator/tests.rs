//! The tests of the calibrator, time 0 and 2 (docs/design/mires.md, amendment 1, A1.12): each says
//! the fault it catches.

use super::*;
use crate::session::{Host, Session};
use crate::ui::{Inputs, Ui};
use t3dd_controls::widgets::test_kit::canvas as sized_canvas;
use t3dd_controls::widgets::{Event, Key, Mods};

/// The registry of the commands and a session of the editor.
fn opened() -> (Host, Session) {
    crate::test_kit::opened(0)
}

/// Calls the command `name` with `json`, applied at the boundary: its code of refusal, and the
/// view it answers, if it answers one.
fn called(
    (host, session): (&mut Host, &mut Session),
    name: &str,
    json: &str,
) -> (Option<String>, Option<u32>) {
    if let Some(refused) = host.call_json(name, json) {
        return (
            refused.error_code().map(|code| code.as_str().to_owned()),
            None,
        );
    }
    host.boundary(session);
    let Some(envelope) = host.answer() else {
        panic!("{name} answers");
    };
    let view = envelope
        .result_as::<crate::command::ViewResult>()
        .map(|result| result.view);
    (
        envelope.error_code().map(|code| code.as_str().to_owned()),
        view,
    )
}

/// Plans the command `name` with `json`, as a dry run: its code of refusal, if refused.
fn planned((host, session): (&mut Host, &mut Session), name: &str, json: &str) -> Option<String> {
    if let Some(refused) = host.dry_json(name, json) {
        return refused.error_code().map(|code| code.as_str().to_owned());
    }
    host.boundary(session);
    let Some(envelope) = host.answer() else {
        panic!("{name} answers its plan");
    };
    envelope.error_code().map(|code| code.as_str().to_owned())
}

/// Opens `name` (with `backend`, if given) in the calibrator by its command: the view it answers.
fn open(host_session: (&mut Host, &mut Session), name: &str, backend: Option<&str>) -> u32 {
    let json = match backend {
        Some(backend) => format!(r#"{{"name": "{name}", "backend": "{backend}"}}"#),
        None => format!(r#"{{"name": "{name}"}}"#),
    };
    let (code, view) = called(host_session, "editor.calibrator.open", &json);
    assert_eq!(code, None, "{name} opens");
    view.unwrap_or_else(|| panic!("{name} answers its view"))
}

/// Paints the calibrator of `session` at 1 pixel a point in a tab of 1 200 by 800 points, as the
/// window shows it in `inputs` (followed first).
fn painted(inputs: &mut Inputs, ui: &mut Ui, session: &Session) -> t3dd_controls::canvas::Canvas {
    let text = crate::test_kit::text(1.0);
    inputs.look = crate::test_kit::look(1.0);
    let kept = &session.editor.kept().calibrator;
    inputs
        .calibrator
        .follow(kept, Language::French, inputs.look.panes.1);
    let mut canvas = sized_canvas(1200, 800);
    ui.begin_under();
    let mut painter = Paint {
        canvas: &mut canvas,
        text: &text,
        scale: 1.0,
        language: Language::French,
        ui,
        inputs,
    };
    paint(&mut painter, Rect::new(0, 0, 1200, 800), kept);
    canvas
}

/// The fault: a test scene of the catalogue missing from Tools › Debug, listed twice, or under the
/// heading of another family; the submenu missing from Tools. Each test scene is listed once,
/// under the heading of its family, the families in the order of the contract; then the test
/// images, a row per backend; the bar holds the submenu in Tools.
#[test]
fn the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family() {
    let mut heading = None;
    let mut seen = [0_u32; SCENE_COUNT];
    let mut families = Vec::new();
    for row in MENU {
        match row {
            MenuRow::Heading(label) => {
                heading = Some(label);
                families.push(label);
            }
            MenuRow::Open(Subject::Scene(place)) => {
                assert_eq!(
                    heading,
                    Some(family_label(SCENES[place].family)),
                    "{} under its family",
                    SCENES[place].name
                );
                seen[place] += 1;
            }
            MenuRow::Open(Subject::TestImage(_)) => assert_eq!(heading, Some(Label::TestImages)),
            _ => {}
        }
    }
    assert!(
        seen.iter().all(|count| *count == 1),
        "each test scene once: {seen:?}"
    );
    let mut expected: Vec<Label> = SceneFamily::ALL
        .iter()
        .map(|one| family_label(*one))
        .collect();
    expected.push(Label::TestImages);
    assert_eq!(
        families, expected,
        "the families in the order of the contract"
    );
    assert_eq!(MENU[0], MenuRow::Calibrator);
    assert_eq!(MENU[MENU_ROWS - 1], MenuRow::CloseAll);
    let tools = crate::shell::MENUS
        .iter()
        .find(|(title, _)| *title == Label::MenuTools)
        .map(|(_, lines)| *lines)
        .unwrap_or_default();
    assert!(
        tools
            .iter()
            .any(|line| line.row == crate::shell::Row::Debug),
        "Tools holds Debug"
    );
    // The command lists the same rows.
    let (mut host, mut session) = opened();
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.menu.get",
        "{}",
    );
    assert_eq!(code, None);
}

/// The fault: a test scene the engine does not play yet shown active, or greyed without saying
/// why. Each is greyed, plays nothing from the menu, and says the lots it waits for, in the row and
/// in the answer of `editor.calibrator.menu.get`; a test image of a backend the program takes is
/// active.
#[test]
fn a_test_scene_not_yet_playable_is_greyed_and_says_what_it_waits_for() {
    let kept = CalibratorKept::new();
    for row in MENU {
        let MenuRow::Open(Subject::Scene(place)) = row else {
            continue;
        };
        assert!(!row.enabled(&kept), "{} greyed", SCENES[place].name);
        assert_eq!(row.action(), None);
        let words = row.words(Language::English);
        assert!(
            words.contains(SCENES[place].waits_for),
            "{words} says it waits for {}",
            SCENES[place].waits_for
        );
    }
    assert!(MenuRow::Open(Subject::TestImage(BackendChoice::Reference)).enabled(&kept));
    let (mut host, mut session) = opened();
    host.call_json("editor.calibrator.menu.get", "{}");
    host.boundary(&mut session);
    let Some(envelope) = host.answer() else {
        panic!("the menu answers");
    };
    let menu = envelope
        .result_as::<crate::command::DebugMenu>()
        .cloned()
        .unwrap_or_default();
    assert_eq!(menu.rows.len(), MENU_ROWS);
    for (row, said) in MENU.iter().zip(&menu.rows) {
        if let MenuRow::Open(Subject::Scene(place)) = row {
            assert!(!said.enabled);
            assert!(
                said.why
                    .as_deref()
                    .is_some_and(|why| why.contains(SCENES[*place].waits_for)),
                "{said:?}"
            );
        }
    }
}

/// The fault: a test scene chosen in the list launching a program, or placing nothing. Chosen in
/// the list of the first free pane, a greyed test scene is opened by its command in a pane that
/// describes it (its name, its two sentences, what it waits for) and runs nothing.
#[test]
fn a_greyed_test_scene_chosen_in_the_list_places_a_pane_that_describes_it() {
    let (mut host, mut session) = opened();
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    painted(&mut inputs, &mut ui, &session);
    let Some(list) = ui.rect_of(Hit::CalibratorList) else {
        panic!("the list is in the free pane");
    };
    // The third row of the list, under the head of its columns.
    let look = crate::test_kit::look(1.0);
    let row = 2;
    let at = (
        (list.x + 10) as f32,
        (list.y + look.control * (row + 1) + look.control / 2) as f32,
    );
    let (_, action) = list_event(
        &mut inputs.calibrator,
        Event::Down(at, Mods::NONE),
        (&look, Language::French),
        list,
    );
    let Some(Action::CalibratorOpen(subject)) = action else {
        panic!("the row chosen opens its test scene: {action:?}");
    };
    assert_eq!(subject, Subject::Scene(usize::try_from(row).unwrap_or(0)));
    let view = open((&mut host, &mut session), subject.name(), None);
    let kept = &session.editor.kept().calibrator;
    let Some(placed) = kept.view(view) else {
        panic!("a view is placed");
    };
    assert!(
        !placed.apart && !placed.plays(),
        "in a pane, running nothing"
    );
    inputs
        .calibrator
        .follow(kept, Language::French, look.panes.1);
    let Some(shown) = inputs.calibrator.view(view) else {
        panic!("its pane shows");
    };
    assert_eq!(shown.state, ViewState::Describing);
    let scene = &SCENES[2];
    // In the language of the window: its sentences in French.
    let [shows, ..] = crate::sample_data::scene_words(2, Language::French);
    for said in [scene.name, shows, scene.waits_for] {
        assert!(
            shown.words().contains(said),
            "{} says {said}",
            shown.words()
        );
    }
}

/// The fault: a second test scene put in place of the first. The second opens beside it: two
/// views in panes, the tab in the layout of two side by side, the two panes laid apart.
#[test]
fn a_second_test_scene_opens_beside_the_first() {
    let (mut host, mut session) = opened();
    let first = open((&mut host, &mut session), "idle-core", None);
    let second = open((&mut host, &mut session), "scale-core", None);
    let kept = &session.editor.kept().calibrator;
    assert_eq!(
        kept.paned().map(|view| view.id).collect::<Vec<_>>(),
        [first, second]
    );
    assert_eq!(kept.layout(), PaneLayout::SideBySide);
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    painted(&mut inputs, &mut ui, &session);
    let (left, right) = (
        inputs.calibrator.laid_at(first),
        inputs.calibrator.laid_at(second),
    );
    assert!(left.w > 0 && right.w > 0, "{left:?} {right:?}");
    assert!(left.right() <= right.x, "side by side: {left:?} {right:?}");
    // The same test scene opens twice.
    let again = open((&mut host, &mut session), "idle-core", None);
    assert_ne!(again, first);
}

/// The fault: a fifth view put in a fifth pane, or refused. Past four panes, a view opens in a
/// window of its own; `editor.calibrator.status` says so; put back in a pane while four are
/// taken, it is refused by its name; one closed, it comes back.
#[test]
fn a_fifth_test_scene_opens_in_a_window_of_its_own() {
    let (mut host, mut session) = opened();
    let views: Vec<u32> = [
        "idle-core",
        "scale-core",
        "shadows",
        "reflections",
        "transparency",
    ]
    .iter()
    .map(|name| open((&mut host, &mut session), name, None))
    .collect();
    let kept = &session.editor.kept().calibrator;
    assert_eq!(kept.paned_count(), MOST_PANES);
    assert_eq!(kept.layout(), PaneLayout::Four);
    assert!(
        kept.view(views[4]).is_some_and(|view| view.apart),
        "the fifth apart"
    );
    let attach = format!(r#"{{"view": {}, "place": "pane"}}"#, views[4]);
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.view.move",
        &attach,
    );
    assert_eq!(code.as_deref(), Some("editor.too_few_panes"));
    // Its plan says the same refusal, nothing applied.
    assert_eq!(
        planned(
            (&mut host, &mut session),
            "editor.calibrator.view.move",
            &attach
        )
        .as_deref(),
        Some("editor.too_few_panes")
    );
    let close = format!(r#"{{"view": {}}}"#, views[0]);
    assert_eq!(
        called((&mut host, &mut session), "editor.calibrator.close", &close).0,
        None
    );
    assert_eq!(
        called(
            (&mut host, &mut session),
            "editor.calibrator.view.move",
            &attach
        )
        .0,
        None
    );
    assert!(
        session
            .editor
            .kept()
            .calibrator
            .view(views[4])
            .is_some_and(|view| !view.apart),
        "back in the pane freed"
    );
    // Asked in a pane while the four are taken: refused, never put in a window unasked.
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.open",
        r#"{"name": "shadows", "place": "pane"}"#,
    );
    assert_eq!(code.as_deref(), Some("editor.too_few_panes"));
    // A test image in a window of its own plays nothing until that window shows it; back in a
    // pane, it plays.
    let mut kept = CalibratorKept::new();
    let image = kept.open(
        Subject::TestImage(BackendChoice::Reference),
        Some(Place::Window),
    );
    assert!(kept.view(image).is_some_and(|view| !view.plays()));
    let launch = kept.view(image).map(|view| view.launches);
    assert_eq!(kept.set_apart(image, false), Ok(()));
    assert!(kept.view(image).is_some_and(View::plays));
    // A launch of its own: the thread of the one before never takes its folder or its image.
    assert_ne!(kept.view(image).map(|view| view.launches), launch);
    let Some(now) = kept.view(image).map(|view| view.launches) else {
        panic!("the view is kept");
    };
    assert!(kept.view(image).is_some_and(|view| view.takes(now)));
    assert!(
        !kept
            .view(image)
            .is_some_and(|view| launch.is_some_and(|old| view.takes(old))),
        "the image of the launch before is let go"
    );
    // Gone to a window of its own, it takes no image, even of the launch it waited for.
    assert_eq!(kept.set_apart(image, true), Ok(()));
    assert!(!kept.view(image).is_some_and(|view| view.takes(now)));
}

/// The fault: a test scene that times what the screen shows played in a pane. Each one opened has
/// a pane that says it is played in the window of its own program, never an image of it.
#[test]
fn a_timed_test_scene_never_opens_in_a_pane() {
    let (mut host, mut session) = opened();
    let timed: Vec<&SceneSample> = SCENES.iter().filter(|scene| scene.timed).collect();
    assert!(timed.iter().any(|scene| scene.name == "cadence-under-load"));
    let (mut inputs, look) = (Inputs::new(), crate::test_kit::look(1.0));
    for scene in timed {
        let view = open((&mut host, &mut session), scene.name, None);
        let kept = &session.editor.kept().calibrator;
        assert!(
            kept.view(view).is_some_and(|view| !view.plays()),
            "{}",
            scene.name
        );
        inputs
            .calibrator
            .follow(kept, Language::English, look.panes.1);
        let said = inputs.calibrator.view(view).map_or("", ViewShown::words);
        assert!(
            said.contains(Label::PlayedInWindow.text(Language::English)),
            "{said}"
        );
    }
}

/// The fault: the link to the settings of a test scene opening another page than the one of its
/// first domain. `idle-core` opens the page of the scheduler's settings, `motion-reprojection`
/// that of the rendering; with `own`, the page of the test scenes' own settings.
#[test]
fn the_settings_link_of_a_test_scene_opens_the_window_on_its_domains() {
    let (mut host, mut session) = opened();
    for (name, domain) in [("idle-core", "task"), ("motion-reprojection", "gpu")] {
        let view = open((&mut host, &mut session), name, None);
        for (own, domain) in [(false, domain), (true, OWN_DOMAIN)] {
            let json = format!(r#"{{"view": {view}, "own": {own}}}"#);
            let (code, _) = called(
                (&mut host, &mut session),
                "editor.calibrator.settings.open",
                &json,
            );
            assert_eq!(code, None);
            let kept = session.editor.kept();
            assert!(kept.settings_open);
            assert_eq!(
                kept.settings_view.page,
                Some(crate::config::domain_page(domain)),
                "{name}, own {own}"
            );
        }
    }
    assert_eq!(
        crate::config::domain_page("task"),
        crate::sample_data::PageId::Quality
    );
    assert_eq!(
        crate::config::domain_page("gpu"),
        crate::sample_data::PageId::Rendering
    );
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.settings.open",
        r#"{"view": 999}"#,
    );
    assert_eq!(code.as_deref(), Some("editor.no_view"));
}

/// The fault: a row of Tools › Debug that acts out of the registry. Each row that plays names a
/// command the registry holds; the layouts, the boundaries, the buttons of a pane too.
#[test]
fn every_row_of_the_debug_menu_plays_a_command() {
    let (host, _session) = opened();
    let mut actions: Vec<Action> = MENU.iter().filter_map(|row| row.action()).collect();
    actions.push(Action::CalibratorCloseAll);
    assert!(
        actions.len() > 2,
        "the calibrator, the test images and closing them all"
    );
    actions.extend([
        Action::CalibratorClose(1),
        Action::CalibratorSettings(1),
        Action::CalibratorRestart(1),
        Action::CalibratorChoose(1),
        Action::CalibratorToPane(1),
        Action::CalibratorShare(SplitEdge::Across, 0.5),
    ]);
    actions.extend(PaneLayout::ALL.map(Action::CalibratorLayout));
    for action in actions {
        let name = action.with_args(false, |name, _| name);
        assert!(host.resolves(name), "{action:?} names {name}");
    }
}

/// The fault: the closed calibrator keeping a pane, a program or a thread. With no view, the tab
/// keeps one pane and its list; closing every view drops their panes; the status lists none.
#[test]
fn the_calibrator_closed_leaves_nothing_running() {
    let (mut host, mut session) = opened();
    let view = open((&mut host, &mut session), "test-image", Some("reference"));
    assert!(
        session
            .editor
            .kept()
            .calibrator
            .view(view)
            .is_some_and(View::plays)
    );
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.close",
        r#"{"all": true}"#,
    );
    assert_eq!(code, None);
    let kept = &session.editor.kept().calibrator;
    assert!(kept.views().is_empty() && kept.chosen().is_none());
    let mut shown = CalibratorShown::new();
    let look = crate::test_kit::look(1.0);
    shown.follow(kept, Language::English, look.panes.1);
    assert!(shown.views.is_empty(), "no pane kept");
    // What follows the calibrator launches a program only for a view that plays.
    assert!(kept.views().iter().all(|view| !view.plays()));
    let (code, _) = called((&mut host, &mut session), "editor.calibrator.status", "{}");
    assert_eq!(code, None);
    // The tab closed by its ×: its views close with it, no program left for a tab not shown.
    open((&mut host, &mut session), "test-image", Some("reference"));
    let documents = &session.editor.kept().documents;
    let tab = (0..documents.count())
        .find(|tab| documents.document(*tab) == Some(CALIBRATOR_DOCUMENT))
        .unwrap_or(usize::MAX);
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.document.close",
        &format!(r#"{{"tab": {tab}}}"#),
    );
    assert_eq!(code, None);
    assert!(session.editor.kept().calibrator.views().is_empty());
}

/// The fault: the details of a test scene chosen missing, or lent to the scene. With the calibrator
/// in front and a view chosen, the details name its test scene, its family, what it waits for;
/// the language changes the words of the panes.
#[test]
fn the_details_describe_the_test_scene_chosen() {
    let (mut host, mut session) = opened();
    let view = open((&mut host, &mut session), "shadows", None);
    let json = format!(r#"{{"view": {view}}}"#);
    assert_eq!(
        called(
            (&mut host, &mut session),
            "editor.calibrator.set_chosen",
            &json
        )
        .0,
        None
    );
    assert_eq!(session.editor.kept().calibrator.chosen(), Some(view));
    assert!(
        session.editor.kept().documents.shown() == Some(CALIBRATOR_DOCUMENT),
        "the calibrator in front"
    );
    let mut shown = CalibratorShown::new();
    let look = crate::test_kit::look(1.0);
    let kept = &session.editor.kept().calibrator;
    shown.follow(kept, Language::English, look.panes.1);
    let english = shown
        .view(view)
        .map(|one| one.words().to_owned())
        .unwrap_or_default();
    assert!(
        shown.follow(kept, Language::French, look.panes.1),
        "the language changes the words"
    );
    let french = shown
        .view(view)
        .map(|one| one.words().to_owned())
        .unwrap_or_default();
    assert_ne!(english, french);
    assert!(
        french.contains(Label::FamilyShadows.text(Language::French)),
        "{french}"
    );
    let Some(place) = SCENES.iter().position(|scene| scene.name == "shadows") else {
        panic!("the test scene shadows is in the catalogue");
    };
    let [shows, right, measures] = crate::sample_data::scene_words(place, Language::French);
    for sentence in [shows, right, measures] {
        assert!(french.contains(sentence), "{french} says {sentence}");
    }
}

/// The fault: a test scene whose sentences are missing or left in English in a language of the
/// style. Every test scene has its three sentences in every language, none empty, and none but
/// the English ones in English (the words of a test scene are the same only where a name is).
#[test]
fn every_test_scene_says_its_sentences_in_every_language() {
    for (place, scene) in SCENES.iter().enumerate() {
        let english = crate::sample_data::scene_words(place, Language::English);
        for language in Language::ALL {
            let words = crate::sample_data::scene_words(place, language);
            assert!(
                words.iter().all(|sentence| !sentence.is_empty()),
                "{} in {language:?}",
                scene.name
            );
            if language != Language::English {
                for (sentence, (said, theirs)) in words.iter().zip(english).enumerate() {
                    assert_ne!(
                        *said, theirs,
                        "{} in {language:?}, sentence {sentence}: left in English",
                        scene.name
                    );
                }
            }
        }
    }
}

/// The fault: a layout that cannot be chosen by a click or the keys, as the web's switch can; one
/// that cannot hold the views in panes set without a word; the layout shown played again; a pane
/// whose head is drawn by hand, its buttons not noted. With two views side by side, every layout
/// plays by a click and by the arrows, Home and End, but the layout shown; « one » is refused by
/// its command, saying why; each pane notes its settings and its close in its head, and a test
/// scene, which runs no program, no button that launches one again.
#[test]
fn every_layout_plays_and_its_command_refuses_and_each_pane_notes_the_buttons_of_its_head() {
    let (mut host, mut session) = opened();
    let first = open((&mut host, &mut session), "idle-core", None);
    let second = open((&mut host, &mut session), "scale-core", None);
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    painted(&mut inputs, &mut ui, &session);
    let Some(run) = ui.rect_of(Hit::CalibratorLayouts) else {
        panic!("the run of the layouts is noted as one piece");
    };
    let look = crate::test_kit::look(1.0);
    let middle = |rect: Rect| {
        let (x, y) = rect.centre();
        (x as f32, y as f32)
    };
    // The places of the segments, as the run lays them.
    let Some(measured) = inputs.calibrator.measured else {
        panic!("the words of the run are measured once painted");
    };
    let kept = &session.editor.kept().calibrator;
    assert_eq!(layout_chosen(kept), 1, "two side by side shown");
    let places: Vec<Rect> = Segmented::places(&look, run, &measured.layouts).collect();
    let mut give = |event| layouts_event(&mut inputs.calibrator, event, (&look, run), kept).1;
    let click = |give: &mut dyn FnMut(Event<'static>) -> Option<Action>, at| {
        give(Event::Down(at, Mods::NONE));
        give(Event::Up(at, Mods::NONE))
    };
    // Every segment plays, as the web's switch: « one » too, refused by its command below.
    assert_eq!(
        click(&mut give, middle(places[0])),
        Some(Action::CalibratorLayout(PaneLayout::Single))
    );
    assert_eq!(
        click(&mut give, middle(places[1])),
        None,
        "shown: nothing to play"
    );
    assert_eq!(
        click(&mut give, middle(places[3])),
        Some(Action::CalibratorLayout(PaneLayout::Three))
    );
    // The keys walk the run, round from the ends.
    let key = |key| Event::Key(key, Mods::NONE);
    assert_eq!(
        give(key(Key::Right)),
        Some(Action::CalibratorLayout(PaneLayout::Stacked))
    );
    assert_eq!(
        give(key(Key::End)),
        Some(Action::CalibratorLayout(PaneLayout::Four))
    );
    assert_eq!(
        give(key(Key::Home)),
        Some(Action::CalibratorLayout(PaneLayout::Single))
    );
    assert_eq!(
        give(key(Key::Left)),
        Some(Action::CalibratorLayout(PaneLayout::Single)),
        "the one before the shown"
    );
    // The layout that cannot hold the two views: refused by its command, saying why.
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.layout.set",
        r#"{"layout": "one"}"#,
    );
    assert_eq!(code.as_deref(), Some("editor.too_few_panes"));
    assert_eq!(
        session.editor.kept().calibrator.layout(),
        PaneLayout::SideBySide
    );
    for view in [first, second] {
        let room = inputs.calibrator.laid_at(view);
        let head_bottom = room.y;
        for hit in [
            Action::CalibratorSettings(view),
            Action::CalibratorClose(view),
        ] {
            let Some(place) = ui.rect_of(Hit::Act(hit)) else {
                panic!("{hit:?} noted in the head of its pane");
            };
            assert_eq!(
                place.bottom() + (look.panel_head - place.h) / 2,
                head_bottom,
                "{hit:?}"
            );
        }
        assert_eq!(
            ui.rect_of(Hit::Act(Action::CalibratorRestart(view))),
            None,
            "a test scene launches nothing again"
        );
    }
}

/// The fault: a layout that drops a view in a pane; a boundary not kept. A layout of fewer panes
/// than the views in panes is refused by its name; a boundary set is kept and shown.
#[test]
fn the_layouts_keep_every_view_and_the_boundaries_are_kept() {
    let (mut host, mut session) = opened();
    open((&mut host, &mut session), "idle-core", None);
    open((&mut host, &mut session), "scale-core", None);
    let refused = called(
        (&mut host, &mut session),
        "editor.calibrator.layout.set",
        r#"{"layout": "one"}"#,
    );
    assert_eq!(refused.0.as_deref(), Some("editor.too_few_panes"));
    let four = called(
        (&mut host, &mut session),
        "editor.calibrator.layout.set",
        r#"{"layout": "four"}"#,
    );
    assert_eq!(four.0, None);
    assert_eq!(session.editor.kept().calibrator.layout(), PaneLayout::Four);
    let split = called(
        (&mut host, &mut session),
        "editor.calibrator.split.set",
        r#"{"edge": "down", "share": 0.25}"#,
    );
    assert_eq!(split.0, None);
    assert_eq!(
        session.editor.kept().calibrator.share(SplitEdge::Down),
        Some(0.25)
    );
    // Every name of a layout names one back.
    for layout in PaneLayout::ALL {
        assert_eq!(
            named(&LAYOUT_NAMES, name_of(&LAYOUT_NAMES, layout)),
            Some(layout)
        );
    }
}

/// The fault: a pane drawn again allocating (D4). The tab of the calibrator with four panes, one of
/// them the list, painted a second time allocates nothing.
#[test]
fn drawing_the_panes_allocates_nothing() {
    let (mut host, mut session) = opened();
    for name in ["idle-core", "cadence-under-load", "shadows"] {
        open((&mut host, &mut session), name, None);
    }
    let set = called(
        (&mut host, &mut session),
        "editor.calibrator.layout.set",
        r#"{"layout": "four"}"#,
    );
    assert_eq!(set.0, None);
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    let text = crate::test_kit::text(1.0);
    inputs.look = crate::test_kit::look(1.0);
    let kept = session.editor.kept().calibrator.clone();
    inputs
        .calibrator
        .follow(&kept, Language::French, inputs.look.panes.1);
    let mut canvas = sized_canvas(1200, 800);
    let mut draw = |inputs: &mut Inputs, ui: &mut Ui| {
        ui.begin_under();
        let mut painter = Paint {
            canvas: &mut canvas,
            text: &text,
            scale: 1.0,
            language: Language::French,
            ui,
            inputs,
        };
        paint(&mut painter, Rect::new(0, 0, 1200, 800), &kept);
    };
    // The first drawing lays the words and the glyphs in the caches of the text.
    draw(&mut inputs, &mut ui);
    let counted = allocation_counter::measure(|| draw(&mut inputs, &mut ui));
    assert_eq!(counted.count_total, 0, "nothing allocated");
}

/// The fault: an image of the editor allocating while a test image is shown (D4). With the test
/// image of the reference shown in its pane, the tab painted again allocates nothing, and the
/// image is drawn, not the empty pane.
#[test]
fn showing_a_test_image_allocates_nothing_per_image() {
    let (mut host, mut session) = opened();
    let view = open((&mut host, &mut session), TEST_IMAGE, Some("reference"));
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    let text = crate::test_kit::text(1.0);
    inputs.look = crate::test_kit::look(1.0);
    let kept = session.editor.kept().calibrator.clone();
    inputs
        .calibrator
        .follow(&kept, Language::French, inputs.look.panes.1);
    let red = [255_u8, 0, 0, 255].repeat(64 * 48);
    let Some(shown) = inputs.calibrator.view_mut(view) else {
        panic!("its pane");
    };
    if let Err(error) = shown.image.show((64, 48), &red) {
        panic!("{error}");
    }
    shown.set_state(ViewState::Shown, Language::French);
    let mut canvas = sized_canvas(1200, 800);
    let draw = |inputs: &mut Inputs, ui: &mut Ui, canvas: &mut t3dd_controls::canvas::Canvas| {
        ui.begin_under();
        let mut painter = Paint {
            canvas,
            text: &text,
            scale: 1.0,
            language: Language::French,
            ui,
            inputs,
        };
        paint(&mut painter, Rect::new(0, 0, 1200, 800), &kept);
    };
    draw(&mut inputs, &mut ui, &mut canvas);
    let counted = allocation_counter::measure(|| draw(&mut inputs, &mut ui, &mut canvas));
    assert_eq!(counted.count_total, 0, "nothing allocated per image");
    let room = inputs.calibrator.laid_at(view);
    let (x, y) = room.middle_px();
    assert_eq!(
        canvas.pixel(x, y),
        Some(t3dd_controls::canvas::rgb(255, 0, 0)),
        "the image is drawn in its pane"
    );
}

/// The fault: the row of a backend the program does not take shown active. Vulkan and Direct3D
/// 12 are greyed, saying the program does not take them; opened, their pane says so and runs
/// nothing.
#[test]
fn a_backend_absent_greys_its_row_with_the_reason() {
    let kept = CalibratorKept::new();
    let english = Language::English;
    for backend in TEST_IMAGE_BACKENDS {
        let row = MenuRow::Open(Subject::TestImage(backend));
        let held = backend_held(backend);
        assert_eq!(row.enabled(&kept), held, "{backend:?}");
        if !held {
            let words = row.words(english);
            let name = backend_words(backend, english);
            assert!(
                words.contains(name) && words.contains("does not take"),
                "{words}"
            );
            let subject = Subject::TestImage(backend);
            assert!(subject.described(english).contains("does not take"));
        }
    }
}

/// The fault: a program that fails leaving its pane mute. Its pane says why, in the words the
/// program gave.
#[test]
fn a_test_image_that_failed_says_why_in_its_pane() {
    let mut kept = CalibratorKept::new();
    let view = kept.open(Subject::TestImage(BackendChoice::Reference), None);
    let mut shown = CalibratorShown::new();
    shown.follow(&kept, Language::English, 0.5);
    let why = "device-closed";
    let Some(pane) = shown.view_mut(view) else {
        panic!("the view is shown");
    };
    let failure = crate::child::Failure {
        what: crate::child::Failed::Ended,
        about: String::new(),
        said: why.to_owned(),
    };
    pane.set_state(ViewState::Failed(failure), Language::French);
    assert!(pane.words().contains(why), "{}", pane.words());
    assert!(
        pane.words().contains("le programme s’est terminé en échec"),
        "said in the language of the window: {}",
        pane.words()
    );
}

/// The fault: a list of views of `--open calibrator.…` with a wrong name opens the views before it
/// and stops halfway. Every name is read first: a wrong one refuses the whole list, named back.
#[test]
fn a_list_of_views_with_a_wrong_name_is_refused_whole() {
    assert_eq!(
        subjects_named("test-image@reference,test-image@metal"),
        Ok(vec![
            Subject::TestImage(BackendChoice::Reference),
            Subject::TestImage(BackendChoice::Metal),
        ])
    );
    assert_eq!(
        subjects_named("test-image@reference,no-such-scene,test-image@metal"),
        Err("no-such-scene")
    );
    assert_eq!(subjects_named("idle-core@metal"), Err("idle-core@metal"));
}

/// The fault: a view gone to a window of its own, which does not exist yet, shown nowhere and
/// out of reach. The tab says how many views wait for their window, and its button brings the
/// first back to a pane, by its command; none waiting, the line is gone.
#[test]
fn the_views_waiting_for_their_window_are_said_and_brought_back_to_a_pane() {
    let (mut host, mut session) = opened();
    let view = open((&mut host, &mut session), "idle-core", None);
    let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
    painted(&mut inputs, &mut ui, &session);
    let back = Hit::Act(Action::CalibratorToPane(view));
    assert_eq!(ui.rect_of(back), None, "nothing waits");
    let away = format!(r#"{{"view": {view}, "place": "window"}}"#);
    let (code, _) = called(
        (&mut host, &mut session),
        "editor.calibrator.view.move",
        &away,
    );
    assert_eq!(code, None);
    painted(&mut inputs, &mut ui, &session);
    assert!(ui.rect_of(back).is_some(), "its button is noted");
    assert!(
        inputs.calibrator.waiting_words.ends_with(": 1"),
        "{}",
        inputs.calibrator.waiting_words
    );
    // The button plays the command of the move, back to a pane.
    let name = Action::CalibratorToPane(view).with_args(false, |name, _| name);
    assert_eq!(name, "editor.calibrator.view.move");
    let back_json = format!(r#"{{"view": {view}, "place": "pane"}}"#);
    let (code, _) = called((&mut host, &mut session), name, &back_json);
    assert_eq!(code, None);
    assert!(
        session
            .editor
            .kept()
            .calibrator
            .view(view)
            .is_some_and(|kept| !kept.apart),
        "back in a pane"
    );
    painted(&mut inputs, &mut ui, &session);
    assert_eq!(ui.rect_of(back), None, "the line gone");
    // Five views: the fifth waits, the four panes taken; its button greyed, its bubble saying why.
    let fifth = ["scale-core", "shadows", "reflections", "transparency"]
        .map(|name| open((&mut host, &mut session), name, None))[3];
    painted(&mut inputs, &mut ui, &session);
    assert!(
        session
            .editor
            .kept()
            .calibrator
            .view(fifth)
            .is_some_and(|kept| kept.apart),
        "the fifth apart"
    );
    assert_eq!(
        ui.rect_of(Hit::Act(Action::CalibratorToPane(fifth))),
        None,
        "greyed: plays nothing"
    );
    assert!(
        ui.rect_of(Hit::Refused(Label::PanesTakenHint)).is_some(),
        "noted with why"
    );
}

/// The fault: a change of `editor.calibrator.list_column_share` that waits for the next command
/// to show. Each version of the settings is taken once, at once; the same version reads nothing.
#[test]
fn a_change_of_the_settings_of_the_calibrator_applies_at_once() {
    let mut shown = CalibratorShown::new();
    let mut settings = crate::settings::CalibratorSettings::default();
    assert!(
        !shown.follow_settings(&settings, 1),
        "the defaults, nothing moved"
    );
    settings.list_column_share = 0.3;
    assert!(shown.follow_settings(&settings, 2), "a new version, taken");
    assert!((shown.column_share - 0.3).abs() < f64::EPSILON);
    settings.list_column_share = 0.4;
    assert!(
        !shown.follow_settings(&settings, 2),
        "the same version, not read again"
    );
    assert!((shown.column_share - 0.3).abs() < f64::EPSILON);
}

/// The fault: the line of the views waiting for their window, its button played or greyed, or
/// the bubble of a segment, allocating at an image. Drawn again, with a view in a window of its
/// own and its button played, then with the four panes taken and its button greyed, and the
/// bubble of the segment under the pointer read: nothing allocated.
#[test]
fn the_line_of_the_views_waiting_and_the_bubble_of_a_segment_allocate_nothing() {
    for names in [
        &["idle-core", "scale-core"][..],
        &[
            "idle-core",
            "scale-core",
            "shadows",
            "reflections",
            "transparency",
        ][..],
    ] {
        let (mut host, mut session) = opened();
        let views: Vec<u32> = names
            .iter()
            .map(|name| open((&mut host, &mut session), name, None))
            .collect();
        // Two views: the second sent to a window of its own, the button played. Five: the fifth
        // apart, the four panes taken, the button greyed.
        if views.len() == 2 {
            let away = format!(r#"{{"view": {}, "place": "window"}}"#, views[1]);
            let (code, _) = called(
                (&mut host, &mut session),
                "editor.calibrator.view.move",
                &away,
            );
            assert_eq!(code, None);
        }
        let (mut inputs, mut ui) = (Inputs::new(), Ui::new());
        let text = crate::test_kit::text(1.0);
        inputs.look = crate::test_kit::look(1.0);
        let look = inputs.look;
        let kept = session.editor.kept().calibrator.clone();
        inputs
            .calibrator
            .follow(&kept, Language::French, inputs.look.panes.1);
        let mut canvas = sized_canvas(1200, 800);
        let mut draw = |inputs: &mut Inputs, ui: &mut Ui| {
            ui.begin_under();
            let mut painter = Paint {
                canvas: &mut canvas,
                text: &text,
                scale: 1.0,
                language: Language::French,
                ui,
                inputs,
            };
            paint(&mut painter, Rect::new(0, 0, 1200, 800), &kept);
        };
        draw(&mut inputs, &mut ui);
        let greyed = views.len() > 2;
        let played = ui
            .rect_of(Hit::Act(Action::CalibratorToPane(views[views.len() - 1])))
            .is_some();
        let refused = ui.rect_of(Hit::Refused(Label::PanesTakenHint)).is_some();
        assert_eq!((played, refused), (!greyed, greyed), "{names:?}");
        // The pointer over the third segment: its bubble.
        let Some(run) = ui.rect_of(Hit::CalibratorLayouts) else {
            panic!("the run is noted");
        };
        let Some(measured) = inputs.calibrator.measured else {
            panic!("its words are measured");
        };
        let third = Segmented::places(&look, run, &measured.layouts)
            .nth(2)
            .map(|place| {
                let (x, y) = place.centre();
                (x as f32, y as f32)
            })
            .unwrap_or_default();
        layouts_event(
            &mut inputs.calibrator,
            Event::Move(third, Mods::NONE),
            (&look, run),
            &kept,
        );
        assert!(
            inputs.calibrator.layout_tip(&look, run).is_some(),
            "its bubble"
        );
        let counted = allocation_counter::measure(|| {
            draw(&mut inputs, &mut ui);
            let _ = inputs.calibrator.layout_tip(&look, run);
        });
        assert_eq!(counted.count_total, 0, "{names:?}: nothing allocated");
    }
}
