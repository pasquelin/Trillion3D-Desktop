//! The table of a profile an edit writes in (`docs/design/reglages.md`, amendment 48): a file
//! may name the selector of a profile by the name of the setting (`[profiles."calls.tier".high]`)
//! or by the group it chooses (`[profiles.calls_tier.high]`), and both read; an edit finds the
//! table the file holds under either name, the first written when it holds both, the one the
//! reader keeps, and writes there; a new table is written under the name of the group.

use t3dd_base::test_support::Outcome;
use t3dd_command::Status;

use crate::host::{Host, Start, project_file_text, project_path, value};
use crate::surface::plan_changes;
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::commands::commands::{
    ProfileCheckCommand, ProfileClearCommand, ProfileCreateCommand, ProfileDescribeCommand,
    ProfileRemoveCommand, ProfileSetCommand, SetCommand,
};

/// A profile of the tier under the name of its group, with comments around it.
const BY_GROUP: &str = "format = \"t3dd.settings.v1\"\n\n# The tiers of the project.\n[profiles.calls_tier.high]   # the strong machines\n# Kept high.\n\"calls.quality\" = 6\n\"calls.detail\" = 5\n";

/// The same profile under the name of its selector.
const BY_SETTING: &str = "format = \"t3dd.settings.v1\"\n\n# The tiers of the project.\n[profiles.\"calls.tier\".high]   # the strong machines\n# Kept high.\n\"calls.quality\" = 6\n\"calls.detail\" = 5\n";

/// The profile `high` written twice, under the name of its group first (line 6): the reader
/// keeps that one and says the second (`setting.profile_exists`). Another profile of the tier
/// comes before both, under the name of the setting: the file names that selector table first.
const BOTH: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.\"calls.tier\".low]\n\"calls.quality\" = 1\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 6\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 2\n";

/// The call that writes the quality of the profile `high`.
const SET_HIGH: &str =
    r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"7"}]}"#;

/// A host on the project `text`, the profile `high` chosen in the session.
fn chosen_high(text: &'static str) -> Host {
    let mut host = Host::new(Start {
        project: Some(text),
        ..Start::default()
    });
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.tier","value":"high"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    host
}

/// The text of the project file.
fn project_text(host: &Host) -> Result<String, &'static str> {
    host.file(&project_path(PROJECT_FILE))
        .ok_or("the project file")
}

/// The count of the tables of profiles a text holds.
fn profile_tables(text: &str) -> usize {
    text.lines()
        .filter(|line| line.starts_with("[profiles."))
        .count()
}

/// `setting.profile.set` writes in the table the file holds, under either name of its selector:
/// the value read back is the new one, no second table appears, the comments stay. Fault seen
/// failing: the table of the group form missed, a second `[profiles."calls.tier".high]` written
/// at the end, the old value kept by the reader. Fault posed for the name of the setting (the
/// old code passed it): a new table always written under the name of the group.
#[test]
fn a_profile_set_writes_in_its_table_under_either_name() -> Outcome {
    for text in [BY_GROUP, BY_SETTING] {
        let mut host = chosen_high(text);
        let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
        assert_eq!(set.status, Status::Done, "{set:?}");
        let written = project_text(&host)?;
        assert_eq!(profile_tables(&written), 1, "{written}");
        assert_eq!(
            written,
            text.replace("= 6", "= 7"),
            "only the value changes"
        );
        assert_eq!(value(&mut host, "calls.quality")?, "7", "{written}");
    }
    Ok(())
}

/// `setting.profile.clear` removes the value from the table the file holds, under either name:
/// the value of the profile goes, the comments and the other value stay. Fault seen failing:
/// the table of the group form missed, the value kept.
#[test]
fn a_profile_clear_removes_from_its_table_under_either_name() -> Outcome {
    for text in [BY_GROUP, BY_SETTING] {
        let mut host = chosen_high(text);
        let cleared = host.run(
            ProfileClearCommand::NAME,
            r#"{"selector":"calls.tier","profile":"high","names":["calls.detail"]}"#,
        );
        assert_eq!(cleared.status, Status::Done, "{cleared:?}");
        let written = project_text(&host)?;
        assert_eq!(
            written,
            text.replace("\"calls.detail\" = 5\n", ""),
            "{written}"
        );
        assert_eq!(value(&mut host, "calls.quality")?, "6");
    }
    Ok(())
}

/// A file that holds the profile under both names: the write goes to the table the reader
/// keeps, the first written, never to the one it sets aside. Faults seen failing: the value
/// written in the second table, which the reader ignores, the first value kept; the table
/// taken in the order the file names its selector tables, not in the order of its lines.
#[test]
fn a_profile_written_twice_is_edited_where_the_reader_reads_it() -> Outcome {
    let mut host = chosen_high(BOTH);
    assert_eq!(value(&mut host, "calls.quality")?, "6");
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let written = project_text(&host)?;
    assert_eq!(written, BOTH.replacen("= 6", "= 7", 1), "{written}");
    assert_eq!(value(&mut host, "calls.quality")?, "7");
    Ok(())
}

/// `setting.profile.remove` removes the profile under every name the file holds it by: no table
/// set aside comes back as the profile. Fault seen failing: the table of the group form left,
/// read again as the profile removed.
#[test]
fn a_profile_removed_leaves_no_table_under_another_name() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(BOTH),
        ..Start::default()
    });
    let removed = host.run(
        ProfileRemoveCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    let written = project_text(&host)?;
    assert!(!written.contains(".high]"), "{written}");
    assert_eq!(
        profile_tables(&written),
        1,
        "the profile low stays: {written}"
    );
    let described = host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_ne!(described.status, Status::Done, "{described:?}");
    Ok(())
}

/// A new table is written under the name of the group its selector chooses, as the design shows
/// it. Fault seen failing: `[profiles."calls.tier".top]`.
#[test]
fn a_new_profile_is_written_under_the_name_of_its_group() -> Outcome {
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        ..Start::default()
    });
    let created = host.run(
        ProfileCreateCommand::NAME,
        &format!(
            r#"{{"selector":"calls.tier","profile":"top","file":"{}","values":[{{"name":"calls.quality","value":"3"}}]}}"#,
            project_file_text()
        ),
    );
    assert_eq!(created.status, Status::Done, "{created:?}");
    let written = project_text(&host)?;
    assert!(
        written.contains("[profiles.calls_tier.top]\n\"calls.quality\" = 3\n"),
        "{written}"
    );
    Ok(())
}

/// The dry run of a write of a profile names the table it writes: the file and the line of the
/// table the reader keeps, or the new table. Faults seen failing: a plan that names no table;
/// the line of the table set aside (the first the file names by its selector tables).
#[test]
fn the_dry_run_of_a_profile_write_names_its_table() -> Outcome {
    let mut host = chosen_high(BOTH);
    let plan = plan_changes(&host.run_dry(ProfileSetCommand::NAME, SET_HIGH));
    assert!(
        plan.iter().any(|line| line
            == &format!(
                "{}, line 6: the table of the profile high",
                project_file_text()
            )),
        "{plan:?}"
    );
    let plan = plan_changes(&host.run_dry(
        ProfileClearCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high","all":true}"#,
    ));
    assert!(
        plan.iter().any(|line| line
            == &format!(
                "{}, line 6: the table of the profile high",
                project_file_text()
            )),
        "{plan:?}"
    );
    let plan = plan_changes(&host.run_dry(
        ProfileCreateCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top"}"#,
    ));
    assert!(
        plan.iter().any(|line| line
            == &format!(
                "{}: a new table [profiles.calls_tier.top]",
                crate::host::file_text(crate::host::settings_file!(profiles "calls.tier"))
            )),
        "{plan:?}"
    );
    Ok(())
}

/// The project writes the profile `high` late in its file (line 9).
const PROJECT_LATE: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n\n# The strong machines.\n\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 6\n";

/// A file of profiles that writes `high` too, early (line 3).
const PROFILES_EARLY: &str =
    "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 2\n";

/// Two files of profiles that write `high`: `b` early (line 3), `a` late (line 6).
const BY_NAME: &[(&str, &str)] = &[
    (crate::host::settings_file!(profiles "b"), PROFILES_EARLY),
    (
        crate::host::settings_file!(profiles "a"),
        "format = \"t3dd.settings.v1\"\n\n\n\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 4\n",
    ),
];

/// The findings of `setting.profile.check` with the code `setting.profile_exists`.
fn exists_findings(host: &mut Host) -> Result<Vec<String>, &'static str> {
    let check = host.run(ProfileCheckCommand::NAME, "{}");
    let check = check
        .result_as::<t3dd_settings::commands::forms::CheckResult>()
        .ok_or("the findings")?;
    Ok(check
        .findings
        .iter()
        .filter(|finding| finding.code == t3dd_settings::codes::PROFILE_EXISTS.to_string())
        .map(|finding| finding.message.clone())
        .collect())
}

/// A profile written in two files of the project is decided by the order of the files, then
/// by the line in the file, one rule for the reader and the edit: the project file first, then
/// the files of profiles by name. The one kept is the one the edit writes in; the other is said
/// `setting.profile_exists`, with its file. Fault seen failing: the lines of two files compared,
/// the profile of the file of profiles kept while the edit wrote in the project file, the value
/// written lost in silence.
#[test]
fn a_profile_written_in_two_files_is_kept_where_the_edit_writes() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT_LATE),
        files: &[(crate::host::settings_file!(profiles "tier"), PROFILES_EARLY)],
        ..Start::default()
    });
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.tier","value":"high"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    assert_eq!(
        value(&mut host, "calls.quality")?,
        "6",
        "the project file first"
    );
    let said = exists_findings(&mut host)?;
    assert!(
        said.iter()
            .any(|message| message.contains(&crate::host::file_text(
                crate::host::settings_file!(profiles "tier")
            ))),
        "{said:?}"
    );
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(set.status, Status::Done, "{set:?}");
    assert_eq!(value(&mut host, "calls.quality")?, "7");
    let tier = host
        .file(&project_path(crate::host::settings_file!(profiles "tier")))
        .ok_or("the file of profiles")?;
    assert_eq!(tier, PROFILES_EARLY, "the other file untouched");
    // Two files of profiles: by name, whatever their lines.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        files: BY_NAME,
        ..Start::default()
    });
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.tier","value":"high"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    assert_eq!(
        value(&mut host, "calls.quality")?,
        "4",
        "a.toml before b.toml"
    );
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(set.status, Status::Done, "{set:?}");
    assert_eq!(value(&mut host, "calls.quality")?, "7");
    let a = host
        .file(&project_path(crate::host::settings_file!(profiles "a")))
        .ok_or("a.toml")?;
    assert!(a.contains("\"calls.quality\" = 7"), "{a}");
    Ok(())
}

/// The dry run of `setting.profile.remove` names every table it removes, the walk of the
/// removal, in the order of `written_rank`, the kept one first. Faults seen failing: a plan
/// that names no table (round 1); a plan that names the table kept alone (round 2).
#[test]
fn the_dry_run_of_a_profile_remove_names_its_table() -> Outcome {
    let remove = r#"{"selector":"calls.tier","profile":"high"}"#;
    let mut host = Host::new(Start {
        project: Some(BOTH),
        ..Start::default()
    });
    let plan = plan_changes(&host.run_dry(ProfileRemoveCommand::NAME, remove));
    let tables: Vec<&String> = plan.iter().filter(|line| line.contains("table")).collect();
    assert_eq!(
        tables,
        [
            &format!(
                "{}, line 6: the table of the profile high",
                project_file_text()
            ),
            &format!(
                "{}, line 9: the table of the profile high",
                project_file_text()
            ),
        ],
        "{plan:?}"
    );
    let mut host = Host::new(Start {
        project: Some(PROJECT_LATE),
        files: &[(crate::host::settings_file!(profiles "tier"), PROFILES_EARLY)],
        ..Start::default()
    });
    let plan = plan_changes(&host.run_dry(ProfileRemoveCommand::NAME, remove));
    let tables: Vec<&String> = plan.iter().filter(|line| line.contains("table")).collect();
    assert_eq!(
        tables,
        [
            &format!(
                "{}, line 9: the table of the profile high",
                project_file_text()
            ),
            &format!(
                "{}, line 3: the table of the profile high",
                crate::host::file_text(crate::host::settings_file!(profiles "tier"))
            ),
        ],
        "{plan:?}"
    );
    Ok(())
}

/// The profile `high` written by a dotted key (line 4), then under a header (line 6).
const DOTTED_FIRST: &str = "format = \"t3dd.settings.v1\"\n\n[profiles]\ncalls_tier.high.\"calls.quality\" = 6\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 2\n";

/// The profile `high` written inline (line 4), then under a header (line 6).
const INLINE_FIRST: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier]\nhigh = { \"calls.quality\" = 6 }\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 2\n";

/// The edit finds the writing the reader keeps by the same place, the key of the profile,
/// whatever its form: a dotted key before a header is the one written in; an inline table
/// before a header is refused at once, with its message, nothing written. Faults seen failing
/// (review round 1): the tables ranked by their header, a table without one last, the value
/// written under the header the reader sets aside.
#[test]
fn a_profile_written_without_a_header_first_is_the_one_edited() -> Outcome {
    let mut host = chosen_high(DOTTED_FIRST);
    assert_eq!(value(&mut host, "calls.quality")?, "6");
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let written = project_text(&host)?;
    assert_eq!(written, DOTTED_FIRST.replacen("= 6", "= 7", 1), "{written}");
    assert_eq!(value(&mut host, "calls.quality")?, "7");
    let mut host = chosen_high(INLINE_FIRST);
    assert_eq!(value(&mut host, "calls.quality")?, "6");
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(
        set.error_code(),
        Some(t3dd_settings::codes::FILE_INVALID),
        "{set:?}"
    );
    assert!(format!("{set:?}").contains("written inline"), "{set:?}");
    assert_eq!(project_text(&host)?, INLINE_FIRST, "nothing written");
    Ok(())
}

/// The row `setting.profile.describe` answers for `high`.
fn described(host: &mut Host) -> Result<t3dd_settings::commands::forms::ProfileRow, &'static str> {
    host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    )
    .result_as::<t3dd_settings::commands::forms::ProfileRow>()
    .cloned()
    .ok_or("the row")
}

/// `setting.profile.describe` shows the writing the reader keeps, by the common rule: in one
/// file the first by its place, in two files the project file first, then the files of profiles
/// by name. Fault seen failing (review round 1): the writing found first in the order the files
/// name their tables, one the compiler sets aside.
#[test]
fn a_profile_is_described_as_the_reader_keeps_it() -> Outcome {
    let mut host = chosen_high(BOTH);
    let row = described(&mut host)?;
    assert_eq!(
        (row.file.as_str(), row.line),
        (project_file_text().as_str(), 6),
        "{row:?}"
    );
    let mut host = Host::new(Start {
        project: Some(PROJECT_LATE),
        files: &[(crate::host::settings_file!(profiles "tier"), PROFILES_EARLY)],
        ..Start::default()
    });
    let row = described(&mut host)?;
    assert_eq!(
        (row.file.as_str(), row.line),
        (project_file_text().as_str(), 9),
        "{row:?}"
    );
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n"),
        files: BY_NAME,
        ..Start::default()
    });
    let row = described(&mut host)?;
    assert_eq!(
        (row.file.as_str(), row.line),
        (
            crate::host::file_text(crate::host::settings_file!(profiles "a")).as_str(),
            6
        ),
        "{row:?}"
    );
    Ok(())
}

/// `setting.profile.remove` removes the profile from every file of the project that writes it:
/// none is read again as the profile removed. Fault seen failing (review round 1): the writing
/// of the file of profiles left, read as the profile.
#[test]
fn a_profile_removed_leaves_no_writing_in_another_file() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PROJECT_LATE),
        files: &[(crate::host::settings_file!(profiles "tier"), PROFILES_EARLY)],
        ..Start::default()
    });
    let removed = host.run(
        ProfileRemoveCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    assert!(!project_text(&host)?.contains(".high]"));
    let tier = host
        .file(&project_path(crate::host::settings_file!(profiles "tier")))
        .ok_or("the file of profiles")?;
    assert!(!tier.contains(".high]"), "{tier}");
    let described = host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_ne!(described.status, Status::Done, "{described:?}");
    Ok(())
}

/// `ultra` written twice: the first, kept, stands alone; the second, set aside, extends `high`.
const ASIDE_EXTENDS: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 6\n\n[profiles.calls_tier.ultra]\n\"calls.quality\" = 7\n\n[profiles.\"calls.tier\".ultra]\nextends = \"high\"\n";

/// A writing the reader sets aside uses no profile: `high`, extended only by it, is removed.
/// Fault seen failing (review round 1): refused as in use by the writing set aside.
#[test]
fn a_writing_set_aside_does_not_hold_a_profile_in_use() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(ASIDE_EXTENDS),
        ..Start::default()
    });
    let removed = host.run(
        ProfileRemoveCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    Ok(())
}

/// A dry run names no table for a call that is refused: a profile set that does not exist, a
/// profile created that exists.
#[test]
fn a_refused_profile_write_names_no_table() -> Outcome {
    let mut host = chosen_high(BOTH);
    let unknown = plan_changes(&host.run_dry(
        ProfileSetCommand::NAME,
        r#"{"selector":"calls.tier","profile":"nowhere","values":[{"name":"calls.quality","value":"7"}]}"#,
    ));
    assert!(
        !unknown.iter().any(|line| line.contains("table")),
        "{unknown:?}"
    );
    let exists = plan_changes(&host.run_dry(
        ProfileCreateCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    ));
    assert!(
        !exists.iter().any(|line| line.contains("table")),
        "{exists:?}"
    );
    Ok(())
}

/// An array of tables under the name of the group, before the table of the profile: the reader
/// refuses it as a profile and keeps the table.
const ARRAY_FIRST: &str = "format = \"t3dd.settings.v1\"\n\n[[profiles.calls_tier.high]]\n\"calls.quality\" = 6\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 2\n";

/// An array of tables is no writing of a profile, for the edit as for the reader: the write goes
/// to the table the reader keeps. Fault seen failing (review round 2): the array taken as the
/// first writing, the write refused as written inline.
#[test]
fn an_array_of_tables_is_no_writing_of_a_profile() -> Outcome {
    let mut host = chosen_high(ARRAY_FIRST);
    assert_eq!(value(&mut host, "calls.quality")?, "2");
    let set = host.run(ProfileSetCommand::NAME, SET_HIGH);
    assert_eq!(set.status, Status::Done, "{set:?}");
    assert_eq!(
        project_text(&host)?,
        ARRAY_FIRST.replace("= 2", "= 7"),
        "the table kept, written"
    );
    assert_eq!(value(&mut host, "calls.quality")?, "7");
    Ok(())
}

/// `high` written as an array of tables, under the name of its group, and as a table, under the
/// name of the setting.
const ARRAY_AND_TABLE: &str = "format = \"t3dd.settings.v1\"\n\n[[profiles.calls_tier.high]]\n\"calls.quality\" = 6\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 2\n";

/// `setting.profile.remove` removes the profile under every name of its selector, whatever its
/// form: nothing of it stays, the array of tables neither. Fault seen failing (review round 3):
/// the array of tables left, a writing the reader refuses on every reading.
#[test]
fn a_profile_removed_leaves_no_writing_of_any_form() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(ARRAY_AND_TABLE),
        ..Start::default()
    });
    let removed = host.run(
        ProfileRemoveCommand::NAME,
        r#"{"selector":"calls.tier","profile":"high"}"#,
    );
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    let written = project_text(&host)?;
    assert!(!written.contains("high"), "{written}");
    Ok(())
}

/// `low` extends `high`: a removal of `high` is refused, and its dry run names no table, by the
/// same check as the call. Fault seen failing (review round 3): the tables of `high` named.
#[test]
fn a_refused_removal_names_no_table() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(
            "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 6\n\n[profiles.calls_tier.low]\nextends = \"high\"\n",
        ),
        ..Start::default()
    });
    let remove = r#"{"selector":"calls.tier","profile":"high"}"#;
    let refused = host.run(ProfileRemoveCommand::NAME, remove);
    assert_eq!(
        refused.error_code(),
        Some(t3dd_settings::codes::PROFILE_IN_USE),
        "{refused:?}"
    );
    let dry = host.run_dry(ProfileRemoveCommand::NAME, remove);
    let plan = plan_changes(&dry);
    assert!(
        !plan.iter().any(|line| line.contains("table")),
        "{plan:?} {dry:?}"
    );
    assert_eq!(
        dry.error_code(),
        Some(t3dd_settings::codes::PROFILE_IN_USE),
        "{dry:?}"
    );
    Ok(())
}

/// The free profile `night`, and a profile of another name under its selector, which the
/// compiler refuses.
const FREE_AND_OTHER: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.night.night]\n\"calls.count\" = 3\n\n[profiles.night.other]\n\"calls.count\" = 5\n";

/// A free selector has one profile, of its own name: the description of another name under it
/// shows none of the values of the free profile. Fault seen failing (review round 3): the
/// values of `night` shown as those of `other`.
#[test]
fn a_profile_of_another_name_under_a_free_selector_shows_no_values() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FREE_AND_OTHER),
        ..Start::default()
    });
    let described = host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.night","profile":"other"}"#,
    );
    if let Some(row) = described.result_as::<t3dd_settings::commands::forms::ProfileRow>() {
        assert!(row.values.is_empty(), "{row:?}");
    }
    Ok(())
}

/// The parent of `top`, in the project file: its value on line 5, column 1.
const PARENT_IN_PROJECT: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.base]\n# the parent\n\"calls.quality\" = 5\n";

/// `top`, in a file of profiles: it extends `base`, its value on line 5, column 1 too.
const CHILD_IN_PROFILES: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.top]\nextends = \"base\"\n\"calls.detail\" = 4\n";

/// The origin of each value of a described profile names the file the compiler took it from,
/// its parent's included, even when two values of two files lie at the same line and column.
#[test]
fn each_value_of_a_profile_names_its_own_file() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(PARENT_IN_PROJECT),
        files: &[(crate::host::settings_file!(profiles "x"), CHILD_IN_PROFILES)],
        ..Start::default()
    });
    let row = host
        .run(
            ProfileDescribeCommand::NAME,
            r#"{"selector":"calls.tier","profile":"top"}"#,
        )
        .result_as::<t3dd_settings::commands::forms::ProfileRow>()
        .cloned()
        .ok_or("the row")?;
    let origin = |name: &str| {
        row.values
            .iter()
            .find(|value| value.name == name)
            .map(|value| value.origin.clone())
    };
    assert_eq!(
        origin("calls.quality").as_deref(),
        Some(format!("{}, line 5, column 1", project_file_text()).as_str()),
        "{row:?}"
    );
    assert_eq!(
        origin("calls.detail").as_deref(),
        Some(
            format!(
                "{}, line 5, column 1",
                crate::host::file_text(crate::host::settings_file!(profiles "x"))
            )
            .as_str()
        ),
        "{row:?}"
    );
    Ok(())
}

/// The reader keeps that a writing is inline: `setting.profile.set` and `setting.profile.clear`,
/// and their dry runs, are refused at once, with the message of the edit, no job started and no
/// file read. Fault seen failing (conformity): the dry run started its job, which read the file
/// to refuse it.
#[test]
fn a_profile_kept_inline_is_refused_before_any_file_is_read() -> Outcome {
    let mut host = chosen_high(INLINE_FIRST);
    let calls = [
        (ProfileSetCommand::NAME, SET_HIGH),
        (
            ProfileClearCommand::NAME,
            r#"{"selector":"calls.tier","profile":"high","all":true}"#,
        ),
    ];
    for (name, args) in calls {
        for dry in [true, false] {
            let answer = if dry {
                host.run_dry(name, args)
            } else {
                host.run(name, args)
            };
            assert_eq!(
                answer.error_code(),
                Some(t3dd_settings::codes::FILE_INVALID),
                "{name}: {answer:?}"
            );
            assert!(
                format!("{answer:?}").contains("is written inline (`high = { … }`)"),
                "{name}: {answer:?}"
            );
        }
        assert_eq!(host.spawned(name), 0, "{name}: no job started");
    }
    assert_eq!(project_text(&host)?, INLINE_FIRST, "nothing written");
    Ok(())
}
