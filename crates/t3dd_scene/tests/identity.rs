//! The tests of the document, the identities and the index (docs/design/scene.md §3.6, §3.8,
//! §3.10, §3.20, §3.22.2, §12, « identités », « inconnues », lot scene-L2): a document read
//! then written gives its bytes back; what the code does not know is kept, written back, and
//! read again when its module returns; identities drawn, derived, duplicated, dangling,
//! copied; paths, names and order keys; assets by identity, never by path; keys of source;
//! screens without literal text, their elements named by a stable path; the index of the
//! documents of a project.

#![cfg(feature = "engine")]

mod common;

use t3dd_base::{AssetId, HasErrorCode, IdSource, RawHandle, SessionSeed, StableId};
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, FrozenTypes, Role, TypeRegistry};
use t3dd_math::WorldPosition;
use t3dd_reflect::value_as;
use t3dd_scene::document::{
    Document, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter, ObjectSlot, codes,
};
use t3dd_scene::format::syntax::{SourceTree, read_source_tree, write_source_tree};
use t3dd_scene::format::{KeptReason, ReadReport, RecordReader, codes as format_codes};
use t3dd_scene::identity::{
    LookupError, ObjectRef, OrderPlacement, derived_id, is_order_key, order_key_between,
};
use t3dd_scene::index::{DocumentFiles, DocumentIndex, DocumentResolver, is_document_path};

use common::types::{
    Body, Crate, EffectInstance, Lamp, Numbers, Path, Placement, Raw, SECOND_OBJECT, Surface,
    migrations, one_object, read, read_with,
};

/// The outcome of a test: a failure says what went wrong.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A label of a screen: its text is a key the localisation resolves.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "ui.label")]
struct Label {
    #[reflect(text_key)]
    text: String,
}

impl Component for Label {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Label>().with_role(Role::Authored);
}

static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[
        Crate::DECL,
        Numbers::DECL,
        Placement::DECL,
        Path::DECL,
        Raw::DECL,
        Lamp::DECL,
        Body::DECL,
        Surface::DECL,
    ],
};

static EFFECT_TYPES: ComponentSet = ComponentSet {
    module: "effects",
    components: &[EffectInstance::DECL],
};

static UI_TYPES: ComponentSet = ComponentSet {
    module: "ui",
    components: &[Label::DECL],
};

/// The types of a build with every module, or without `effects`.
fn types(with_effects: bool) -> Result<FrozenTypes, t3dd_ecs::EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TEST_TYPES);
    registry.declare(&UI_TYPES);
    if with_effects {
        registry.declare(&EFFECT_TYPES);
    }
    registry.freeze()
}

/// The bounds of the readings of the tests: the default of `scene.source_key.max_bytes`.
const LIMITS: DocumentLimits = DocumentLimits {
    source_key_max_bytes: 256,
};

/// Opens `text` with `types` and the steps of the test module.
fn open_with(
    text: &str,
    types: &FrozenTypes,
) -> Result<(Document, ReadReport), Box<dyn std::error::Error>> {
    let migrations = migrations()?;
    let context = DocumentRead {
        types,
        migrations: &migrations,
        limits: LIMITS,
    };
    let mut document = Document::new();
    let mut report = ReadReport::new();
    document.read(text, &context, &mut RecordReader::new(), &mut report)?;
    Ok((document, report))
}

/// Opens `text` with every module.
fn open(text: &str) -> Result<(Document, ReadReport), Box<dyn std::error::Error>> {
    open_with(text, &types(true)?)
}

/// The canonical text of `document`.
fn written(document: &Document) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = String::new();
    let report = DocumentWriter::new().write_text(document, &mut out)?;
    assert_eq!(report.unknown_not_written, 0);
    Ok(out)
}

/// The text the syntax alone writes for `text`: the canonical form.
fn canonical(text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut tree = SourceTree::new();
    read_source_tree(text, &mut tree)?;
    let mut out = String::new();
    write_source_tree(&tree, &mut out);
    Ok(out)
}

/// The count of remarks of `code`, and their subjects.
fn said(report: &ReadReport, code: t3dd_base::ErrorCode) -> Vec<String> {
    report
        .remarks
        .of(code)
        .map(|remark| report.remarks.subject(remark).to_owned())
        .collect()
}

fn id(text: &str) -> Result<StableId, t3dd_base::BaseError> {
    StableId::parse(text)
}

/// A scene of every kind of thing a document keeps: settings, comments on objects, keys and
/// blocks, a block of an absent module, a field unknown to its type, a reference between
/// objects, a track, metadata, a key of source, comments that end the file.
const WAREHOUSE: &str = r#"#:schema ../.t3dd/schema/scene.schema.json
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[include]]
document = "77aa00bb11cc22dd-0000000000000003"
path = "scenes/terrain.scene.toml"

# The floor of the warehouse
[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = "Floor"
order = "a0"

[object."test.placement@1"]
position = [0.0, 0.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [20.0, 1.0, 20.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate" # the first one
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."audio.emitter@1"]
event = "weapon.fire"
loop = true

# the crate itself
[object."test.crate@2"]
label = "Old crate"
mass = 2.0 # kilograms
kind = "dynamic"
tags = ["wood", "heavy"]
count = 3
target = "1f2c4a1b7e3d5f60-000000000000002b"
color = { r = 1, g = 0 }

[object."test.placement@1"]
position = [12.5, 0.0, -3.25]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object.track]]
component = "test.placement@1"
field = "position"

[object.track.curve]
kind = "linear"
rate = "24000/1001"
keys = [
  { t = 0, v = [12.5, 0.0, -3.25] },
  { t = 24024, v = [12.5, 1.0, -3.25] },
]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Crate 2"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a1"
source_key = "2O2Fr$t4X7Zf8NOew3FLOH"

[object."test.crate@2"]
label = "New crate"
mass = 0.5
kind = { capsule = { radius = 0.4, height = 1.8 } }
tags = []
count = 18

[object.meta]
supplier = "north"

# The end of the warehouse
"#;

// ---- the document written back ----

#[test]
fn a_document_read_then_written_gives_its_bytes_back() -> Outcome {
    assert_eq!(canonical(WAREHOUSE)?, WAREHOUSE, "the scene is canonical");
    let (document, report) = open(WAREHOUSE)?;
    assert_eq!(document.len(), 3);
    assert_eq!(report.remarks.of(format_codes::FIELD_UNKNOWN).count(), 1);
    assert_eq!(written(&document)?, WAREHOUSE);
    Ok(())
}

#[test]
fn the_document_holds_what_the_reader_gives() -> Outcome {
    // The same objects and values as a sink that keeps everything; a block holding two
    // objects, read through the tree, too.
    let text = one_object(&format!(
        "\n[object.\"test.crate@2\"]\nlabel = \"first\"\n{SECOND_OBJECT}\n[object.\"test.crate@2\"]\nlabel = \"second\"\n"
    ));
    let (records, _) = read(&text)?;
    let (document, _) = open(&text)?;
    let types = types(true)?;
    let key = types.key_of::<Crate>().ok_or("the key of a crate")?;
    let ids: Vec<StableId> = records.objects.iter().map(|(id, _)| *id).collect();
    let crates: Vec<Crate> = ids
        .iter()
        .filter_map(|&id| document.find(id))
        .filter_map(|slot| document.component(slot, key))
        .filter_map(|value| value_as::<Crate>(value).cloned())
        .collect();
    assert_eq!(crates, records.all::<Crate>());
    assert_eq!(crates.len(), 2);
    // Read with the steps of no module, an old crate is kept as it is.
    let old = one_object("\n[object.\"test.crate@1\"]\ntitle = \"x\"\n");
    let (records, _) = read_with(&old, &t3dd_scene::migrate::MigrationRegistry::new())?;
    assert_eq!(records.kept.len(), 1);
    Ok(())
}

#[test]
fn golden_files_open_into_a_document_and_stay_put() -> Outcome {
    for (path, text) in common::golden("")? {
        let (document, _) = open(&text)?;
        let first = written(&document)?;
        let (again, _) = open(&first)?;
        assert_eq!(written(&again)?, first, "{}", path.display());
        assert!(!document.is_empty(), "{}", path.display());
    }
    Ok(())
}

// ---- what the code does not know ----

#[test]
fn unknown_blocks_round_trip_bytes() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Smoke"

[object."effects.instance@1"]
effect = "5d0c11aa22bb33cc5d0c11aa22bb33cc"
seed   =   7 # odd spacing kept
spawn_step = 1200

[object."test.placement@1"]
position = [1.0, 2.0, 3.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Crate"

[object."test.placement@1"]
position = [0.0, 0.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]
"#;
    let without = types(false)?;
    let (mut document, report) = open_with(text, &without)?;
    assert_eq!(report.remarks.of(format_codes::MODULE_MISSING).count(), 1);
    let smoke = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("smoke")?;
    let kept: Vec<(KeptReason, &str)> = document
        .kept_blocks(smoke)
        .map(|(reason, name, _)| (reason, name))
        .collect();
    assert_eq!(kept, vec![(KeptReason::ModuleAbsent, "effects.instance")]);
    // Another object edited, the document written: the kept block is the same, byte for byte.
    let crate_slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002b")?)
        .ok_or("crate")?;
    document.advance_revision();
    document.set_component(
        crate_slot,
        &without,
        &Placement {
            position: [5.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        },
    )?;
    let expected = text.replacen(
        "position = [0.0, 0.0, 0.0]",
        "position = [5.0, 0.0, 0.0]",
        1,
    );
    assert_eq!(written(&document)?, expected);
    assert_eq!(document.object_revision(crate_slot), Some(1));
    assert_eq!(document.object_revision(smoke), Some(0));
    Ok(())
}

#[test]
fn kept_blocks_keep_their_place_among_components() -> Outcome {
    // Blocks of absent modules on both sides of a known one; an object whose identity cannot
    // be read, kept whole; a table that ends the file.
    let text = r#"format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"

[object."audio.emitter@1"]
event = "weapon.fire"

[object."test.placement@1"]
position = [1.0, 2.0, 3.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

# a block of a module to come
[object."zeta.thing@2"]
level = 3

[[object]]
id = "not an identity"
name = "Kept whole"

[[merge_conflict]]
kind = "field"
object = "1f2c4a1b7e3d5f60-000000000000002a"
component = "test.placement@1"
field = "scale"
base = "[1.0, 1.0, 1.0]"
ours = "[2.0, 2.0, 2.0]"
theirs = "[3.0, 3.0, 3.0]"
"#;
    let (document, report) = open(text)?;
    assert_eq!(report.remarks.of(format_codes::PARSE_FAILED).count(), 1);
    let loose: Vec<KeptReason> = document.loose_blocks().map(|(reason, _)| reason).collect();
    assert_eq!(loose, vec![KeptReason::ParseFailed]);
    assert_eq!(written(&document)?, text);
    // The table that ends the file after a valid object.
    let conflict = text.replace(
        "id = \"not an identity\"",
        "id = \"1f2c4a1b7e3d5f60-000000000000002b\"",
    );
    assert_eq!(canonical(&conflict)?, conflict);
    let (document, _) = open(&conflict)?;
    assert_eq!(written(&document)?, conflict);
    // And in a file without objects.
    let alone = "format = \"t3dd.scene.v1\"\n\n# settle it\n[[merge_conflict]]\nkind = \"key\"\n";
    assert_eq!(canonical(alone)?, alone);
    let (document, _) = open(alone)?;
    assert_eq!(written(&document)?, alone);
    Ok(())
}

#[test]
fn returning_module_reads_kept_blocks() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Smoke"

[object."effects.instance@1"]
effect = "5d0c11aa22bb33cc5d0c11aa22bb33cc"
seed = 7
spawn_step = 1200
"#;
    let without = types(false)?;
    // Opened, edited and written three times without the module.
    let mut current = text.to_owned();
    for round in 0..3 {
        let (mut document, _) = open_with(&current, &without)?;
        let smoke = document
            .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
            .ok_or("smoke")?;
        document.set_name(smoke, Some(&format!("Smoke {round}")))?;
        current = written(&document)?;
    }
    assert!(current.contains("seed = 7"));
    // The module back: the block is a component again, its value whole.
    let (document, report) = open(&current)?;
    assert_eq!(report.kept, 0);
    let smoke = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("smoke")?;
    assert_eq!(document.name(smoke), Some("Smoke 2"));
    let types = types(true)?;
    let key = types
        .key_of::<EffectInstance>()
        .ok_or("the key of an effect")?;
    let effect = document
        .component(smoke, key)
        .and_then(|value| value_as::<EffectInstance>(value))
        .ok_or("the effect read")?;
    assert_eq!(effect.seed, 7);
    assert_eq!(effect.spawn_step, 1200);
    assert_eq!(
        effect.effect,
        AssetId::parse("5d0c11aa22bb33cc5d0c11aa22bb33cc")?
    );
    Ok(())
}

#[test]
fn unknown_field_round_trips() -> Outcome {
    let text = one_object(
        "\n[object.\"test.crate@2\"]\nlabel = \"x\"\nmass = 1.0\nkind = \"fixed\"\ntags = []\ncount = 1\n# before the colour\ncolor = { r = 1, g = 0 } # a colour\nsize = 3\n",
    );
    assert_eq!(canonical(&text)?, text);
    let (mut document, report) = open(&text)?;
    assert_eq!(
        said(&report, format_codes::FIELD_UNKNOWN),
        vec!["color", "size"]
    );
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object")?;
    let types = types(true)?;
    let key = types.key_of::<Crate>().ok_or("the key of a crate")?;
    let unknown: Vec<(&str, &str)> = document.unknown_fields(slot, key).collect();
    assert_eq!(unknown, vec![("color", "{ r = 1, g = 0 }"), ("size", "3")]);
    assert_eq!(written(&document)?, text);
    // The known fields changed: the unknown ones stay after them, in their order.
    document.set_component(
        slot,
        &types,
        &Crate {
            label: "y".to_owned(),
            mass: 1.0,
            count: 1,
            ..Crate::default()
        },
    )?;
    assert_eq!(
        written(&document)?,
        text.replace("label = \"x\"", "label = \"y\"")
    );
    // A field unknown inside a value goes back into it, in its place.
    let nested = one_object(
        "\n[object.\"test.crate@2\"]\nlabel = \"x\"\nmass = 1.0\nkind = { capsule = { radius = 0.4, height = 1.8, extra = { a = 1, b = \"}\" } } }\ntags = []\ncount = 1\n",
    );
    assert_eq!(canonical(&nested)?, nested);
    let (document, report) = open(&nested)?;
    assert_eq!(said(&report, format_codes::FIELD_UNKNOWN), vec!["extra"]);
    assert_eq!(written(&document)?, nested);
    Ok(())
}

// ---- identities ----

#[test]
fn derived_ids_same_on_all_machines() -> Outcome {
    // Values computed once and frozen: a change of the derivation changes every identity
    // already projected, on every machine.
    let instance = id("1f2c4a1b7e3d5f60-000000000000002b")?;
    let nested = id("291f00000000beef-0000000000000001")?;
    let origin = id("291f00000000beef-0000000000000003")?;
    assert_eq!(
        derived_id(&[instance], origin).to_string(),
        "ff8e9a8ea8ec64ac-dda2e42706cf7afb"
    );
    assert_eq!(
        derived_id(&[instance, nested], origin).to_string(),
        "f029b5a121106751-460137d8e68b363d"
    );
    assert!(derived_id(&[instance], origin).is_derived());
    Ok(())
}

/// Builds a small scene from a seed: what a script of commands does, without the commands.
fn scene_from_seed(seed: u64) -> Result<String, Box<dyn std::error::Error>> {
    let types = types(true)?;
    let mut ids = IdSource::new(SessionSeed(seed), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let mut order = String::new();
    let mut name = String::new();
    document.order_key_for(None, None, &mut order)?;
    let room = document.insert_object(ids.next(), None, Some("Room"), &order)?;
    let mut last = None;
    for _ in 0..3 {
        document.free_name(Some(room), "Crate", &mut name);
        document.order_key_for(Some(room), last, &mut order)?;
        let slot = document.insert_object(ids.next(), Some(room), Some(&name), &order)?;
        last = Some(slot);
    }
    let first = document.children(Some(room)).last().ok_or("a crate")?;
    let target = document.id(room).map(|room| document.reference_to(room));
    document.set_component(
        first,
        &types,
        &Crate {
            label: "pointing at the room".to_owned(),
            target,
            ..Crate::default()
        },
    )?;
    let mut copies = Vec::new();
    document.copy_subtrees(&[room], None, &types, &mut ids, &mut copies)?;
    written(&document)
}

#[test]
fn replay_gives_same_file() -> Outcome {
    let first = scene_from_seed(0x1f2c_4a1b)?;
    assert_eq!(
        scene_from_seed(0x1f2c_4a1b)?,
        first,
        "the same seed, the same file"
    );
    assert_ne!(scene_from_seed(0x0bad_5eed)?, first);
    assert!(first.contains("name = \"Crate 3\""));
    Ok(())
}

#[test]
fn duplicates_and_dangling_references_are_said_and_kept() -> Outcome {
    let text = r#"format = "t3dd.scene.v1"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "First"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Second"

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Orphan"
parent = "1f2c4a1b7e3d5f60-00000000000000ff"

[object."test.crate@2"]
label = "pointing nowhere"
mass = 0.0
kind = "fixed"
tags = []
count = 0
target = "1f2c4a1b7e3d5f60-00000000000000fe"
"#;
    assert_eq!(canonical(text)?, text);
    let (mut document, report) = open(text)?;
    assert_eq!(report.remarks.of(codes::OBJECT_ID_DUPLICATE).count(), 1);
    assert_eq!(
        said(&report, codes::REFERENCE_DANGLING),
        vec![
            "1f2c4a1b7e3d5f60-00000000000000ff".to_owned(),
            "1f2c4a1b7e3d5f60-00000000000000fe".to_owned()
        ]
    );
    let first = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("first")?;
    assert_eq!(
        document.name(first),
        Some("First"),
        "the first is the one found"
    );
    assert!(document.is_read_only(first));
    assert_eq!(
        document
            .set_name(first, Some("Renamed"))
            .map_err(|error| error.code()),
        Err(codes::READ_ONLY)
    );
    let orphan = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002b")?)
        .ok_or("orphan")?;
    assert_eq!(document.parent(orphan), None, "projected at the root");
    assert_eq!(
        document.written_parent(orphan),
        Some(id("1f2c4a1b7e3d5f60-00000000000000ff")?)
    );
    // Everything written back as read.
    assert_eq!(written(&document)?, text);
    Ok(())
}

#[test]
fn a_copy_points_to_its_own_copies() -> Outcome {
    let types = types(true)?;
    let mut ids = IdSource::new(SessionSeed(7), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let outside = document.insert_object(ids.next(), None, Some("Outside"), "a0")?;
    let top = document.insert_object(ids.next(), None, Some("Top"), "a1")?;
    let child = document.insert_object(ids.next(), Some(top), Some("Child"), "a0")?;
    let pointing =
        |document: &mut Document, at: ObjectSlot| -> Result<Crate, Box<dyn std::error::Error>> {
            let target = document.id(at).ok_or("an object")?;
            Ok(Crate {
                target: Some(document.reference_to(target)),
                ..Crate::default()
            })
        };
    let to_child = pointing(&mut document, child)?;
    document.set_component(top, &types, &to_child)?;
    let to_outside = pointing(&mut document, outside)?;
    document.set_component(child, &types, &to_outside)?;
    let mut copies = Vec::new();
    document.copy_subtrees(&[top, child], None, &types, &mut ids, &mut copies)?;
    assert_eq!(copies.len(), 1, "a source under another is copied with it");
    let copy = *copies.first().ok_or("the copy")?;
    let copy_child = document
        .children(Some(copy))
        .next()
        .ok_or("the copied child")?;
    assert_ne!(document.id(copy), document.id(top));
    assert_eq!(document.descendants(copy), Some(1));
    let key = types.key_of::<Crate>().ok_or("the key of a crate")?;
    let target_of = |slot: ObjectSlot| {
        document
            .component(slot, key)
            .and_then(|value| value_as::<Crate>(value))
            .and_then(|value| value.target)
            .and_then(|handle: RawHandle| document.referenced(handle))
    };
    assert_eq!(
        target_of(copy),
        document.id(copy_child),
        "inside: to the copy"
    );
    assert_eq!(
        target_of(copy_child),
        document.id(outside),
        "outside: unchanged"
    );
    assert_eq!(target_of(top), document.id(child), "the source unchanged");
    Ok(())
}

#[test]
fn order_keys_total_and_stable() -> Outcome {
    // Insertions at places drawn by a fixed generator: every key strictly between its
    // neighbours, never ending with the lowest digit, the same keys every run.
    let mut keys: Vec<String> = Vec::new();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut key = String::new();
    for _ in 0..2_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let at = usize::try_from(state % (keys.len() as u64 + 1))?;
        let before = if at == 0 {
            ""
        } else {
            keys.get(at - 1).map_or("", String::as_str)
        };
        let after = keys.get(at).map(String::as_str);
        assert_eq!(
            order_key_between(before, after, &mut key)?,
            OrderPlacement::Between
        );
        assert!(is_order_key(&key) && !key.ends_with('0'));
        assert!(before < key.as_str() && after.is_none_or(|after| key.as_str() < after));
        keys.insert(at, key.clone());
    }
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(keys.iter().all(|key| key.len() <= 12), "keys stay short");
    assert_eq!(keys.first().map(String::as_str), Some("000V"));
    Ok(())
}

#[test]
fn paths_names_and_references_find_their_objects() -> Outcome {
    let mut ids = IdSource::new(SessionSeed(3), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let level = document.insert_object(ids.next(), None, Some("Level"), "a0")?;
    let props = document.insert_object(ids.next(), Some(level), Some("Props/Old"), "a0")?;
    let crate_a = document.insert_object(ids.next(), Some(props), Some("Crate"), "a0")?;
    let crate_b = document.insert_object(ids.next(), Some(props), Some("Crate"), "a1")?;
    let unnamed = document.insert_object(ids.next(), Some(level), None, "a1")?;
    let mut path = String::new();
    document.write_path(crate_a, &mut path);
    assert_eq!(path, "/Level/Props\\/Old/Crate");
    let reference = ObjectRef::parse(&path)?;
    assert_eq!(
        document.resolve(&reference),
        Err(LookupError::Ambiguous { count: 2 }),
        "two siblings of one name"
    );
    let mut found = Vec::new();
    document.find_path(&path, &mut found)?;
    assert_eq!(found.len(), 2);
    path.clear();
    document.write_path(unnamed, &mut path);
    let unnamed_id = document.id(unnamed).ok_or("the unnamed object")?;
    assert_eq!(path, format!("/Level/{unnamed_id}"));
    assert_eq!(document.resolve(&ObjectRef::parse(&path)?), Ok(unnamed));
    assert_eq!(
        document.resolve(&ObjectRef::Stable(unnamed_id)),
        Ok(unnamed)
    );
    assert_eq!(
        document.resolve(&ObjectRef::parse("/Level/Nothing")?),
        Err(LookupError::NotFound)
    );
    let mut name = String::new();
    document.free_name(Some(props), "Crate", &mut name);
    assert_eq!(name, "Crate 2");
    document.set_name(crate_b, Some("Crate 2"))?;
    document.free_name(Some(props), "Crate 2", &mut name);
    assert_eq!(name, "Crate 3");
    document.free_name(Some(props), "Lamp", &mut name);
    assert_eq!(name, "Lamp");
    // A move keeps the counts of descendants right, and refuses a cycle.
    assert_eq!(document.descendants(level), Some(4));
    document.set_parent(crate_b, None)?;
    assert_eq!(document.descendants(level), Some(3));
    assert_eq!(document.descendants(props), Some(1));
    assert!(document.set_parent(level, Some(crate_a)).is_err());
    assert_eq!(document.remove_subtree(props)?, 2);
    assert_eq!(document.descendants(level), Some(1));
    assert_eq!(document.id(crate_a), None, "a removed slot is stale");
    Ok(())
}

#[test]
fn a_new_sibling_takes_its_place_in_the_file() -> Outcome {
    let mut ids = IdSource::new(SessionSeed(5), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let mut order = String::new();
    document.order_key_for(None, None, &mut order)?;
    let first = document.insert_object(ids.next(), None, Some("A"), &order)?;
    document.order_key_for(None, Some(first), &mut order)?;
    let last = document.insert_object(ids.next(), None, Some("C"), &order)?;
    document.order_key_for(None, Some(first), &mut order)?;
    document.insert_object(ids.next(), None, Some("B"), &order)?;
    document.order_key_for(None, None, &mut order)?;
    document.insert_object(ids.next(), None, Some("Start"), &order)?;
    let text = written(&document)?;
    let names: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("name = "))
        .collect();
    assert_eq!(names, vec!["\"Start\"", "\"A\"", "\"B\"", "\"C\""]);
    assert!(document.order(last).is_some());
    Ok(())
}

// ---- assets and keys of source ----

#[test]
fn asset_ref_round_trips() -> Outcome {
    let text = one_object(
        "\n[object.\"effects.instance@1\"]\neffect = \"5d0c11aa22bb33cc5d0c11aa22bb33cc\"\nseed = 9\nspawn_step = 0\n",
    );
    let (mut document, report) = open(&text)?;
    assert!(report.remarks.list().is_empty());
    assert_eq!(written(&document)?, text);
    let types = types(true)?;
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object")?;
    let asset = AssetId::from_bits(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
    document.set_component(
        slot,
        &types,
        &EffectInstance {
            effect: asset,
            seed: 9,
            spawn_step: 0,
            particles: 0,
        },
    )?;
    let changed = written(&document)?;
    assert!(changed.contains("effect = \"0123456789abcdeffedcba9876543210\""));
    let (again, _) = open(&changed)?;
    let key = types
        .key_of::<EffectInstance>()
        .ok_or("the key of an effect")?;
    let read_back = again
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .and_then(|slot| again.component(slot, key))
        .and_then(|value| value_as::<EffectInstance>(value))
        .ok_or("the effect read back")?;
    assert_eq!(read_back.effect, asset);
    Ok(())
}

#[test]
fn asset_path_refused() -> Outcome {
    let text = one_object(
        "\n[object.\"effects.instance@1\"]\neffect = \"effects/smoke.fx\"\nseed = 9\nspawn_step = 0\n",
    );
    let (document, report) = open(&text)?;
    let refused: Vec<(String, u32)> = report
        .remarks
        .of(format_codes::ASSET_PATH_REFUSED)
        .map(|remark| (report.remarks.subject(remark).to_owned(), remark.spot.line))
        .collect();
    assert_eq!(
        refused,
        vec![("effect".to_owned(), 7)],
        "the field and its line"
    );
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object")?;
    let kept: Vec<KeptReason> = document
        .kept_blocks(slot)
        .map(|(reason, ..)| reason)
        .collect();
    assert_eq!(kept, vec![KeptReason::ValueInvalid], "kept, not projected");
    assert_eq!(written(&document)?, text, "kept as it is");
    Ok(())
}

#[test]
fn source_key_found() -> Outcome {
    let long = "k".repeat(LIMITS.source_key_max_bytes as usize + 1);
    let text = format!(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nsource_key = \"2O2Fr$t4X7Zf8NOew3FLOH\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\nsource_key = \"{long}\"\n"
    );
    let (document, report) = open(&text)?;
    let found: Vec<Option<StableId>> = document
        .find_source_key("2O2Fr$t4X7Zf8NOew3FLOH")
        .map(|slot| document.id(slot))
        .collect();
    assert_eq!(found, vec![Some(id("1f2c4a1b7e3d5f60-000000000000002a")?)]);
    assert_eq!(
        said(&report, format_codes::VALUE_INVALID),
        vec!["source_key"]
    );
    assert_eq!(document.find_source_key(&long).count(), 1, "too long, kept");
    assert_eq!(written(&document)?, text);
    Ok(())
}

// ---- positions far from the origin ----

#[test]
fn far_position_round_trips() -> Outcome {
    let types = types(true)?;
    let far = 4_398_046_511_104.0_f64; // 2^42
    let position = [far + 0.125, -far - 0.375, far * 0.5 + 1.0e-3];
    let mut ids = IdSource::new(SessionSeed(11), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let slot = document.insert_object(ids.next(), None, Some("Far"), "a0")?;
    document.set_component(
        slot,
        &types,
        &Placement {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        },
    )?;
    document.set_component(
        slot,
        &types,
        &Path {
            points: vec![WorldPosition::from_array(position)],
            ..Path::default()
        },
    )?;
    let text = written(&document)?;
    let (again, _) = open(&text)?;
    let slot = again
        .find(document.id(slot).ok_or("the object")?)
        .ok_or("read back")?;
    let placement = types.key_of::<Placement>().ok_or("placement")?;
    let read = again
        .component(slot, placement)
        .and_then(|value| value_as::<Placement>(value))
        .ok_or("the placement")?;
    let bits = |values: &[f64]| {
        values
            .iter()
            .map(|value| value.to_bits())
            .collect::<Vec<_>>()
    };
    assert_eq!(bits(&read.position), bits(&position));
    let path = types.key_of::<Path>().ok_or("path")?;
    let points = again
        .component(slot, path)
        .and_then(|value| value_as::<Path>(value))
        .ok_or("the path")?;
    let point = points.points.first().ok_or("a point")?;
    assert_eq!(bits(&point.to_array()), bits(&position));
    assert_eq!(written(&again)?, text);
    Ok(())
}

// ---- screens ----

/// A screen with a label whose text is `text`.
fn screen(text: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\npurpose = \"ui_screen\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nname = \"Start\"\n\n[object.\"ui.label@1\"]\ntext = \"{text}\"\n"
    )
}

#[test]
fn ui_screen_literal_text_refused() -> Outcome {
    let (document, report) = open(&screen("menu.start"))?;
    assert!(report.remarks.list().is_empty());
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the label")?;
    let types = types(true)?;
    let key = types.key_of::<Label>().ok_or("the key of a label")?;
    assert!(document.component(slot, key).is_some());
    // A literal text: refused, kept as it is, not projected, its line said.
    let literal = screen("Press start");
    let (document, report) = open(&literal)?;
    let refused: Vec<(String, u32)> = report
        .remarks
        .of(codes::LITERAL_TEXT_REFUSED)
        .map(|remark| (report.remarks.subject(remark).to_owned(), remark.spot.line))
        .collect();
    assert_eq!(refused, vec![("text".to_owned(), 10)]);
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the label")?;
    assert!(document.component(slot, key).is_none());
    assert_eq!(written(&document)?, literal);
    // Outside a screen, the same text is an invalid value, not a refused literal.
    let (_, report) = open(&literal.replace("purpose = \"ui_screen\"\n", ""))?;
    assert_eq!(report.remarks.of(codes::LITERAL_TEXT_REFUSED).count(), 0);
    assert_eq!(report.remarks.of(format_codes::VALUE_INVALID).count(), 1);
    Ok(())
}

#[test]
fn ui_element_path_stable_after_reorder() -> Outcome {
    let mut ids = IdSource::new(SessionSeed(13), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let root = document.insert_object(ids.next(), None, Some("Menu"), "a0")?;
    let start = document.insert_object(ids.next(), Some(root), Some("Start"), "a0")?;
    let quit = document.insert_object(ids.next(), Some(root), Some("Quit"), "a1")?;
    let mut before = String::new();
    document.write_stable_path(quit, &mut before);
    let parts: Vec<&str> = before.split('/').collect();
    assert_eq!(
        parts.len(),
        3,
        "the screen, then its root, then the element"
    );
    // Reordered, renamed, written and read again: the same path.
    document.set_order(quit, "V")?;
    document.set_order(start, "a0V")?;
    document.set_name(quit, Some("Leave"))?;
    let (again, _) = open(&written(&document)?)?;
    let quit = again
        .find(document.id(quit).ok_or("quit")?)
        .ok_or("read back")?;
    let mut after = String::new();
    again.write_stable_path(quit, &mut after);
    assert_eq!(after, before);
    Ok(())
}

// ---- the index of the documents ----

/// Files in memory.
#[derive(Default)]
struct Files(Vec<(String, String)>);

impl DocumentFiles for Files {
    fn list(&mut self, root: &str, found: &mut dyn FnMut(&str)) {
        for (path, _) in &self.0 {
            if path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
            {
                found(path);
            }
        }
    }

    fn read_head(&mut self, path: &str, out: &mut String) -> bool {
        out.clear();
        match self.0.iter().find(|(name, _)| name == path) {
            Some((_, text)) => {
                out.push_str(text);
                true
            }
            None => false,
        }
    }
}

fn scene_file(key: &str) -> String {
    format!("format = \"t3dd.scene.v1\"\nid = \"{key}\"\n")
}

#[test]
fn the_index_finds_documents_by_identity() -> Outcome {
    let one = "1f2c4a1b7e3d5f60-0000000000000001";
    let two = "1f2c4a1b7e3d5f60-0000000000000002";
    let mut files = Files(vec![
        ("scenes/level.scene.toml".to_owned(), scene_file(one)),
        ("scenes/city.scene/scene.toml".to_owned(), scene_file(two)),
        (
            "scenes/city.scene/objects/0a.toml".to_owned(),
            String::new(),
        ),
        ("scenes/copy.scene.toml".to_owned(), scene_file(one)),
        (
            "scenes/Level.scene.toml".to_owned(),
            scene_file("1f2c4a1b7e3d5f60-0000000000000003"),
        ),
        ("scenes/broken.scene.toml".to_owned(), "id = 1".to_owned()),
        (
            "other/far.scene.toml".to_owned(),
            scene_file("1f2c4a1b7e3d5f60-0000000000000004"),
        ),
    ]);
    let mut index = DocumentIndex::new();
    let report = index.build(&["scenes"], &mut files);
    assert_eq!(report.files, 5);
    assert_eq!(
        report.unreadable,
        vec!["scenes/broken.scene.toml".to_owned()]
    );
    let key =
        |text: &str| -> Result<DocumentKey, t3dd_base::BaseError> { Ok(DocumentKey(id(text)?)) };
    assert_eq!(
        index.path_of(key(two)?),
        Some("scenes/city.scene/scene.toml")
    );
    let duplicates: Vec<(DocumentKey, &str, &str)> = index.duplicates().collect();
    assert_eq!(
        duplicates,
        vec![(
            key(one)?,
            "scenes/copy.scene.toml",
            "scenes/level.scene.toml"
        )]
    );
    let clashes: Vec<(&str, &str)> = index.case_clashes().collect();
    assert_eq!(
        clashes,
        vec![("scenes/Level.scene.toml", "scenes/level.scene.toml")]
    );
    // Outside the roots: found by its hint, whose header carries the identity.
    let far = key("1f2c4a1b7e3d5f60-0000000000000004")?;
    assert!(
        index
            .resolve(far, Some("other/wrong.scene.toml"), &mut files)
            .is_err()
    );
    assert_eq!(
        index.resolve(far, Some("other/far.scene.toml"), &mut files)?,
        "other/far.scene.toml"
    );
    let missing = key("1f2c4a1b7e3d5f60-0000000000000009")?;
    assert_eq!(
        index
            .resolve(missing, Some("scenes/level.scene.toml"), &mut files)
            .map_err(|error| error.code()),
        Err(t3dd_scene::index::codes::DOCUMENT_NOT_FOUND),
        "a hint whose header carries another identity"
    );
    assert!(is_document_path("scenes/level.scene.toml"));
    Ok(())
}

// ---- allocation ----

#[test]
fn a_warm_writer_writes_again_without_allocating() -> Outcome {
    let (document, _) = open(WAREHOUSE)?;
    let mut writer = DocumentWriter::new();
    let mut out = String::new();
    writer.write_text(&document, &mut out)?;
    let mut result = Ok(Default::default());
    let counted = allocation_counter::measure(|| {
        out.clear();
        result = writer.write_text(&document, &mut out);
    })
    .count_total;
    result?;
    assert_eq!(out, WAREHOUSE);
    assert_eq!(counted, 0);
    Ok(())
}
