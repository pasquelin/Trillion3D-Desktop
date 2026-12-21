//! The merge of three versions of a file of the author (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11;
//! `001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md` and `001-socle-du-moteur-et-reglages/190-reglages-decision-015-validation.md`): by name of setting and by section, in either form of a section, one
//! conflict per entry kept in the file, nothing lost without a conflict.

use t3dd_settings::codes;
use t3dd_settings::file::{merge_conflicts, merge3};

use crate::common::{assert_one_conflict, index, merged_files, platform, project};

/// The common version of the merges of profiles.
const PROFILES_BASE: &str = r#"format = "t3dd.settings.v1"

[profiles.shadow_budget.small]
"shadow.cascades" = 2
"#;

#[test]
fn merge_keeps_our_profiles_when_they_remove_theirs() {
    // They remove the last profile of the selector; we add one: ours stays.
    let ours = format!("{PROFILES_BASE}\n[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8\n");
    let theirs = "format = \"t3dd.settings.v1\"\n";
    let merged = merged_files(PROFILES_BASE, &ours, theirs);
    assert!(
        merged
            .text
            .contains("[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8"),
        "{}",
        merged.text
    );
    assert!(
        !merged.text.contains("shadow_budget.small"),
        "{}",
        merged.text
    );
    // A profile we changed is not removed with theirs: the change is a conflict.
    let ours = PROFILES_BASE.replace("= 2", "= 3");
    let merged = merged_files(PROFILES_BASE, &ours, theirs);
    assert!(
        merged.text.contains("\"shadow.cascades\" = 3"),
        "{}",
        merged.text
    );
    assert_eq!(merged.conflicts.len(), 1);
}

/// A version with a list of tables, the form the reader takes for a list of structures.
const TABLES_BASE: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 3

[[values."shadow.layers"]]
width = 1
"#;

#[test]
fn merge_keeps_a_list_of_tables_and_sees_through_comments() {
    // Theirs changes the list; ours does not: the list stays a list of tables.
    let theirs = TABLES_BASE.replace("width = 1", "width = 2");
    let merged = merged_files(TABLES_BASE, TABLES_BASE, &theirs);
    assert!(merged.conflicts.is_empty());
    assert!(
        merged
            .text
            .contains("[[values.\"shadow.layers\"]]\nwidth = 2"),
        "{}",
        merged.text
    );
    // A comment we add in the list, a value they change elsewhere: no conflict.
    let ours = TABLES_BASE.replace("width = 1", "width = 1 # tuned");
    let theirs = TABLES_BASE.replace("\"shadow.cascades\" = 3", "\"shadow.cascades\" = 4");
    let merged = merged_files(TABLES_BASE, &ours, &theirs);
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert!(merged.text.contains("width = 1 # tuned"));
    assert!(merged.text.contains("\"shadow.cascades\" = 4"));
}

#[test]
fn merge_refuses_a_file_of_a_newer_engine() {
    let newer = "format = \"t3dd.settings.v2\"\n[values]\n\"shadow.cascades\" = 3\n";
    let older = "format = \"t3dd.settings.v1\"\n[values]\n\"shadow.cascades\" = 3\n";
    for (base, ours, theirs) in [
        (older, older, newer),
        (older, newer, older),
        (newer, older, older),
    ] {
        assert_eq!(
            merge3(base, ours, theirs).map_err(|error| error.code()),
            Err(codes::FILE_VERSION_TOO_NEW)
        );
    }
}

/// A file that keeps one conflict on `shadow.cascades`.
const IN_CONFLICT: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 4

[[merge_conflict]]
section = "values"
name = "shadow.cascades"
base = "3"
ours = "4"
theirs = "6"
"#;

#[test]
fn merge_drops_a_conflict_they_settled_and_keeps_one_per_place() {
    // They settled the conflict (it is gone from theirs): it does not come back.
    let theirs = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n";
    let merged = merged_files(IN_CONFLICT, IN_CONFLICT, theirs);
    assert!(!merged.text.contains("merge_conflict"), "{}", merged.text);
    // A new conflict on the same place replaces the one kept: one entry per place.
    let ours = IN_CONFLICT.replace("\"shadow.cascades\" = 4", "\"shadow.cascades\" = 5");
    let theirs = IN_CONFLICT.replace("\"shadow.cascades\" = 4", "\"shadow.cascades\" = 7");
    let merged = merged_files(IN_CONFLICT, &ours, &theirs);
    assert_one_conflict(&merged.text);
    let Ok(kept) = merge_conflicts(&merged.text) else {
        panic!("the conflicts are listed");
    };
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].theirs.as_deref(), Some("7"));
    // The same conflict written another way is one conflict: compared by its fields, not
    // by its text, though the common version holds none.
    let spaced = IN_CONFLICT.replace(
        "name = \"shadow.cascades\"",
        "name   =   \"shadow.cascades\"",
    );
    let without = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n";
    let merged = merged_files(without, IN_CONFLICT, &spaced);
    assert_one_conflict(&merged.text);
}

/// The common version: a section and a profile, each a table with a header.
const FORMS_BASE: &str = r#"format = "t3dd.settings.v1"

[values]
"shadow.cascades" = 3

[profiles.shadow_budget.high]
"shadow.cascades" = 8
"#;

#[test]
fn merge_loses_nothing_when_a_table_changes_its_form() {
    let index = index();
    // They write `[values]` inline and add an entry: both stay.
    let theirs = FORMS_BASE.replace(
        "[values]\n\"shadow.cascades\" = 3\n",
        "values = { \"shadow.cascades\" = 3, \"shadow.distance\" = 2.0 }\n",
    );
    let merged = merged_files(FORMS_BASE, FORMS_BASE, &theirs);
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
    let inline = FORMS_BASE.replace(
        "[values]\n\"shadow.cascades\" = 3\n",
        "values = { \"shadow.cascades\" = 3 }\n",
    );
    let theirs = FORMS_BASE.replace(
        "\"shadow.cascades\" = 3\n",
        "\"shadow.cascades\" = 3\n\"shadow.distance\" = 2.0\n",
    );
    let merged = merged_files(&inline, &inline, &theirs);
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let parsed = project(&merged.text, &index);
    assert_eq!(parsed.values.len(), 2, "{}", merged.text);
    // We change a profile; they only write it inline: our change stays.
    let ours = FORMS_BASE.replace("\"shadow.cascades\" = 8", "\"shadow.cascades\" = 9");
    let theirs = FORMS_BASE.replace(
        "[profiles.shadow_budget.high]\n\"shadow.cascades\" = 8\n",
        "[profiles.shadow_budget]\nhigh = { \"shadow.cascades\" = 8 }\n",
    );
    let merged = merged_files(FORMS_BASE, &ours, &theirs);
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    assert!(
        merged.text.contains("\"shadow.cascades\" = 9"),
        "{}",
        merged.text
    );
    // What a form cannot hold is a conflict, never a value thrown away: a list of tables
    // they add into a section that is inline on our side.
    let theirs = format!("{FORMS_BASE}\n[[values.\"shadow.layers\"]]\nwidth = 1\n");
    let merged = merged_files(&inline, &inline, &theirs);
    assert_eq!(merged.conflicts.len(), 1, "{}", merged.text);
    assert_eq!(&*merged.conflicts[0].name, "shadow.layers");
}

#[test]
fn a_table_with_a_header_goes_inline_into_an_inline_section() {
    let index = index();
    let base = "format = \"t3dd.settings.v1\"\n\nlimits = { \"shadow.cascades\" = { max = 6 } }\n";
    // They write the section with a header, and add a limit as a table with its own header.
    let theirs = "format = \"t3dd.settings.v1\"\n\n[limits]\n\"shadow.cascades\" = { max = 6 }\n\n[limits.\"shadow.distance\"]\nmin = 2.0\n";
    let merged = merged_files(base, base, theirs);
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
    let merged = merged_files(base, ours, &theirs);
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
    let merged = merged_files(base, &ours, &theirs);
    assert_one_conflict(&merged.text);
    assert!(merged.text.contains("theirs = \"6\""), "{}", merged.text);
}

#[test]
fn an_entry_they_add_into_a_section_we_removed_is_a_conflict() {
    let base = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 3\n\n[profiles.shadow_budget.small]\n\"shadow.cascades\" = 2\n";
    let ours = "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 3\n";
    let theirs = format!("{base}\"shadow.distance\" = 40.0\n");
    let merged = merged_files(base, ours, &theirs);
    assert_eq!(merged.conflicts.len(), 1, "{}", merged.text);
    assert_eq!(
        &*merged.conflicts[0].section,
        "profiles.shadow_budget.small"
    );
    assert_eq!(&*merged.conflicts[0].name, "shadow.distance");
    assert_eq!(merged.conflicts[0].ours, None);
    // The section stays removed: never back with their entry alone.
    assert!(!merged.text.contains("[profiles"), "{}", merged.text);
}

#[test]
fn a_conflict_kept_keeps_its_comments_and_an_inline_list_is_read() {
    // Ours keeps a commented conflict on `shadow.cascades`; both sides change
    // `shadow.softness`: a second conflict is added, the first keeps its comment.
    let with = |softness: &str, note: &str| {
        format!(
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"shadow.cascades\" = 4\n\"shadow.softness\" = {softness}\n\n[[merge_conflict]]\n{note}section = \"values\"\nname = \"shadow.cascades\"\nbase = \"3\"\nours = \"4\"\ntheirs = \"6\"\n"
        )
    };
    let base = with("0.25", "");
    let ours = with("0.5", "# asked to the lead\n");
    let theirs = with("0.75", "");
    let merged = merged_files(&base, &ours, &theirs);
    assert!(
        merged.text.contains("# asked to the lead"),
        "{}",
        merged.text
    );
    let Ok(kept) = merge_conflicts(&merged.text) else {
        panic!("the conflicts are listed");
    };
    assert_eq!(kept.len(), 2, "{}", merged.text);
    // The same conflicts written by hand as an inline list: read, never lost.
    let inline = "format = \"t3dd.settings.v1\"\nmerge_conflict = [{ section = \"values\", name = \"shadow.cascades\", base = \"3\", ours = \"4\", theirs = \"6\" }]\n\n[values]\n\"shadow.cascades\" = 4\n";
    let Ok(read) = merge_conflicts(inline) else {
        panic!("the conflicts are listed");
    };
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].theirs.as_deref(), Some("6"));
}
