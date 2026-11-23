//! The tests of versions and migration (docs/design/scene.md §3.5, §3.22.6, §12,
//! « migration », lot scene-L1): every step with its example, the whole chain replayed, a
//! block more recent than the code kept, a format more recent refused, the former names of
//! types, fields and variants, a step of an object, the golden files of scenes and of game
//! saves opened by the current code, a save newer than the game refused.

#![cfg(feature = "engine")]

use t3dd_base::{AssetId, FieldPath, StableId};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, FrozenTypes, Role, TypeRegistry,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_scene::format::{
    KeptBlock, KeptReason, NoEntities, ObjectHead, ReadContext, ReadReport, RecordReader,
    RecordSink, SceneError, codes,
};
use t3dd_scene::migrate::{
    BlockValue, FixtureProblem, MigrationError, MigrationRegistry, MigrationStep, ObjectValue,
    StepAction, ValueOp,
};

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A kind of body.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.kind")]
enum Kind {
    #[default]
    Fixed,
    #[reflect(alias("moving"))]
    Dynamic,
    Capsule {
        radius: f32,
        height: f32,
    },
}

/// A crate; version 1 named `test.box`, its label `title`, its mass `weight` in grams.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2, alias("test.box"))]
struct Crate {
    #[reflect(alias("title"))]
    label: String,
    mass: f32,
    kind: Kind,
    tags: Vec<String>,
    count: u64,
}

/// Where an object lies.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.placement")]
struct Placement {
    position: [f64; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

/// The mode of a lamp.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp_mode")]
enum LampMode {
    #[default]
    Off,
    Steady,
    Blink,
}

/// A lamp: version 1 named its steady mode `on`; version 2 gave its power as a ratio of
/// 100 W; version 3 gives watts.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp", version = 3)]
struct Lamp {
    power: f32,
    mode: LampMode,
}

/// A body; version 1 held its friction, which version 2 moved to its surface.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.body", version = 2)]
struct Body {
    mass: f32,
}

/// The surface of a body.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.surface")]
struct Surface {
    friction: f32,
}

/// An effect, saved by its seed.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "effects.instance")]
struct EffectInstance {
    #[reflect(default = AssetId::from_bits(0))]
    effect: AssetId,
    #[reflect(default)]
    seed: u64,
    #[reflect(default)]
    spawn_step: u64,
}

macro_rules! authored {
    ($($ty:ty),+) => {
        $(impl Component for $ty {
            const DECL: &'static ComponentDecl =
                &ComponentDecl::of_cloneable::<$ty>().with_role(Role::Authored);
        })+
    };
}

authored!(Crate, Placement, Lamp, Body, Surface, EffectInstance);

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[
        Crate::DECL,
        Placement::DECL,
        Lamp::DECL,
        Body::DECL,
        Surface::DECL,
    ],
};

static EFFECT_TYPES: ComponentSet = ComponentSet {
    module: "effects",
    components: &[EffectInstance::DECL],
};

/// Version 2 to 3 of a lamp: a ratio of 100 W becomes watts.
fn power_in_watts(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    let ratio = block
        .number("power")
        .ok_or(MigrationError::Refused("a lamp with its power"))?;
    block.set_number("power", ratio * 100.0);
    Ok(())
}

/// Version 1 to 2 of a body: its friction moves to a block of its own.
fn split_friction(object: &mut ObjectValue<'_>) -> Result<(), MigrationError> {
    let mut body = object
        .block("test.body")
        .ok_or(MigrationError::BlockMissing)?;
    let friction = body.number("friction").unwrap_or_default();
    body.remove("friction");
    object
        .add_block("test.surface", 1)
        .set_number("friction", friction);
    Ok(())
}

/// The steps of the module `test`, as a module declares them.
static STEPS: &[MigrationStep] = t3dd_scene::scene_migrations! {
    "test.crate": 1 => 2, "the mass is in kilograms, was in grams under the name `weight`",
        ops: [
            RenameField { from: "weight", to: "mass" },
            ScaleNumber { field: "mass", factor: 0.001 },
        ],
        fixture: ("weight = 2000.0", "mass = 2.0");
    "test.lamp": 1 => 2, "the mode `on` is `steady`; a mode is always written; `legacy` kept aside",
        ops: [
            RenameVariant { field: "mode", from: "on", to: "steady" },
            AddField { name: "mode", value: "\"off\"" },
            RemoveField { name: "legacy", keep: true },
        ],
        fixture: ("power = 0.5\nmode = \"on\"\nlegacy = 1", "power = 0.5\nmode = \"steady\"");
    "test.lamp": 2 => 3, "the power is in watts, was a ratio of 100 W",
        run: power_in_watts,
        fixture: ("power = 0.5\nmode = \"steady\"", "power = 50.0\nmode = \"steady\"");
    "test.body": 1 => 2, "the friction moves to the surface",
        object: split_friction,
        fixture: (
            "[\"test.body@1\"]\nmass = 1.0\nfriction = 0.5",
            "[\"test.body@2\"]\nmass = 1.0\n[\"test.surface@1\"]\nfriction = 0.5",
        );
};

fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TEST_TYPES);
    registry.declare(&EFFECT_TYPES);
    registry.freeze()
}

fn migrations() -> Result<MigrationRegistry, MigrationError> {
    let mut registry = MigrationRegistry::new();
    registry.declare(STEPS)?;
    Ok(registry)
}

/// What a reading gave.
#[derive(Default)]
struct Records {
    objects: Vec<StableId>,
    crates: Vec<Crate>,
    placements: Vec<Placement>,
    lamps: Vec<Lamp>,
    bodies: Vec<Body>,
    surfaces: Vec<Surface>,
    effects: Vec<EffectInstance>,
    kept: Vec<(KeptReason, String, String)>,
    unknown: Vec<(String, String)>,
}

impl RecordSink for Records {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError> {
        self.objects.push(head.id);
        Ok(())
    }

    fn component(&mut self, _key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError> {
        if let Some(found) = value_as::<Crate>(value) {
            self.crates.push(found.clone());
        } else if let Some(found) = value_as::<Placement>(value) {
            self.placements.push(found.clone());
        } else if let Some(found) = value_as::<Lamp>(value) {
            self.lamps.push(found.clone());
        } else if let Some(found) = value_as::<Body>(value) {
            self.bodies.push(found.clone());
        } else if let Some(found) = value_as::<Surface>(value) {
            self.surfaces.push(found.clone());
        } else if let Some(found) = value_as::<EffectInstance>(value) {
            self.effects.push(found.clone());
        }
        Ok(())
    }

    fn kept_block(&mut self, block: &KeptBlock<'_>) {
        self.kept.push((
            block.reason,
            block.type_name.to_owned(),
            block.text.to_owned(),
        ));
    }

    fn end_object(&mut self) {}

    fn unknown_field(&mut self, _key: ComponentKey, _path: &FieldPath, name: &str, text: &str) {
        self.unknown.push((name.to_owned(), text.to_owned()));
    }
}

/// Reads `text` with the test types and steps.
fn read(text: &str) -> Result<(Records, ReadReport), Box<dyn std::error::Error>> {
    let types = types()?;
    let migrations = migrations()?;
    let mut entities = NoEntities;
    let mut context = ReadContext {
        types: &types,
        migrations: &migrations,
        entities: &mut entities,
    };
    let mut records = Records::default();
    let mut report = ReadReport::new();
    RecordReader::new().read(text, &mut context, &mut records, &mut report)?;
    Ok((records, report))
}

/// A scene of one object holding `blocks`.
fn one_object(blocks: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n{blocks}"
    )
}

#[test]
fn every_migration_step_has_a_fixture() -> Outcome {
    let registry = migrations()?;
    assert_eq!(registry.steps().len(), STEPS.len());
    let mut failures = Vec::new();
    registry.check_fixtures(&mut failures);
    assert!(failures.is_empty(), "{failures:?}");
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
    let mut wrong = MigrationRegistry::new();
    wrong.declare(WRONG)?;
    wrong.check_fixtures(&mut failures);
    let problems: Vec<FixtureProblem> = failures.iter().map(|failure| failure.problem).collect();
    assert_eq!(
        problems,
        vec![FixtureProblem::Missing, FixtureProblem::Mismatch]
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
        records.lamps,
        vec![Lamp {
            power: 25.0,
            mode: LampMode::Steady
        }]
    );
    assert_eq!(report.migrated, 1);
    assert_eq!(
        records.unknown,
        vec![("legacy".to_owned(), "7".to_owned())],
        "a field set aside is kept as unknown"
    );
    assert!(records.kept.is_empty());
    Ok(())
}

#[test]
fn a_block_too_new_is_kept_and_the_rest_is_read() -> Outcome {
    let newer = "[object.\"test.crate@3\"]\nlabel = \"from a newer engine\"\nvolume = 2.0";
    let (records, report) = read(&one_object(&format!(
        "\n{newer}\n\n[object.\"test.placement@1\"]\nposition = [1.0, 2.0, 3.0]\nrotation = [0.0, 0.0, 0.0, 1.0]\nscale = [1.0, 1.0, 1.0]\n"
    )))?;
    assert_eq!(
        records.kept,
        vec![(
            KeptReason::TooNew,
            "test.crate".to_owned(),
            newer.to_owned()
        )]
    );
    assert_eq!(records.placements.len(), 1);
    assert_eq!(report.remarks.of(codes::TYPE_VERSION_TOO_NEW).count(), 1);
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
fn a_format_too_new_is_refused_properly() {
    let refused = read(
        "format = \"t3dd.scene.v2\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n",
    );
    let error = refused
        .err()
        .and_then(|error| error.downcast::<SceneError>().ok());
    assert_eq!(
        error.as_deref(),
        Some(&SceneError::FormatTooNew { read: 2, engine: 1 })
    );
}

#[test]
fn former_names_of_types_fields_and_variants_are_read() -> Outcome {
    let (records, report) = read(&one_object(
        "\n[object.\"test.box@2\"]\ntitle = \"An old name\"\nmass = 1.5\nkind = \"moving\"\ntags = []\ncount = 1\n",
    ))?;
    assert_eq!(
        records.crates,
        vec![Crate {
            label: "An old name".to_owned(),
            mass: 1.5,
            kind: Kind::Dynamic,
            tags: Vec::new(),
            count: 1,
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
    assert_eq!(records.bodies, vec![Body { mass: 3.0 }]);
    assert_eq!(records.surfaces, vec![Surface { friction: 0.75 }]);
    assert!(records.kept.is_empty(), "{:?}", records.kept);
    assert!(report.migrated >= 1);
    Ok(())
}

/// The golden files under `tests/golden/<dir>`.
fn golden(dir: &str) -> Result<Vec<(std::path::PathBuf, String)>, std::io::Error> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(dir);
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "toml")
        {
            let text = std::fs::read_to_string(&path)?;
            found.push((path, text));
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn golden_files_open_current() -> Outcome {
    let files = golden("v1")?;
    assert!(!files.is_empty());
    for (path, text) in files {
        let (records, report) = read(&text)?;
        assert!(
            records.kept.is_empty(),
            "{}: {:?}",
            path.display(),
            records.kept
        );
        assert_eq!(report.remarks.of(codes::VALUE_INVALID).count(), 0);
        assert_eq!(records.objects.len(), 3, "{}", path.display());
        assert_eq!(report.migrated, 1, "the crate of version 1");
        assert_eq!(
            records.crates.first(),
            Some(&Crate {
                label: "Old crate".to_owned(),
                mass: 2.0,
                kind: Kind::Dynamic,
                tags: vec!["wood".to_owned(), "heavy".to_owned()],
                count: 3,
            })
        );
        assert_eq!(
            records.crates.get(1).map(|found| found.count),
            Some(u64::MAX)
        );
        assert_eq!(records.placements.len(), 2);
    }
    Ok(())
}

#[test]
fn save_golden_files_open_current() -> Outcome {
    let files = golden("save/v1")?;
    assert!(!files.is_empty());
    for (path, text) in files {
        let (records, report) = read(&text)?;
        assert!(
            records.kept.is_empty(),
            "{}: {:?}",
            path.display(),
            records.kept
        );
        assert_eq!(report.migrated, 1);
        assert_eq!(records.crates.first().map(|found| found.mass), Some(1.5));
        assert_eq!(records.effects.first().map(|found| found.seed), Some(7));
    }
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
