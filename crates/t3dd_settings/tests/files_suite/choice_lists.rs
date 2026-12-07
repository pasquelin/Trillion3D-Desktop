//! A list of choices and a list of known color spaces read by name from every file
//! (`docs/design/reglages.md` §3.3, §3.11, amendment 25): the file of the player, a file of the
//! author and the command line; and a list refused at `setting.max_list_items` while it is
//! read.

use crate::common::{index_with_choices, own, player};
use t3dd_base::ColorSpace;
use t3dd_settings::file::read_command_line;
use t3dd_settings::test_support::setting_key;
use t3dd_settings::{
    DeclIndex, EntryValue, ParsedSettingsFile, SettingKey, SettingType, SettingValue,
};

/// The value `parsed` gives `key`.
fn value_of(parsed: &ParsedSettingsFile, key: SettingKey) -> Option<&EntryValue> {
    parsed
        .values
        .iter()
        .find(|entry| entry.key == key)
        .map(|entry| &entry.value)
}

/// The known space named `text`, as a value.
fn known(text: &str) -> SettingValue {
    match ColorSpace::KNOWN
        .iter()
        .find(|space| space.known_text() == Some(text))
    {
        Some(space) => space.to_value(),
        None => panic!("{text} is a known space"),
    }
}

/// The values the files below give: `["beta", "gamma"]` and `["srgb", "acescg"]`.
fn expected() -> [EntryValue; 2] {
    [
        EntryValue::Value(SettingValue::List(Box::new([
            SettingValue::Choice(1),
            SettingValue::Choice(2),
        ]))),
        EntryValue::Value(SettingValue::List(Box::new([
            known("srgb"),
            known("acescg"),
        ]))),
    ]
}

/// What `parsed` gives the list of choices and the list of spaces of `index`.
fn both(index: &DeclIndex, parsed: &ParsedSettingsFile) -> [Option<EntryValue>; 2] {
    ["pick.choices", "pick.spaces"].map(|name| value_of(parsed, setting_key(index, name)).cloned())
}

#[test]
fn a_list_of_choices_is_read_from_every_file() {
    let index = index_with_choices();
    let [choices, spaces] = expected().map(Some);
    // The file of the player.
    let text = r#"{
  "format": "t3dd.settings.v1",
  "values": {
    "pick.choices": ["beta", "gamma"],
    "pick.spaces": ["srgb", "acescg"]
  }
}
"#;
    let (parsed, _) = player(text, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(both(&index, &parsed), [choices.clone(), spaces.clone()]);
    // A file of the author.
    #[cfg(feature = "author-files")]
    {
        let text = r#"format = "t3dd.settings.v1"

[values]
"pick.choices" = ["beta", "gamma"]
"pick.spaces" = ["srgb", "acescg"]
"#;
        let parsed = crate::common::project(text, &index);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(both(&index, &parsed), [choices.clone(), spaces.clone()]);
    }
    // The command line.
    let read = read_command_line(
        &[
            "--set",
            r#"pick.choices=["beta","gamma"]"#,
            "--set",
            r#"pick.spaces=["srgb","acescg"]"#,
        ],
        &index,
        &own(),
    );
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let given: Vec<_> = read
        .settings
        .into_iter()
        .map(|setting| Some(setting.value))
        .collect();
    assert_eq!(given, [choices, spaces]);
}

/// A list of `count` texts, one per line from the line `FIRST_NOTE_LINE`, as a file of the
/// author writes it, the cap of every list set after it to `cap` when given; and the same list
/// as JSON.
fn long_notes(count: usize, cap: Option<u32>) -> (String, String) {
    let items = vec!["\"n\""; count];
    let cap = cap.map_or_else(String::new, |cap| {
        format!("\"setting.max_list_items\" = {cap}\n")
    });
    let toml = format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"pick.notes\" = [\n{}\n]\n{cap}",
        items.join(",\n")
    );
    (toml, format!("[{}]", items.join(",")))
}

/// The line of the first item of the list `long_notes` writes.
#[cfg(feature = "author-files")]
const FIRST_NOTE_LINE: u32 = 4;

/// The line of the entry of the list `long_notes` writes.
#[cfg(feature = "author-files")]
const NOTES_LINE: u32 = 3;

/// The count of items of the list `value` holds.
fn items_of(value: &EntryValue) -> usize {
    match value {
        EntryValue::Value(SettingValue::List(items)) => items.len(),
        other => panic!("a list: {other:?}"),
    }
}

#[test]
fn a_long_setting_list_is_refused_at_its_cap_while_read() -> Result<(), String> {
    let index = index_with_choices();
    let cap = own().max_list_items;
    let at_cap = usize::try_from(cap).map_err(|error| error.to_string())?;
    // A file of the author, which may raise the cap itself, is read at the most it admits, not
    // at the cap resolved: a list past it is read whole, the registry judges it.
    #[cfg(feature = "author-files")]
    {
        let notes = setting_key(&index, "pick.notes");
        let (toml, _) = long_notes(at_cap + 1, None);
        let parsed = crate::common::project(&toml, &index);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(value_of(&parsed, notes).map(items_of), Some(at_cap + 1));
    }
    // The command line, as `setting.set` reads it, at the cap resolved: a list of as many items
    // as the cap is read whole.
    let (_, json) = long_notes(at_cap, None);
    let argument = format!("pick.notes={json}");
    let read = read_command_line(&["--set", &argument], &index, &own());
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    let read_items: Vec<_> = read
        .settings
        .iter()
        .map(|setting| items_of(&setting.value))
        .collect();
    assert_eq!(read_items, [at_cap]);
    // One more is refused, the message naming the setting to raise.
    let (_, json) = long_notes(at_cap + 1, None);
    let argument = format!("pick.notes={json}");
    let read = read_command_line(&["--set", &argument], &index, &own());
    let refused: Vec<_> = read
        .errors
        .iter()
        .map(|error| (error.code.to_string(), error.message.to_string()))
        .collect();
    assert!(
        matches!(
            refused.as_slice(),
            [(code, message)] if code == "setting.list_too_long"
                && message.contains(&format!("a list past {cap} items (setting.max_list_items)"))
        ),
        "{refused:?}"
    );
    assert!(read.settings.is_empty());
    // A small cap given cuts the reading at the item past it, as it cuts at any cap.
    let small = t3dd_settings::RegistrySettings {
        max_list_items: 3,
        ..own()
    };
    let read = read_command_line(
        &["--set", r#"pick.notes=["a","b","c","d"]"#],
        &index,
        &small,
    );
    let refused: Vec<_> = read
        .errors
        .iter()
        .map(|error| error.code.to_string())
        .collect();
    assert_eq!(refused, ["setting.list_too_long"]);
    let read = read_command_line(&["--set", r#"pick.notes=["a","b","c"]"#], &index, &small);
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    Ok(())
}

/// The weights of a long list: as many items as there are faults to keep.
#[cfg(feature = "author-files")]
const WEIGHTS: usize = 1_000;

/// A file of the author that gives `items` to the setting `name`, one per line from the line
/// `FIRST_NOTE_LINE`.
#[cfg(feature = "author-files")]
fn list_file(name: &str, items: &[&str]) -> String {
    format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"{name}\" = [\n{}\n]\n",
        items.join(",\n")
    )
}

/// A file of the author that gives `items` to the weights.
#[cfg(feature = "author-files")]
fn weights_file(items: &[&str]) -> String {
    list_file("pick.weights", items)
}

/// The name of a setting of `water`, a module known and never taken: its entry is kept, its
/// value never read.
#[cfg(feature = "author-files")]
const UNREAD_WEIGHTS: &str = "water.weights";

/// The allocations the reading of the weights `items` makes past those of the same text where
/// the entry names a setting of a module absent: the same reading of the TOML, the value not
/// read. With the file read.
#[cfg(feature = "author-files")]
fn reading_cost(items: &[&str], index: &DeclIndex) -> (ParsedSettingsFile, i128) {
    let (read, read_allocations) = read_counted(&weights_file(items), index);
    let (unread, unread_allocations) = read_counted(&list_file(UNREAD_WEIGHTS, items), index);
    assert!(unread.errors.is_empty(), "{:?}", unread.errors);
    assert_eq!(
        unread.kept.len(),
        1,
        "the entry of the module absent is kept"
    );
    (
        read,
        i128::from(read_allocations) - i128::from(unread_allocations),
    )
}

/// The file of the project `text` read, and the allocations its reading made.
#[cfg(feature = "author-files")]
fn read_counted(text: &str, index: &DeclIndex) -> (ParsedSettingsFile, u64) {
    let mut parsed = None;
    let counted =
        allocation_counter::measure(|| parsed = Some(crate::common::project(text, index)));
    match parsed {
        Some(parsed) => (parsed, counted.count_total),
        None => panic!("the file is read"),
    }
}

/// Each fault `error` keeps, its own then its further ones: its item and its place.
#[cfg(feature = "author-files")]
fn places(error: &t3dd_settings::FileError) -> Vec<(Option<u32>, u32, u32)> {
    let mut all = vec![(error.element, error.at.line, error.at.column)];
    all.extend(
        error
            .further
            .iter()
            .map(|fault| (Some(fault.rank), fault.at.line, fault.at.column)),
    );
    all
}

/// The lines a report writes of `error`: its own, then one per further fault.
#[cfg(feature = "author-files")]
fn report_lines(error: &t3dd_settings::FileError) -> Vec<String> {
    let mut lines = vec![format!("line {}: {}", error.at.line, error.message)];
    error.write_further(&mut |at, text| lines.push(format!("line {}: {text}", at.line)));
    lines
}

#[cfg(feature = "author-files")]
#[test]
fn every_fault_of_a_long_list_keeps_its_place_without_a_text() {
    let index = index_with_choices();
    // The bound of the allocations: the room of the further faults doubling, a few more.
    let bound = u64::from(WEIGHTS.ilog2()) + 4;
    let (admitted, admitted_allocations) = read_counted(&weights_file(&["1"; WEIGHTS]), &index);
    assert!(admitted.errors.is_empty(), "{:?}", admitted.errors);
    // Every item past its bounds: one error, its further faults beside it.
    let (refused, allocations) = read_counted(&weights_file(&["99"; WEIGHTS]), &index);
    assert!(
        allocations <= admitted_allocations + bound,
        "{allocations} allocations, {admitted_allocations} for the list admitted"
    );
    let [error] = refused.errors.as_slice() else {
        panic!("one error: {:?}", refused.errors.len());
    };
    // Each fault at the line and the column of its item, in the text.
    let expected: Vec<_> = (0..WEIGHTS)
        .map(|item| {
            let rank = u32::try_from(item).unwrap_or(u32::MAX);
            (Some(rank), FIRST_NOTE_LINE + rank, 1)
        })
        .collect();
    assert_eq!(places(error), expected);
    // The report writes a line per fault, each naming its item.
    let lines = report_lines(error);
    assert_eq!(lines.len(), WEIGHTS);
    assert!(lines[0].contains("weights/0"), "{}", lines[0]);
    for (item, line) in (0_u32..).zip(&lines).skip(1) {
        assert!(
            line.starts_with(&format!("line {}: item {item},", FIRST_NOTE_LINE + item)),
            "{line}"
        );
    }
    // A text and a number past its bounds, in turn: two sorts, an error each, the further
    // faults of each beside it.
    const SORTS: usize = 2;
    let alternate = |count: usize| -> Vec<&str> {
        (0..count)
            .map(|item| if item % 2 == 0 { "\"t\"" } else { "99" })
            .collect()
    };
    let (mixed, long_cost) = reading_cost(&alternate(WEIGHTS), &index);
    let (_, base_cost) = reading_cost(&alternate(SORTS), &index);
    // Only what grows with the count of items, against one item of each sort: the room of the
    // further faults of each sort, and the stack of the check of the depth of the value read,
    // each doubling. What a reading costs whatever the count is bounded apart (the warm reader
    // of values); no text is written for a further fault.
    let rise = long_cost - base_cost;
    let rise_bound =
        i128::from(u32::try_from(SORTS + 1).unwrap_or(u32::MAX)) * i128::from(WEIGHTS.ilog2() + 2);
    assert!(
        rise <= rise_bound,
        "{rise} allocations more at {WEIGHTS} items than at {SORTS}, {rise_bound} at most"
    );
    let kept: Vec<_> = mixed
        .errors
        .iter()
        .map(|error| (error.code.to_string(), error.element, error.further.len()))
        .collect();
    let half = WEIGHTS / 2 - 1;
    assert_eq!(
        kept,
        [
            (String::from("setting.wrong_type"), Some(0), half),
            (String::from("setting.out_of_range"), Some(1), half),
        ]
    );
    // The text of the first fault of a sort names its item by its rank in the list given, the
    // item refused before it counted.
    assert!(
        mixed.errors[1].message.contains("weights/1"),
        "{}",
        mixed.errors[1].message
    );
}

/// The registry frozen with the file of the project `text`, and what its freeze reports.
#[cfg(feature = "author-files")]
fn frozen_with_project(
    text: &str,
) -> (t3dd_settings::SettingsRegistry, t3dd_settings::FreezeReport) {
    let mut builder = crate::common::builder_with_choices();
    builder.add_source_file(crate::common::project(text, &index_with_choices()));
    match builder.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// The count of notes `registry` holds.
#[cfg(feature = "author-files")]
fn notes_held(registry: &t3dd_settings::SettingsRegistry) -> usize {
    match crate::common::effective(registry, "pick.notes", t3dd_settings::Address::Common) {
        SettingValue::List(items) => items.len(),
        other => panic!("the notes are a list: {other:?}"),
    }
}

/// The code, line and message of each error of the files `report` gives.
#[cfg(feature = "author-files")]
fn refused(report: &t3dd_settings::FreezeReport) -> Vec<(String, u32, String)> {
    report
        .file_errors
        .iter()
        .map(|(_, error)| {
            (
                error.code.to_string(),
                error.at.line,
                error.message.to_string(),
            )
        })
        .collect()
}

#[cfg(feature = "author-files")]
#[test]
fn a_project_file_that_raises_the_list_cap_keeps_its_long_list() {
    let index = index_with_choices();
    // The project raises the cap, after a list longer than its default: the file reads it.
    let (toml, _) = long_notes(1_500, Some(2_048));
    let parsed = crate::common::project(&toml, &index);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    // The registry resolves the cap the project gives, and keeps the list.
    let (registry, report) = frozen_with_project(&toml);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(
        crate::common::effective(
            &registry,
            "setting.max_list_items",
            t3dd_settings::Address::Common
        ),
        SettingValue::Unsigned(2_048)
    );
    assert_eq!(notes_held(&registry), 1_500);
    // Past the cap the project gives, the registry refuses the list, as it refuses any entry.
    let (toml, _) = long_notes(2_049, Some(2_048));
    let (registry, report) = frozen_with_project(&toml);
    assert_eq!(
        refused(&report),
        [(
            String::from("setting.list_too_long"),
            NOTES_LINE,
            String::from("pick.notes")
        )]
    );
    assert_eq!(notes_held(&registry), 0);
}

#[cfg(feature = "author-files")]
#[test]
fn a_project_file_that_lowers_the_list_cap_refuses_its_longer_list() {
    // The project lowers the cap under its default, after a list longer than the cap it gives.
    let (toml, _) = long_notes(800, Some(512));
    let (registry, report) = frozen_with_project(&toml);
    assert_eq!(
        refused(&report),
        [(
            String::from("setting.list_too_long"),
            NOTES_LINE,
            String::from("pick.notes")
        )]
    );
    assert_eq!(notes_held(&registry), 0);
    // Within it, kept.
    let (toml, _) = long_notes(512, Some(512));
    let (registry, report) = frozen_with_project(&toml);
    assert!(report.file_errors.is_empty(), "{:?}", report.file_errors);
    assert_eq!(notes_held(&registry), 512);
}

#[cfg(feature = "author-files")]
#[test]
fn a_session_list_past_the_cap_is_refused_in_its_own_file_and_the_one_before_stays() {
    use t3dd_settings::FileLayer;
    use t3dd_settings::file::{FileLimits, parse_player_file};

    let index = index_with_choices();
    let session = |path: &str, count: usize| {
        let (_, json) = long_notes(count, None);
        let text =
            format!("{{\"format\":\"t3dd.settings.v1\",\"values\":{{\"pick.notes\":{json}}}}}");
        let origin = crate::common::origin(FileLayer::Session, path, &text);
        parse_player_file(&text, origin, &index, &own(), &FileLimits::default()).0
    };
    // The project lowers the cap to 512; two files of the session give the notes, the last one
    // past that cap.
    let (toml, _) = long_notes(0, Some(512));
    let mut builder = crate::common::builder_with_choices();
    builder.add_source_file(crate::common::project(&toml, &index));
    builder.add_source_file(session("session/a.json", 10));
    builder.add_source_file(session("session/b.json", 800));
    let (registry, report) = match builder.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    // The refusal names the file of the list refused; the list of the file before it stays.
    let refused: Vec<_> = report
        .file_errors
        .iter()
        .map(|(path, error)| (&**path, error.code.to_string()))
        .collect();
    assert_eq!(
        refused,
        [("session/b.json", String::from("setting.list_too_long"))]
    );
    assert_eq!(notes_held(&registry), 10);
}
