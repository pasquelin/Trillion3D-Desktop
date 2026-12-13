//! Several values of a file of the author in one text (`docs/design/reglages.md`, amendment 52,
//! point 6): written in place in the order of the call, the comments, the spaces and the order of
//! the author kept; a new file made as a command makes it; an absent platform file refused.

use crate::common::{SCHEMA, index};
use t3dd_command::{StoragePath, StorageRoot};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::file::{
    AuthorValue, NewAuthorFile, SettingsFileError, author_values_text, schema_directive,
};
use t3dd_settings::test_support::{interned, setting_key};
use t3dd_settings::{DeclIndex, EntryValue, SettingValue};

/// A file of the project as an author writes it: a comment at its head, a comment above each
/// entry, comments at the end of lines, blank lines, `[select]`, `[values]` and a table of
/// profile.
const AUTHOR: &str = r#"# The settings of the demo.
format = "t3dd.settings.v1"

[select]
# The shadows of a small scene.
"render.shadow_level" = "medium"   # chosen on the demo

[values]
# Few cascades: the scene is small.
"shadow.cascades" = 3   # tuned on the demo

# Far enough for the valley.
"shadow.distance" = 120.0   # metres

[profiles.shadow_budget.small]   # the weakest machines
"shadow.cascades" = 2
"#;

/// `AUTHOR` once `shadow.distance` is changed in place, `shadow.label` added and
/// `shadow.cascades` removed, in one call: only the lines of those three entries change; the
/// comment above the removed entry goes with it, as `FileEdit::Remove` takes it.
const AUTHOR_AFTER: &str = r#"# The settings of the demo.
format = "t3dd.settings.v1"

[select]
# The shadows of a small scene.
"render.shadow_level" = "medium"   # chosen on the demo

[values]

# Far enough for the valley.
"shadow.distance" = 80.5   # metres
"shadow.label" = "valley"

[profiles.shadow_budget.small]   # the weakest machines
"shadow.cascades" = 2
"#;

/// The lines of `before` that `after` no longer has, and the lines `after` has that `before` did
/// not, the lines both keep matched in their order (a longest common subsequence of lines).
fn changed_lines(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    // kept[i][j]: the longest run of lines kept in common by old[i..] and new[j..].
    let mut kept = vec![vec![0_usize; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            kept[i][j] = if old[i] == new[j] {
                kept[i + 1][j + 1] + 1
            } else {
                kept[i + 1][j].max(kept[i][j + 1])
            };
        }
    }
    let (mut gone, mut came) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            i += 1;
            j += 1;
        } else if j < new.len() && (i == old.len() || kept[i][j + 1] >= kept[i + 1][j]) {
            came.push(String::from(new[j]));
            j += 1;
        } else {
            gone.push(String::from(old[i]));
            i += 1;
        }
    }
    (gone, came)
}

/// A value posed.
fn set(index: &DeclIndex, name: &str, value: SettingValue) -> AuthorValue {
    AuthorValue {
        key: setting_key(index, name),
        value: Some(EntryValue::Value(value)),
    }
}

/// An entry removed.
fn removed(index: &DeclIndex, name: &str) -> AuthorValue {
    AuthorValue {
        key: setting_key(index, name),
        value: None,
    }
}

/// The text of `values` written to `read`, which must change.
fn written(read: Option<&str>, values: &[AuthorValue], new_file: NewAuthorFile<'_>) -> String {
    match author_values_text(read, values, new_file, &index()) {
        Ok(Some(text)) => text,
        other => panic!("the values are written: {other:?}"),
    }
}

/// What a new file of the project is made with.
const MADE: NewAuthorFile<'static> = NewAuthorFile::Made { directive: None };

#[test]
fn author_values_keep_comments_and_order() {
    let index = index();
    let values = [
        set(&index, "shadow.distance", SettingValue::Float(80.5)),
        set(&index, "shadow.label", SettingValue::Text("valley".into())),
        removed(&index, "shadow.cascades"),
    ];
    let text = written(Some(AUTHOR), &values, MADE);
    // One text, and only the lines of the three entries of the call changed: the removed entry
    // and the comment above it gone, the value changed in place with the comment at the end of
    // its line, the new value at the end of `[values]`; every other line kept, in its order.
    assert_eq!(
        changed_lines(AUTHOR, &text),
        (
            vec![
                String::from("# Few cascades: the scene is small."),
                String::from("\"shadow.cascades\" = 3   # tuned on the demo"),
                String::from("\"shadow.distance\" = 120.0   # metres"),
            ],
            vec![
                String::from("\"shadow.distance\" = 80.5   # metres"),
                String::from("\"shadow.label\" = \"valley\""),
            ],
        )
    );
    assert_eq!(text, AUTHOR_AFTER);
    // A selector goes to `[select]`, in place.
    let chosen = written(
        Some(AUTHOR),
        &[set(
            &index,
            "render.shadow_level",
            SettingValue::Name(interned("small")),
        )],
        MADE,
    );
    assert_eq!(
        chosen,
        AUTHOR.replace(
            "\"render.shadow_level\" = \"medium\"",
            "\"render.shadow_level\" = \"small\""
        )
    );
    // A selector the file does not hold yet goes to the end of `[select]`, not to `[values]`.
    let unchosen = AUTHOR.replace(
        "\"render.shadow_level\" = \"medium\"   # chosen on the demo\n",
        "",
    );
    let fresh = written(
        Some(&unchosen),
        &[set(
            &index,
            "render.shadow_level",
            SettingValue::Name(interned("small")),
        )],
        MADE,
    );
    assert_eq!(
        changed_lines(&unchosen, &fresh),
        (
            Vec::new(),
            vec![String::from("\"render.shadow_level\" = \"small\"")]
        )
    );
    // In `[select]`, before `[values]` (a comment alone in a table stays at its end).
    let select = fresh.find("[select]").ok_or("[select]");
    let chosen_at = fresh.find("\"render.shadow_level\"").ok_or("the selector");
    let values = fresh.find("[values]").ok_or("[values]");
    assert!(
        matches!((select, chosen_at, values), (Ok(s), Ok(c), Ok(v)) if s < c && c < v),
        "{fresh}"
    );
}

#[test]
fn a_file_without_its_last_line_break_gets_one_and_nothing_else() {
    let index = index();
    let without = AUTHOR.trim_end_matches('\n');
    assert!(!without.ends_with('\n'));
    // A value equal to the one the file holds: the text is the one read, but for its last line
    // break, which the editor of the files always ends a document with.
    let same = written(
        Some(without),
        &[set(&index, "shadow.distance", SettingValue::Float(120.0))],
        MADE,
    );
    assert_eq!(same, AUTHOR, "one byte added at the end, nothing else");
    // The same values on the file that ends with it: nothing to write.
    assert_eq!(
        author_values_text(
            Some(AUTHOR),
            &[set(&index, "shadow.distance", SettingValue::Float(120.0))],
            MADE,
            &index
        ),
        Ok(None)
    );
}

#[test]
fn an_absent_platform_file_is_refused_and_a_project_file_is_made() {
    let index = index();
    let values = [set(&index, "shadow.distance", SettingValue::Float(80.5))];
    let Some(path) = StoragePath::new(StorageRoot::Project, "settings/platforms/small.toml") else {
        panic!("a path of a platform file");
    };
    // A platform file must exist: refused as the host refuses it.
    assert_eq!(
        author_values_text(
            None,
            &values,
            NewAuthorFile::Refused { path: &path },
            &index
        ),
        Err(SettingsFileError::not_found(&path))
    );
    // The file of the project is made, its directive on the first line, then the format, then
    // the values sorted by name, whatever their order in the call.
    let directive = schema_directive(PROJECT_FILE, SCHEMA);
    let made = written(
        None,
        &[
            set(&index, "shadow.label", SettingValue::Text("valley".into())),
            set(&index, "shadow.distance", SettingValue::Float(80.5)),
        ],
        NewAuthorFile::Made {
            directive: Some(&directive),
        },
    );
    assert_eq!(
        made,
        "#:schema ../.t3dd/schema/settings.schema.json\nformat = \"t3dd.settings.v1\"\n\n\
         [values]\n\"shadow.distance\" = 80.5\n\"shadow.label\" = \"valley\"\n"
    );
    // The file for all the projects names no schema.
    let global = written(None, &values, MADE);
    assert_eq!(
        global,
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.distance\" = 80.5\n"
    );
}
