//! The files of the author as the first review of L4b settled them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
//! `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`): each file checked or compared read as the source it feeds, a save to the
//! project that leaves a newer value of the session, the profiles and platforms checked before
//! anything is written, a file read again unchanged that swaps nothing.

use serde_json::json;
use t3dd_base::TrackId;
use t3dd_base::test_support::Outcome;
use t3dd_command::{Envelope, Status, StoragePath, StorageRoot};
use t3dd_settings::codes;
use t3dd_settings::commands::forms::{
    CheckResult, DiffResult, FileWritten, MigrateResult, ProfileRow, SelectorList, SelectorRow,
};
use t3dd_settings::commands::{FileSettings, SettingsService};

use crate::host::{
    Host, ROOM_RELOAD, SHELVES_RELOAD, Start, project_path, queued, reloaded_unchanged,
    schema_path_host, value,
};
use crate::plain_hosts::project_host;
use crate::surface::{outweighing_warned, plan_changes};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::commands::commands::{
    ClearCommand, DiffCommand, FactSimulateCommand, FileCheckCommand, FileMigrateCommand,
    FileReloadCommand, GetCommand, MachineCheckCommand, MatchSetCommand, OrderSetCommand,
    PlatformClearCommand, PlatformCreateCommand, PlatformSetCommand, ProfileCreateCommand,
    ProfileDescribeCommand, ProfileDiffCommand, ProfileListCommand, ProfileRemoveCommand,
    ProfileSetCommand, ProjectClearCommand, ProjectSetCommand, SaveCommand, SelectorListCommand,
    SetCommand, UserSetCommand,
};
use t3dd_settings::{ReloadTarget, Reloaded, SettingValue, SettingsEntry};

/// A project that orders its platforms and holds a profile of the tier.
pub(crate) const SHAPED: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 7\n\n[platforms]\norder = [\"small\"]\n\n[profiles.calls_tier.high]\n\"calls.quality\" = 6\n";

/// A platform file: its conditions, a limit, a value.
const SMALL: &str = "format = \"t3dd.settings.v1\"\n\n[match]\nos = \"macos\"\n\n[limits]\n\"calls.quality\" = { max = 4 }\n\n[values]\n\"calls.count\" = 3\n";

/// A file of profiles of the project.
const PROFILES: &str =
    "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.low]\n\"calls.quality\" = 1\n";

/// The profiles the engine ships.
const ENGINE: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.ultra]\n\"calls.quality\" = 6\n\"calls.detail\" = 5\n";

/// The files of the project besides its own.
pub(crate) const FILES: &[(&str, &str)] = &[
    (crate::host::settings_file!(platform "small"), SMALL),
    (crate::host::settings_file!(profiles "tier"), PROFILES),
];

/// A host with every kind of file the project ships.
fn shaped() -> Host {
    Host::new(Start {
        project: Some(SHAPED),
        files: FILES,
        engine: Some(ENGINE),
        ..Start::default()
    })
}

/// A [`shaped`] host with a profile `top` of `calls.tier` that extends `ultra`, its detail at 7.
#[track_caller]
fn top_over_ultra() -> Host {
    let mut host = shaped();
    let create = host.run(
        ProfileCreateCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top","extends":"ultra","values":[{"name":"calls.detail","value":"7"}]}"#,
    );
    assert_eq!(create.status, Status::Done, "{create:?}");
    host
}

/// A value and its floor, written by the project.
const FLOORED: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"floor.wanted\" = 4\n";

/// The warnings of a write to the project, as the two of `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`: `setting.masked`,
/// `setting.outweighs`.
fn project_set(host: &mut Host, name: &str, value: &str) -> (bool, bool) {
    let written = host.run(
        ProjectSetCommand::NAME,
        &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    outweighing_warned(&written)
}

/// The lines of the plan of a write to the project.
fn project_plan(host: &mut Host, name: &str, value: &str) -> Vec<String> {
    plan_changes(&host.run_dry(
        ProjectSetCommand::NAME,
        &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
    ))
}

/// A write to the file of the project says what masks it or what it outweighs
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): under its floor, `setting.masked`, which
/// its plan says first; a floor the session holds over the one written, `setting.masked` and
/// no `setting.outweighs` — the floor that acts is the session's, not the one written; a value
/// the session holds over the one written, `setting.masked`, and its plan says the session
/// masks it. Faults seen failing: the plan without its line; the floor masked by the session
/// said outweighing and not masked; the value masked by the session said nothing.
#[test]
fn a_file_write_says_what_masks_or_outweighs_it() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    let plan = project_plan(&mut host, "floor.wanted", "1");
    assert!(
        plan.iter()
            .any(|line| line == "outweighed by floor.least: 2"),
        "{plan:?}"
    );
    assert_eq!(project_set(&mut host, "floor.wanted", "1"), (true, false));
    let set = host.run(SetCommand::NAME, r#"{"name":"floor.least","value":"6"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    assert_eq!(project_set(&mut host, "floor.least", "5"), (true, false));
    let set = host.run(SetCommand::NAME, r#"{"name":"floor.wanted","value":"9"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let plan = project_plan(&mut host, "floor.wanted", "3");
    assert!(
        plan.iter().any(|line| line.starts_with("masked by the ")),
        "{plan:?}"
    );
    assert_eq!(project_set(&mut host, "floor.wanted", "3"), (true, false));
    Ok(())
}

/// The warnings of a call, as the two of `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`: `setting.masked`, `setting.outweighs`.
fn warned(host: &mut Host, name: &str, args: &str) -> (bool, bool) {
    let answer = host.run(name, args);
    assert_eq!(answer.status, Status::Done, "{name}: {answer:?}");
    let codes = answer.warnings.codes();
    (
        codes.contains(&codes::warnings::MASKED),
        codes.contains(&codes::warnings::OUTWEIGHS),
    )
}

/// A project that holds a quality, and a profile of the tier that sets it.
const TIERED: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.quality\" = 3\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 6\n";

/// A write of a profile is judged at the place it fills, the profile its selector chooses
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, point 15 (a), review round 2): a value of the profile the
/// session chooses wins over the value of the project, and says nothing; a direct value of the
/// session over that profile masks it, `setting.masked`. Faults seen failing: the profile said
/// masked by the source of its selector; the direct value of the session over it said nothing.
#[test]
fn a_profile_write_is_judged_at_its_place() -> Outcome {
    let mut host = project_host(TIERED);
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.tier","value":"high"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    let profile = r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"5"}]}"#;
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, profile),
        (false, false)
    );
    assert_eq!(value(&mut host, "calls.quality")?, "5");
    let cleared = host.run(ProjectClearCommand::NAME, r#"{"names":["calls.quality"]}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    let direct = host.run(SetCommand::NAME, r#"{"name":"calls.quality","value":"4"}"#);
    assert_eq!(direct.status, Status::Done, "{direct:?}");
    let profile = r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"7"}]}"#;
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, profile),
        (true, false)
    );
    Ok(())
}

/// Profiles of the tier: `ultra` extends `high`; `low` stands alone.
const LINEAGE: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.\"calls.tier\".high]\n\"calls.quality\" = 6\n\n[profiles.\"calls.tier\".ultra]\nextends = \"high\"\n\"calls.detail\" = 5\n\n[profiles.\"calls.tier\".low]\n\"calls.quality\" = 1\n";

/// A profile is placed where a source chooses it, or a profile that extends it
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, point 16, review round 3): (a) the session
/// chooses `ultra`, which extends `high`, and holds a direct value over it: a write of `high`
/// is masked; (b) the project chooses `high`, the session `low`: a write of `high` is masked by
/// the choice of the session. Faults seen failing: `high` placed only when it is the profile
/// chosen, said nothing in both cases.
#[test]
fn a_profile_reached_by_extends_or_by_another_choice_is_masked() -> Outcome {
    let profile = r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"7"}]}"#;
    let mut host = project_host(LINEAGE);
    warned(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"calls.tier","value":"ultra"}"#,
    );
    warned(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"calls.quality","value":"4"}"#,
    );
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, profile),
        (true, false)
    );
    let mut host = project_host(LINEAGE);
    warned(
        &mut host,
        ProjectSetCommand::NAME,
        r#"{"name":"calls.tier","value":"high"}"#,
    );
    warned(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"calls.tier","value":"low"}"#,
    );
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, profile),
        (true, false)
    );
    Ok(())
}

/// A write to a platform is judged at its own place (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`,
/// point 15 (a), review round 2): a platform whose conditions do not hold says nothing, never what the
/// value of another source does; of two platforms that hold, the one the order puts under the
/// other is masked by it, `setting.masked`, and outweighs nothing. Faults seen failing: the
/// platform that does not hold said `setting.outweighs` from the floor of the session; the
/// platform under the other said `setting.outweighs` from the floor of the other.
#[test]
fn a_platform_write_is_judged_at_its_place() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    for platform in ["far", "near", "nearer"] {
        let os = if platform == "far" { "haiku" } else { "macos" };
        let created = host.run(
            PlatformCreateCommand::NAME,
            &format!(
                r#"{{"platform":"{platform}","conditions":[{{"fact":"os","equals":"{os}"}}]}}"#
            ),
        );
        assert_eq!(created.status, Status::Done, "{created:?}");
    }
    let simulated = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"os","value":"macos"}]}"#,
    );
    assert_eq!(simulated.status, Status::Done, "{simulated:?}");
    let set = host.run(SetCommand::NAME, r#"{"name":"floor.least","value":"6"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let far = r#"{"platform":"far","name":"floor.least","value":"7"}"#;
    assert_eq!(
        warned(&mut host, PlatformSetCommand::NAME, far),
        (false, false)
    );
    let cleared = host.run(ClearCommand::NAME, r#"{"names":["floor.least"]}"#);
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    for platform in ["near", "nearer"] {
        let set = host.run(
            PlatformSetCommand::NAME,
            &format!(r#"{{"platform":"{platform}","name":"floor.least","value":"6"}}"#),
        );
        assert_eq!(set.status, Status::Done, "{set:?}");
    }
    // The one the order puts under the other: not the platform the value comes from.
    let got = host.run(GetCommand::NAME, r#"{"names":["floor.least"]}"#);
    let position = got
        .result_as::<t3dd_settings::commands::forms::GetResult>()
        .ok_or("the state")?
        .states[0]
        .position
        .clone();
    let under = if position.contains("nearer") {
        "near"
    } else {
        "nearer"
    };
    let args = format!(r#"{{"platform":"{under}","name":"floor.least","value":"7"}}"#);
    assert_eq!(
        warned(&mut host, PlatformSetCommand::NAME, &args),
        (true, false),
        "{position}"
    );
    Ok(())
}

#[test]
fn each_file_is_checked_and_compared_as_its_source() -> Outcome {
    let mut host = shaped();
    for path in [
        crate::host::project_file_text(),
        crate::host::file_text(crate::host::settings_file!(platform "small")),
        crate::host::file_text(crate::host::settings_file!(profiles "tier")),
    ] {
        // Read as the source it feeds: its sections are those of its kind, its values those
        // its source admits.
        let check = host.run(FileCheckCommand::NAME, &crate::host::path_args(&path));
        assert_eq!(check.status, Status::Done, "{check:?}");
        let findings = &check
            .result_as::<CheckResult>()
            .ok_or("the findings")?
            .findings;
        assert!(findings.is_empty(), "{path}: {findings:?}");
        let diff = host.run(
            DiffCommand::NAME,
            &format!(r#"{{"a":{{"file":"{path}"}},"b":{{"file":"{path}"}}}}"#),
        );
        let diff = diff.result_as::<DiffResult>().ok_or("the differences")?;
        assert!(diff.refused.is_empty(), "{path}: {:?}", diff.refused);
        assert!(
            diff.differences.is_empty(),
            "{path}: {:?}",
            diff.differences
        );
    }
    Ok(())
}

#[test]
fn diff_says_the_entries_a_file_refuses() -> Outcome {
    let mut host = shaped();
    // A value of the author in a file of the player: the user source does not admit it.
    let path = StoragePath::new(StorageRoot::User, "player/other.json").ok_or("a path")?;
    host.put(
        &path,
        "{\"format\":\"t3dd.settings.v1\",\"values\":{\"calls.count\":5,\"calls.workers\":3}}",
    );
    let diff = host.run(
        DiffCommand::NAME,
        r#"{"a":{"file":"user:player/other.json"},"b":{"source":"session"}}"#,
    );
    let diff = diff.result_as::<DiffResult>().ok_or("the differences")?;
    assert!(
        diff.refused
            .iter()
            .any(|entry| entry.name == "calls.workers"),
        "{diff:?}"
    );
    Ok(())
}

#[test]
fn save_to_the_project_keeps_a_newer_value_of_the_session() -> Outcome {
    let mut host = shaped();
    let set = host.run(SetCommand::NAME, r#"{"name":"calls.count","value":"12"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = queued(host.call(
        SaveCommand::NAME,
        r#"{"names":["calls.count"],"to":"project"}"#,
    ));
    // Prepared: the job is to write 12. Meanwhile the session moves on to 13.
    host.lot();
    let newer = queued(host.call(SetCommand::NAME, r#"{"name":"calls.count","value":"13"}"#));
    host.settle();
    assert_eq!(host.answer(save).status, Status::Done);
    assert_eq!(host.answer(newer).status, Status::Done);
    let text = host.file(&project_path(PROJECT_FILE)).ok_or("the file")?;
    assert!(text.contains("\"calls.count\" = 12"), "{text}");
    // The newer entry of the session stays: it was not the one written.
    assert_eq!(value(&mut host, "calls.count")?, "13");
    Ok(())
}

#[test]
fn a_profile_of_the_engine_is_replaced_whole() -> Outcome {
    let mut host = shaped();
    let set = host.run(
        ProfileSetCommand::NAME,
        r#"{"selector":"calls.tier","profile":"ultra","values":[{"name":"calls.quality","value":"7"}]}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let path = project_path(crate::host::settings_file!(profiles "calls.tier"));
    let text = host.file(&path).ok_or("the profile of the project")?;
    // Every value of the engine's profile, then the call's.
    assert!(text.contains("\"calls.detail\" = 5"), "{text}");
    assert!(text.contains("\"calls.quality\" = 7"), "{text}");
    Ok(())
}

#[test]
fn platforms_and_conditions_are_checked_before_writing() -> Outcome {
    let mut host = shaped();
    let before = host.storage.snapshot();
    // A limit whose least value passes its greatest; a limit of a setting no platform sets.
    let crossed = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.quality","limit":{"min":"6","max":"2"}}"#,
    );
    assert_eq!(
        crossed.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{crossed:?}"
    );
    let not_platform = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.title","limit":{"max":"4"}}"#,
    );
    assert_eq!(
        not_platform.error_code(),
        Some(codes::SOURCE_NOT_ALLOWED),
        "{not_platform:?}"
    );
    // A condition that holds on no machine; an order that names a platform twice.
    let condition = host.run(
        MatchSetCommand::NAME,
        r#"{"platform":"small","conditions":[{"fact":"memory.total_bytes","min":16,"max":8}]}"#,
    );
    assert_eq!(
        condition.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{condition:?}"
    );
    let order = host.run(OrderSetCommand::NAME, r#"{"order":["small","small"]}"#);
    assert_eq!(
        order.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{order:?}"
    );
    // A file of profiles outside the profiles of the project.
    let outside = host.run(
        ProfileCreateCommand::NAME,
        &serde_json::json!({
            "selector": "calls.tier",
            "profile": "top",
            "file": crate::host::file_text(crate::host::settings_file!(platform "small")),
        })
        .to_string(),
    );
    assert_eq!(
        outside.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{outside:?}"
    );
    assert_eq!(host.storage.snapshot(), before, "nothing written");
    Ok(())
}

#[test]
fn a_condition_reads_its_value_as_the_command_line() -> Outcome {
    let mut host = shaped();
    // `"14"` is a text, as `--fact os="14"` reads it.
    let set = host.run(
        MatchSetCommand::NAME,
        r#"{"platform":"small","conditions":[{"fact":"os","equals":"\"14\""}]}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let text = host
        .file(&project_path(crate::host::settings_file!(platform "small")))
        .ok_or("the platform file")?;
    assert!(text.contains("os = \"14\""), "{text}");
    Ok(())
}

/// The origin of `calls.quality` in the profile `top` of `calls.tier`, which inherits it.
fn inherited_quality(host: &mut Host) -> Outcome<String> {
    let describe = host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top"}"#,
    );
    let row = describe.result_as::<ProfileRow>().ok_or("the profile")?;
    let inherited = row
        .values
        .iter()
        .find(|value| value.name == "calls.quality")
        .ok_or("the value inherited")?;
    Ok(inherited.origin.clone())
}

#[test]
fn profiles_are_named_and_traced_to_their_file() -> Outcome {
    let mut host = shaped();
    // A profile no file declares is refused, never compared as empty.
    let diff = host.run(
        ProfileDiffCommand::NAME,
        r#"{"selector":"calls.tier","a":"high","b":"hgh"}"#,
    );
    assert_eq!(diff.error_code(), Some(codes::PROFILE_UNKNOWN), "{diff:?}");
    // A value inherited from a profile of another file names the file it is written in.
    let create = host.run(
        ProfileCreateCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top","extends":"low","values":[{"name":"calls.detail","value":"8"}]}"#,
    );
    assert_eq!(create.status, Status::Done, "{create:?}");
    let inherited = inherited_quality(&mut host)?;
    assert!(
        inherited.starts_with(&crate::host::file_text(
            crate::host::settings_file!(profiles "tier")
        )),
        "{inherited:?}"
    );
    Ok(())
}

#[test]
fn a_file_unchanged_is_neither_swapped_nor_written() -> Outcome {
    let mut host = shaped();
    // Read again as it is: nothing is taken as changed.
    reloaded_unchanged(&mut host)?;
    // Migrated while already current: not written again, no copy kept.
    let before = host.kept_copies();
    let migrate = host.run(
        FileMigrateCommand::NAME,
        &crate::host::path_args(&crate::host::project_file_text()),
    );
    assert_eq!(migrate.status, Status::Done, "{migrate:?}");
    let migrate = migrate.result_as::<MigrateResult>().ok_or("the report")?;
    assert!(migrate.file.files.is_empty(), "{migrate:?}");
    assert_eq!(host.kept_copies(), before);
    Ok(())
}

/// A project that holds nothing of the room.
const ROOMLESS: &str = "format = \"t3dd.settings.v1\"\n";

/// What `say` reads of the service after each service batch of the call of `command`, in their
/// order; the call is done or unchanged.
#[track_caller]
fn waits_of_call<T>(
    host: &mut Host,
    (command, args): (&str, &str),
    mut say: impl FnMut(&SettingsService, &mut Vec<T>),
) -> Vec<T> {
    let mut said = Vec::new();
    let written = host.run_watching(command, args, &mut |service| say(service, &mut said));
    assert!(
        matches!(written.status, Status::Done | Status::Unchanged),
        "{written:?}"
    );
    said
}

/// The arguments of `setting.project.set` that write `value` to `name`.
fn project_value(name: &str, value: &str) -> String {
    format!(r#"{{"name":"{name}","value":"{value}"}}"#)
}

/// Says `target` reloaded, in `track` (`None`: the common value), and settles.
fn say_reloaded(host: &mut Host, target: ReloadTarget, track: Option<TrackId>) {
    let reloaded = SettingsEntry::Reloaded(Reloaded {
        target,
        module: None,
        track,
    });
    assert!(host.lent.0.push(reloaded).is_ok());
    host.settle();
}

/// The values of `room.lots` each service batch of the call of `command` said waiting for the
/// reload of the room (`None`: its wait ended), in their order.
#[track_caller]
fn room_waits_of_call(host: &mut Host, command: &str, args: &str) -> Vec<Option<u64>> {
    waits_of_call(host, (command, args), |service, said| {
        said.extend(
            service
                .pending_common_reloads(ROOM_RELOAD)
                .iter()
                .map(|wait| wait.value.as_ref().and_then(SettingValue::as_unsigned)),
        );
    })
}

/// What `room_waits_of_call` reads of a write of `value` to the project.
#[track_caller]
fn room_waits_of(host: &mut Host, value: &str) -> Vec<Option<u64>> {
    room_waits_of_call(
        host,
        ProjectSetCommand::NAME,
        &project_value("room.lots", value),
    )
}

/// The call of `command` made twice, then once more with the room reloaded in between: the wait
/// of `room.lots` at 9 is said by the first, said again by the second, whose value is the same,
/// and nothing is said of the value in force.
#[track_caller]
fn the_same_write_says_its_wait_again(host: &mut Host, command: &str, args: &str) {
    assert_eq!(
        room_waits_of_call(host, command, args),
        [Some(9)],
        "the wait begins"
    );
    // The host never says the room reloaded, as a reload refused: written again the same.
    assert_eq!(
        room_waits_of_call(host, command, args),
        [Some(9)],
        "the wait is said again"
    );
    say_reloaded(host, ROOM_RELOAD, None);
    assert!(
        room_waits_of_call(host, command, args).is_empty(),
        "a value in force written again asks nothing"
    );
}

/// A value of the project that waits for the reload of its resource, written again the same:
/// the file is not written nor swapped, but the batch of the write says the wait again, so that
/// what reloads the resource tries once more (a reload it refused). Once in force, the same
/// value written again says nothing. Faults seen failing: the wait said once, never again, so a
/// reload refused could be tried again only through another value.
#[test]
fn a_value_that_waits_written_again_to_the_project_is_said_again() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(ROOMLESS),
        room: true,
        ..Start::default()
    });
    assert_eq!(room_waits_of(&mut host, "9"), [Some(9)], "the wait begins");
    // The host never says the room reloaded, as a reload refused: written again the same.
    let file = host.file(&project_path(PROJECT_FILE));
    assert_eq!(
        room_waits_of(&mut host, "9"),
        [Some(9)],
        "the wait is said again"
    );
    assert_eq!(
        host.file(&project_path(PROJECT_FILE)),
        file,
        "the file is not written again"
    );
    // The room reloaded: the value in force, written again the same, waits for nothing.
    say_reloaded(&mut host, ROOM_RELOAD, None);
    assert!(
        room_waits_of(&mut host, "9").is_empty(),
        "a value in force written again asks nothing"
    );
    Ok(())
}

/// The values of `room.shelves` each service batch of a write of `value` to the project said
/// waiting for the reload of the shelves of a track (`None`: its wait ended), in their order.
#[track_caller]
fn shelf_waits_of(host: &mut Host, value: &str) -> Vec<(TrackId, Option<u64>)> {
    let args = project_value("room.shelves", value);
    waits_of_call(host, (ProjectSetCommand::NAME, &args), |service, said| {
        said.extend(service.pending_reloads(SHELVES_RELOAD).iter().map(|wait| {
            (
                wait.track,
                wait.value.as_ref().and_then(SettingValue::as_unsigned),
            )
        }));
    })
}

/// A value of the project for a setting per track, which a track follows and which waits there
/// for the reload of its resource, written again the same: the batch of the write says the wait
/// of that track again, as for a common value. Once in force, the same value written again says
/// nothing. Faults seen failing: the wait of a track said once, never again, so a reload refused
/// for that track could be tried again only through another value.
#[test]
fn a_value_that_waits_in_a_track_written_again_to_the_project_is_said_again() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(ROOMLESS),
        room: true,
        ..Start::default()
    });
    host.main_world_born();
    let main = |value| vec![(TrackId::MAIN, Some(value))];
    assert_eq!(shelf_waits_of(&mut host, "5"), main(5), "the wait begins");
    // The host never says the shelves reloaded, as a reload refused: written again the same.
    assert_eq!(
        shelf_waits_of(&mut host, "5"),
        main(5),
        "the wait of the track is said again"
    );
    // The shelves reloaded: the value in force, written again the same, waits for nothing.
    say_reloaded(&mut host, SHELVES_RELOAD, Some(TrackId::MAIN));
    assert!(
        shelf_waits_of(&mut host, "5").is_empty(),
        "a value in force written again asks nothing"
    );
    Ok(())
}

/// Creates the platform `small`, which applies.
#[track_caller]
fn small_platform_applies(host: &mut Host) {
    for (command, args) in [
        (
            PlatformCreateCommand::NAME,
            r#"{"platform":"small","conditions":[{"fact":"os","equals":"macos"}]}"#,
        ),
        (
            FactSimulateCommand::NAME,
            r#"{"facts":[{"name":"os","value":"macos"}]}"#,
        ),
    ] {
        let done = host.run(command, args);
        assert_eq!(done.status, Status::Done, "{done:?}");
    }
}

/// A value of a platform that applies, written again the same by `setting.platform.set` while it
/// waits for the reload of its resource. Fault seen failing: only a direct entry of the project
/// said its wait again.
#[test]
fn a_value_that_waits_written_again_to_a_platform_is_said_again() {
    let mut host = Host::new(Start {
        project: Some(ROOMLESS),
        room: true,
        ..Start::default()
    });
    small_platform_applies(&mut host);
    the_same_write_says_its_wait_again(
        &mut host,
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"room.lots","value":"9"}"#,
    );
}

/// A project that chooses the free profile `night`, which sets nothing of the room.
const NIGHT: &str = "format = \"t3dd.settings.v1\"\n\n[select]\n\"calls.night\" = true\n\n[profiles.night.night]\n\"calls.detail\" = 3\n";

/// The write of 9 lots in the profile `night`.
const NIGHT_LOTS: &str =
    r#"{"selector":"calls.night","profile":"night","values":[{"name":"room.lots","value":"9"}]}"#;

/// A value of a profile the project chooses, written again the same by `setting.profile.set`
/// while it waits for the reload of its resource. Fault seen failing: only a direct entry of the
/// project said its wait again.
#[test]
fn a_value_that_waits_written_again_to_a_profile_is_said_again() {
    let mut host = Host::new(Start {
        project: Some(NIGHT),
        room: true,
        ..Start::default()
    });
    the_same_write_says_its_wait_again(&mut host, ProfileSetCommand::NAME, NIGHT_LOTS);
}

/// A value masked is not the one that waits: a profile written again the same under a session
/// value that waits says nothing of it. Fault it would catch: a wait said again for a value
/// another place gives.
#[test]
fn a_profile_written_again_under_a_session_value_says_nothing() {
    let mut host = Host::new(Start {
        project: Some(NIGHT),
        room: true,
        ..Start::default()
    });
    let lots = room_waits_of_call(&mut host, ProfileSetCommand::NAME, NIGHT_LOTS);
    assert_eq!(lots, [Some(9)], "the wait begins");
    let args = project_value("room.lots", "12");
    let lots = room_waits_of_call(&mut host, SetCommand::NAME, &args);
    assert_eq!(lots, [Some(12)], "the session gives another value");
    let lots = room_waits_of_call(&mut host, ProfileSetCommand::NAME, NIGHT_LOTS);
    assert!(lots.is_empty(), "the value that waits is the session's");
}

/// A project whose free profile `night` gives 9 lots, and whose tier `low` turns on the free
/// profile `turbo`, which gives 9 too, after `night` as two that overlap must say: it chooses none
/// of them.
const CHOICES: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.night.night]\n\"room.lots\" = 9\n\n[profiles.calls_tier.low]\n\"calls.turbo\" = true\n\n[profiles.turbo.turbo]\nafter = [\"night\"]\n\"room.lots\" = 9\n";

/// A host of the project [`CHOICES`], a file of the player in place, on a machine of one unit:
/// the rule of `calls.turbo` leaves it off, and the 4 lots of the default are in force.
#[track_caller]
fn choices_host() -> Host {
    let mut host = Host::new(Start {
        project: Some(CHOICES),
        room: true,
        user_place: true,
        ..Start::default()
    });
    let one_unit = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"cpu.allowed_units","value":"1"}]}"#,
    );
    assert_eq!(one_unit.status, Status::Done, "{one_unit:?}");
    say_reloaded(&mut host, ROOM_RELOAD, None);
    host
}

/// The same choice of a selector written again, in the project, for the player or in the session,
/// while the value its profile gives waits for the reload of its resource: the wait is said
/// again, as when that value is written. The profile is chosen by the selector itself, or by a
/// selector the profile chosen sets. Fault seen failing: only a write of the value that waits
/// said its wait again.
#[test]
fn a_choice_written_again_says_the_waits_of_its_profile_again() {
    for command in [
        ProjectSetCommand::NAME,
        UserSetCommand::NAME,
        SetCommand::NAME,
    ] {
        for (selector, choice) in [("calls.night", "true"), ("calls.tier", "low")] {
            the_same_write_says_its_wait_again(
                &mut choices_host(),
                command,
                &project_value(selector, choice),
            );
        }
    }
}

/// A choice masked gives nothing: written again the same in the project while the session makes
/// the choice, it says nothing of the value that waits. Fault it would catch: the wait said again
/// for a choice of the same selector another place makes.
#[test]
fn a_choice_written_again_under_that_of_the_session_says_nothing() {
    let mut host = choices_host();
    let night = project_value("calls.night", "true");
    let lots = room_waits_of_call(&mut host, SetCommand::NAME, &night);
    assert_eq!(lots, [Some(9)], "the wait begins");
    for round in ["written", "the same"] {
        let lots = room_waits_of_call(&mut host, ProjectSetCommand::NAME, &night);
        assert!(lots.is_empty(), "{round}: the choice is the session's");
    }
}

/// The same limit of a platform that applies written again while the value it bounds waits for
/// the reload of its resource: the wait is said again. A limit that bounds nothing, or that of
/// another platform, says nothing. Faults seen failing: a limit written alone named no setting
/// whose wait to say again; it would also catch a wait said again whatever the limit does.
#[test]
fn a_limit_written_again_says_the_wait_of_the_value_it_bounds_again() {
    let mut host = Host::new(Start {
        project: Some(ROOMLESS),
        room: true,
        ..Start::default()
    });
    small_platform_applies(&mut host);
    assert_eq!(room_waits_of(&mut host, "12"), [Some(12)]);
    let limit = |platform: &str, bound: &str| {
        format!(r#"{{"platform":"{platform}","name":"room.lots","limit":{{{bound}}}}}"#)
    };
    let max = limit("small", r#""max":"9""#);
    let lots = room_waits_of_call(&mut host, PlatformSetCommand::NAME, &max);
    assert_eq!(lots, [Some(9)], "the value bounded waits");
    let created = host.run(
        PlatformCreateCommand::NAME,
        r#"{"platform":"wide","conditions":[{"fact":"os","equals":"macos"}]}"#,
    );
    assert_eq!(created.status, Status::Done, "{created:?}");
    let wide = limit("wide", r#""max":"20""#);
    for round in ["written", "the same"] {
        let lots = room_waits_of_call(&mut host, PlatformSetCommand::NAME, &wide);
        assert!(lots.is_empty(), "{round}: a limit that bounds nothing");
    }
    the_same_write_says_its_wait_again(&mut host, PlatformSetCommand::NAME, &max);
}

/// A value of the session that waits for the reload of its resource, saved by `setting.save`
/// where the same value is written already, or not, moved out of the session or kept in it: each
/// save writes the value that waits, and says its wait again. Once in force, a save says nothing.
/// Faults seen failing: the wait looked for before the session gave the value up, or in the file
/// alone while the session kept it.
#[test]
fn a_value_that_waits_saved_the_same_is_said_again() {
    let set = project_value("room.lots", "9");
    for to in ["project", "platform", "user"] {
        for keep in [true, false] {
            let mut host = Host::new(Start {
                project: Some(ROOMLESS),
                room: true,
                user_place: true,
                ..Start::default()
            });
            let platform = if to == "platform" {
                small_platform_applies(&mut host);
                r#","platform":"small""#
            } else {
                ""
            };
            let save = format!(
                r#"{{"names":["room.lots"],"to":"{to}"{platform},"keep_in_session":{keep}}}"#
            );
            let begins = room_waits_of_call(&mut host, SetCommand::NAME, &set);
            assert_eq!(begins, [Some(9)], "to {to}, kept {keep}: the wait begins");
            // The first save writes the value in the file; the second finds it there.
            for round in ["written", "the same"] {
                let said = room_waits_of_call(&mut host, SaveCommand::NAME, &save);
                assert_eq!(said, [Some(9)], "to {to}, kept {keep}: {round}");
                let again = host.run(SetCommand::NAME, &set);
                assert!(
                    matches!(again.status, Status::Done | Status::Unchanged),
                    "{again:?}"
                );
            }
            say_reloaded(&mut host, ROOM_RELOAD, None);
            let said = room_waits_of_call(&mut host, SaveCommand::NAME, &save);
            assert!(said.is_empty(), "to {to}, kept {keep}: in force, {said:?}");
        }
    }
}

/// A name addressed to a track is refused by `setting.project.set` before any file is written:
/// the project holds common values only, so no entry of a track waits there. The name of the same
/// setting without its address is taken.
#[test]
fn a_name_addressed_to_a_track_is_refused_before_the_project() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(ROOMLESS),
        room: true,
        ..Start::default()
    });
    host.main_world_born();
    let before = host.storage.snapshot();
    let refused = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"room.shelves@0","value":"5"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert_eq!(host.storage.snapshot(), before, "no file is written");
    assert!(
        !shelf_waits_of(&mut host, "5").is_empty(),
        "the common name"
    );
    Ok(())
}

#[test]
fn a_line_refused_then_admitted_is_taken_back() -> Outcome {
    let long = "a title of the project longer than sixteen bytes";
    // The project caps the texts.
    let mut host = project_host(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_text_bytes\" = 16\n",
    );
    // The project file changed outside the commands: it gives a title above the cap. Read
    // again, the title is refused.
    host.put(
        &project_path(PROJECT_FILE),
        &format!(
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_text_bytes\" = 16\n\"calls.title\" = \"{long}\"\n"
        ),
    );
    let reload = host.run(FileReloadCommand::NAME, "{}");
    assert_eq!(reload.status, Status::Done, "{reload:?}");
    assert_eq!(value(&mut host, "calls.title")?, "\"calls\"");
    // The cap raised in the project; the same title set in the session, then saved to the
    // project, whose text does not change.
    let raised = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"setting.max_text_bytes","value":"4096"}"#,
    );
    assert_eq!(raised.status, Status::Done, "{raised:?}");
    let set = host.run(
        SetCommand::NAME,
        &format!(r#"{{"name":"calls.title","value":"{long}"}}"#),
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let save = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.title"],"to":"project"}"#,
    );
    assert_eq!(save.status, Status::Done, "{save:?}");
    // The line of the file is taken back: the title stays, from the project.
    assert_eq!(value(&mut host, "calls.title")?, format!("\"{long}\""));
    Ok(())
}

#[test]
fn a_profile_after_one_of_another_selector_does_not_use_it() -> Outcome {
    // A free profile comes after a profile of its own name in another selector.
    let mut host = Host::new(Start {
        project: Some(
            "format = \"t3dd.settings.v1\"\n\n[profiles.night.night]\nafter = [\"low\"]\n\"calls.detail\" = 3\n",
        ),
        files: FILES,
        ..Start::default()
    });
    // The free profile is read, after `low`.
    let list = host.run(ProfileListCommand::NAME, r#"{"selector":"calls.night"}"#);
    let list = list
        .result_as::<t3dd_settings::commands::forms::ProfileList>()
        .ok_or("the profiles")?;
    assert!(
        list.profiles
            .iter()
            .any(|row| row.profile == "night" && row.after == ["low"]),
        "{list:?}"
    );
    // The profile `low` of the tier is used by nothing: it goes.
    let removed = host.run(
        ProfileRemoveCommand::NAME,
        r#"{"selector":"calls.tier","profile":"low"}"#,
    );
    assert_eq!(removed.status, Status::Done, "{removed:?}");
    Ok(())
}

#[test]
fn a_refusal_of_a_freeze_names_its_own_file() -> Outcome {
    // The project and its platform write the title at the same place; the platform may not.
    let mut host = Host::new(Start {
        project: Some(
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.title\" = \"ours\"\n\n[platforms]\norder = [\"small\"]\n",
        ),
        files: &[(
            crate::host::settings_file!(platform "small"),
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.title\" = \"theirs\"\n",
        )],
        ..Start::default()
    });
    let check = host.run(MachineCheckCommand::NAME, r#"{"prefix":"calls."}"#);
    assert_eq!(check.status, Status::Done, "{check:?}");
    let check = check
        .result_as::<t3dd_settings::commands::forms::MachineCheck>()
        .ok_or("the machines")?;
    let refused: Vec<&str> = check
        .machines
        .iter()
        .flat_map(|machine| &machine.errors)
        .filter(|error| error.code == codes::SOURCE_NOT_ALLOWED.to_string())
        .map(|error| error.file.as_str())
        .collect();
    assert!(!refused.is_empty(), "{check:?}");
    assert!(
        refused
            .iter()
            .all(|file| *file
                == crate::host::file_text(crate::host::settings_file!(platform "small"))),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_fault_of_the_reading_is_no_refusal_of_a_value_written() -> Outcome {
    // A platform file edited by hand: the bound of its limit is no number.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n\n[platforms]\norder = [\"small\"]\n"),
        files: &[(
            crate::host::settings_file!(platform "small"),
            "format = \"t3dd.settings.v1\"\n\n[limits]\n\"calls.quality\" = { max = \"x\" }\n",
        )],
        ..Start::default()
    });
    // A value of the same setting written in that file: posed, the fault of the line beside
    // it said among the refusals of the file, never as the value refused.
    let set = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.quality","value":"3"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let set = set.result_as::<FileWritten>().ok_or("the files")?;
    assert!(
        set.refused
            .iter()
            .any(|entry| entry.name == "calls.quality" && entry.message.starts_with("line 4")),
        "{set:?}"
    );
    Ok(())
}

#[test]
fn a_write_of_the_same_text_says_the_faults_of_the_file() -> Outcome {
    // A platform file with a value and a faulty line beside it.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n\n[platforms]\norder = [\"small\"]\n"),
        files: &[(
            crate::host::settings_file!(platform "small"),
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 3\n\n[limits]\n\"calls.quality\" = { max = \"x\" }\n",
        )],
        ..Start::default()
    });
    // A dry run answers its plan alone, with no faults.
    let dry = host.run_dry(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.count","value":"3"}"#,
    );
    assert!(dry.result_as::<FileWritten>().is_none(), "{dry:?}");
    assert!(dry.result_as::<t3dd_command::Plan>().is_some(), "{dry:?}");
    // The value it holds written again: the text does not change, nothing is written nor
    // swapped, the fault is said as when it does.
    let set = small_count_written(&mut host)?;
    assert!(set.files.is_empty(), "{set:?}");
    assert_eq!(set.changed, 0, "{set:?}");
    assert!(
        set.refused
            .iter()
            .any(|entry| entry.name == "calls.quality"),
        "{set:?}"
    );
    Ok(())
}

#[test]
fn each_fault_of_a_limit_names_its_setting() -> Outcome {
    // Three limits read wrong: a number, `auto`, a bound of no name.
    let mut host = Host::new(Start {
        project: Some("format = \"t3dd.settings.v1\"\n\n[platforms]\norder = [\"small\"]\n"),
        files: &[(
            crate::host::settings_file!(platform "small"),
            "format = \"t3dd.settings.v1\"\n\n[limits]\n\"calls.quality\" = 5\n\"calls.detail\" = { max = \"auto\" }\n\"calls.count\" = { least = 1 }\n",
        )],
        ..Start::default()
    });
    let set = small_count_written(&mut host)?;
    let mut names: Vec<&str> = set
        .refused
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["calls.count", "calls.detail", "calls.quality"],
        "{set:?}"
    );
    Ok(())
}

#[test]
fn an_empty_parent_takes_the_parent_away() -> Outcome {
    let mut host = top_over_ultra();
    let set = host.run(
        ProfileSetCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top","extends":""}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let describe = host.run(
        ProfileDescribeCommand::NAME,
        r#"{"selector":"calls.tier","profile":"top"}"#,
    );
    let row = describe.result_as::<ProfileRow>().ok_or("the profile")?;
    assert_eq!(row.extends, None, "{row:?}");
    Ok(())
}

#[test]
fn profile_diff_lists_all_values() -> Outcome {
    // `low` (a file of profiles of the project) against `ultra` (of the engine): every
    // setting either profile sets, with both values; one only `ultra` sets has no value on
    // the side of `low`.
    let mut host = shaped();
    let diff = host.run(
        ProfileDiffCommand::NAME,
        r#"{"selector":"calls.tier","a":"low","b":"ultra"}"#,
    );
    assert_eq!(diff.status, Status::Done, "{diff:?}");
    let differences = &diff
        .result_as::<DiffResult>()
        .ok_or("the differences")?
        .differences;
    let rows: Vec<(&str, Option<&str>, Option<&str>)> = differences
        .iter()
        .map(|row| (row.name.as_str(), row.a.as_deref(), row.b.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("calls.detail", None, Some("5")),
            ("calls.quality", Some("1"), Some("6")),
        ]
    );
    Ok(())
}

/// The profiles of the engine of a level over a group: `ultra` chooses the budget `fine`,
/// `plain` chooses nothing, `ruled` leaves the free choice `turbo` to its rule.
const LEVELS: &str = "format = \"t3dd.settings.v1\"\n\n[profiles.calls_tier.ultra]\n\"calls.budget\" = \"fine\"\n\n[profiles.calls_tier.plain]\n\n[profiles.calls_tier.ruled]\n\"calls.turbo\" = \"auto\"\n\n[profiles.calls_budget.fine]\n\n[profiles.calls_budget.coarse]\n";

#[test]
fn selector_deviations_listed() -> Outcome {
    // The level `ultra` chooses the budget `fine`: the group follows, nothing departs.
    let mut host = Host::new(Start {
        engine: Some(LEVELS),
        ..Start::default()
    });
    // Each write, the budget then chosen, and whether it departs from its level.
    for (setting, written, budget, departing) in [
        ("calls.tier", "ultra", "fine", false),
        ("calls.budget", "coarse", "coarse", true),
        ("calls.budget", "fine", "fine", false),
    ] {
        let set = host.run(
            SetCommand::NAME,
            &format!(r#"{{"name":"{setting}","value":"{written}"}}"#),
        );
        assert_eq!(set.status, Status::Done, "{set:?}");
        let list = selectors(&mut host)?;
        let row = row_of(&list, "calls.budget", "the budget")?;
        // A name is written as a text of JSON.
        assert_eq!(row.level_chooses, "\"fine\"", "{row:?}");
        assert_eq!(row.chosen, format!("\"{budget}\""), "{row:?}");
        // A budget chosen past its level departs from it, and is listed.
        let expected: &[&str] = if departing { &["calls.budget"] } else { &[] };
        assert_eq!(list.departing_groups, expected, "{list:?}");
        // The level itself belongs to no group: none chooses it.
        let tier = row_of(&list, "calls.tier", "the tier")?;
        assert_eq!(tier.level_chooses, "", "{tier:?}");
    }
    // A level whose profile leaves the budget chooses nothing for it: nothing departs, the
    // budget chosen in the session as it is. A level whose profile gives the free choice
    // `turbo` as `auto` chooses what its rule gives on this machine. The session poses the
    // free choice against its rule (the host gives no unit, and the rule gives `false`): what
    // the level chooses is read apart from the value that runs, which the session gives.
    let turbo = host.run(SetCommand::NAME, r#"{"name":"calls.turbo","value":"true"}"#);
    assert_eq!(turbo.status, Status::Done, "{turbo:?}");
    for (tier, selector, ruled) in [
        ("plain", "calls.budget", false),
        ("ruled", "calls.turbo", true),
    ] {
        let set = host.run(
            SetCommand::NAME,
            &format!(r#"{{"name":"calls.tier","value":"{tier}"}}"#),
        );
        assert_eq!(set.status, Status::Done, "{set:?}");
        let list = selectors(&mut host)?;
        let row = row_of(&list, selector, "the selector")?;
        if ruled {
            assert_eq!(row.level_chooses, "false", "{tier}: {row:?}");
            assert_eq!(row.chosen, "true", "{tier}: {row:?}");
        } else {
            assert_eq!(row.level_chooses, "", "{tier}: {row:?}");
            assert_eq!(row.chosen, "\"fine\"", "{tier}: {row:?}");
        }
        assert!(list.departing_groups.is_empty(), "{tier}: {list:?}");
    }
    Ok(())
}

/// `calls.count` set to 3 in the file of the platform `small`: done, and what the files say.
#[track_caller]
fn small_count_written(host: &mut Host) -> Outcome<FileWritten> {
    let set = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.count","value":"3"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    Ok(set.result_as::<FileWritten>().cloned().ok_or("the files")?)
}

/// The selectors `setting.selector.list` gives.
fn selectors(host: &mut Host) -> Outcome<SelectorList> {
    let list = host.run(SelectorListCommand::NAME, "{}");
    Ok(list
        .result_as::<SelectorList>()
        .cloned()
        .ok_or("the selectors")?)
}

/// The row of the selector `name` in `list`; `missing` says its absence.
fn row_of<'l>(list: &'l SelectorList, name: &str, missing: &str) -> Outcome<&'l SelectorRow> {
    Ok(list
        .selectors
        .iter()
        .find(|row| row.name == name)
        .ok_or(missing)?)
}

/// The file of the project a first project value, `calls.count` at 9, writes new.
fn new_project_file(host: &mut Host) -> Outcome<String> {
    let written = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"calls.count","value":"9"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    Ok(host
        .file(&project_path(PROJECT_FILE))
        .ok_or("the file of the project")?)
}

#[test]
fn a_new_file_names_the_schema_of_its_setting() -> Outcome {
    let mut host = schema_path_host();
    let text = new_project_file(&mut host)?;
    // The directive names the path of the setting, relative to the file.
    assert!(
        text.starts_with("#:schema ../tools/settings.schema.json\n"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_schema_path_of_another_form_is_refused() -> Outcome {
    let mut host = Host::new(Start::default());
    // Empty: below the length its declaration gives, which the refusal cites as it reads it.
    let length = FileSettings::SCHEMA_PATH_LENGTH;
    let set = |host: &mut Host, value: &str| {
        host.run(
            SetCommand::NAME,
            &serde_json::json!({"name": t3dd_settings::commands::FileSettings::SCHEMA_PATH_NAME, "value": value}).to_string(),
        )
    };
    let empty = set(&mut host, "");
    assert_eq!(empty.error_code(), Some(codes::OUT_OF_RANGE), "{empty:?}");
    let said = format!("{}..={}", length.start(), length.end());
    assert!(format!("{empty:?}").contains(&said), "{said}: {empty:?}");
    // A line break, which would write a second line under `#:schema`; a path that climbs out
    // of the project; an absolute path; every text the path of the engine would read
    // otherwise: refused by the check of the set, each saying the rule it breaks
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 48 (c)).
    for (wrong, rule) in [
        ("a\n\"calls.count\" = 99", "no control character"),
        ("../x.json", "names no folder `.` or `..`"),
        ("./x.json", "names no folder `.` or `..`"),
        ("/x.json", "no `/` at its start or at its end"),
        ("schemas/", "no `/` at its start or at its end"),
        ("a//b.json", "no `//`"),
        ("a:b.json", "separates its folders by `/` alone"),
        ("a\\b.json", "separates its folders by `/` alone"),
    ] {
        let refused = set(&mut host, wrong);
        assert_eq!(
            refused.error_code(),
            Some(codes::INVALID_COMBINATION),
            "{wrong:?}: {refused:?}"
        );
        assert!(
            format!("{refused:?}").contains(rule),
            "{wrong:?}: {rule}: {refused:?}"
        );
    }
    // After the refusals, a new file names the default path, relative to it: one folder up
    // for the file of the project, two for a file of a platform.
    let text = new_project_file(&mut host)?;
    let default = FileSettings::default().schema_path;
    assert!(
        text.starts_with(&format!("#:schema ../{default}\n")),
        "{text}"
    );
    let create = host.run(
        PlatformCreateCommand::NAME,
        r#"{"platform":"x","conditions":[{"fact":"os","equals":"linux"}]}"#,
    );
    assert_eq!(create.status, Status::Done, "{create:?}");
    let text = host
        .file(&project_path(crate::host::settings_file!(platform "x")))
        .ok_or("the file of the platform")?;
    assert!(
        text.starts_with(&format!("#:schema ../../{default}\n")),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_inherited_value_names_the_file_of_its_parent() -> Outcome {
    let mut host = top_over_ultra();
    let inherited = inherited_quality(&mut host)?;
    assert!(
        inherited.starts_with("project:engine/calls.toml"),
        "{inherited:?}"
    );
    Ok(())
}

#[test]
fn the_session_given_up_after_a_save_to_the_project_says_its_refusals() -> Outcome {
    // The player gives a low bound of 3; the session masks it with 1 and lowers the high bound
    // to 2. Saving the low bound to the project gives the session up: the player's 3 comes back
    // over a high bound of 2, a line leaves, and the answer of the save says it
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 51 (c)).
    let mut host = Host::new(Start {
        project: Some(SHAPED),
        files: FILES,
        engine: Some(ENGINE),
        user_place: true,
        ..Start::default()
    });
    for (command, name, value) in [
        (UserSetCommand::NAME, "duo.low", "3"),
        (SetCommand::NAME, "duo.low", "1"),
        (SetCommand::NAME, "duo.high", "2"),
    ] {
        let done = host.run(
            command,
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        );
        assert_eq!(done.status, Status::Done, "{command} {name}: {done:?}");
    }
    let save = host.run(SaveCommand::NAME, r#"{"names":["duo.low"],"to":"project"}"#);
    assert_eq!(save.status, Status::Done, "{save:?}");
    let saved = save.result_as::<FileWritten>().ok_or("the files")?;
    assert!(
        saved
            .refused
            .iter()
            .any(|entry| entry.name.starts_with("duo.")
                && entry.code == codes::INVALID_COMBINATION.to_string()),
        "{saved:?}"
    );
    let low: u64 = value(&mut host, "duo.low")?.parse()?;
    let high: u64 = value(&mut host, "duo.high")?.parse()?;
    assert!(low < high, "{low} {high}");
    Ok(())
}

#[test]
fn a_project_value_the_session_masks_is_written() -> Outcome {
    // The session holds the low bound; the project is given one over the default high bound,
    // which the session masks: checked as its dry run checks it, the value posed in the
    // project, it is no wrong combination, and the file is written
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 56 (b)).
    let mut host = Host::new(Start::default());
    let set = host.run(SetCommand::NAME, r#"{"name":"duo.low","value":"2"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let written = host.run(ProjectSetCommand::NAME, r#"{"name":"duo.low","value":"9"}"#);
    assert_eq!(written.status, Status::Done, "{written:?}");
    let text = host
        .file(&project_path(PROJECT_FILE))
        .ok_or("the file of the project")?;
    assert!(text.contains("\"duo.low\" = 9"), "{text}");
    assert_eq!(value(&mut host, "duo.low")?, "2");
    Ok(())
}

/// Asserts that the project value `value` of `name` breaks the check of its set, refused before
/// the file of the project is written: the file stays as it was. Gives the refusal back, for
/// the words of its message.
#[track_caller]
fn refused_before_the_file(host: &mut Host, name: &str, value: &str) -> Envelope {
    let before = host.file(&project_path(PROJECT_FILE));
    let refused = host.run(
        ProjectSetCommand::NAME,
        &serde_json::json!({ "name": name, "value": value }).to_string(),
    );
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_COMBINATION),
        "{refused:?}"
    );
    assert_eq!(host.file(&project_path(PROJECT_FILE)), before);
    refused
}

#[test]
fn a_project_value_that_breaks_its_set_is_refused_before_the_file() -> Outcome {
    // Nothing masks a high bound of 0 given to the project, under the low bound: refused by
    // the check of its set before any file is written.
    let mut host = Host::new(Start::default());
    refused_before_the_file(&mut host, "duo.high", "0");
    Ok(())
}

/// A project that orders two platforms: `here`, which applies on every machine, and `there`,
/// whose condition no machine of the tests meets.
const TWO_PLATFORMS: &str =
    "format = \"t3dd.settings.v1\"\n\n[platforms]\norder = [\"here\", \"there\"]\n";

/// The platform the program runs on: no condition.
const HERE: &str = "format = \"t3dd.settings.v1\"\n";

/// A platform the program does not run on.
const THERE: &str = "format = \"t3dd.settings.v1\"\n\n[match]\nos = \"nowhere\"\n";

/// The file of the platform `here`.
const HERE_FILE: &str = crate::host::settings_file!(platform "here");

/// The file of the platform `there`.
const THERE_FILE: &str = crate::host::settings_file!(platform "there");

/// A host whose project orders the two platforms.
fn two_platforms() -> Host {
    Host::new(Start {
        project: Some(TWO_PLATFORMS),
        files: &[(HERE_FILE, HERE), (THERE_FILE, THERE)],
        ..Start::default()
    })
}

#[test]
fn a_platform_value_the_session_masks_is_written() -> Outcome {
    // The platform the program runs on is given a low bound over the default high bound,
    // which the session masks: checked as its dry run checks it, posed at the place of that
    // platform, it is no wrong combination, and its file is written
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // points 56 (b) and 57 (c)).
    let mut host = two_platforms();
    let set = host.run(SetCommand::NAME, r#"{"name":"duo.low","value":"2"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let written = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"here","name":"duo.low","value":"9"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let text = host
        .file(&project_path(HERE_FILE))
        .ok_or("the file of the platform")?;
    assert!(text.contains("\"duo.low\" = 9"), "{text}");
    assert_eq!(value(&mut host, "duo.low")?, "2");
    Ok(())
}

#[test]
fn a_platform_value_that_breaks_its_set_is_refused_before_the_file() -> Outcome {
    // Nothing masks a high bound of 0 given to the platform the program runs on: refused by
    // the check of its set, and its file is left as it was.
    let mut host = two_platforms();
    let refused = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"here","name":"duo.high","value":"0"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_COMBINATION),
        "{refused:?}"
    );
    assert_eq!(host.file(&project_path(HERE_FILE)).as_deref(), Some(HERE));
    Ok(())
}

#[test]
fn a_value_for_another_platform_is_judged_alone() -> Outcome {
    // A high bound of 0 for a platform the program does not run on would break the pair here;
    // there it takes no part in the structure resolved: the value is checked alone, its kind
    // and its bounds, and the set is judged where the file is read
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 57 (c)).
    let mut host = two_platforms();
    let written = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"there","name":"duo.high","value":"0"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let text = host
        .file(&project_path(THERE_FILE))
        .ok_or("the file of the platform")?;
    assert!(text.contains("\"duo.high\" = 0"), "{text}");
    // Its bounds still hold.
    let refused = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"there","name":"duo.high","value":"99"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(codes::OUT_OF_RANGE),
        "{refused:?}"
    );
    Ok(())
}

/// A project that gives the base of the step its own value, under the top.
const RISEN: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"rise.base\" = 4\n";

#[test]
fn a_project_auto_whose_rule_breaks_its_set_is_refused_before_the_file() -> Outcome {
    // The project holds a base of 4 and the session a step of 6: `auto` for the base of the
    // project would give it 12, over the top of 10. Judged by the value its rule gives, it is
    // refused before the file is written
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (a)).
    let mut host = project_host(RISEN);
    let set = host.run(SetCommand::NAME, r#"{"name":"rise.step","value":"6"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    refused_before_the_file(&mut host, "rise.base", "auto");
    Ok(())
}

#[test]
fn a_project_value_wrong_in_a_world_is_refused_before_the_file() -> Outcome {
    // The main world holds a high bound of 3 of its own; a low bound of 5 for the project is
    // right in common (under 8) but not in that world. Judged in the common context and in
    // each world that holds a copy of the pair, it is refused before the file is written
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (b)).
    let mut host = Host::new(Start::default());
    host.main_world_born();
    let set = host.run(SetCommand::NAME, r#"{"name":"ridge.high@0","value":"3"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    refused_before_the_file(&mut host, "ridge.low", "5");
    Ok(())
}

#[test]
fn a_project_value_common_to_every_world_is_judged_in_each_world() -> Outcome {
    // The main world holds a high bound of 12 of its own. A cap of 10 for the project, a field
    // common to every world, is right in common (over the high bound of 8) but not in that
    // world: judged there with its own high bound, it is refused before the file is written,
    // the cap named. A cap of 12 is right in both, and written
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    // `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // points 57 (a) and 58 (b)).
    let mut host = Host::new(Start::default());
    host.main_world_born();
    let set = host.run(SetCommand::NAME, r#"{"name":"ridge.high@0","value":"12"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let refused = refused_before_the_file(&mut host, "ridge.cap", "10");
    let said = format!("{refused:?}");
    assert!(said.contains("ridge.cap"), "{refused:?}");
    assert!(
        said.contains("the high bound must stay at most the cap"),
        "{refused:?}"
    );
    let written = host.run(
        ProjectSetCommand::NAME,
        r#"{"name":"ridge.cap","value":"12"}"#,
    );
    assert_eq!(written.status, Status::Done, "{written:?}");
    let text = host
        .file(&project_path(PROJECT_FILE))
        .ok_or("the file of the project")?;
    assert!(text.contains("\"ridge.cap\" = 12"), "{text}");
    Ok(())
}

#[test]
fn a_save_to_a_platform_of_a_wrong_name_says_the_name() -> Outcome {
    // A platform name that is no name, for a value of the session that a platform file takes:
    // the wrong name is said, by its text, once the setting is admitted for such a file
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (e)).
    let mut host = two_platforms();
    let set = host.run(SetCommand::NAME, r#"{"name":"duo.low","value":"2"}"#);
    assert_eq!(set.status, Status::Done, "{set:?}");
    let refused = host.run(
        SaveCommand::NAME,
        r#"{"names":["duo.low"],"to":"platform","platform":"Bad Name"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(t3dd_command::codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert!(format!("{refused:?}").contains("Bad Name"), "{refused:?}");
    Ok(())
}

#[test]
fn a_save_to_a_platform_says_an_unknown_setting_before_the_platform() -> Outcome {
    // A setting no module declares, and no platform named: the settings named are said before the
    // platform name
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (e)).
    let mut host = two_platforms();
    let refused = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.unknown"],"to":"platform"}"#,
    );
    assert_eq!(refused.error_code(), Some(codes::UNKNOWN), "{refused:?}");
    Ok(())
}

#[test]
fn a_save_to_a_platform_says_a_source_refused_before_the_platform() -> Outcome {
    // A setting of the session that no platform file takes, and no platform named: what the
    // settings named admit, their source, is said before the platform name; only the judgment of
    // the values comes after it
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (e)).
    let mut host = two_platforms();
    let set = host.run(
        SetCommand::NAME,
        r#"{"name":"calls.title","value":"saved"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    let refused = host.run(
        SaveCommand::NAME,
        r#"{"names":["calls.title"],"to":"platform"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(codes::SOURCE_NOT_ALLOWED),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn a_text_that_cannot_be_read_is_found_at_its_place_its_message_alone() -> Outcome {
    let mut host = shaped();
    // A wrong byte in the value of the fourth line, after the 17 characters before it.
    let mut bytes = b"format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = \"".to_vec();
    bytes.push(u8::MAX);
    bytes.extend_from_slice(b"\"\n");
    if let Err(error) = host.storage.write(&project_path(PROJECT_FILE), &bytes) {
        return Err(format!("the file written: {error:?}").into());
    }
    let check = host.run(
        FileCheckCommand::NAME,
        &crate::host::path_args(&crate::host::project_file_text()),
    );
    let findings = &check
        .result_as::<CheckResult>()
        .ok_or(format!("the findings: {check:?}"))?
        .findings;
    let found: Vec<_> = findings
        .iter()
        .map(|finding| {
            (
                finding.code.as_str(),
                finding.line,
                finding.column,
                finding.message.as_str(),
            )
        })
        .collect();
    let code = codes::FILE_INVALID.to_string();
    assert_eq!(
        found,
        [(code.as_str(), 4, 18, "the file is not UTF-8 text")],
        "{findings:?}"
    );
    Ok(())
}

/// A write to a profile that the chosen one extends, when the chosen one gives the value
/// itself, is masked by it (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, point 17, conformity):
/// the session chooses `ultra`, which extends `high` and gives `calls.detail` itself. Fault seen
/// failing: the chain followed without its values, the write said acting.
#[test]
fn a_profile_under_a_closer_one_that_gives_the_value_is_masked() -> Outcome {
    let mut host = project_host(LINEAGE);
    warned(
        &mut host,
        SetCommand::NAME,
        r#"{"name":"calls.tier","value":"ultra"}"#,
    );
    let detail = r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.detail","value":"3"}]}"#;
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, detail),
        (true, false)
    );
    let quality = r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"7"}]}"#;
    assert_eq!(
        warned(&mut host, ProfileSetCommand::NAME, quality),
        (false, false)
    );
    Ok(())
}

/// A clear of the file of the project says what it removed, and only that
/// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, points 14 (d) and 16 (b)): a name the file does not
/// hold says nothing, though its value outweighs another; the floor of the project cleared
/// brings back its default over the value it bounds, `setting.outweighs`. Faults seen failing:
/// every name judged, held or not; the clear of the project judged nowhere.
#[test]
fn a_file_clear_says_what_it_removed() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    assert_eq!(project_set(&mut host, "floor.wanted", "1"), (true, false));
    let clear = r#"{"names":["floor.least"]}"#;
    assert_eq!(
        warned(&mut host, ProjectClearCommand::NAME, clear),
        (false, false)
    );
    assert_eq!(project_set(&mut host, "floor.least", "1"), (false, false));
    assert_eq!(
        warned(&mut host, ProjectClearCommand::NAME, clear),
        (false, true)
    );
    Ok(())
}

/// A clear of a platform whose conditions do not hold says nothing (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`, point 16 (a)), though the value that shows outweighs another. Fault seen
/// failing: the platform judged at its source, the floor of the project said outweighing.
#[test]
fn a_clear_of_a_platform_that_does_not_hold_says_nothing() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    warned(
        &mut host,
        PlatformCreateCommand::NAME,
        r#"{"platform":"far","conditions":[{"fact":"os","equals":"haiku"}]}"#,
    );
    warned(
        &mut host,
        PlatformSetCommand::NAME,
        r#"{"platform":"far","name":"floor.least","value":"7"}"#,
    );
    assert_eq!(project_set(&mut host, "floor.least", "6"), (false, true));
    assert_eq!(
        warned(
            &mut host,
            PlatformClearCommand::NAME,
            r#"{"platform":"far","names":["floor.least"]}"#
        ),
        (false, false)
    );
    Ok(())
}

/// A write of a platform is placed as its platform stands when the write ends, never as it
/// stood when it was called: a platform that comes to apply meanwhile is judged at its rank.
/// Fault seen failing: the platform, not applying at the call, placed nothing, and the value
/// written, masked by the platform above it, was said to be nothing.
#[test]
fn a_platform_write_is_placed_as_its_platform_stands_when_it_ends() -> Outcome {
    let mut host = Host::new(Start {
        project: Some(FLOORED),
        floored: true,
        ..Start::default()
    });
    // `nearer` holds on any machine.
    for (platform, conditions) in [
        ("near", r#"[{"fact":"os","equals":"haiku"}]"#),
        ("nearer", "[]"),
    ] {
        let created = host.run(
            PlatformCreateCommand::NAME,
            &format!(r#"{{"platform":"{platform}","conditions":{conditions}}}"#),
        );
        assert_eq!(created.status, Status::Done, "{created:?}");
    }
    let order = host.run(OrderSetCommand::NAME, r#"{"order":["near","nearer"]}"#);
    assert_eq!(order.status, Status::Done, "{order:?}");
    let simulated = host.run(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"os","value":"macos"}]}"#,
    );
    assert_eq!(simulated.status, Status::Done, "{simulated:?}");
    let set = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"nearer","name":"floor.least","value":"6"}"#,
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    // `near` applies on no machine of this kind when the write is called, and on this one
    // when it ends: both apply then, `nearer` above it.
    let write = host.call(
        PlatformSetCommand::NAME,
        r#"{"platform":"near","name":"floor.least","value":"7"}"#,
    );
    let both = host.call(
        FactSimulateCommand::NAME,
        r#"{"facts":[{"name":"os","value":"haiku"}]}"#,
    );
    let written = host.settled(write);
    let simulated = host.settled(both);
    assert_eq!(simulated.status, Status::Done, "{simulated:?}");
    assert_eq!(written.status, Status::Done, "{written:?}");
    assert!(
        written.warnings.codes().contains(&codes::warnings::MASKED),
        "{written:?}"
    );
    Ok(())
}

/// The answer of `setting.get_schema`, its full form.
fn schema_read(host: &mut Host) -> Outcome<(String, serde_json::Value)> {
    let answer = host.run("setting.get_schema", r#"{"format":"full"}"#);
    let read = answer
        .result_as::<t3dd_settings::commands::forms::SchemaResult>()
        .ok_or("the schema")?;
    Ok((
        read.fingerprint.clone(),
        serde_json::from_str(&read.schema)?,
    ))
}

/// The schema holds no live value: it admits every text the cap can be raised to, and names the
/// setting of the cap; the registry refuses what is past the cap in force, and says it. A cap
/// raised makes no schema again: the value it now admits was valid already. Fault seen failing:
/// the schema bounded by the cap of the freeze refused a value the registry admits.
#[test]
fn the_schema_admits_what_a_raised_cap_admits() -> Outcome {
    use t3dd_settings::RegistrySettings;
    use t3dd_settings::commands::SettingsCatalog;

    let mut host = project_host(
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.max_text_bytes\" = 16\n",
    );
    let (first, schema) = schema_read(&mut host)?;
    let validator = jsonschema::validator_for(&schema)?;
    let long = "a title longer than sixteen bytes";
    let file = json!({"format": "t3dd.settings.v1", "values": {"calls.title": long}});
    assert!(validator.is_valid(&file));
    let definition = &schema["$defs"]["calls.title"];
    let cap = RegistrySettings::MAX_TEXT_BYTES_NAME;
    assert_eq!(definition["x-t3dd-capped-by"], cap, "{definition}");
    // Past the cap in force: refused by the registry, which names the cap and its setting.
    let set = json!({"name": "calls.title", "value": long}).to_string();
    let refused = host.run(SetCommand::NAME, &set);
    let error = refused.error.as_ref().ok_or("a refusal")?;
    assert_eq!(error.code(), codes::TEXT_TOO_LONG, "{error:?}");
    let said = format!("{error:?}");
    assert!(
        said.contains("past 16 bytes") && said.contains(cap),
        "{said}"
    );
    // The cap raised: the same value is admitted, the schema is the same, made once.
    project_set(&mut host, cap, "4096");
    let admitted = host.run(SetCommand::NAME, &set);
    assert_eq!(admitted.status, Status::Done, "{admitted:?}");
    assert_eq!(schema_read(&mut host)?, (first, schema.clone()));
    let builds = t3dd_command::published::<SettingsCatalog>(&host.commands)
        .map(SettingsCatalog::schema_builds);
    assert_eq!(builds, Some(1));
    // The description of a setting says its schema as the whole does.
    for name in ["calls.title", "calls.quality", cap] {
        let described = host.run("setting.describe", &format!(r#"{{"name":"{name}"}}"#));
        let described = described
            .result_as::<t3dd_settings::commands::forms::Description>()
            .ok_or("the description")?;
        let described: serde_json::Value = serde_json::from_str(&described.schema)?;
        assert_eq!(described, schema["$defs"][name], "{name}");
    }
    Ok(())
}

/// What an edit of the profile `high` of the project does, refused, and what an edit of another
/// file of the shape brings in after it.
fn refused_then_another(refuse: impl FnOnce(&mut Host) -> t3dd_command::Envelope) -> Outcome {
    let mut host = shaped();
    let chosen = host.run(SetCommand::NAME, r#"{"name":"calls.tier","value":"high"}"#);
    assert_eq!(chosen.status, Status::Done, "{chosen:?}");
    let before = value(&mut host, "calls.quality")?;
    let refused = refuse(&mut host);
    assert_ne!(refused.status, Status::Done, "{refused:?}");
    assert_eq!(value(&mut host, "calls.quality")?, before);
    // A limit is of the shape of the files: its edit compiles the profiles of every file again.
    let other = host.run(
        PlatformSetCommand::NAME,
        r#"{"platform":"small","name":"calls.count","limit":{"max":"9"}}"#,
    );
    assert_eq!(other.status, Status::Done, "{other:?}");
    assert_eq!(
        value(&mut host, "calls.quality")?,
        before,
        "a text refused came in"
    );
    Ok(())
}

/// The edit refused by [`refused_then_another`].
const QUALITY_EDIT: &str =
    r#"{"selector":"calls.tier","profile":"high","values":[{"name":"calls.quality","value":"2"}]}"#;

/// A text refused by a conflict never comes in by the edit of another file. Fault seen failing:
/// the compiler of the profiles had taken the text in before it was written, and the next edit
/// of a file brought its values into the registry.
#[test]
fn a_text_refused_by_a_conflict_never_comes_in_with_another_file() -> Outcome {
    let path = project_path(PROJECT_FILE);
    let mut conflicts = 0;
    for rounds in 0.. {
        // The last moment a text written by hand is seen: the copy not kept yet.
        let mut probe = shaped();
        let copies = probe.kept_copies();
        let answer = overtaken(&mut probe, rounds, &path)?;
        if probe.kept_copies() > copies && answer.is_none() {
            break;
        }
        if answer.is_some_and(|answer| answer.status != Status::Done) {
            conflicts += 1;
            refused_then_another(|host| match overtaken(host, rounds, &path) {
                Ok(Some(answer)) => answer,
                other => panic!("the same moment, the same answer: {other:?}"),
            })?;
        }
    }
    assert!(conflicts > 0);
    Ok(())
}

/// Edits the profile `high`, `path` being written by another program after `rounds` rounds of the
/// storage; none when the copy of the write was kept before.
fn overtaken(
    host: &mut Host,
    rounds: usize,
    path: &t3dd_command::StoragePath,
) -> Outcome<Option<t3dd_command::Envelope>> {
    let copies = host.kept_copies();
    host.storage.answer_later(true);
    let t3dd_command::CallTicket::Queued(invocation) =
        host.call(ProfileSetCommand::NAME, QUALITY_EDIT)
    else {
        return Err("a write of a file is never answered at once".into());
    };
    for _ in 0..rounds {
        host.lot();
        host.storage.release();
        host.commands.service_storage();
        host.run_jobs();
    }
    let seen = host.kept_copies() == copies;
    if seen {
        host.put(path, &format!("{SHAPED}# by hand\n"));
    }
    host.settle();
    host.storage.answer_later(false);
    let answer = host.answer(invocation);
    Ok(seen.then_some(answer))
}

/// The same with a disk that fails: the text refused never comes in later.
#[test]
fn a_text_the_disk_refused_never_comes_in_with_another_file() -> Outcome {
    refused_then_another(|host| {
        let path = project_path(PROJECT_FILE);
        host.storage.fail_writes_after(1);
        // The one write left: a file of no interest.
        host.put(&project_path("settings/notes.txt"), "notes");
        let answer = host.run(ProfileSetCommand::NAME, QUALITY_EDIT);
        host.storage.fail_writes_after(0);
        assert_eq!(host.file(&path).as_deref(), Some(SHAPED));
        answer
    })
}

/// The disk refuses the removal of the file of a platform: the file of the project, written
/// before by the same call, goes back too, and still lists the platform. Fault seen failing: the
/// platform was out of the order, its file still there.
#[test]
fn a_removal_the_disk_refuses_leaves_the_project_as_it_was() {
    let path = project_path(crate::host::settings_file!(platform "small"));
    let mut host = shaped();
    let project = host.file(&project_path(PROJECT_FILE));
    host.storage.fail_removes_ending(Some(path.file_name()));
    let answer = host.run(
        t3dd_settings::commands::commands::PlatformRemoveCommand::NAME,
        r#"{"platform":"small"}"#,
    );
    host.storage.fail_removes_ending(None);
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    assert_eq!(host.file(&path).as_deref(), Some(SMALL));
    assert_eq!(host.file(&project_path(PROJECT_FILE)), project);
}

/// The folder of a platform cannot be synced once its file is removed: the file comes back with
/// the order that lists it, and nothing of the call holds. Fault seen failing: the project still
/// listed the platform, its file gone, and the answer did not name the kept copy.
#[test]
fn a_platform_whose_folder_is_not_synced_comes_back_whole() {
    let path = project_path(crate::host::settings_file!(platform "small"));
    let mut host = shaped();
    let project = host.file(&project_path(PROJECT_FILE));
    host.storage.fail_folder_sync(Some(path.folder()));
    let answer = host.run(
        t3dd_settings::commands::commands::PlatformRemoveCommand::NAME,
        r#"{"platform":"small"}"#,
    );
    host.storage.fail_folder_sync(None);
    assert_eq!(answer.status, Status::Failed, "{answer:?}");
    assert_eq!(host.file(&path).as_deref(), Some(SMALL));
    assert_eq!(host.file(&project_path(PROJECT_FILE)), project);
}

/// A file the registry reads is known under another case where the disk ignores it: read again or
/// migrated, it is taken in, and the answer names it as the registry does. Where the disk tells
/// the cases apart, the path names no file. Fault seen failing: `setting.file.reload` answered
/// `command.not_found` on every disk.
#[test]
fn a_known_file_is_known_under_another_case() -> Outcome {
    let known = project_path(PROJECT_FILE);
    let path = json!({ "path": known.to_text().replace("project.toml", "PROJECT.toml") });
    for name in [FileReloadCommand::NAME, FileMigrateCommand::NAME] {
        let mut host = Host::new(Start {
            project: Some(crate::surface::PROJECT),
            ..Start::default()
        });
        host.put(&known, &crate::surface::PROJECT.replace('7', "9"));
        let apart = host.run(name, &path.to_string());
        assert_eq!(
            apart.error.as_ref().map(|error| error.code()),
            Some(t3dd_command::codes::NOT_FOUND),
            "{name}: {apart:?}"
        );
        assert_eq!(value(&mut host, "calls.count")?, "7", "{name}");
        host.storage.ignore_case(true);
        let same = host.run(name, &path.to_string());
        assert_eq!(same.status, Status::Done, "{name}: {same:?}");
        assert_eq!(value(&mut host, "calls.count")?, "9", "{name}");
    }
    Ok(())
}

/// A known file checked or compared under another case is read as its own source, under the path
/// the registry knows, its storage answering at once or later. Fault seen failing: the files were
/// read as the session, and the sections and the values of their kind refused.
#[test]
fn a_known_file_under_another_case_is_read_as_its_source() -> Outcome {
    for later in [false, true] {
        for known in [
            crate::host::project_file_text(),
            crate::host::file_text(crate::host::settings_file!(platform "small")),
            crate::host::file_text(crate::host::settings_file!(profiles "tier")),
        ] {
            let mut host = shaped();
            host.storage.ignore_case(true);
            let path = known.replace("settings/", "SETTINGS/");
            let id = StoragePath::parse(&known).ok_or("a path")?;
            // The storage in memory holds one text per spelling: the same under both, as a disk
            // that ignores the case gives it.
            let text = host.file(&id).ok_or("the text")?;
            host.put(&StoragePath::parse(&path).ok_or("a path")?, &text);
            let run = |host: &mut Host, name: &str, args: &str| {
                if later {
                    host.run_later(name, args)
                } else {
                    host.run(name, args)
                }
            };
            let check = run(
                &mut host,
                FileCheckCommand::NAME,
                &crate::host::path_args(&path),
            );
            assert_eq!(check.status, Status::Done, "{check:?}");
            let findings = &check
                .result_as::<CheckResult>()
                .ok_or("the findings")?
                .findings;
            assert!(findings.is_empty(), "{path}: {findings:?}");
            let diff = run(
                &mut host,
                DiffCommand::NAME,
                &format!(r#"{{"a":{{"file":"{path}"}},"b":{{"file":"{known}"}}}}"#),
            );
            let diff = diff.result_as::<DiffResult>().ok_or("the differences")?;
            assert!(diff.refused.is_empty(), "{path}: {:?}", diff.refused);
            assert!(
                diff.differences.is_empty(),
                "{path}: {:?}",
                diff.differences
            );
            // A finding names the file as the registry does.
            host.put(&id, "format = ");
            let check = run(
                &mut host,
                FileCheckCommand::NAME,
                &crate::host::path_args(&path),
            );
            let check = check.result_as::<CheckResult>().ok_or("the findings")?;
            let named: Vec<&str> = check
                .findings
                .iter()
                .map(|finding| finding.file.as_str())
                .collect();
            assert!(
                !named.is_empty() && named.iter().all(|file| *file == known),
                "{known}: {named:?}"
            );
        }
    }
    Ok(())
}

/// A profile written in a file the registry reads, named under another case, goes into that file
/// where the disk ignores the case: the file never becomes a second source. Where the disk tells
/// the cases apart, it is a new file. Fault seen failing: a second file of profiles was read.
#[test]
fn a_profile_written_under_another_case_goes_into_the_file_known() -> Outcome {
    let known = project_path(crate::host::settings_file!(profiles "tier"));
    let other = StoragePath::parse(&known.to_text().replace("tier", "TIER")).ok_or("a path")?;
    // A profile made, and a profile of the engine replaced in the project.
    for (name, profile) in [
        (ProfileCreateCommand::NAME, "top"),
        (ProfileSetCommand::NAME, "ultra"),
    ] {
        for (ignored, later) in [(false, false), (true, false), (true, true)] {
            let mut host = shaped();
            host.storage.ignore_case(ignored);
            let args = json!({
                "selector": "calls.tier",
                "profile": profile,
                "file": other.to_text(),
                "values": [{"name": "calls.detail", "value": "7"}],
            })
            .to_string();
            let answer = if later {
                host.run_later(name, &args)
            } else {
                host.run(name, &args)
            };
            assert_eq!(answer.status, Status::Done, "{name}: {answer:?}");
            let table = format!(".{profile}]");
            let holds = |host: &Host, path: &StoragePath| {
                host.file(path).is_some_and(|text| text.contains(&table))
            };
            assert_eq!(holds(&host, &known), ignored, "{name}");
            assert_eq!(host.file(&other).is_some(), !ignored, "{name}");
        }
    }
    Ok(())
}

/// Another program writes the file of a platform while it is removed: its text stays, with the
/// order that lists the platform, under `command.conflict`; or it was read, and goes with its
/// copy kept. Fault seen failing: the text was removed, and the answer was `Done`.
#[test]
fn a_platform_file_written_meanwhile_is_not_removed() {
    let path = project_path(crate::host::settings_file!(platform "small"));
    let by_hand = format!("{SMALL}# by hand\n");
    let mut refused = 0;
    for rounds in 0.. {
        let mut host = shaped();
        let project = host.file(&project_path(PROJECT_FILE));
        let copies = host.kept_copies();
        host.storage.answer_later(true);
        let t3dd_command::CallTicket::Queued(invocation) = host.call(
            t3dd_settings::commands::commands::PlatformRemoveCommand::NAME,
            r#"{"platform":"small"}"#,
        ) else {
            panic!("a removal of a file is never answered at once");
        };
        for _ in 0..rounds {
            host.lot();
            host.storage.release();
            host.commands.service_storage();
            host.run_jobs();
        }
        // The copy of the file of the project, then that of the platform.
        if host.kept_copies() > copies + 1 {
            break;
        }
        host.put(&path, &by_hand);
        host.settle();
        let answer = host.answer(invocation);
        if answer.status == Status::Done {
            assert_eq!(host.file(&path), None, "{rounds}");
            continue;
        }
        refused += 1;
        assert_eq!(
            answer.error.as_ref().map(|error| error.code()),
            Some(t3dd_command::codes::CONFLICT),
            "{rounds}: {answer:?}"
        );
        assert_eq!(
            host.file(&path).as_deref(),
            Some(by_hand.as_str()),
            "{rounds}"
        );
        assert_eq!(host.file(&project_path(PROJECT_FILE)), project, "{rounds}");
    }
    assert!(refused > 0);
}
