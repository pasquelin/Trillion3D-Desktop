//! The module `system_ui` in a host of the modules, over the reference loop of the windows on a
//! thread of its own: what its commands answer, on a system served and on the others.

use std::thread::JoinHandle;

use t3dd_base::{ErrorCode, HostKind, HostSet};
use t3dd_module::PresentModule;
#[cfg(target_os = "macos")]
use t3dd_module::Switch;
use t3dd_platform::conformance::{NativeLog, ReferenceBackend, one_display};
use t3dd_platform::{WindowHeader, WindowMode, WindowSpec};

use hosted::args;

#[path = "../tests/common/hosted.rs"]
mod hosted;

/// The module of the tests, over a state of the windows the test places itself.
static SYSTEM_UI: PresentModule = PresentModule::new(
    crate::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &crate::MODULE,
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
            over: Some(hosted::Hosted::new(&SYSTEM_UI, client)),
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
    let served = cfg!(target_os = "macos");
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

/// The same everywhere but under macOS: a window whose header is ours is refused by its name.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_header_of_ours_is_said_unavailable() {
    let hosted = Hosted::new();
    assert_own_refused(&hosted, t3dd_platform::codes::HEADER_UNAVAILABLE);
}

#[cfg(target_os = "macos")]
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

/// The module off: no line left in the loop, and a window whose header is ours refused.
#[cfg(target_os = "macos")]
#[test]
fn system_ui_off_costs_nothing() {
    let mut hosted = Hosted::new();
    let own = hosted.window(WindowHeader::Own);
    let kept = crate::system_ui(&hosted.world).unwrap_or_else(|| panic!("the module runs"));
    // The service kept here is the last to hold what the line shared.
    let line_gone = || {
        std::sync::Arc::strong_count(&kept.shared) == 1
            && std::sync::Arc::strong_count(&kept.menus) == 1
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
    let served = cfg!(target_os = "macos");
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

#[cfg(target_os = "macos")]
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

/// Off the main thread of the process no menu opens: the one asked is said dismissed, never left
/// waiting.
#[cfg(target_os = "macos")]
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
