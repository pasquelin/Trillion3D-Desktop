//! A guard over the sources of the window: no file of the editor draws anything itself, the
//! components (`t3dd_controls`) drawing for it. Words, a glyph, a rule, a ground, a card, a field,
//! a button, a list, a line: each is drawn by its component, which every panel and window places.
//!
//! How it tells: it reads every source file under `src/`, but for the files set aside below, each
//! with its reason; it drops the lines of comments and the module of tests
//! at the end of a file, joins the rest without its spaces (a call cut over several lines is read
//! whole), and looks for the primitives of drawing: filling, blending or mixing pixels, writing
//! words, laying a glyph, the shapes of the components called from outside them. One is enough
//! to fail, with the file and the primitive.
//!
//! Its limits: it reads words, not meaning. A drawing through a name it does not know escapes it
//! (a new primitive must be added to its list); a call of one of these names that draws nothing
//! fails it, and is renamed.
//!
//! A second guard reads every source under `src/` and those of the components (but their tests),
//! for a component written twice, by the signs of its writing ([`ONCE`]): a second editing of a line of
//! text (an edit made, the caret of a text kept), a second filter of a list by the words typed
//! (letters compared in small letters), a second floating list (a surface framed whose lines are
//! laid by the file itself). It sees those signs only: a second list written with other words, a
//! search written without comparing small letters, a second component of another sort (a button,
//! a line) escape it.
//!
//! A third guard holds the sets of settings of the engine in two halves. The half here pins, in
//! `tests/fixtures/engine-sets.txt`, every set the host of the editor carries
//! (`engine_settings::linked_sets`) and every set it leaves out with its reason
//! (`engine_settings::LEFT_OUT`), and fails when the file says otherwise, or when a set is left
//! out for nothing. The other half, a test of the tooling (`engine_sets` of `xtask`), reads the
//! sources of every crate of the engine (but their tests and their comments) for the sets they
//! declare, and fails, naming the set, when one is neither carried nor left out in that file, and
//! when a set left out is declared nowhere: a set added to the engine shows in the editor, or is
//! said not to. It runs with the tests of the tooling, in the full check, without building the
//! editor; this half runs with the tests of the editor.

use std::path::Path;

use t3dd_base::test_support::{
    TEST_MODULE_START, bare_code as read, comment_end, literal_at, without_items,
};

use crate::test_kit::text_of;

/// The files under `src/` that draw by nature, each with its reason.
const ASIDE: [(&str, &str); 3] = [
    (
        "bands.rs",
        "the scene of the view drawn on several cores, a band of its rows to each",
    ),
    (
        "space.rs",
        "the scene of the view: the world drawn in 3D, not an element of the interface",
    ),
    ("guard.rs", "this guard: it names the primitives"),
];

/// The sources of the components, beside those of the editor.
fn controls_sources() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../t3dd_controls/src")
}

/// The primitives of drawing, as written without spaces.
const PRIMITIVES: [&str; 16] = [
    ".fill(",
    ".fill_rounded(",
    ".blend(",
    "mix(",
    "span_mut(",
    "row_mut(",
    "text.draw(",
    ".draw_within(",
    ".draw_right(",
    ".draw_fitted(",
    "text.icon(",
    "font::draw(",
    "paint::",
    "rounded(",
    "rail_tool(",
    "fnround(",
];

/// The primitives `source` calls, outside its comments and its tests.
fn found(source: &str) -> Vec<&'static str> {
    // The borrow of a cell of the standard library draws nothing: `row_mut(` ends its name.
    let read = read(source).replace("borrow_mut(", "");
    PRIMITIVES
        .iter()
        .copied()
        .filter(|primitive| read.contains(primitive))
        .collect()
}

/// Every source file under `folder`, its path from `src/` with `/`, but the files and folders
/// `skip` leaves out (by that path).
fn sources(
    folder: &Path,
    from: &str,
    skip: fn(&str) -> bool,
    out: &mut Vec<(String, std::path::PathBuf)>,
) {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => panic!("{}: {error}", folder.display()),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let named = format!("{from}{name}");
        if skip(&named) {
            continue;
        }
        if path.is_dir() {
            sources(&path, &format!("{named}/"), skip, out);
        } else if name.ends_with(".rs") {
            out.push((named, path));
        }
    }
}

/// Every source file of the editor under `src/` and its text, its path from `src/` with `/`, but
/// the files and folders `aside` leaves out ([`sources`]); enough of them to be its sources.
#[track_caller]
fn read_sources(aside: fn(&str) -> bool) -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&folder, "", aside, &mut files);
    assert!(files.len() > 10, "the sources are read: {files:?}");
    files
        .into_iter()
        .map(|(name, path)| (name, text_of(&path)))
        .collect()
}

#[test]
fn no_file_outside_the_components_draws_anything_itself() {
    // But the files set aside.
    let set_aside = |named: &str| ASIDE.iter().any(|(aside, _)| *aside == named);
    let mut drawn = Vec::new();
    for (name, source) in read_sources(set_aside) {
        for primitive in found(&source) {
            drawn.push(format!("{name}: {primitive}"));
        }
    }
    drawn.sort();
    assert!(
        drawn.is_empty(),
        "drawn by hand outside the components: place the component of t3dd_controls (or ask for \
         the one that is missing there): {drawn:?}"
    );
}

/// A component written once: what it is, the signs of its writing as written without spaces (all
/// of them in one file is the component written there; several sets, any of them), and the one file
/// that writes it.
struct Once {
    what: &'static str,
    signs: &'static [&'static [&'static str]],
    home: &'static str,
}

/// The components a second writing of fails the second guard.
const ONCE: [Once; 4] = [
    Once {
        what: "the editing of a line of text",
        signs: &[&["Edit::with_capacity("]],
        home: "widgets/field.rs",
    },
    Once {
        what: "the caret and the selection of a text edited",
        signs: &[&["caret:usize", "anchor:usize"]],
        home: "widgets/edit.rs",
    },
    Once {
        what: "the filter of a list by the words typed",
        signs: &[
            &["char::to_lowercase"],
            &["to_lowercase().eq("],
            // The words lowered into a room of their own (`room.extend(letter.to_lowercase());`),
            // to be looked for there.
            &["to_lowercase());"],
        ],
        home: "widgets/found.rs",
    },
    Once {
        what: "the floating list",
        signs: &[&["surface_frame(", "Rows{"], &["surface_frame(", ".seen()"]],
        home: "widgets/menu.rs",
    },
];

/// The files that write a component of [`ONCE`] a second time for now, each with its reason: each
/// is a debt, never a rule.
const SECOND: [(&str, &str, &str); 1] = [(
    "widgets/status.rs",
    "the floating list",
    "the flyout of the status bar: on the web it shows the lines of the journal, each its glyph \
     of level and its words (`Tagged`, as the panel of the journal draws them); its host does not \
     give it the level of a line yet",
)];

impl Once {
    /// Whether the source `read` (as [`read`] gives it) holds a set of its signs.
    fn written_in(&self, read: &str) -> bool {
        self.signs
            .iter()
            .any(|set| set.iter().all(|sign| read.contains(sign)))
    }
}

/// The components of [`ONCE`] the file `name`, read as `read`, writes outside their home.
fn written_again(name: &str, read: &str) -> Vec<&'static str> {
    ONCE.iter()
        .filter(|once| once.home != name && once.written_in(read))
        .filter(|once| {
            !SECOND
                .iter()
                .any(|(file, what, _)| *file == name && *what == once.what)
        })
        .map(|once| once.what)
        .collect()
}

#[test]
fn no_component_is_written_twice() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    // The files of tests left out, and this guard, which names the signs.
    let tests = |named: &str| {
        named.ends_with("tests.rs") || named.ends_with("test_kit.rs") || named == "guard.rs"
    };
    let controls = controls_sources();
    sources(&folder, "", tests, &mut files);
    sources(&controls, "", tests, &mut files);
    assert!(
        files.iter().any(|(name, _)| name == "widgets/menu.rs"),
        "the components are read: {files:?}"
    );
    let mut twice = Vec::new();
    for (name, path) in files {
        let source = text_of(&path);
        for what in written_again(&name, &read(&source)) {
            twice.push(format!("{name}: {what}"));
        }
    }
    twice.sort();
    assert!(
        twice.is_empty(),
        "a component written a second time: place the one of t3dd_controls (or ask for what it \
         lacks): {twice:?}"
    );
    // Each debt still holds: one paid is taken off the list.
    for (file, what, _) in SECOND {
        let path = controls.join(file);
        let source = text_of(&path);
        let read = read(&source);
        let still = ONCE
            .iter()
            .any(|once| once.what == what && once.written_in(&read));
        assert!(
            still,
            "{file} no longer writes {what}: take it off the debts"
        );
    }
}

/// Fixed (structure): the calls of the bridge and the plans that place the buttons of the system:
/// the module `system_ui` writes their following, once.
const BUTTONS_SERVICE: [&str; 9] = [
    "place_system_buttons",
    "restore_system_buttons",
    "hold_full_screen_head",
    "release_full_screen_head",
    "show_full_screen_signs",
    "read_menu_band",
    "reserved_menu_band",
    "ButtonsOnRow",
    "HeadOnRow",
];

/// The buttons of the system in the header are followed by the module `system_ui` alone
/// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md,
/// step 8a). Fault caught: a call of the bridge that moves or holds them, written in the editor.
#[test]
fn no_second_writing_of_a_service_of_the_system() {
    let written: Vec<String> = read_sources(|named| named == "guard.rs")
        .iter()
        .flat_map(|(name, source)| {
            let read = read(source);
            BUTTONS_SERVICE
                .iter()
                .filter(move |call| read.contains(**call))
                .map(move |call| format!("{name}: {call}"))
        })
        .collect();
    assert!(
        written.is_empty(),
        "asked of the module system_ui: {written:?}"
    );
}

#[test]
fn the_second_guard_sees_a_list_an_edit_and_a_filter_written_again() {
    let list = read("paint::surface_frame(canvas, look, frame);\nfor place in rows.seen() {}");
    assert_eq!(written_again("panels.rs", &list), ["the floating list"]);
    assert!(written_again("widgets/menu.rs", &list).is_empty());
    let edit = read("struct Line {\n    caret: usize,\n    anchor: usize,\n}");
    assert_eq!(
        written_again("widgets/tree.rs", &edit),
        ["the caret and the selection of a text edited"]
    );
    let made = read("let edit = Edit::with_capacity(64);");
    assert_eq!(
        written_again("config.rs", &made),
        ["the editing of a line of text"]
    );
    let filter = read("let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());");
    assert_eq!(
        written_again("panels.rs", &filter),
        ["the filter of a list by the words typed"]
    );
    // The filter the window of settings had: the words lowered into a room, then looked for.
    let lowered = read(
        "for letter in search.chars() {\n    self.query.extend(letter.to_lowercase());\n}\n\
         if row.words.contains(self.query.as_str()) {}",
    );
    assert_eq!(
        written_again("config.rs", &lowered),
        ["the filter of a list by the words typed"]
    );
    // A list placed, a field placed, a search read through the filter: nothing.
    let placed = read("let found = widgets::holds(name, searched);\nmenu.draw_framed(canvas, at);");
    assert!(written_again("panels.rs", &placed).is_empty());
}

#[test]
fn the_guard_sees_a_drawing_cut_over_lines_and_not_a_comment_nor_a_test() {
    assert_eq!(
        found("paint\n    .canvas\n    .fill(x, y, w, h, ink);"),
        [".fill("]
    );
    assert_eq!(
        found("text.draw_within(canvas, at, style, ink, words, room, cut);"),
        [".draw_within("]
    );
    assert_eq!(
        found("paint.text.icon(canvas, icon, x, y, side, ink);"),
        ["text.icon("]
    );
    assert_eq!(
        found("cell.borrow_mut().push(1); canvas.row_mut(2);"),
        ["row_mut("]
    );
    assert_eq!(found("cell.borrow_mut().push(1);"), Vec::<&str>::new());
    assert_eq!(
        found("// canvas.fill(0, 0, 1, 1, ink);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        found("widgets::Rule::across(canvas, look, at, width);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        found("fn a() {}\n#[cfg(test)]\nmod tests {\n    canvas.fill(0, 0, 1, 1, ink);\n}"),
        Vec::<&str>::new()
    );
}

#[test]
fn the_guard_reads_the_code_after_a_module_of_tests_in_the_middle_of_a_file() {
    // In the module of tests, each a brace or a quote the count must pass over, then a primitive
    // (`.draw_right(`) written nowhere else: it is never found, and what follows the module is.
    let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    let open = '{';\n    \
                  let words = \"}}\";\n    let quote = '\\'';\n    // a brace } and a quote \"\n    \
                  let raw = r#\"}\" } \"#;\n    fn b() { text.draw_right(canvas, at, words); }\n}\n\
                  fn c(canvas: &mut Canvas) {\n    canvas.fill(0, 0, 1, 1, ink);\n}\n\
                  #[cfg(test)]\nmod more;\nfn d() { text.icon(canvas, icon, x, y, side, ink); }";
    assert_eq!(found(source), [".fill(", "text.icon("]);
}

/// Whether the manifest `manifest` of the editor asks the facade for its option `federation`:
/// on the line of its dependency on `t3dd_engine`, or by a feature that names
/// `t3dd_engine/federation`. Comments aside.
fn asks_federation_of_the_facade(manifest: &str) -> bool {
    asks_option(manifest, "t3dd_engine", "federation")
}

/// Whether the manifest `manifest` of the editor asks the world, or the loop that turns it on there,
/// for the option `rollback`: on the line of its dependency on `t3dd_ecs` or `t3dd_frame`, or by a
/// feature that names it. Comments aside.
fn asks_rollback_of_the_world(manifest: &str) -> bool {
    ["t3dd_ecs", "t3dd_frame"]
        .iter()
        .any(|member| asks_option(manifest, member, "rollback"))
}

/// Whether the manifest `manifest` asks the member `dependency` for its option `option`: on the
/// line of its dependency on it, or by a feature that names `<dependency>/<option>`. Comments
/// aside.
fn asks_option(manifest: &str, dependency: &str, option: &str) -> bool {
    let named = format!("{dependency}/{option}");
    let quoted = format!("\"{option}\"");
    manifest
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .any(|line| {
            line.contains(&named)
                || (line.trim_start().starts_with(dependency) && line.contains(&quoted))
        })
}

/// The sets of settings of the engine the editor carries and leaves out, pinned for the half of
/// the guard the tooling runs (`engine_sets` of `xtask`): one line `carried <name>` or
/// `left-out <name>` per set, sorted; the lines starting with `#` say what the file is.
const PINNED_SETS: &str = include_str!("../tests/fixtures/engine-sets.txt");

/// Fixed (format): the word of a line of [`PINNED_SETS`] for a set the host carries.
const CARRIED_WORD: &str = "carried";

/// Fixed (format): the word of a line of [`PINNED_SETS`] for a set the editor leaves out.
const LEFT_OUT_WORD: &str = "left-out";

#[test]
fn the_sets_pinned_are_those_the_host_carries_and_leaves_out() {
    let carried = match crate::engine_settings::linked_sets() {
        Ok(carried) => carried,
        Err(message) => panic!("{message}"),
    };
    // A set left out because the editor does not take the option `federation` of the facade is
    // left out for nothing only once the manifest of the editor asks for that option itself: the
    // option lit by the unification of a build of several crates (every option at once) is not the
    // editor's (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest = text_of(&manifest);
    let takes_federation = asks_federation_of_the_facade(&manifest);
    // The same for the option `rollback` of the world and of the loop (`004-monde-entites-et-composants` 82.1).
    let takes_rollback = asks_rollback_of_the_world(&manifest);
    let takes_pairs = asks_option(&manifest, "t3dd_frame", "paired-tracks");
    for (left, why) in crate::engine_settings::LEFT_OUT {
        let for_nothing = if why == crate::engine_settings::FEDERATION_LEFT_OUT {
            takes_federation
        } else if why == crate::engine_settings::ROLLBACK_LEFT_OUT {
            takes_rollback
        } else if why == crate::engine_settings::PAIRING_LEFT_OUT {
            takes_pairs
        } else {
            carried.iter().any(|set| set.type_name == left)
        };
        assert!(!for_nothing, "{left} is left out for nothing");
    }
    // A set the unification carries by its option is pinned as left out, never as carried.
    let mut expected: Vec<String> = carried
        .iter()
        .filter(|set| {
            !crate::engine_settings::LEFT_OUT.iter().any(|(left, why)| {
                crate::engine_settings::left_out_by_option(why) && *left == set.type_name
            })
        })
        .map(|set| format!("{CARRIED_WORD} {}", set.type_name))
        .chain(
            crate::engine_settings::LEFT_OUT
                .iter()
                .map(|(left, _)| format!("{LEFT_OUT_WORD} {left}")),
        )
        .collect();
    expected.sort_unstable();
    expected.dedup();
    let pinned: Vec<&str> = PINNED_SETS
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert!(
        pinned.windows(2).all(|pair| pair[0] < pair[1]),
        "the pinned sets are kept sorted, one per line, each once"
    );
    assert_eq!(
        pinned,
        expected,
        "the sets the host carries or leaves out changed: write tests/fixtures/engine-sets.txt of \
         t3dd_editor again with these lines:\n{}",
        expected.join("\n")
    );
}

#[test]
fn the_guard_reads_whether_the_editor_asks_for_the_rollback() {
    assert!(!asks_rollback_of_the_world(
        "t3dd_ecs = { path = \"../t3dd_ecs\" }\n# t3dd_ecs/rollback later\n"
    ));
    assert!(asks_rollback_of_the_world(
        "t3dd_ecs = { path = \"../t3dd_ecs\", features = [\"rollback\"] }\n"
    ));
    assert!(asks_rollback_of_the_world(
        "[features]\nrollback = [\"t3dd_ecs/rollback\"]\n"
    ));
    assert!(asks_rollback_of_the_world(
        "t3dd_frame = { path = \"../t3dd_frame\", features = [\"rollback\"] }\n"
    ));
}

#[test]
fn the_guard_reads_whether_the_editor_asks_for_the_federation() {
    assert!(!asks_federation_of_the_facade(
        "t3dd_engine = { path = \"../t3dd_engine\" }\n# t3dd_engine/federation later\n"
    ));
    assert!(asks_federation_of_the_facade(
        "t3dd_engine = { path = \"../t3dd_engine\", features = [\"federation\"] }\n"
    ));
    assert!(asks_federation_of_the_facade(
        "[features]\nfederation = [\"t3dd_engine/federation\"]\n"
    ));
}

/// The files whose texts are not the words of the window, each with its reason: the guard of the
/// texts shown reads every other source of the editor.
const TEXTS_ASIDE: [(&str, &str); 15] = [
    (
        "command/object_tests.rs",
        "the tests of the commands of the objects: the arguments they call them with",
    ),
    (
        "command/scene_tests.rs",
        "the tests of the commands of the scene: what they look for in the world",
    ),
    (
        "engine_settings/profile_tests.rs",
        "the tests of a value a profile gives: the file of the project and the words of the host",
    ),
    (
        "settings_target/tests.rs",
        "the tests of where the window keeps a value: the files of settings they write",
    ),
    (
        "selftest.rs",
        "the self-test: what it reports goes to the terminal",
    ),
    (
        "labels.rs",
        "the one table of the words of the window, in the fifteen languages",
    ),
    (
        "sample_data.rs",
        "the data of example (names of documents, of licences, of languages in their own words)",
    ),
    (
        "args.rs",
        "the help of the command line, written in the terminal",
    ),
    (
        "bundle.rs",
        "the property list of the bundle, read by the system",
    ),
    (
        "settings.rs",
        "the declarations of the settings: their help, the engine's own words",
    ),
    ("guard.rs", "this guard: it names what it looks for"),
    (
        "child/tests.rs",
        "the tests of the programs of the test images: the scripts of shell they write",
    ),
    (
        "rescue/tests.rs",
        "the tests of the rescue copies: the texts of the files they write and read",
    ),
    (
        "scene_file/tests.rs",
        "the tests of the files of the scenes: the texts of the files they write and read",
    ),
    (
        "space/floor_noise_tests.rs",
        "the tests of the noise of the floor: the measures they print in the terminal",
    ),
];

/// How a module of tests starts: its code is no text of the window.
const TEST_MODULES: [&str; 2] = [TEST_MODULE_START, "#[cfg(all(test"];

/// The texts that go to the terminal or to the journal of the events by a name a function gives
/// them, never to the window, each with where it goes.
const TEXTS_NOT_SHOWN: [(&str, &str); 36] = [
    (
        "window open",
        "the refusal of a command, read by who calls it",
    ),
    (
        "part that can be played",
        "the refusal of a command, read by who calls it",
    ),
    (
        "choice of this part",
        "the refusal of a command, read by who calls it",
    ),
    (
        "trillion3d-editor-recent-projects 1",
        "a file: the first line of the file of the projects opened, what it is and its version",
    ),
    (
        "trillion3d-editor-shortcuts 3",
        "a file: the first line of the file of the shortcuts, what it is and its version",
    ),
    (
        "trillion3d-editor-shortcuts 2",
        "a file: the first line of the file of the shortcuts, what it is and its version",
    ),
    (
        "taken ",
        "a file: before the keys a shortcut lost, in the file of the shortcuts",
    ),
    (
        "the swarm moves",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "a world is being made",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "the camera flies",
        "the journal of the events: why the view is drawn image after image",
    ),
    (
        "trillion3d-editor-shortcuts 1",
        "a file: the first line of the file of the shortcuts of the version before, still read",
    ),
    (
        "Library/Application Support",
        "the folder of macOS the files of the editor are kept in",
    ),
    (
        "panel window",
        "the journal of the events: the name of a window",
    ),
    (
        "hidden window",
        "the journal of the events: the name of a window",
    ),
    (
        "the system",
        "the journal of the events: why an image was drawn",
    ),
    (
        "images asked one after another",
        "the journal of the events: why the loop woke",
    ),
    ("an event", "the journal of the events: why the loop woke"),
    ("its time", "the journal of the events: why the loop woke"),
    (
        "the opening",
        "the journal of the events: why the loop woke",
    ),
    (
        "the layout",
        "the terminal: what a file that does not read held",
    ),
    (
        "the shortcuts",
        "the terminal: what a file that does not read held",
    ),
    (
        "the recent projects",
        "the terminal: what a file that does not read held",
    ),
    (
        "self-test: ended before its last step",
        "the terminal: the end of the self-test",
    ),
    (
        "Metal 3",
        "the terminal: the path of Metal of the last line of a measured run",
    ),
    (
        "Metal 4",
        "the terminal: the path of Metal of the last line of a measured run",
    ),
    (
        "closed without waiting for it",
        "the terminal and the journal: a saving not written as the editor closes",
    ),
    (
        "the thread of presentation did not end in time: the graphics card is silent",
        "the terminal and the journal: a window whose display did not end",
    ),
    (
        "the disk did not answer in time (editor.scene_file.close_wait_most_ms)",
        "the terminal and the journal: a saving not finished as the editor closes",
    ),
    (
        "the disk did not answer in time",
        "the terminal and the journal: a file not finished as the editor closes",
    ),
    (
        "the scene of the rescue copy is shown, not saved",
        "the plan of a command, read by who calls it",
    ),
    (
        "the configuration that connects an AI goes on the clipboard",
        "the plan of a command, read by who calls it",
    ),
    (
        "the rescue copy is removed",
        "the plan of a command, read by who calls it",
    ),
    (
        "trillion3d-editor-rescue 1",
        "a file: the first line of a rescue copy, what it is and its version",
    ),
    (
        "it is cut",
        "the terminal and the log: why a rescue copy does not read",
    ),
    (
        "id = ",
        "a file: how the line of the identity of a document begins",
    ),
    (
        "editor.scene_file.rescue_wait_most_ms, editor.scene_file.close_wait_most_ms",
        "the names of two settings, in no language",
    ),
];

/// The calls whose texts go to the terminal, to a journal, to a file or to an error, never to the
/// window: a text inside one of them, at any depth, is not read as shown; `#[` is an attribute.
const NOT_SHOWN: [&str; 25] = [
    "say_error!",
    "say!",
    "format!",
    "format_args!",
    "message!",
    "panic!",
    "assert!",
    "assert_eq!",
    "assert_ne!",
    "debug_assert!",
    "debug_assert_eq!",
    "Err",
    "map_err",
    "ok_or",
    "ok_or_else",
    "expect",
    "fact",
    "write!",
    "writeln!",
    "#[",
    "concat!",
    "refused",
    "failed",
    "unreachable!",
    "env!",
];

/// Fixed (format): the attribute that keeps the item after it to the tests.
const TEST_ATTRIBUTE: &str = "[cfg(test)]";

/// The texts of `source` that read as words of a language, outside its comments, its tests and
/// the calls that write elsewhere than the window ([`NOT_SHOWN`]): a text with a letter outside its
/// places for values (`{…}`) and a space or a letter beyond ASCII. The signs of the keys of macOS
/// before a letter (`⌘X`, `⇧⌘G`) are no words.
fn texts_shown(source: &str) -> Vec<String> {
    let code = without_items(source, &TEST_MODULES);
    literals(&code)
        .into_iter()
        .filter(|(_, aside)| !aside)
        .map(|(text, _)| text)
        .filter(|text| worded(text))
        .map(str::to_owned)
        .collect()
}

/// Whether the text `text`, as written, reads as words of a language ([`texts_shown`]).
fn worded(text: &str) -> bool {
    let mut plain = String::new();
    let mut depth = 0_usize;
    for one in text.chars() {
        match one {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(one),
            _ => {}
        }
    }
    let keys = plain
        .trim_start_matches(['⌘', '⇧', '⌃', '⌥'])
        .chars()
        .all(|one| one.is_ascii_uppercase());
    let lettered = plain.chars().any(char::is_alphabetic);
    let spaced = plain.contains(' ') || !plain.is_ascii();
    let aside = TEXTS_NOT_SHOWN.iter().any(|(said, _)| *said == text);
    lettered && spaced && !keys && !aside
}

/// The texts written in `code`, as written (escapes kept), each with whether a call of
/// [`NOT_SHOWN`] holds it: read sign by sign, past the comments, the characters (`'"'`) and the
/// lifetimes, a text to its closing quote (an escaped quote, a raw text's hashes).
fn literals(code: &str) -> Vec<(&str, bool)> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    // The open brackets, each with whether it sets its texts aside.
    let mut open: Vec<bool> = Vec::new();
    // The depth of an item of the tests (`#[cfg(test)]` before it), read until it ends.
    let mut test_item: Option<usize> = None;
    let mut at = 0;
    while let Some(&one) = bytes.get(at) {
        if let Some(end) = comment_end(code, at) {
            at = end;
            continue;
        }
        if let Some(literal) = literal_at(code, at) {
            if let Some(text) = literal.text {
                let aside = test_item.is_some() || open.contains(&true);
                found.push((code.get(text).unwrap_or_default(), aside));
            }
            at = literal.end;
            continue;
        }
        match one {
            b'(' | b'[' | b'{' => {
                let callee = callee_before(code, at);
                if callee == "#[" && code[at..].starts_with(TEST_ATTRIBUTE) && test_item.is_none() {
                    test_item = Some(open.len());
                }
                let whole = NOT_SHOWN.contains(&callee);
                open.push(whole);
                at += 1;
            }
            b')' | b']' | b'}' => {
                open.pop();
                // The item ends with its body, or with the brackets that held it (a field, a
                // variant).
                if test_item.is_some_and(|depth| open.len() < depth)
                    || (one == b'}' && test_item == Some(open.len()))
                {
                    test_item = None;
                }
                at += 1;
            }
            // A statement ends it, or a comma at its depth (a field, a variant, an argument).
            b';' | b',' => {
                if test_item == Some(open.len()) {
                    test_item = None;
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    found
}

/// The name of the call or the macro whose bracket opens at `at` (`format!`, `map_err`), or `#[`
/// for an attribute; empty for a bracket of another sort.
fn callee_before(code: &str, at: usize) -> &str {
    let before = code[..at].trim_end();
    if before.ends_with('#') || before.ends_with("#!") {
        return "#[";
    }
    let start = before
        .rfind(|one: char| !(one.is_alphanumeric() || one == '_' || one == '!'))
        .map_or(0, |at| at + 1);
    &before[start..]
}

/// Every word the window shows is in the one table of the words (`labels.rs`), in its fifteen
/// languages: no source of the editor writes a text the window shows (écart C 9 of
/// docs/specs/A-FAIRE-DANS-L-ORDRE.md, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md §14.1, lot E2). The data of example and the texts
/// that go to the terminal, a journal or an error are not shown in the window.
#[test]
fn no_text_shown_is_written_in_the_code() {
    let aside = |named: &str| TEXTS_ASIDE.iter().any(|(file, _)| *file == named);
    let mut written = Vec::new();
    for (name, source) in read_sources(aside) {
        written.extend(
            texts_shown(&source)
                .into_iter()
                .map(|text| (name.clone(), text)),
        );
    }
    assert!(
        written.is_empty(),
        "texts the window shows written outside the table of the words: {written:?}"
    );
}

/// Every file that opens a window of the system for the editor, with how many it opens (the settings
/// and a panel taken out; those of `WindowKind`; the picker of a colour) and the files that lay and
/// draw what they show: each does so by the frame every window shares, and
/// `every_window_has_the_same_head_column_margins_and_foot` compares each. One more is added there too.
const WINDOWS_FRAMED: [(&str, usize, &[&str]); 3] = [
    ("app.rs", 2, &["app/panel_window.rs", "config.rs"]),
    ("editor_windows.rs", 1, &["editor_windows.rs"]),
    ("picker.rs", 1, &["picker.rs"]),
];

/// The files among `sources` that open a window of the system and are not known to frame it, those
/// that open another number of them than known, and those known to frame theirs that do not: what is
/// wrong of each.
fn unframed(sources: &[(String, String)]) -> Vec<String> {
    let code = |name: &str| {
        let found = sources.iter().find(|(known, _)| known == name);
        found.map_or_else(String::new, |(_, source)| read(source))
    };
    let mut wrong = Vec::new();
    for (name, source) in sources {
        let opens = read(source).matches("PaneKind::Window{").count();
        let known = WINDOWS_FRAMED.iter().find(|(file, ..)| file == name);
        match known {
            None if opens > 0 => wrong.push(format!("{name}: a window opened with no frame")),
            Some((_, count, _)) if opens != *count => {
                wrong.push(format!("{name}: {opens} windows opened, {count} compared"));
            }
            _ => {}
        }
    }
    for (.., drawn) in WINDOWS_FRAMED {
        for name in drawn {
            let code = code(name);
            if !(code.contains("WindowFrame::") && code.contains("FrameSpec{")) {
                wrong.push(format!("{name}: a window laid without the frame"));
            }
        }
    }
    wrong
}

/// A window of the editor other than the main one is laid, drawn and driven by the one frame
/// (`WindowFrame`): its head, its column, its page, its foot, the keys. The head alone of such a
/// window cannot be reached from here. Fault caught: a window that places its own title and its
/// own buttons.
#[test]
fn every_window_of_the_editor_uses_the_one_frame() {
    // `panes.rs` opens those the others ask, and one of its own, hidden, to read its bar.
    // This guard writes one in its own test.
    let sources = read_sources(|name| ["panes.rs", "guard.rs"].contains(&name));
    assert_eq!(unframed(&sources), Vec::<String>::new());
}

/// The guard of the frames sees a window opened by a file it does not know, and one of those it
/// knows that lays itself.
#[test]
fn the_guard_of_the_frames_sees_a_window_that_lays_itself() {
    let opens = "let kind = PaneKind::Window { title };";
    let frames = "let frame = WindowFrame::WINDOW; let spec = FrameSpec { title };";
    let both = format!("{opens}\n{frames}");
    let source = |name: &str, code: &str| (name.to_owned(), code.to_owned());
    let mut sources = vec![
        source("app.rs", &format!("{opens}\n{opens}")),
        source("config.rs", frames),
        source("editor_windows.rs", &both),
        source("picker.rs", &both),
    ];
    sources.push(source("app/panel_window.rs", frames));
    assert!(unframed(&sources).is_empty());
    sources.push(source("projects.rs", opens));
    let given = "Pane::open(turn, PaneKind::Window { title }, place, size, main)";
    sources.push(source("history.rs", given));
    sources[1].1 = "let head = Rect::default();".to_owned();
    sources[2].1 = format!("{both}\n{opens}");
    assert_eq!(
        unframed(&sources),
        [
            "editor_windows.rs: 2 windows opened, 1 compared",
            "projects.rs: a window opened with no frame",
            "history.rs: a window opened with no frame",
            "config.rs: a window laid without the frame"
        ]
    );
}

#[test]
fn the_guard_of_the_texts_sees_a_word_and_not_a_log_a_comment_a_key_nor_a_test() {
    let source = "let a = \"Bonjour le monde\";\n\
                  // let b = \"a comment\";\n\
                  t3dd_base::say_error!(\"to the terminal\");\n\
                  let c = \"⇧⌘G\";\n\
                  let d = \"{shown} / {}\";\n\
                  let e = \"plain_name\";\n\
                  #[cfg(test)]\nmod tests {\n    let f = \"in a test\";\n}\n\
                  let g = \" m/s\";\n";
    assert_eq!(texts_shown(source), ["Bonjour le monde", " m/s"]);
}

/// A text is read to its true end, past an escaped quote and beside a quote written as a
/// character; a call that goes to the terminal sets aside its own texts, not those of the rest of
/// the statement (finding 25).
#[test]
fn the_guard_of_the_texts_reads_strings_whole_and_sets_aside_a_call_alone() {
    let source = "let a = \"a \\\"quoted\\\" word\";\n\
                  let q = '\"'; let b = \"Salut le monde\";\n\
                  let c = (log(format!(\"not shown {a}\")), \"Shown here\");\n\
                  let d = Some(\"Texte affiché\");\n\
                  window.set_title(\"Réglages du jeu\");\n\
                  let k = Some(\"system\");\n\
                  let e = Err(\"to the error\");\n\
                  let f: &'static str = \"the end of it\";\n\
                  #[cfg(test)]\nconst T: &str = \"a text of the tests\";\n\
                  let g = r#\"a raw \"text\" here\"#;\n\
                  let h = Kept { #[cfg(test)]\nseen: 0 };\n\
                  let i = \"after a field of the tests\";\n";
    assert_eq!(
        texts_shown(source),
        [
            "a \\\"quoted\\\" word",
            "Salut le monde",
            "Shown here",
            "Texte affiché",
            "Réglages du jeu",
            "the end of it",
            "a raw \"text\" here",
            "after a field of the tests"
        ]
    );
}
