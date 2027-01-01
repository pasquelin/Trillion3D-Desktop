//! The module `system_ui` in a host of the modules, over the reference loop of the windows on a
//! thread of its own: what its commands answer, on a system served and on the others.

use std::thread::JoinHandle;

use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
use t3dd_base::{ErrorCode, HostKind, HostSet};
use t3dd_module::PresentModule;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
use t3dd_module::Switch;
use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
use t3dd_platform::{
    LineWindows, ReleaseWait, SurfaceLine, SurfaceState, WindowHeader, WindowId, WindowMode,
    WindowNotice, WindowSpec,
};

use hosted::args;

#[path = "../tests/common/hosted.rs"]
mod hosted;

/// The module, under an identity Windows and Linux take for none: no test here notifies a person for real.
static UNKNOWN: crate::SystemUiModule =
    crate::SystemUiModule::new(|_| {}).known_as("no identity", "The tests");

/// The module of the tests, over a state of the windows the test places itself.
static SYSTEM_UI: PresentModule = PresentModule::new(
    crate::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &UNKNOWN,
);

/// The module over the reference loop, which runs on a thread standing for the main one.
struct Hosted {
    // Dropped first: it asks the loop to leave.
    over: Option<hosted::Hosted>,
    main: Option<JoinHandle<()>>,
}

impl Hosted {
    fn new() -> Self {
        let client = hosted::client();
        let loop_client = client.clone();
        let main = std::thread::spawn(move || {
            let (backend, _events, _passages) =
                ReferenceBackend::new(NativeLog::default(), vec![one_display()]);
            hosted::run_loop(&loop_client, Box::new(backend));
        });
        Self {
            over: Some(hosted::Hosted::new(&SYSTEM_UI, client, &[])),
            main: Some(main),
        }
    }
}

impl core::ops::Deref for Hosted {
    type Target = hosted::Hosted;

    fn deref(&self) -> &hosted::Hosted {
        self.over.as_ref().unwrap_or_else(|| panic!("in place"))
    }
}

impl core::ops::DerefMut for Hosted {
    fn deref_mut(&mut self) -> &mut hosted::Hosted {
        self.over.as_mut().unwrap_or_else(|| panic!("in place"))
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        drop(self.over.take());
        if let Some(main) = self.main.take() {
            let _ = main.join();
        }
    }
}

/// The arguments of a row, after the window.
const ROW: &str = ",\"top_pt\":8.0,\"height_pt\":28.0,\"left_pt\":14.0";

/// A window whose header is ours is refused, by `code`.
fn assert_own_refused(hosted: &Hosted, code: ErrorCode) {
    let spec = WindowSpec {
        title: "header".into(),
        size_px: None,
        mode: WindowMode::Windowed,
        decorations: false,
        header: WindowHeader::Own,
        ime: false,
        placement: t3dd_platform::WindowPlacement::default(),
    };
    let answer = hosted.client.request_create(&spec);
    assert_eq!(answer.map_err(|error| error.code()), Err(code));
}

#[test]
fn system_buttons_answer_on_every_system() {
    let mut hosted = Hosted::new();
    let framed = hosted.window(WindowHeader::System);
    let served = cfg!(any(target_os = "macos", target_os = "linux", windows));
    let status = hosted.call("system_ui.status", "{}");
    assert!(
        status.contains(&format!("\"available\":{served}")),
        "{status}"
    );
    let said = hosted.call("system_ui.buttons.get", &args(framed, ""));
    assert!(said.contains("\"placement\":\"system\""), "{said}");
    let refused = hosted.call("system_ui.buttons.set", &args(framed, ROW));
    let code = if served {
        crate::codes::HEADER_NOT_OWN
    } else {
        crate::codes::UNAVAILABLE
    };
    assert!(refused.contains(code.as_str()), "{refused}");
    // A row with a part missing is refused on every system.
    let refused = hosted.call("system_ui.buttons.set", &args(framed, ",\"top_pt\":8.0"));
    assert!(refused.contains("row_invalid"), "{refused}");
}

/// Where nothing serves it: a window whose header is ours is refused by its name.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
#[test]
fn a_header_of_ours_is_said_unavailable() {
    let hosted = Hosted::new();
    assert_own_refused(&hosted, t3dd_platform::codes::HEADER_UNAVAILABLE);
}

/// Under Linux and Windows the buttons to draw are said with the row, by the layout of the setting, and
/// why they are ours; what the desktop chose is said on every system. Fault posed: the line of the
/// headers not handed to the loop → the window is refused.
#[cfg(any(target_os = "linux", windows))]
#[test]
fn the_buttons_to_draw_are_read_by_a_command() {
    let mut hosted = Hosted::new();
    let own = hosted.window(WindowHeader::Own);
    let _set = hosted.call("system_ui.buttons.set", &args(own, ROW));
    let mut said = String::new();
    until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
        said = hosted.call("system_ui.buttons.get", &args(own, ""));
        said.contains("\"button\":\"close\"")
    });
    assert!(said.contains("\"button\":\"close\""), "{said}");
    assert!(said.contains("\"placement\":\"placed\""), "{said}");
    let status = hosted.call("system_ui.status", "{}");
    let (by, because, alert) = if cfg!(windows) {
        ("per_window", "image_opaque", "system")
    } else {
        ("interface", "system_has_none", "absent")
    };
    assert!(
        said.contains(&format!("\"interface_because\":\"{because}\"")),
        "{said}"
    );
    assert!(
        status.contains(&format!("\"buttons\":\"{by}\"")),
        "{status}"
    );
    assert!(
        status.contains(&format!("\"alert\":\"{alert}\"")),
        "{status}"
    );
}

/// The desktop is asked from the first turn of the loop under Linux, where its answer comes at any
/// time after; never elsewhere. Where it does not answer, the fallbacks of the settings hold. Fault
/// posed: the following of the desktop never started → not asked for ever under Linux.
#[test]
fn what_the_desktop_chose_is_said_on_every_system() {
    let mut hosted = Hosted::new();
    let mut said = hosted.call("system_ui.desktop.get", "{}");
    if cfg!(target_os = "linux") {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            said = hosted.call("system_ui.desktop.get", "{}");
            !said.contains("\"source\":\"not_asked\"")
        });
        if said.contains("\"source\":\"followed\"") {
            // A machine with a desktop: what is used is its choice.
            return;
        }
        assert!(said.contains("\"source\":\"refused\""), "{said}");
    } else {
        assert!(said.contains("\"source\":\"not_asked\""), "{said}");
    }
    assert!(
        said.contains("\"layout_used\":\":minimize,maximize,close\""),
        "{said}"
    );
    assert!(
        said.contains("\"second_click_used\":\"window_menu\""),
        "{said}"
    );
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[test]
fn a_row_is_asked_read_back_and_undone_by_the_same_command() {
    let mut hosted = Hosted::new();
    let own = hosted.window(WindowHeader::Own);
    let set = hosted.call("system_ui.buttons.set", &args(own, ROW));
    assert!(!set.contains("top_pt"), "no row before: {set}");
    let said = hosted.call("system_ui.buttons.get", &args(own, ""));
    assert!(said.contains("\"height_pt\":28"), "{said}");
    let undone = hosted.call("system_ui.buttons.set", &args(own, ""));
    assert!(undone.contains("\"height_pt\":28"), "{undone}");
    let bad = ",\"top_pt\":8.0,\"height_pt\":0.0,\"left_pt\":14.0";
    let refused = hosted.call("system_ui.buttons.set", &args(own, bad));
    assert!(refused.contains("row_invalid"), "{refused}");
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let mut writer = ui
        .part_writer(own)
        .unwrap_or_else(|error| panic!("the parts: {error}"));
    let zone = t3dd_platform::WindowPartZone {
        part: t3dd_platform::WindowPart::Drag,
        rect_px: t3dd_math::Rect {
            left: 0.0,
            top: 0.0,
            width: 640.0,
            height: 40.0,
        },
    };
    let _published = writer.publish(&[zone]);
    let header = hosted.call("system_ui.header.get", &args(own, ""));
    assert!(header.contains("\"part\":\"drag\""), "{header}");
    assert!(header.contains("\"publishes\":\"1\""), "{header}");
}

/// The module off: no line left in the loop, no thread that follows the desktop, and a window whose
/// header is ours refused.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[test]
fn system_ui_off_costs_nothing() {
    let mut hosted = Hosted::new();
    let own = hosted.window(WindowHeader::Own);
    let kept = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    // The service kept here is the last to hold what the line shared.
    let line_gone = || {
        std::sync::Arc::strong_count(&kept.shared) == 1
            && std::sync::Arc::strong_count(&kept.menus) == 1
            && std::sync::Arc::strong_count(&kept.alerts) == 1
            && std::sync::Arc::strong_count(&kept.file_dialogs) == 1
            && std::sync::Arc::strong_count(&kept.notifications) == 1
            && std::sync::Arc::strong_count(&kept.popups) == 1
            && std::sync::Arc::strong_count(&kept.tips) == 1
    };
    assert!(!line_gone());
    let _ = hosted
        .host
        .board()
        .request(
            crate::MODULE_NAME.0,
            Switch {
                sense: t3dd_module::SwitchSense::Off { cascade: false },
                admin: true,
                invocation: 0,
            },
        )
        .unwrap_or_else(|error| panic!("the switch: {error}"));
    hosted.serves_until("the module stops", |hosted| {
        crate::system_ui(&hosted.world).is_none() && line_gone()
    });
    // What was given before says it serves no more, instead of doing nothing.
    let refused = kept.set_row(own, None).map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    let refused = kept.set_app_menu(None).map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    let alert = crate::alert::tests::delete(false);
    let refused = kept.open_alert(alert).map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    let files = kept.open_file_dialog(crate::FileDialogRequest::default());
    let refused = files.map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    let anchor = t3dd_math::Rect::of([0.0; 4]);
    let list = crate::RaisedWindowRequest::new(own, anchor, [10, 10]);
    let refused = kept.open_popup(list).map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    let refused = kept.set_tip(own, t3dd_math::Rect::of([0.0, 0.0, 9.0, 9.0]), "Save");
    let refused = refused.map_err(|error| error.code);
    assert_eq!(refused, Err(crate::codes::UNAVAILABLE));
    assert_own_refused(&hosted, t3dd_platform::codes::HEADER_NEEDS_SYSTEM_UI);
}

/// The rows of a menu, and those of a bar.
const MENU_ROWS: &str = "\"rows\":[{\"id\":1,\"words\":\"Copy\"}]";
const BAR_ROWS: &str = "{\"rows\":[{\"id\":1,\"kind\":\"menu\",\"words\":\"File\"},\
    {\"id\":2,\"under\":1,\"words\":\"Save\"},\
    {\"id\":3,\"under\":1,\"words\":\"Print\",\"greyed\":true}]}";

/// A menu where the system has none is an answer, `absent`, never a refusal.
#[test]
fn menus_answer_on_every_system() {
    let mut hosted = Hosted::new();
    let window = hosted.window(WindowHeader::System);
    let served = cfg!(any(target_os = "macos", windows));
    let path = if served { "system" } else { "absent" };
    let status = hosted.call("system_ui.status", "{}");
    for menu in ["app_menu", "context_menu"] {
        assert!(
            status.contains(&format!("\"{menu}\":\"{path}\"")),
            "{status}"
        );
    }
    let opened = hosted.call(
        "system_ui.context_menu.create",
        &args(window, &format!(",{MENU_ROWS}")),
    );
    assert!(opened.contains(&format!("\"path\":\"{path}\"")), "{opened}");
    assert_eq!(
        opened.contains(crate::codes::UNAVAILABLE.as_str()),
        !served,
        "{opened}"
    );
    let bar = hosted.call("system_ui.app_menu.set", BAR_ROWS);
    assert_eq!(
        bar.contains(crate::codes::UNAVAILABLE.as_str()),
        !served,
        "{bar}"
    );
    // From an icon, only where the system has no bar of its own; the plan says the same.
    let opened = hosted.call("system_ui.app_menu.open", &args(window, ""));
    assert_eq!(
        opened.contains(crate::codes::UNAVAILABLE.as_str()),
        !cfg!(windows),
        "{opened}"
    );
    let closed = hosted.call("system_ui.app_menu.close", "{}");
    assert!(closed.contains("\"status\":\"done\""), "{closed}");
    // Closed by now, or never asked: nothing waits.
    hosted.call("system_ui.context_menu.destroy", "{\"request\":\"1\"}");
    let list = hosted.call("system_ui.context_menu.list", "{}");
    assert!(list.contains("\"menus\":[]"), "{list}");
    // Rows of no known kind are refused on every system.
    let wrong = "{\"rows\":[{\"id\":1,\"kind\":\"button\",\"words\":\"File\"}]}";
    let refused = hosted.call("system_ui.app_menu.set", wrong);
    assert!(
        refused.contains(crate::codes::ROWS_INVALID.as_str()),
        "{refused}"
    );
}

/// The command answers when the menu closes: it sleeps already as the menu does.
#[test]
fn a_command_waits_until_the_menu_closes() {
    let mut hosted = Hosted::new();
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let menus = &*ui.menus;
    let request = menus.unheard();
    let waited = std::thread::scope(|scope| {
        scope.spawn(|| {
            menus.until_awaited();
            menus.dismiss(request);
        });
        hosted.call(
            "system_ui.context_menu.wait",
            &format!("{{\"request\":\"{request}\",\"timeout_ms\":60000}}"),
        )
    });
    assert!(waited.contains("\"state\":\"dismissed\""), "{waited}");
}

/// A command that did not open the menu reads what it needs to answer it: the request, the window, the
/// rows. The refusal of a row sends there.
#[test]
fn the_menu_that_waits_is_listed_with_its_rows() {
    let mut hosted = Hosted::new();
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let request = ui.menus.unheard();
    let list = hosted.call("system_ui.context_menu.list", "{}");
    for said in [
        format!("\"request\":\"{request}\""),
        "\"window\":\"0v1\"".to_owned(),
        "\"open\":false".to_owned(),
        "\"words\":\"row 7\"".to_owned(),
        "\"greyed\":true".to_owned(),
    ] {
        assert!(list.contains(&said), "{said}: {list}");
    }
    if cfg!(any(target_os = "macos", windows)) {
        let refused = hosted.call(
            "system_ui.menu.simulate",
            &format!("{{\"request\":\"{request}\",\"row\":7}}"),
        );
        assert!(refused.contains("system_ui.context_menu.list"), "{refused}");
    }
    ui.menus.dismiss(request);
    let list = hosted.call("system_ui.context_menu.list", "{}");
    assert!(list.contains("\"menus\":[]"), "answered: {list}");
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_bar_is_asked_read_back_driven_and_undone_by_commands() {
    let mut hosted = Hosted::new();
    let set = hosted.call("system_ui.app_menu.set", BAR_ROWS);
    assert!(!set.contains("Save"), "no rows before: {set}");
    let said = hosted.call("system_ui.app_menu.get", "{}");
    assert!(said.contains("Save"), "{said}");
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    hosted.call("system_ui.menu.simulate", "{\"row\":2}");
    let choice = crate::MenuChoice {
        from: crate::MenuFrom::Bar,
        row: 2,
        origin: crate::MenuOrigin::Command,
    };
    assert_eq!(ui.next_menu_choice(), Some(choice));
    let greyed = hosted.call("system_ui.menu.simulate", "{\"row\":3}");
    assert!(
        greyed.contains(crate::codes::MENU_UNKNOWN.as_str()),
        "{greyed}"
    );
    assert_eq!(ui.next_menu_choice(), None);
    let undone = hosted.call("system_ui.app_menu.set", "{}");
    assert!(undone.contains("Save"), "{undone}");
    let said = hosted.call("system_ui.app_menu.get", "{}");
    assert!(!said.contains("Save"), "{said}");
}

/// Where no menu can open (off the main thread of the process, or over the windows of the reference
/// loop, which are none of the system), the one asked is said dismissed, never left waiting.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn a_menu_of_the_right_click_is_awaited_by_a_command() {
    let mut hosted = Hosted::new();
    let window = hosted.window(WindowHeader::System);
    let opened = hosted.call(
        "system_ui.context_menu.create",
        &args(window, &format!(",{MENU_ROWS}")),
    );
    assert!(opened.contains("\"request\":\"1\""), "{opened}");
    let waited = hosted.call(
        "system_ui.context_menu.wait",
        "{\"request\":\"1\",\"timeout_ms\":60000}",
    );
    assert!(waited.contains("\"state\":\"dismissed\""), "{waited}");
    let again = hosted.call("system_ui.context_menu.destroy", "{\"request\":\"1\"}");
    assert!(
        !again.contains(crate::codes::MENU_UNKNOWN.as_str()),
        "closed already: {again}"
    );
    for command in [
        "system_ui.context_menu.wait",
        "system_ui.context_menu.destroy",
    ] {
        let unknown = hosted.call(command, "{\"request\":\"9\"}");
        assert!(
            unknown.contains(crate::codes::MENU_UNKNOWN.as_str()),
            "{unknown}"
        );
    }
}

/// An alert that a person alone may answer.
const ALERT: &str = "{\"level\":\"warning\",\"title\":\"Delete the level?\",\"person_only\":true,\
    \"buttons\":[{\"words\":\"Delete\",\"role\":\"destructive\"},\
    {\"words\":\"Cancel\",\"role\":\"cancel\"}]}";

/// Asks [`ALERT`], and waits until it is left to the interface: the windows of the reference loop are
/// none of the system, which shows no alert over them.
fn absent_alert(hosted: &mut Hosted) -> (crate::SystemUi, u64) {
    let asked = hosted.call("system_ui.alert.create", ALERT);
    assert!(asked.contains("\"request\":\"1\""), "{asked}");
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let of = ui.clone();
    hosted.serves_until("the alert is left to the interface", |_| {
        of.alert(1) == Some(crate::AlertState::Absent)
    });
    (ui, 1)
}

/// An alert the system does not show is an answer, `absent`, never a refusal: the dialog of the
/// interface answers the same request, with the origin of its event.
#[test]
fn alerts_answer_on_every_system() {
    let mut hosted = Hosted::new();
    let _window = hosted.window(WindowHeader::System);
    let served = cfg!(any(target_os = "macos", windows));
    let path = if served { "system" } else { "absent" };
    let status = hosted.call("system_ui.status", "{}");
    assert!(
        status.contains(&format!("\"alert\":\"{path}\"")),
        "{status}"
    );
    let (ui, request) = absent_alert(&mut hosted);
    let list = hosted.call("system_ui.alert.list", "{}");
    for said in [
        "Delete the level?",
        "\"destructive\"",
        "\"state\":\"absent\"",
    ] {
        assert!(list.contains(said), "{said}: {list}");
    }
    let person = crate::AlertOrigin::Person;
    let unknown = ui.answer_absent_alert(request, 2, person);
    assert_eq!(
        unknown.map_err(|error| error.code),
        Err(crate::codes::ALERT_UNKNOWN),
        "it has two buttons"
    );
    ui.answer_absent_alert(request, 0, person)
        .unwrap_or_else(|error| panic!("the answer: {error}"));
    let waited = hosted.call(
        "system_ui.alert.wait",
        "{\"request\":\"1\",\"timeout_ms\":60000}",
    );
    for said in [
        "\"state\":\"answered\"",
        "\"button\":0",
        "\"origin\":\"person\"",
    ] {
        assert!(waited.contains(said), "{said}: {waited}");
    }
    let list = hosted.call("system_ui.alert.list", "{}");
    assert!(!list.contains("Delete the level?"), "{list}");
    for command in ["system_ui.alert.wait", "system_ui.alert.destroy"] {
        let unknown = hosted.call(command, "{\"request\":\"9\"}");
        assert!(
            unknown.contains(crate::codes::ALERT_UNKNOWN.as_str()),
            "{unknown}"
        );
    }
}

/// The box open took the keyboard from its window: one asked meanwhile without a window follows it there,
/// not on the first window open.
#[test]
fn an_alert_without_a_window_follows_the_one_that_waits() {
    let mut hosted = Hosted::new();
    let _first = hosted.window(WindowHeader::System);
    let second = hosted.window(WindowHeader::System);
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let mut alert = crate::AlertRequest {
        title: "The import is done".to_owned(),
        parent: Some(second),
        ..crate::AlertRequest::default()
    };
    assert_eq!(ui.open_alert(alert.clone()).ok(), Some(1));
    alert.parent = None;
    assert_eq!(ui.open_alert(alert).ok(), Some(2));
    let parents: Vec<_> = ui.alerts().iter().map(|view| view.parent).collect();
    assert_eq!(parents, [Some(second); 2]);
}

/// What a command does never chooses a button of an alert for a person only: not through the dialog
/// of the interface, where a simulated event keeps its origin, nor by a command of the alerts, whose
/// one answer is the button that loses nothing.
#[test]
fn simulated_input_never_answers_a_person_only_alert() {
    let mut hosted = Hosted::new();
    let _window = hosted.window(WindowHeader::System);
    let (ui, request) = absent_alert(&mut hosted);
    let simulated = ui.answer_absent_alert(request, 0, crate::AlertOrigin::Command);
    assert_eq!(
        simulated.map_err(|error| error.code),
        Err(crate::codes::ALERT_PERSON_ONLY)
    );
    // Longer than one step of the wait: its job is taken again until the delay passes.
    let waited = hosted.call(
        "system_ui.alert.wait",
        "{\"request\":\"1\",\"timeout_ms\":150}",
    );
    assert!(waited.contains("\"state\":\"pending\""), "{waited}");
    hosted.call("system_ui.alert.destroy", "{\"request\":\"1\"}");
    let answer = crate::AlertAnswer {
        button: 1,
        origin: crate::AlertOrigin::Command,
    };
    assert_eq!(ui.alert(request), Some(crate::AlertState::Answered(answer)));
}

#[test]
fn a_wrong_alert_is_refused_on_every_system() {
    let mut hosted = Hosted::new();
    let _window = hosted.window(WindowHeader::System);
    for (code, wrong) in [
        (
            crate::codes::ALERT_DESTRUCTIVE_DEFAULT,
            ALERT.replace("\"destructive\"", "\"destructive\",\"enter\":true"),
        ),
        (
            crate::codes::ALERT_INVALID,
            ALERT.replace("\"cancel\"", "\"button\""),
        ),
        (
            crate::codes::ALERT_INVALID,
            ALERT.replace("Delete the level?", "\u{200B}"),
        ),
        (
            t3dd_command::codes::INVALID_ARGUMENTS,
            ALERT.replace("\"warning\"", "\"grave\""),
        ),
    ] {
        let refused = hosted.call("system_ui.alert.create", &wrong);
        assert!(refused.contains(code.as_str()), "{refused}");
    }
    let list = hosted.call("system_ui.alert.list", "{}");
    assert!(!list.contains("Delete the level?"), "{list}");
}

/// A notification the system does not show is said refused, with its reason; no window opens in its
/// place.
#[test]
fn notification_refusal_is_said_never_drawn() {
    let mut hosted = Hosted::new();
    let reason = if cfg!(target_os = "macos") {
        crate::codes::NOTIFICATION_NO_BUNDLE
    } else if cfg!(any(target_os = "linux", windows)) {
        crate::codes::NOTIFICATION_FAILED
    } else {
        crate::codes::UNAVAILABLE
    };
    let asked = "{\"title\":\"The import is done\"}";
    for (command, args) in [
        ("system_ui.notification.create", asked),
        ("system_ui.notification.status", "{}"),
    ] {
        let said = hosted.call(command, args);
        assert!(said.contains("\"path\":\"refused\""), "{said}");
        assert!(said.contains(reason.as_str()), "{said}");
        assert!(said.contains("\"hint\":\""), "what to do is said: {said}");
    }
    let status = hosted.call("system_ui.status", "{}");
    assert!(status.contains("\"notification\":\"refused\""), "{status}");
    let none = hosted.call("system_ui.notification.list", "{}");
    assert!(none.contains("\"notifications\":[]"), "{none}");
    // Windows alone registers a program that notifies.
    let cleared = hosted.call("system_ui.notification.clear", "{}");
    let refused = cleared.contains(crate::codes::UNAVAILABLE.as_str());
    assert_eq!(refused, !cfg!(windows), "{cleared}");
    let unknown = crate::codes::NOTIFICATION_UNKNOWN.as_str();
    for command in [
        "system_ui.notification.wait",
        "system_ui.notification.destroy",
    ] {
        let said = hosted.call(command, "{\"request\":\"1\"}");
        assert!(said.contains(unknown), "{said}");
    }
    let untitled = hosted.call("system_ui.notification.create", "{}");
    assert!(!untitled.contains("\"path\":\"refused\""), "{untitled}");
    let unseen = "{\"title\":\"\u{200B}\"}";
    let unseen = hosted.call("system_ui.notification.create", unseen);
    let invalid = crate::codes::NOTIFICATION_INVALID.as_str();
    assert!(unseen.contains(invalid), "{unseen}");
    let mut windows = Vec::new();
    let _being_written = hosted.client.windows(&mut windows);
    assert!(windows.is_empty(), "nothing drawn");
    let list = hosted.call("system_ui.alert.list", "{}");
    assert!(!list.contains("The import is done"), "{list}");
}

/// Each event says the request, then who ended it or how, by the words its topic promises. No loop
/// turns here: under macOS its line would refuse them first, for want of a bundle.
#[test]
fn the_end_of_a_notification_is_told_by_its_words() {
    use crate::asked::AnswerOrigin::{Command, Person, System};
    use crate::notification::{NotificationEnd, NotificationState};

    let hosted = hosted::Hosted::new(&SYSTEM_UI, hosted::client(), &[]);
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let commands = &hosted.commands;
    let source = t3dd_command::SourceId::live(1);
    let [activated, dismissed] = ["activated", "dismissed"].map(|end| {
        let topic = commands.topic(&format!("system_ui.notification.{end}"));
        topic.unwrap_or_else(|| panic!("the topic {end}"))
    });
    let listening = commands
        .subscribe(source, &[activated, dismissed])
        .unwrap_or_else(|| panic!("subscribed"));
    let mut sorter = commands
        .event_sorter()
        .unwrap_or_else(|| panic!("the sorter"));
    let values = ui.shared.values.load();
    let press = |by_action| Some(NotificationEnd::Activated { by_action });
    for (choice, origin) in [
        (press(true), Person),
        (press(false), Person),
        (None, Person),
        (None, Command),
        (None, System),
    ] {
        let asked = &ui.notifications.asked;
        let words = crate::NotificationRequest::default();
        let request = asked
            .ask(None, words, NotificationState::Shown, &values.os_dialog)
            .unwrap_or_else(|error| panic!("the notification: {error}"));
        assert!(asked.answer(request, choice, origin));
    }
    commands.sort_events(&mut sorter);
    let read = commands
        .read_subscription(source, listening, 16)
        .unwrap_or_else(|error| panic!("the events: {error:?}"));
    let told: Vec<_> = read
        .events
        .iter()
        .map(|event| (event.topic, event.payload))
        .collect();
    let wanted = [
        (activated.0, [1, 1, 0, 0, 0, 0]),
        (activated.0, [2, 0, 0, 0, 0, 0]),
        (dismissed.0, [3, 0, 0, 0, 0, 0]),
        (dismissed.0, [4, 1, 0, 0, 0, 0]),
        (dismissed.0, [5, 2, 0, 0, 0, 0]),
    ];
    assert_eq!(told, wanted);
}

/// The list says all that a box of files asks, its first folder and its first name included.
#[test]
fn the_list_says_where_a_box_of_files_starts() {
    let mut hosted = Hosted::new();
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let save = crate::FileDialogRequest {
        kind: crate::FileDialogKind::Save,
        start_dir: Some("/levels/forest".into()),
        name: "Forest.t3dd".to_owned(),
        ..crate::FileDialogRequest::default()
    };
    // Kept without a window: no system shows it, so it waits on each of them.
    let state = crate::FileDialogState::Asked;
    let values = ui.shared.values.load();
    for dialog in [save, crate::FileDialogRequest::default()] {
        let asked = ui
            .file_dialogs
            .ask(None, dialog, state.clone(), &values.os_dialog);
        assert!(asked.is_ok(), "{asked:?}");
    }
    let list = hosted.call("system_ui.file_dialog.list", "{}");
    for said in [
        "\"start_dir\":\"/levels/forest\"",
        "\"name\":\"Forest.t3dd\"",
    ] {
        assert_eq!(list.matches(said).count(), 1, "{said}: {list}");
    }
}

/// A desktop known to have neither a portal nor `zenity` shows no box: it is blocked, by its name, and
/// nothing is asked. The choice of one way alone counts that way alone.
#[cfg(target_os = "linux")]
fn no_desktop_box_is_blocked(hosted: &mut Hosted) {
    use crate::settings::LinuxFileBox::{Auto, Portal, Zenity};

    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let ways = &ui.shared.file_ways;
    hosted.serves_until("the desktop is looked at", |_| ways.looked());
    ways.say(false, true);
    assert_eq!(
        [Auto, Portal, Zenity].map(|way| ways.lack(way)),
        [false, true, false]
    );
    ways.say(true, false);
    assert_eq!(
        [Auto, Portal, Zenity].map(|way| ways.lack(way)),
        [false, false, true]
    );
    ways.say(false, false);
    let reason = crate::codes::FILE_DIALOG_NO_DESKTOP_BOX;
    for command in ["system_ui.status", "system_ui.file_dialog.create"] {
        let said = hosted.call(command, "{}");
        assert!(said.contains("\"blocked\""), "{said}");
        assert!(said.contains(reason.as_str()), "{said}");
    }
    assert!(ui.file_dialogs().is_empty(), "nothing asked");
    let refused = ui.open_file_dialog(crate::FileDialogRequest::default());
    assert_eq!(refused.map_err(|error| error.code), Err(reason));
    // Each of the two asked another look, which must not write over what follows.
    hosted.serves_until("the desktop is looked at again", |_| ways.at_rest());
    ways.say(true, false);
}

/// Where the system is served, a box of files is asked, and one that cannot show (the windows of the
/// reference loop are none of the system) is cancelled by the system. Elsewhere it is blocked, by its
/// name, and nothing is asked.
#[test]
fn a_box_of_files_answers_on_every_system() {
    let mut hosted = Hosted::new();
    let _window = hosted.window(WindowHeader::System);
    #[cfg(target_os = "linux")]
    no_desktop_box_is_blocked(&mut hosted);
    let served = cfg!(any(target_os = "macos", target_os = "linux", windows));
    let path = if served { "system" } else { "blocked" };
    let status = hosted.call("system_ui.status", "{}");
    assert!(
        status.contains(&format!("\"file_dialog\":\"{path}\"")),
        "{status}"
    );
    let asked = hosted.call("system_ui.file_dialog.create", "{\"kind\":\"folder\"}");
    assert!(asked.contains(&format!("\"path\":\"{path}\"")), "{asked}");
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    if served {
        assert!(asked.contains("\"request\":\"1\""), "{asked}");
        let of = ui.clone();
        hosted.serves_until("the box is cancelled", |_| {
            of.file_dialog(1)
                .is_some_and(|state| state.answer().is_some())
        });
        let waited = hosted.call(
            "system_ui.file_dialog.wait",
            "{\"request\":\"1\",\"timeout_ms\":60000}",
        );
        for said in ["\"state\":\"cancelled\"", "\"origin\":\"system\""] {
            assert!(waited.contains(said), "{said}: {waited}");
        }
    } else {
        let reason = crate::codes::UNAVAILABLE.as_str();
        assert!(asked.contains(reason), "{asked}");
        assert!(!asked.contains("\"request\":\"1\""), "{asked}");
    }
    assert!(ui.file_dialogs().is_empty());
    for command in [
        "system_ui.file_dialog.wait",
        "system_ui.file_dialog.destroy",
    ] {
        let unknown = hosted.call(command, "{\"request\":\"9\"}");
        assert!(
            unknown.contains(crate::codes::FILE_DIALOG_UNKNOWN.as_str()),
            "{unknown}"
        );
    }
    for (code, wrong) in [
        (
            crate::codes::FILE_DIALOG_INVALID,
            "{\"kind\":\"folder\",\"many\":true}",
        ),
        (
            t3dd_command::codes::INVALID_ARGUMENTS,
            "{\"kind\":\"print\"}",
        ),
    ] {
        let refused = hosted.call("system_ui.file_dialog.create", wrong);
        assert!(refused.contains(code.as_str()), "{refused}");
    }
}

/// Where the system is served, a surface is raised, listed, placed again and closed by commands, over the
/// loop of the windows. Elsewhere it is blocked, by its name.
#[test]
fn a_surface_answers_on_every_system() {
    let mut hosted = Hosted::new();
    let owner = hosted.window(WindowHeader::System);
    let list = |rest: &str| {
        let raw = owner.raw();
        let (slot, generation) = (raw.index(), raw.generation());
        format!("{{\"owner\":\"{slot}v{generation}\",\"anchor_px\":[10.0,20.0,80.0,20.0]{rest}}}")
    };
    let sized = list(",\"size_px\":[100,200]");
    let served = cfg!(any(target_os = "macos", target_os = "linux", windows));
    let path = if served { "system" } else { "blocked" };
    let status = hosted.call("system_ui.status", "{}");
    assert!(
        status.contains(&format!("\"popup\":\"{path}\"")),
        "{status}"
    );
    for wrong in [
        list(",\"size_px\":[100,200],\"side\":\"under\""),
        list(",\"size_px\":[100]"),
    ] {
        let refused = hosted.call("system_ui.popup.create", &wrong);
        let code = t3dd_command::codes::INVALID_ARGUMENTS;
        assert!(refused.contains(code.as_str()), "{refused}");
    }
    let flat = hosted.call("system_ui.popup.create", &list(",\"size_px\":[0,200]"));
    assert!(
        flat.contains(crate::codes::POPUP_INVALID.as_str()),
        "{flat}"
    );
    if !served {
        let refused = hosted.call("system_ui.popup.create", &sized);
        assert!(
            refused.contains(crate::codes::UNAVAILABLE.as_str()),
            "{refused}"
        );
        return;
    }
    let mut raised = String::new();
    hosted.serves_until("the surface is raised", |hosted| {
        raised = hosted.call("system_ui.popup.create", &sized);
        raised.contains("\"id\":\"1\"")
    });
    assert!(raised.contains("\"side\":\"below\""), "{raised}");
    let said = hosted.call("system_ui.popup.list", "{}");
    assert!(said.contains("\"id\":\"1\""), "{said}");
    let placed = hosted.call(
        "system_ui.popup.set",
        "{\"id\":\"1\",\"anchor_px\":[10.0,40.0,80.0,20.0]}",
    );
    assert!(!placed.contains("\"failed\""), "{placed}");
    let closed = hosted.call("system_ui.popup.destroy", "{\"id\":\"1\"}");
    assert!(!closed.contains("\"failed\""), "{closed}");
    let unknown = hosted.call("system_ui.popup.destroy", "{\"id\":\"1\"}");
    assert!(
        unknown.contains(crate::codes::POPUP_UNKNOWN.as_str()),
        "{unknown}"
    );
    let ui = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    let kept = crate::PopupSettings::default().pool as usize;
    hosted.serves_until("the pool is whole", |_| {
        ui.popups.state().pool.len() == kept
    });
    // The window of the closed surface keeps its size, those never raised are of one pixel; nothing
    // presents here, so none holds a thread. Fault seen failing: the sizes left out.
    let pooled = ui.popups.state().pool.last().map(|kept| kept.size_px);
    let said = hosted.call("system_ui.popup.list", "{}");
    let [width, height] = pooled.unwrap_or_default();
    assert!(width > 1 && height > 1, "{said}");
    assert!(
        said.contains(&format!("\"size_px\":[{width},{height}]"))
            && said.contains("\"size_px\":[1,1]"),
        "{said}"
    );
    let status = hosted.call("system_ui.status", "{}");
    assert!(status.contains("\"popup_pool_threads\":0"), "{status}");
    // Once something presents on every window, each hidden one counts. Fault seen failing: none counted.
    assert!(hosted.client.register_line(Box::new(Presents)).is_ok());
    let all = format!("\"popup_pool_threads\":{kept}");
    hosted.serves_until("the hidden windows hold a surface", |hosted| {
        hosted.call("system_ui.status", "{}").contains(&all)
    });
}

/// A line that says it presents on every window.
struct Presents;

impl SurfaceLine for Presents {
    fn serve(&mut self, _: &mut dyn LineWindows) {}
    fn notice(&mut self, notice: WindowNotice, windows: &mut dyn LineWindows) {
        if let WindowNotice::Created { id } = notice {
            windows.set_surface(id, SurfaceState::Presenting);
        }
    }
    fn displays_changed(&mut self, _: &mut dyn LineWindows) {}
    fn release(&mut self, _: WindowId, _: &mut dyn LineWindows, _: ReleaseWait) -> bool {
        true
    }
    fn ended(&self) -> bool {
        false
    }
}

/// Windows shows the name of the program on its notifications: the one its settings say, else its own.
#[test]
fn a_program_gives_itself_the_identity_its_settings_leave_empty() {
    let module = crate::SystemUiModule::new(|_| {}).known_as("a.b", "The program");
    let chosen = crate::SystemUiSettings {
        app_name: "Chosen".to_owned(),
        ..crate::SystemUiSettings::default()
    };
    let known = module.known(chosen);
    assert_eq!((&*known.app_id, &*known.app_name), ("a.b", "Chosen"));
}

/// Where the system is served, a bubble of help is asked, listed and taken back by commands. Elsewhere it is
/// refused with its reason, and the status says who draws them.
#[test]
fn a_bubble_of_help_answers_on_every_system() {
    let mut hosted = Hosted::new();
    let raw = hosted.window(WindowHeader::System).raw();
    let window = format!("{}v{}", raw.index(), raw.generation());
    let asked = |parts: &str, text: &str| {
        format!("{{\"window\":\"{window}\",\"rect_px\":[{parts}],\"text\":\"{text}\"}}")
    };
    let (path, served, why) = if cfg!(any(target_os = "macos", windows)) {
        ("system", true, "")
    } else {
        ("interface", false, "this system has no bubble of help")
    };
    let said = format!("\"tooltip\":\"{path}\"");
    let status = hosted.call("system_ui.status", "{}");
    assert!(status.contains(&said), "{status}");
    let part = "40.0,80.0,120.0,24.0";
    for (code, wrong) in [
        (
            crate::codes::TOOLTIP_INVALID,
            asked("40.0,80.0,0.0,24.0", "Save"),
        ),
        (
            t3dd_command::codes::INVALID_ARGUMENTS,
            asked("40.0,80.0", "Save"),
        ),
        (t3dd_command::codes::INVALID_ARGUMENTS, asked(part, "")),
    ] {
        let refused = hosted.call("system_ui.tooltip.set", &wrong);
        assert!(refused.contains(code.as_str()), "{refused}");
    }
    let save = asked(part, "Save the level");
    let answer = hosted.call("system_ui.tooltip.set", &save);
    if served {
        assert!(answer.contains("\"had\":false"), "{answer}");
        let again = hosted.call("system_ui.tooltip.set", &save);
        assert!(again.contains("\"had\":true"), "{again}");
        let list = hosted.call("system_ui.tooltip.list", "{}");
        assert_eq!(list.matches("Save the level").count(), 1, "{list}");
        let status = hosted.call("system_ui.status", "{}");
        assert!(status.contains("\"tooltips\":1"), "{status}");
    } else {
        let code = crate::codes::UNAVAILABLE.as_str();
        assert!(answer.contains(code) && answer.contains(why), "{answer}");
    }
    let of = format!("{{\"window\":\"{window}\"}}");
    let cleared = hosted.call("system_ui.tooltip.clear", &of);
    assert!(cleared.contains(&format!("\"had\":{served}")), "{cleared}");
    let list = hosted.call("system_ui.tooltip.list", "{}");
    assert!(!list.contains("Save the level"), "{list}");
}

/// A person waits for what the thread of a box draws: under Windows, a class under `Prompt` leaves it
/// almost without a core while other programs hold them all.
#[test]
fn the_thread_of_a_box_takes_its_turn_among_the_other_programs() {
    let class = crate::settings::SystemUiSettings::default().os_dialog_class;
    assert_eq!(class.class(), t3dd_topology::ThreadClass::Prompt);
}
