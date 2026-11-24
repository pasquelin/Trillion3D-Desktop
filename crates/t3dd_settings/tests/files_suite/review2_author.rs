//! What the second review of the lot found in the files of the author: a table written in the
//! other form loses nothing at the merge, one conflict per entry whoever kept it, the
//! migration never drops a profile, a profile removed settles its conflicts.

use t3dd_settings::file::{FileEdit, edit_settings_file, merge3, migrate_settings_file};

use crate::common::{index, key, platform, project};

/// The common version: a section and a profile, each a table with a header.
const BASE: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 3

[profiles.shadow_budget.high]
"shadow.cascades" = 8
"#;

#[test]
fn merge_loses_nothing_when_a_table_changes_its_form() {
    let index = index();
    // They write `[values]` inline and add an entry: both stay.
    let theirs = BASE.replace(
        "[values]\n\"shadow.cascades\" = 3\n",
        "values = { \"shadow.cascades\" = 3, \"shadow.distance\" = 2.0 }\n",
    );
    let merged = merge3(BASE, BASE, &theirs);
    let Ok(merged) = merged else {
        panic!("the files merge: {merged:?}");
    };
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let parsed = project(&merged.text, &index);
    assert!(
        parsed.errors.is_empty(),
        "{:?}\n{}",
        parsed.errors,
        merged.text
    );
    assert_eq!(parsed.values.len(), 2, "{}", merged.text);
    // Our section is inline; they add an entry under a header: it comes into ours.
    let inline = BASE.replace(
        "[values]\n\"shadow.cascades\" = 3\n",
        "values = { \"shadow.cascades\" = 3 }\n",
    );
    let theirs = BASE.replace(
        "\"shadow.cascades\" = 3\n",
        "\"shadow.cascades\" = 3\n\"shadow.distance\" = 2.0\n",
    );
    let Ok(merged) = merge3(&inline, &inline, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let parsed = project(&merged.text, &index);
    assert_eq!(parsed.values.len(), 2, "{}", merged.text);
    // We change a profile; they only write it inline: our change stays.
    let ours = BASE.replace("\"shadow.cascades\" = 8", "\"shadow.cascades\" = 9");
    let theirs = BASE.replace(
        "[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8\n",
        "[profiles.shadow_budget]\nhigh = { \"shadow.cascades\" = 8 }\n",
    );
    let Ok(merged) = merge3(BASE, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert!(
        merged.text.contains("\"shadow.cascades\" = 9"),
        "{}",
        merged.text
    );
    // What a form cannot hold is a conflict, never a value thrown away: a list of tables
    // they add into a section that is inline on our side.
    let theirs = format!("{BASE}\n[[values.\"shadow.layers\"]]\nwidth = 1\n");
    let Ok(merged) = merge3(&inline, &inline, &theirs) else {
        panic!("the files merge");
    };
    assert_eq!(merged.conflicts.len(), 1, "{}", merged.text);
    assert_eq!(&*merged.conflicts[0].name, "shadow.layers");
}

#[test]
fn a_table_with_a_header_goes_inline_into_an_inline_section() {
    let index = index();
    let base = "format = \"t3dd.settings.v1\"\n\nlimits = { \"shadow.cascades\" = { max = 6 } }\n";
    // They write the section with a header, and add a limit as a table with its own header.
    let theirs = "format = \"t3dd.settings.v1\"\n\n[limits]\n\"shadow.cascades\" = { max = 6 }\n\n[limits.\"shadow.distance\"]\nmin = 2.0\n";
    let Ok(merged) = merge3(base, base, theirs) else {
        panic!("the files merge");
    };
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let parsed = platform(&merged.text, &index);
    assert!(
        parsed.errors.is_empty(),
        "{:?}\n{}",
        parsed.errors,
        merged.text
    );
    assert_eq!(parsed.limits.len(), 2, "{}", merged.text);
    // Our section stays inline.
    assert!(!merged.text.contains("[limits"), "{}", merged.text);
}

#[test]
fn a_list_of_tables_reads_the_same_in_either_form() {
    // We write the list of tables as a list of inline tables; they change another entry.
    let base = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 3\n\n[[values.\"shadow.layers\"]]\nwidth = 1\n";
    let ours = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 3\n\"shadow.layers\" = [{ width = 1 }]\n";
    let theirs = base.replace("width = 1", "width = 2");
    let Ok(merged) = merge3(base, ours, &theirs) else {
        panic!("the files merge");
    };
    // Our form is no change: theirs passes, as a value our section holds.
    assert!(merged.conflicts.is_empty(), "{}", merged.text);
    assert!(merged.text.contains("width = 2"), "{}", merged.text);
}

/// A file that keeps one conflict on `shadow.cascades`, their value written `theirs`.
fn in_conflict(theirs: &str) -> String {
    format!(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n\n[[merge_conflict]]\nsection = \"values\"\nname = \"shadow.cascades\"\nbase = \"3\"\nours = \"4\"\ntheirs = \"{theirs}\"\n"
    )
}

#[test]
fn one_conflict_per_entry_whoever_kept_it() {
    // Each side kept its own conflict on the same entry: one stays, ours.
    let base = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n";
    let (ours, theirs) = (in_conflict("6"), in_conflict("7"));
    let Ok(merged) = merge3(base, &ours, &theirs) else {
        panic!("the files merge");
    };
    assert_eq!(
        merged.text.matches("[[merge_conflict]]").count(),
        1,
        "{}",
        merged.text
    );
    assert!(merged.text.contains("theirs = \"6\""), "{}", merged.text);
}

#[test]
fn migration_never_drops_a_profile_of_a_renamed_selector() {
    let index = index();
    let former = "[profiles.\"render.shadow_tier\".high]\n\"shadow.cascades\" = 8\n";
    let current = "[profiles.\"render.shadow_level\".low]\n\"shadow.cascades\" = 1\n";
    for text in [
        format!("format = \"t3dd.settings.v1\"\n\n{former}\n{current}"),
        format!("format = \"t3dd.settings.v1\"\n\n{current}\n{former}"),
    ] {
        let migrated = migrate_settings_file(&text, &index);
        let Ok((written, report)) = migrated else {
            panic!("the file migrates: {migrated:?}");
        };
        let parsed = project(&written, &index);
        assert!(parsed.errors.is_empty(), "{:?}\n{written}", parsed.errors);
        assert_eq!(parsed.profiles.len(), 2, "{written}");
        // The former name stays, and the report says why.
        assert!(written.contains("\"render.shadow_tier\""), "{written}");
        assert!(report.renamed.is_empty(), "{report:?}");
        assert_eq!(
            report
                .left_unrenamed
                .iter()
                .map(|entry| (&*entry.from, &*entry.to))
                .collect::<Vec<_>>(),
            [("render.shadow_tier", "render.shadow_level")]
        );
    }
}

#[test]
fn removing_an_inline_profile_settles_its_conflict() {
    let index = index();
    let text = r#"format = "t3dd.settings.v1"

[profiles.shadow_budget]
high = { "shadow.cascades" = 8 }

[[merge_conflict]]
section = "profiles.shadow_budget"
name = "high"
ours = "{}"
theirs = "{}"
"#;
    let edited = edit_settings_file(
        text,
        &[FileEdit::RemoveProfile {
            selector: Box::from("shadow_budget"),
            name: key("high"),
        }],
        &index,
    );
    let Ok(edited) = edited else {
        panic!("the file is edited: {edited:?}");
    };
    assert!(!edited.contains("merge_conflict"), "{edited}");
    assert!(!edited.contains("high"), "{edited}");
}
