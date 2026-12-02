//! A list of choices and a list of known color spaces read by name from every file
//! (`docs/design/reglages.md` §3.3, §3.11, amendment 25): the file of the player, a file of the
//! author and the command line; and a list refused at `setting.max_list_items` while it is
//! read.

use crate::common::{index_with_choices, own, player, setting};
use t3dd_base::ColorSpace;
use t3dd_settings::file::read_command_line;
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
    ["pick.choices", "pick.spaces"].map(|name| value_of(parsed, setting(index, name)).cloned())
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
/// author writes it, and the same list as JSON.
fn long_notes(count: usize) -> (String, String) {
    let items = vec!["\"n\""; count];
    let toml = format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"pick.notes\" = [\n{}\n]\n",
        items.join(",\n")
    );
    (toml, format!("[{}]", items.join(",")))
}

/// The line of the first item of the list `long_notes` writes.
const FIRST_NOTE_LINE: u32 = 4;

#[test]
fn a_long_setting_list_is_refused_at_its_cap_while_read() -> Result<(), String> {
    let index = index_with_choices();
    let cap = own().max_list_items;
    let count = usize::try_from(cap).map_err(|error| error.to_string())? + 1;
    let (toml, json) = long_notes(count);
    // A file of the author: refused at the item too many, its line and column.
    #[cfg(feature = "author-files")]
    {
        let parsed = crate::common::project(&toml, &index);
        assert_eq!(
            crate::common::errors_at(&parsed.errors),
            [(
                String::from("setting.list_too_long"),
                FIRST_NOTE_LINE + cap,
                1
            )]
        );
        assert!(
            parsed.errors[0].message.contains("setting.max_list_items"),
            "{}",
            parsed.errors[0].message
        );
        assert!(parsed.values.is_empty(), "{:?}", parsed.values);
        // At the cap, the list is read whole.
        let (toml, _) = long_notes(count - 1);
        let parsed = crate::common::project(&toml, &index);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    }
    #[cfg(not(feature = "author-files"))]
    let _ = (toml, FIRST_NOTE_LINE);
    // The command line, as `setting.set` reads it: the message names the setting to raise.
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
    Ok(())
}
