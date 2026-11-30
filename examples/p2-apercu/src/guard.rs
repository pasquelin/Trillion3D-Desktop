//! A guard over the sources of the window: no file outside the components (`widgets/`) draws a
//! field, a button, a list or a line by hand (DEC-265 asks it of the interface).
//!
//! How it tells: it reads every source file at the top of `src/` (the components, the text, the
//! icons and the canvas itself left aside) and counts, line by line outside the comments, the
//! calls that draw a control without a component: the shapes of a control (`round`, `edged`,
//! `rounded`, `fill_rounded`) and the controls the frame of the editor still paints itself
//! (`tool`, `select`, `section`, `toggle`, `property`), called on `paint` or `self`, or defined.
//!
//! Its limits: it reads words, not meaning. A control drawn through another name (a pixel loop,
//! a helper of another name) escapes it; a call of one of these names that draws no control is
//! counted. The frame of the editor still has calls of these, each listed below with its count:
//! the count of a file may only fall, and must be lowered here when it does, so that what is
//! moved onto the components never comes back.

use std::path::Path;

/// The files the guard leaves aside: the components, the text, the icons, the canvas, itself.
const ASIDE: [&str; 5] = ["widgets.rs", "text.rs", "icons.rs", "canvas.rs", "guard.rs"];

/// The calls that draw a control by hand, as written.
const NEEDLES: [&str; 22] = [
    "paint.round(",
    "paint.edged(",
    "paint.tool(",
    "paint.select(",
    "paint.section(",
    "paint.toggle(",
    "paint.property(",
    "self.round(",
    "self.edged(",
    "self.tool(",
    "self.select(",
    "self.section(",
    "self.toggle(",
    "self.property(",
    "rounded(",
    "fn tool(",
    "fn select(",
    "fn section(",
    "fn toggle(",
    "fn property(",
    "fn round(",
    "fn edged(",
];

/// The files of the frame that still draw controls by hand, and how many calls: to lower as they
/// move onto the components, never to raise.
const ALLOWED: [(&str, usize); 4] = [
    ("panels.rs", 24),
    ("shell.rs", 3),
    ("ui.rs", 17),
    ("viewbar.rs", 5),
];

/// The calls of `source` that draw a control by hand, outside its comments.
fn count(source: &str) -> usize {
    source
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .map(|line| {
            NEEDLES
                .iter()
                .map(|needle| line.matches(needle).count())
                .sum::<usize>()
        })
        .sum()
}

#[test]
fn no_file_outside_the_components_draws_a_control_by_hand() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) => panic!("{}: {error}", folder.display()),
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.ends_with(".rs") || ASIDE.contains(&name) {
            continue;
        }
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => panic!("{}: {error}", path.display()),
        };
        let calls = count(&source);
        let allowed = ALLOWED
            .iter()
            .find(|(file, _)| *file == name)
            .map_or(0, |(_, calls)| *calls);
        if calls != allowed {
            found.push(format!("{name}: {calls} (allowed {allowed})"));
        }
    }
    found.sort();
    assert!(
        found.is_empty(),
        "controls drawn by hand: place the component of widgets/ instead (a count that fell is \
         lowered in ALLOWED): {found:?}"
    );
}

#[test]
fn the_guard_sees_a_control_drawn_by_hand_and_not_a_comment() {
    assert_eq!(count("paint.round(rect, 4.0, ink);"), 1);
    assert_eq!(count("canvas.fill_rounded(x, y, w, h, r, ink);"), 1);
    assert_eq!(count("// paint.tool(rect, hit, icon)"), 0);
    assert_eq!(
        count("widgets::Toggle::default().draw(canvas, look, rect, on);"),
        0
    );
}
