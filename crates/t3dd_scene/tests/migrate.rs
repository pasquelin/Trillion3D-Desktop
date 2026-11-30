//! The tests of versions and migration (docs/design/scene.md §3.5, §3.22.6, §12,
//! « migration », lot scene-L1): every step with its example, the whole chain replayed, a
//! block more recent than the code kept, a format more recent refused, the former names of
//! types, fields and variants, a step of an object, the golden files of scenes and of game
//! saves opened by the current code, a save newer than the game refused.

#![cfg(feature = "engine")]

mod common;

use t3dd_base::StableId;
use t3dd_ecs::FrozenTypes;
use t3dd_scene::document::{Document, DocumentLimits, DocumentRead, DocumentWriter, Replaced};
use t3dd_scene::format::syntax::DocumentFormat;
use t3dd_scene::format::{KeptReason, ReadReport, RecordReader, SceneError, codes};
use t3dd_scene::migrate::{
    BlockValue, FixtureProblem, MigrationError, MigrationRegistry, MigrationStep, ObjectValue,
    StepAction, ValueOp,
};

use common::types::{
    Body, Crate, EffectInstance, Kind, Lamp, LampMode, Placement, SECOND_OBJECT, STEPS, Surface,
    migrations, one_object, read, read_with, types,
};

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The problems the check of the examples of `steps` finds, in the order of the steps.
fn fixture_problems(
    steps: &'static [MigrationStep],
) -> Result<Vec<FixtureProblem>, MigrationError> {
    let mut registry = MigrationRegistry::new();
    registry.declare(steps)?;
    let mut failures = Vec::new();
    registry.check_fixtures(&mut failures);
    Ok(failures.iter().map(|failure| failure.problem).collect())
}

#[test]
fn every_migration_step_has_a_fixture() -> Outcome {
    assert_eq!(migrations()?.steps().len(), STEPS.len());
    assert_eq!(fixture_problems(STEPS)?, Vec::new());
    // A step without its example, and one whose example is wrong, fail the check.
    static WRONG: &[MigrationStep] = &[
        MigrationStep {
            type_name: "test.other",
            from: 1,
            to: 2,
            summary: "no example",
            action: StepAction::Ops(&[ValueOp::RenameField { from: "a", to: "b" }]),
            fixture: ("", ""),
        },
        MigrationStep {
            type_name: "test.other",
            from: 2,
            to: 3,
            summary: "an example that does not hold",
            action: StepAction::Ops(&[ValueOp::ScaleNumber {
                field: "b",
                factor: 2.0,
            }]),
            fixture: ("b = 1.0", "b = 3.0"),
        },
    ];
    assert_eq!(
        fixture_problems(WRONG)?,
        vec![FixtureProblem::Missing, FixtureProblem::Mismatch]
    );
    Ok(())
}

#[test]
fn a_scaled_integer_stays_an_integer_and_a_field_renamed_to_itself_stays() -> Outcome {
    static STEPS_OF_OTHER: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.other": 1 => 2, "doubles a count",
            ops: [ScaleNumber { field: "n", factor: 2.0 }],
            fixture: ("n = 3", "n = 6");
        "test.other": 2 => 3, "halves a count: 3 has no half",
            ops: [ScaleNumber { field: "n", factor: 0.5 }],
            fixture: ("n = 3", "n = 1");
        "test.other": 3 => 4, "a field renamed to its own name",
            ops: [RenameField { from: "n", to: "n" }],
            fixture: ("n = 1", "n = 1");
    };
    assert_eq!(
        fixture_problems(STEPS_OF_OTHER)?,
        vec![
            // The example of the second step: 3 has no half. The chain from the first
            // example halves 6, and keeps the count an integer.
            FixtureProblem::Failed(MigrationError::NotAnInteger),
        ]
    );
    Ok(())
}

/// A step of an object that needs the block `test.y` beside its own.
fn needs_its_neighbour(object: &mut ObjectValue<'_>) -> Result<(), MigrationError> {
    object
        .block("test.y")
        .map(drop)
        .ok_or(MigrationError::BlockMissing)
}

#[test]
fn the_chain_of_an_example_stops_at_a_step_of_an_object() -> Outcome {
    static CHAIN: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.x": 1 => 2, "a renamed",
            ops: [RenameField { from: "a", to: "b" }],
            fixture: ("a = 1", "b = 1");
        "test.x": 2 => 3, "needs the block beside it",
            object: needs_its_neighbour,
            fixture: (
                "[\"test.x@2\"]\nb = 1\n[\"test.y@1\"]\nc = 1",
                "[\"test.x@3\"]\nb = 1\n[\"test.y@1\"]\nc = 1",
            );
        "test.z": 1 => 2, "nothing, then a gap",
            ops: [RenameField { from: "a", to: "a" }],
            fixture: ("a = 1", "a = 1");
        "test.z": 3 => 4, "nothing, after the gap",
            ops: [RenameField { from: "a", to: "a" }],
            fixture: ("a = 1", "a = 1");
    };
    assert_eq!(
        fixture_problems(CHAIN)?,
        vec![FixtureProblem::Failed(MigrationError::ChainMissing)],
        "only the gap is a failure, said as a missing chain"
    );
    Ok(())
}

#[test]
fn a_declaration_that_skips_a_version_or_repeats_one_is_refused() -> Outcome {
    static SKIPS: &[MigrationStep] = &[MigrationStep {
        type_name: "test.other",
        from: 1,
        to: 3,
        summary: "skips",
        action: StepAction::Ops(&[]),
        fixture: ("a = 1", "a = 1"),
    }];
    let mut registry = MigrationRegistry::new();
    assert_eq!(registry.declare(SKIPS), Err(MigrationError::NotNextVersion));
    registry.declare(STEPS)?;
    assert_eq!(registry.declare(STEPS), Err(MigrationError::DeclaredTwice));
    assert_eq!(registry.steps().len(), STEPS.len());
    Ok(())
}

#[test]
fn the_whole_chain_is_replayed() -> Outcome {
    let registry = migrations()?;
    assert_eq!(registry.chain("test.lamp", 1, 3).map(<[_]>::len), Some(2));
    assert!(registry.chain("test.lamp", 0, 3).is_none());
    let (records, report) = read(&one_object(
        "\n[object.\"test.lamp@1\"]\npower = 0.25\nmode = \"on\"\nlegacy = 7\n",
    ))?;
    assert_eq!(
        records.all::<Lamp>(),
        vec![Lamp {
            power: 25.0,
            mode: LampMode::Steady
        }]
    );
    assert_eq!(report.migrated, 1);
    assert_eq!(
        records.unknown,
        vec![("#".to_owned(), "legacy".to_owned(), "7".to_owned())],
        "a field set aside is kept as unknown"
    );
    assert!(records.kept.is_empty());
    assert!(records.filled.is_empty());
    assert!(records.comments.is_empty());
    assert_eq!(records.ended, 1);
    Ok(())
}

/// Sets aside the field `legacy` of the capsule inside the kind of a crate.
fn legacy_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut kind) = block.table("kind")
        && let Some(mut capsule) = kind.table("capsule")
    {
        capsule.set_aside("legacy");
    }
    Ok(())
}

#[test]
fn a_field_set_aside_inside_a_table_keeps_its_path() -> Outcome {
    static ASIDE: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "the capsule loses its legacy field",
            run: legacy_aside,
            fixture: (
                "kind = { capsule = { radius = 0.5, height = 1.0, legacy = 1 } }",
                "kind = { capsule = { radius = 0.5, height = 1.0 } }",
            );
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(ASIDE)?;
    let (records, _) = read_with(
        &one_object(
            "\n[object.\"test.crate@1\"]\nlabel = \"x\"\nkind = { capsule = { radius = 0.5, height = 1.0, legacy = 7 } }\n",
        ),
        &registry,
    )?;
    // At its path, the capsule of the kind (`#2/2`), never at the root of the block.
    assert_eq!(
        records.unknown,
        vec![("#2/2".to_owned(), "legacy".to_owned(), "7".to_owned())]
    );
    assert_eq!(records.all::<Crate>().len(), 1);
    Ok(())
}

#[test]
fn a_value_a_step_writes_is_said_at_its_block() -> Outcome {
    static HEAVY: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.crate": 1 => 2, "a mass written as a word",
            ops: [AddField { name: "mass", value: "\"heavy\"" }],
            fixture: ("label = \"a\"", "label = \"a\"\nmass = \"heavy\"");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(HEAVY)?;
    let (records, report) = read_with(
        &one_object("\n[object.\"test.crate@1\"]\nlabel = \"x\"\n"),
        &registry,
    )?;
    assert_eq!(records.kept.len(), 1);
    let lines: Vec<u32> = report
        .remarks
        .of(codes::VALUE_INVALID)
        .map(|remark| remark.spot.line)
        .collect();
    assert_eq!(
        lines,
        vec![6],
        "the line of the block, not of the value of the step"
    );
    Ok(())
}

/// Reads `text` into `document` with `types`, the steps of `migrations` and the bounds of the
/// declared defaults; what the reading met goes to `report`.
fn read_document(
    document: &mut Document,
    text: &str,
    types: &FrozenTypes,
    migrations: &MigrationRegistry,
    report: &mut ReadReport,
) -> Result<DocumentFormat, SceneError> {
    let context = DocumentRead {
        types,
        migrations,
        limits: DocumentLimits::default(),
    };
    document.read(text, &context, &mut RecordReader::new(), report)
}

/// The remarks of `code` in `report`: the subject of each and its line.
fn said_at(report: &ReadReport, code: t3dd_base::ErrorCode) -> Vec<(&str, u32)> {
    report
        .remarks
        .of(code)
        .map(|remark| (report.remarks.subject(remark), remark.spot.line))
        .collect()
}

#[test]
fn newer_block_opens_rest() -> Outcome {
    let newer = "[object.\"test.crate@3\"]\nlabel = \"from a newer engine\"\nvolume = 2.0";
    let text = format!(
        "{}\n[object.\"test.placement@1\"]\nposition = [1.0, 2.0, 3.0]\nrotation = [0.0, 0.0, 0.0, 1.0]\nscale = [1.0, 1.0, 1.0]\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\n\n[object.\"test.crate@2\"]\nlabel = \"current\"\nmass = 1.0\nkind = \"fixed\"\ntags = []\ncount = 1\n",
        one_object(&format!("\n{newer}\n"))
    );
    let (records, report) = read(&text)?;
    // The block is kept as it is, and named with its line.
    assert_eq!(
        records.kept,
        vec![(
            KeptReason::TooNew,
            "test.crate".to_owned(),
            newer.to_owned()
        )]
    );
    assert_eq!(
        said_at(&report, codes::TYPE_VERSION_TOO_NEW),
        vec![("test.crate", 6)]
    );
    // The rest opens: the other block of the object, and the other object.
    assert_eq!(records.all::<Placement>().len(), 1);
    let labels: Vec<String> = records
        .all::<Crate>()
        .into_iter()
        .map(|value| value.label)
        .collect();
    assert_eq!(labels, vec!["current".to_owned()]);
    // The document the editor opens says it too.
    let types = types()?;
    let mut document = Document::new();
    let mut report = ReadReport::new();
    read_document(&mut document, &text, &types, &migrations()?, &mut report)?;
    assert_eq!(
        said_at(&report, codes::TYPE_VERSION_TOO_NEW),
        vec![("test.crate", 6)]
    );
    // The object that holds the block is edited: the block kept is written back as it is, and
    // the file changes by the edit alone.
    let holder = document
        .find(StableId::parse("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object of the block kept")?;
    let moved = Placement {
        position: [4.0, 5.0, 6.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    document.set_component(holder, &types, &moved, &mut Replaced::default())?;
    let mut written = String::new();
    DocumentWriter::new().write_text(&document, &mut written)?;
    assert_eq!(
        written,
        text.replace("position = [1.0, 2.0, 3.0]", "position = [4.0, 5.0, 6.0]")
    );
    Ok(())
}

#[test]
fn a_block_without_its_migration_is_kept() -> Outcome {
    let older = "[object.\"test.crate@0\"]\nweight = 1.0";
    let (records, report) = read(&one_object(&format!("\n{older}\n")))?;
    assert_eq!(
        records.kept,
        vec![(
            KeptReason::MigrationMissing,
            "test.crate".to_owned(),
            older.to_owned()
        )]
    );
    let missing: Vec<_> = report.remarks.of(codes::MIGRATION_MISSING).collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing.first().map(|remark| remark.spot.line), Some(6));
    Ok(())
}

#[test]
fn a_failed_migration_is_kept_as_such_and_said_once() -> Outcome {
    // Read in one pass, then through the tree (a second object in the block takes it there).
    for extra in ["", SECOND_OBJECT] {
        let (records, report) = read(&one_object(&format!(
            "\n[object.\"test.lamp@2\"]\npower = \"bright\"\nmode = \"steady\"\n{extra}"
        )))?;
        let reasons: Vec<KeptReason> = records.kept.iter().map(|kept| kept.0).collect();
        assert_eq!(reasons, vec![KeptReason::MigrationFailed], "{extra}");
        let failed: Vec<&str> = report
            .remarks
            .of(t3dd_scene::migrate::codes::MIGRATION_FAILED)
            .map(|remark| report.remarks.subject(remark))
            .collect();
        assert_eq!(failed, vec!["a lamp with its power"], "{extra}");
        assert_eq!(report.remarks.list().len(), 1, "{extra}");
    }
    Ok(())
}

#[test]
fn a_second_block_of_the_same_type_is_kept() -> Outcome {
    let second = "[object.\"test.crate@2\"]\nlabel = \"under the current name\"";
    let (records, report) = read(&one_object(&format!(
        "\n[object.\"test.box@2\"]\nlabel = \"under the former name\"\n\n{second}\n"
    )))?;
    let labels: Vec<String> = records
        .all::<Crate>()
        .into_iter()
        .map(|found| found.label)
        .collect();
    assert_eq!(labels, vec!["under the former name".to_owned()]);
    let kept: Vec<(KeptReason, &str)> = records
        .kept
        .iter()
        .map(|(reason, name, _)| (*reason, name.as_str()))
        .collect();
    assert_eq!(kept, vec![(KeptReason::ParseFailed, "test.crate")]);
    assert_eq!(report.remarks.of(codes::PARSE_FAILED).count(), 1);
    Ok(())
}

#[test]
fn a_second_block_of_the_same_type_is_never_migrated() -> Outcome {
    // The current version then an old one; the current version under the former name, then
    // an old one under the current name.
    for first in ["test.crate@2", "test.box@2"] {
        let second = "[object.\"test.crate@1\"]\nweight = 3000.0";
        let (records, report) = read(&one_object(&format!(
            "\n[object.\"{first}\"]\nlabel = \"first\"\n\n{second}\n"
        )))?;
        let labels: Vec<String> = records
            .all::<Crate>()
            .into_iter()
            .map(|found| found.label)
            .collect();
        assert_eq!(labels, vec!["first".to_owned()], "{first}");
        assert_eq!(
            records.kept,
            vec![(
                KeptReason::ParseFailed,
                "test.crate".to_owned(),
                second.to_owned()
            )],
            "{first}: kept at its own version, as written"
        );
        assert_eq!(report.migrated, 0, "{first}");
    }
    Ok(())
}

#[test]
fn comments_go_to_the_same_place_on_both_readings() -> Outcome {
    let block = "\n[object.\"test.crate@2\"] # the block\n# before the label\nlabel = \"x\" # the label\ntags = [\n  \"a\", # first tag\n  # inside the tags\n  \"b\",\n] # after the tags\nmass = 1.0\n";
    let mut given = Vec::new();
    // Read directly, then through the tree.
    for extra in ["", SECOND_OBJECT] {
        let (records, _) = read(&one_object(&format!("{block}{extra}")))?;
        assert_eq!(records.all::<Crate>().len(), 1, "{extra}");
        given.push(records.comments);
    }
    let field = |name: &str| Some(name.to_owned());
    let expected = vec![
        (None, true, "# the block".to_owned()),
        (field("label"), false, "# before the label".to_owned()),
        (field("label"), true, "# the label".to_owned()),
        (field("tags"), true, "# first tag".to_owned()),
        (field("mass"), false, "# inside the tags".to_owned()),
        (field("mass"), false, "# after the tags".to_owned()),
    ];
    assert_eq!(given, vec![expected.clone(), expected]);
    Ok(())
}

/// A step of an object that brings a lamp of version 1 along.
fn adds_an_old_lamp(object: &mut ObjectValue<'_>) -> Result<(), MigrationError> {
    object.add_block("test.lamp", 1).set_number("power", 0.5);
    Ok(())
}

#[test]
fn a_block_a_step_adds_at_an_old_version_is_kept() -> Outcome {
    static ADDS: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.surface": 0 => 1, "a lamp of version 1 comes with the surface",
            object: adds_an_old_lamp,
            fixture: (
                "[\"test.surface@0\"]\nfriction = 0.5",
                "[\"test.surface@1\"]\nfriction = 0.5\n[\"test.lamp@1\"]\npower = 0.5",
            );
    };
    let mut registry = migrations()?;
    registry.declare(ADDS)?;
    let (records, report) = read_with(
        &one_object("\n[object.\"test.surface@0\"]\nfriction = 0.5\n"),
        &registry,
    )?;
    assert_eq!(records.all::<Surface>(), vec![Surface { friction: 0.5 }]);
    let kept: Vec<(KeptReason, &str)> = records
        .kept
        .iter()
        .map(|(reason, name, _)| (*reason, name.as_str()))
        .collect();
    assert_eq!(kept, vec![(KeptReason::MigrationMissing, "test.lamp")]);
    assert_eq!(report.remarks.of(codes::MIGRATION_MISSING).count(), 1);
    Ok(())
}

#[test]
fn format_too_new_is_refused_cleanly() -> Outcome {
    let newer =
        "format = \"t3dd.scene.v2\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n";
    let refused = read(newer);
    let error = refused
        .err()
        .and_then(|error| error.downcast::<SceneError>().ok())
        .ok_or("a refusal of the reading")?;
    assert_eq!(*error, SceneError::FormatTooNew { read: 2, engine: 1 });
    // A message, with its code and both versions.
    let message = error.to_string();
    assert!(message.starts_with("scene.format_too_new: "), "{message}");
    assert!(
        message.contains("version 2") && message.contains("up to version 1"),
        "{message}"
    );
    // Nothing opened halfway: the document stays empty, with nothing to write back.
    let mut document = Document::new();
    let opened = read_document(
        &mut document,
        newer,
        &types()?,
        &migrations()?,
        &mut ReadReport::new(),
    );
    assert_eq!(opened, Err(SceneError::FormatTooNew { read: 2, engine: 1 }));
    assert!(document.is_empty());
    Ok(())
}

#[test]
fn former_names_of_types_fields_and_variants_are_read() -> Outcome {
    let (records, report) = read(&one_object(
        "\n[object.\"test.box@2\"]\ntitle = \"An old name\"\nmass = 1.5\nkind = \"moving\"\ntags = []\ncount = 1\n",
    ))?;
    assert_eq!(
        records.all::<Crate>(),
        vec![Crate {
            label: "An old name".to_owned(),
            mass: 1.5,
            kind: Kind::Dynamic,
            tags: Vec::new(),
            count: 1,
            target: None,
            note: None,
        }]
    );
    assert_eq!(report.renamed, 1);
    assert!(records.kept.is_empty());
    Ok(())
}

#[test]
fn a_step_of_an_object_splits_a_component() -> Outcome {
    let (records, report) = read(&one_object(
        "\n[object.\"test.body@1\"]\nmass = 3.0\nfriction = 0.75\n",
    ))?;
    assert_eq!(records.all::<Body>(), vec![Body { mass: 3.0 }]);
    assert_eq!(records.all::<Surface>(), vec![Surface { friction: 0.75 }]);
    assert!(records.kept.is_empty(), "{:?}", records.kept);
    assert!(report.migrated >= 1);
    Ok(())
}

#[test]
fn golden_files_open_current() -> Outcome {
    let files = common::golden("v1")?;
    assert!(!files.is_empty());
    for (path, text) in files {
        let (records, report) = read(&text)?;
        assert!(
            records.kept.is_empty(),
            "{}: {:?}",
            path.display(),
            records.kept
        );
        assert!(report.remarks.is_empty(), "{}", path.display());
        assert!(!records.objects.is_empty(), "{}", path.display());
        assert_eq!(
            records.ended,
            u32::try_from(records.objects.len())?,
            "{}",
            path.display()
        );
    }
    Ok(())
}

#[test]
fn the_golden_warehouse_reads_its_values() -> Outcome {
    let files = common::golden("v1")?;
    let (_, text) = files
        .iter()
        .find(|(path, _)| path.ends_with("warehouse.scene.toml"))
        .ok_or("the warehouse")?;
    let (records, report) = read(text)?;
    assert_eq!(records.objects.len(), 3);
    assert_eq!(report.migrated, 1, "the crate of version 1");
    let crates = records.all::<Crate>();
    assert_eq!(
        crates.first(),
        Some(&Crate {
            label: "Old crate".to_owned(),
            mass: 2.0,
            kind: Kind::Dynamic,
            tags: vec!["wood".to_owned(), "heavy".to_owned()],
            count: 3,
            target: None,
            note: None,
        })
    );
    assert_eq!(crates.get(1).map(|found| found.count), Some(u64::MAX));
    assert_eq!(records.all::<Placement>().len(), 2);
    Ok(())
}

#[test]
fn save_golden_files_open_current() -> Outcome {
    let files = common::golden("save/v1")?;
    assert!(!files.is_empty());
    for (path, text) in files {
        let (records, report) = read(&text)?;
        assert!(
            records.kept.is_empty(),
            "{}: {:?}",
            path.display(),
            records.kept
        );
        assert!(report.remarks.is_empty(), "{}", path.display());
        assert!(!records.objects.is_empty(), "{}", path.display());
        assert_eq!(
            records.ended,
            u32::try_from(records.objects.len())?,
            "{}",
            path.display()
        );
    }
    Ok(())
}

#[test]
fn the_golden_save_reads_its_values() -> Outcome {
    let files = common::golden("save/v1")?;
    let (_, text) = files
        .iter()
        .find(|(path, _)| path.ends_with("slot1.save.toml"))
        .ok_or("the first slot")?;
    let (records, report) = read(text)?;
    assert_eq!(records.objects.len(), 2);
    assert_eq!(report.migrated, 1, "the crate of version 1");
    assert_eq!(
        records.all::<Crate>().first().map(|found| found.mass),
        Some(1.5)
    );
    assert_eq!(
        records
            .all::<EffectInstance>()
            .first()
            .map(|found| found.seed),
        Some(7)
    );
    Ok(())
}

#[test]
fn save_newer_than_game_refused() {
    let save_of = |format: &str, block: &str| {
        format!(
            "format = \"{format}\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n\n[object.\"{block}\"]\nlabel = \"x\"\n"
        )
    };
    let refused = |text: &str| {
        read(text)
            .err()
            .and_then(|error| error.downcast::<SceneError>().ok())
            .map(|error| *error)
    };
    match refused(&save_of("t3dd.save.v1", "test.crate@3")) {
        Some(SceneError::SaveNewerThanGame { file, game, spot }) => {
            assert_eq!((file, game, spot.line), (3, 2, 6));
        }
        other => panic!("a save newer than the game, not {other:?}"),
    }
    match refused(&save_of("t3dd.save.v2", "test.crate@2")) {
        Some(SceneError::SaveNewerThanGame { file, game, .. }) => assert_eq!((file, game), (2, 1)),
        other => panic!("a save format newer than the game, not {other:?}"),
    }
    // The same block in a scene is kept, not refused.
    assert!(refused(&save_of("t3dd.scene.v1", "test.crate@3")).is_none());
}

/// A block of a crate whose last field is a list, a comment inside it, then `next`.
fn crate_then(next: &str) -> String {
    format!(
        "\n[object.\"test.crate@2\"]\nlabel = \"x\"\ntags = [\n  \"a\",\n  # inside the tags\n]\n\n{next}\n"
    )
}

#[test]
fn a_comment_inside_the_last_value_before_a_block_read_through_the_tree() -> Outcome {
    // The lamp fails its migration: kept, its text from its header on.
    let lamp = "[object.\"test.lamp@2\"]\npower = \"bright\"\nmode = \"steady\"";
    let (records, _) = read(&one_object(&crate_then(lamp)))?;
    assert_eq!(
        records.kept,
        vec![(
            KeptReason::MigrationFailed,
            "test.lamp".to_owned(),
            lamp.to_owned()
        )]
    );
    assert_eq!(
        records.comments,
        vec![(
            Some("tags".to_owned()),
            false,
            "# inside the tags".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn a_comment_inside_the_last_value_before_a_kept_block_goes_to_the_last_field() -> Outcome {
    let newer = "[object.\"test.lamp@4\"]\npower = 5.0";
    let block = crate_then(newer);
    // Read directly, then through the tree.
    for extra in ["", SECOND_OBJECT] {
        let (records, _) = read(&one_object(&format!("{block}{extra}")))?;
        assert_eq!(
            records.kept,
            vec![(KeptReason::TooNew, "test.lamp".to_owned(), newer.to_owned())],
            "{extra}"
        );
        assert_eq!(
            records.comments,
            vec![(
                Some("tags".to_owned()),
                false,
                "# inside the tags".to_owned()
            )],
            "{extra}"
        );
    }
    Ok(())
}

#[test]
fn a_step_of_a_block_leaves_the_other_blocks_as_the_file_has_them() -> Outcome {
    let blocks = "\n[object.\"test.crate@2\"]\nlabel = \"x\"\ncolor = [1, # c\n  2]\n\n[object.\"test.lamp@1\"]\npower = 0.5\nmode = \"on\"\n";
    // Read in one pass, then through the tree.
    for extra in ["", SECOND_OBJECT] {
        let (records, _) = read(&one_object(&format!("{blocks}{extra}")))?;
        assert_eq!(records.all::<Lamp>().len(), 1, "{extra}");
        assert_eq!(
            records.unknown,
            vec![(
                "#".to_owned(),
                "color".to_owned(),
                "[1, # c\n  2]".to_owned()
            )],
            "{extra}"
        );
    }
    Ok(())
}

/// Sets aside `info` inside the table `info` of a lamp.
fn info_of_info_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut info) = block.table("info") {
        info.set_aside("info");
    }
    Ok(())
}

/// Sets aside `b` inside the table `a` of a lamp.
fn b_of_a_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut a) = block.table("a") {
        a.set_aside("b");
    }
    Ok(())
}

/// Renames the table `a` of a lamp to `b`.
fn a_renamed_b(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    block.rename("a", "b");
    Ok(())
}

/// Sets aside `a` inside the table `b` of a lamp.
fn a_of_b_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut b) = block.table("b") {
        b.set_aside("a");
    }
    Ok(())
}

#[test]
fn a_field_leaving_under_another_name_frees_its_name() -> Outcome {
    // `a` is renamed onto `b`, whose field `a` set aside comes up: `a` is leaving.
    static LEAVING: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "a of b set aside",
            run: a_of_b_aside,
            fixture: ("b = { a = 1 }", "b = {}");
        "test.lamp": 2 => 3, "a renamed b",
            run: a_renamed_b,
            fixture: ("a = 1", "b = 1");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(LEAVING)?;
    let (records, _) = read_with(
        &one_object(
            "\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\na = 1\nb = { a = 2 }\n",
        ),
        &registry,
    )?;
    assert!(records.kept.is_empty(), "{:?}", records.kept);
    let a: Vec<&(String, String, String)> = records
        .unknown
        .iter()
        .filter(|(_, name, _)| name == "a")
        .collect();
    assert_eq!(a, vec![&("#".to_owned(), "a".to_owned(), "2".to_owned())]);
    Ok(())
}

#[test]
fn a_field_set_aside_brought_up_does_not_count_the_table_removed() -> Outcome {
    // The table removed does not count: its field set aside, of the same name, comes up.
    static REMOVED: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "the info of the information set aside",
            run: info_of_info_aside,
            fixture: ("info = { info = 1 }", "info = {}");
        "test.lamp": 2 => 3, "the information removed",
            run: info_removed,
            fixture: ("power = 1.0\ninfo = {}", "power = 1.0");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(REMOVED)?;
    let (records, _) = read_with(
        &one_object(
            "\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\ninfo = { info = 9 }\n",
        ),
        &registry,
    )?;
    assert!(records.kept.is_empty(), "{:?}", records.kept);
    assert_eq!(
        records.unknown,
        vec![("#".to_owned(), "info".to_owned(), "9".to_owned())]
    );
    Ok(())
}

#[test]
fn a_table_renamed_onto_its_own_field_set_aside_fails_the_migration() -> Outcome {
    // A table renamed onto the name of its own field set aside, which comes up: refused.
    static RENAMED: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "b of a set aside",
            run: b_of_a_aside,
            fixture: ("a = { b = 1 }", "a = {}");
        "test.lamp": 2 => 3, "a renamed b",
            run: a_renamed_b,
            fixture: ("a = {}", "b = {}");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(RENAMED)?;
    let (records, report) = read_with(
        &one_object("\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\na = { b = 9 }\n"),
        &registry,
    )?;
    let reasons: Vec<KeptReason> = records.kept.iter().map(|kept| kept.0).collect();
    assert_eq!(reasons, vec![KeptReason::MigrationFailed]);
    let said: Vec<&str> = report
        .remarks
        .of(t3dd_scene::migrate::codes::MIGRATION_FAILED)
        .map(|remark| report.remarks.subject(remark))
        .collect();
    assert_eq!(said, vec![MigrationError::NameSetAside.reason()]);
    Ok(())
}

#[test]
fn a_comment_inside_a_migrated_block_before_a_kept_block_goes_to_its_last_field() -> Outcome {
    let newer = "[object.\"test.lamp@4\"]\npower = 5.0";
    let block = crate_then(newer).replace(
        "test.crate@2\"]\nlabel = \"x\"",
        "test.crate@1\"]\nweight = 1000.0",
    );
    // Read in one pass, then through the tree.
    for extra in ["", SECOND_OBJECT] {
        let (records, _) = read(&one_object(&format!("{block}{extra}")))?;
        assert_eq!(
            records.kept,
            vec![(KeptReason::TooNew, "test.lamp".to_owned(), newer.to_owned())],
            "{extra}"
        );
        assert_eq!(records.all::<Crate>().len(), 1, "{extra}");
        assert_eq!(
            records.comments,
            vec![(
                Some("tags".to_owned()),
                false,
                "# inside the tags".to_owned()
            )],
            "{extra}"
        );
    }
    Ok(())
}

/// Sets aside `mode` inside the table `info` of a lamp.
fn mode_of_info_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut info) = block.table("info") {
        info.set_aside("mode");
    }
    Ok(())
}

/// Removes the table `info` of a lamp.
fn info_removed(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    block.remove("info");
    Ok(())
}

#[test]
fn a_field_set_aside_brought_up_onto_a_name_of_the_block_fails_the_migration() -> Outcome {
    static REMOVED: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "the mode of the information set aside",
            run: mode_of_info_aside,
            fixture: ("info = { mode = 1 }", "info = {}");
        "test.lamp": 2 => 3, "the information removed",
            run: info_removed,
            fixture: ("power = 1.0\ninfo = {}", "power = 1.0");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(REMOVED)?;
    let (records, report) = read_with(
        &one_object(
            "\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\ninfo = { mode = 9 }\n",
        ),
        &registry,
    )?;
    let reasons: Vec<KeptReason> = records.kept.iter().map(|kept| kept.0).collect();
    assert_eq!(reasons, vec![KeptReason::MigrationFailed]);
    let said: Vec<&str> = report
        .remarks
        .of(t3dd_scene::migrate::codes::MIGRATION_FAILED)
        .map(|remark| report.remarks.subject(remark))
        .collect();
    assert_eq!(said, vec![MigrationError::NameSetAside.reason()]);
    Ok(())
}

/// Sets aside `legacy` inside the table `shape`, then copies `shape` to `collider`.
fn aside_then_copy(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut shape) = block.table("shape") {
        shape.set_aside("legacy");
    }
    block.copy("shape", "collider");
    Ok(())
}

#[test]
fn a_copy_takes_no_field_set_aside() -> Outcome {
    static COPY: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.shape": 1 => 2, "a collider like the shape, without its legacy field",
            run: aside_then_copy,
            fixture: (
                "shape = { a = 1, legacy = 2 }",
                "shape = { a = 1 }\ncollider = { a = 1 }",
            );
    };
    assert_eq!(fixture_problems(COPY)?, Vec::new());
    Ok(())
}

/// Sets aside `legacy` inside the table `info` of a lamp.
fn legacy_of_info_aside(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    if let Some(mut info) = block.table("info") {
        info.set_aside("legacy");
    }
    Ok(())
}

/// Replaces the table `info` of a lamp.
fn info_replaced(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    block.set_value("info", "{ note = 3 }")
}

#[test]
fn a_field_set_aside_in_a_table_replaced_stays_with_the_block() -> Outcome {
    static REPLACED: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "the legacy field of the information set aside",
            run: legacy_of_info_aside,
            fixture: ("info = { legacy = 1 }", "info = {}");
        "test.lamp": 2 => 3, "the information written anew",
            run: info_replaced,
            fixture: ("info = {}", "info = { note = 3 }");
    };
    let mut registry = MigrationRegistry::new();
    registry.declare(REPLACED)?;
    let (records, _) = read_with(
        &one_object(
            "\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\ninfo = { legacy = 7, note = 1 }\n",
        ),
        &registry,
    )?;
    assert_eq!(records.all::<Lamp>().len(), 1);
    let mut unknown = records.unknown.clone();
    unknown.sort();
    assert_eq!(
        unknown,
        vec![
            ("#".to_owned(), "info".to_owned(), "{ note = 3 }".to_owned()),
            ("#".to_owned(), "legacy".to_owned(), "7".to_owned()),
        ],
        "the field set aside kept, with the block"
    );
    Ok(())
}

#[test]
fn a_field_named_as_a_field_set_aside_fails_the_migration() -> Outcome {
    static ADDS: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "legacy set aside",
            ops: [RemoveField { name: "legacy", keep: true }],
            fixture: ("legacy = 1", "");
        "test.lamp": 2 => 3, "a field made under the name set aside",
            ops: [AddField { name: "legacy", value: "1" }],
            fixture: ("power = 1.0", "power = 1.0\nlegacy = 1");
    };
    static RENAMES: &[MigrationStep] = t3dd_scene::scene_migrations! {
        "test.lamp": 1 => 2, "legacy set aside",
            ops: [RemoveField { name: "legacy", keep: true }],
            fixture: ("legacy = 1", "");
        "test.lamp": 2 => 3, "a field renamed to the name set aside",
            ops: [RenameField { from: "mode", to: "legacy" }],
            fixture: ("mode = \"off\"", "legacy = \"off\"");
    };
    for steps in [ADDS, RENAMES] {
        let mut registry = MigrationRegistry::new();
        registry.declare(steps)?;
        let (records, report) = read_with(
            &one_object("\n[object.\"test.lamp@1\"]\npower = 5.0\nmode = \"steady\"\nlegacy = 7\n"),
            &registry,
        )?;
        let reasons: Vec<KeptReason> = records.kept.iter().map(|kept| kept.0).collect();
        assert_eq!(reasons, vec![KeptReason::MigrationFailed]);
        let said: Vec<&str> = report
            .remarks
            .of(t3dd_scene::migrate::codes::MIGRATION_FAILED)
            .map(|remark| report.remarks.subject(remark))
            .collect();
        assert_eq!(said, vec![MigrationError::NameSetAside.reason()]);
    }
    Ok(())
}
