//! The tests of the document, the identities and the index (docs/design/scene.md §3.6, §3.8,
//! §3.10, §3.20, §3.22.2, §12; lot scene-L2): a document read then written gives its bytes
//! back; every field is written, so a default the code changes moves no document; what the
//! code does not know is kept, written back, and read again when its module returns;
//! identities drawn, derived, duplicated, dangling, copied; paths, names and order
//! keys; assets by identity, never by path; keys of source; screens without literal text,
//! their elements named by a stable path; the index of the documents of a project; nothing
//! removed is lost.

#![cfg(feature = "engine")]

mod common;

use t3dd_base::{AssetId, HasErrorCode, IdSource, RawHandle, SessionSeed, StableId};
use t3dd_command::Revision;
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, EcsError, FrozenTypes, Role, TypeRegistry};
use t3dd_math::WorldPosition;
use t3dd_reflect::value_as;
use t3dd_scene::document::{
    Document, DocumentError, DocumentKey, DocumentLimits, DocumentRead, DocumentWriter, ObjectSlot,
    OrderKeys, Removed, Replaced, codes,
};
use t3dd_scene::format::syntax::{SourceTree, read_source_tree, write_source_tree};
use t3dd_scene::format::{KeptReason, ReadReport, RecordReader, codes as format_codes};
use t3dd_scene::identity::{
    LookupError, ObjectRef, OrderPlacement, derived_id, is_order_key, order_key_between,
};
use t3dd_scene::index::{DocumentFiles, DocumentIndex, DocumentResolver};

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

/// A slot of a rack.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.slot")]
struct Slot {
    x: f32,
}

/// A rack: a list of tables, where a field unknown to a slot lies inside the value.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.rack")]
struct Rack {
    all: Vec<Slot>,
}

/// The mesh of a model: an asset, one level down.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.mesh_ref")]
struct MeshRef {
    #[reflect(default = AssetId::from_bits(0))]
    asset: AssetId,
}

/// A model, its asset inside a structure.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.model")]
struct Model {
    #[reflect(default = MeshRef { asset: AssetId::from_bits(0) })]
    mesh: MeshRef,
}

/// A holder of a slot.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.holder")]
struct Holder {
    slot: Slot,
}

/// A shelf: a list of optional holders, where a field unknown to a slot lies inside an
/// optional item, one level down.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.shelf")]
struct Shelf {
    all: Vec<Option<Holder>>,
}

/// A gallery: a list of optional meshes, an asset inside an optional item.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.gallery")]
struct Gallery {
    meshes: Vec<Option<MeshRef>>,
}

/// An album: assets in an optional list, and in lists of lists.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.album")]
struct Album {
    maybe: Option<Vec<AssetId>>,
    rows: Vec<Vec<AssetId>>,
}

impl Component for Album {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Album>().with_role(Role::Authored);
}

impl Component for Shelf {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Shelf>().with_role(Role::Authored);
}

impl Component for Gallery {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Gallery>().with_role(Role::Authored);
}

/// A value that moves but is never copied: its column refuses a copy.
#[derive(Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.owned")]
struct Owned {
    level: u32,
}

impl Component for Rack {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Rack>().with_role(Role::Authored);
}

impl Component for Model {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Model>().with_role(Role::Authored);
}

impl Component for Owned {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Owned>().with_role(Role::Authored);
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
        Rack::DECL,
        Model::DECL,
        Owned::DECL,
        Shelf::DECL,
        Gallery::DECL,
        Album::DECL,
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

/// The subjects of the remarks of `code`, in their order.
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

// ---- values graved, not inherited ----

/// A glow, as the code first declares it: each default the derived one.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.glow")]
struct Glow {
    level: f32,
    pulses: u32,
    tint: String,
}

impl Component for Glow {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Glow>().with_role(Role::Authored);
}

/// The same glow, of the same name and version, once the code changed every default.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.glow")]
struct GlowOfNewDefaults {
    level: f32,
    pulses: u32,
    tint: String,
}

impl Default for GlowOfNewDefaults {
    fn default() -> Self {
        Self {
            level: 0.5,
            pulses: 3,
            tint: "amber".to_owned(),
        }
    }
}

impl Component for GlowOfNewDefaults {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<GlowOfNewDefaults>().with_role(Role::Authored);
}

static GLOW_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Glow::DECL],
};

static GLOW_OF_NEW_DEFAULTS_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[GlowOfNewDefaults::DECL],
};

/// The types of a build that declares `set` alone.
fn types_of(set: &'static ComponentSet) -> Result<FrozenTypes, t3dd_ecs::EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(set);
    registry.freeze()
}

#[test]
fn default_change_does_not_change_documents() -> Outcome {
    let before = types_of(&GLOW_TYPES)?;
    let (mut document, mut ids) = drawn(31)?;
    // A glow added without a value takes the defaults of the code of the day; an author's
    // choice equals them on two fields of three.
    let (added_id, chosen_id) = (ids.next(), ids.next());
    let added = put(&mut document, added_id, None, Some("Added"), "a0")?;
    document.set_component(added, &before, &Glow::default(), &mut Replaced::default())?;
    let chosen = put(&mut document, chosen_id, None, Some("Chosen"), "a1")?;
    let choice = Glow {
        level: 2.0,
        ..Glow::default()
    };
    document.set_component(chosen, &before, &choice, &mut Replaced::default())?;
    let text = written(&document)?;
    // Every field is written, even equal to the default.
    for line in ["\nlevel = 0.0\n", "\nlevel = 2.0\n"] {
        assert_eq!(text.matches(line).count(), 1, "{line:?} in\n{text}");
    }
    for line in ["\npulses = 0\n", "\ntint = \"\"\n"] {
        assert_eq!(text.matches(line).count(), 2, "{line:?} in\n{text}");
    }
    // The code changes every default. The document reads what it wrote, not the new defaults,
    // with nothing filled; written again, it does not move by a byte.
    let after = types_of(&GLOW_OF_NEW_DEFAULTS_TYPES)?;
    let (reopened, report) = open_with(&text, &after)?;
    assert!(report.filled.is_empty(), "{:?}", report.filled);
    let key = after
        .key_of::<GlowOfNewDefaults>()
        .ok_or("the key of a glow")?;
    let glow_of = |id: StableId| -> Option<GlowOfNewDefaults> {
        let slot = reopened.find(id)?;
        value_as::<GlowOfNewDefaults>(reopened.component(slot, key)?).cloned()
    };
    let as_written = |level: f32| GlowOfNewDefaults {
        level,
        pulses: 0,
        tint: String::new(),
    };
    assert_eq!(glow_of(added_id), Some(as_written(0.0)));
    assert_eq!(glow_of(chosen_id), Some(as_written(2.0)));
    assert_eq!(written(&reopened)?, text);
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
        &mut Replaced::default(),
    )?;
    let expected = text.replacen(
        "position = [0.0, 0.0, 0.0]",
        "position = [5.0, 0.0, 0.0]",
        1,
    );
    assert_eq!(written(&document)?, expected);
    assert_eq!(document.object_revision(crate_slot), Some(Revision(1)));
    assert_eq!(document.object_revision(smoke), Some(Revision(0)));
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
        &mut Replaced::default(),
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
    let room = put(&mut document, ids.next(), None, Some("Room"), &order)?;
    let mut last = None;
    for _ in 0..3 {
        document.free_name(Some(room), "Crate", &mut name);
        document.order_key_for(Some(room), last, &mut order)?;
        let slot = put(&mut document, ids.next(), Some(room), Some(&name), &order)?;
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
        &mut Replaced::default(),
    )?;
    let mut copies = Vec::new();
    document.copy_subtrees(
        &[room],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    )?;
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
            "parent 1f2c4a1b7e3d5f60-00000000000000ff".to_owned(),
            "test.crate.target 1f2c4a1b7e3d5f60-00000000000000fe".to_owned()
        ],
        "the field, the type and the identity named"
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
    let outside = put(&mut document, ids.next(), None, Some("Outside"), "a0")?;
    let top = put(&mut document, ids.next(), None, Some("Top"), "a1")?;
    let child = put(&mut document, ids.next(), Some(top), Some("Child"), "a0")?;
    let pointing =
        |document: &mut Document, at: ObjectSlot| -> Result<Crate, Box<dyn std::error::Error>> {
            let target = document.id(at).ok_or("an object")?;
            Ok(Crate {
                target: Some(document.reference_to(target)),
                ..Crate::default()
            })
        };
    let to_child = pointing(&mut document, child)?;
    document.set_component(top, &types, &to_child, &mut Replaced::default())?;
    let to_outside = pointing(&mut document, outside)?;
    document.set_component(child, &types, &to_outside, &mut Replaced::default())?;
    let mut copies = Vec::new();
    document.copy_subtrees(
        &[top, child],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    )?;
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
    // neighbours, the same keys every run.
    let mut keys: Vec<String> = Vec::new();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut key = String::new();
    for _ in 0..2_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let at = usize::try_from(state % (keys.len() as u64 + 1))?;
        let before = at
            .checked_sub(1)
            .and_then(|left| keys.get(left))
            .map_or("", String::as_str);
        let after = keys.get(at).map(String::as_str);
        assert_eq!(
            order_key_between(before, after, &mut key),
            OrderPlacement::Between
        );
        assert!(is_order_key(&key));
        assert!(before < key.as_str() && after.is_none_or(|after| key.as_str() < after));
        keys.insert(at, key.clone());
    }
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(keys.iter().all(|key| key.len() <= 12), "keys stay short");
    assert_eq!(keys.first().map(String::as_str), Some("Zl"));
    // After a whole key, towards the next: never tied (an `a0` is no prefix to lengthen).
    assert_eq!(
        order_key_between("a0", Some("b0"), &mut key),
        OrderPlacement::Between
    );
    let middle = key.clone();
    assert_eq!(
        order_key_between(&middle, Some("b0"), &mut key),
        OrderPlacement::Between
    );
    assert!("a0" < middle.as_str() && middle < key && key.as_str() < "b0");
    // Two siblings of one key: no key between them, the edit gives them new ones.
    assert_eq!(
        order_key_between("a1", Some("a1"), &mut key),
        OrderPlacement::Tied
    );
    Ok(())
}

#[test]
fn paths_names_and_references_find_their_objects() -> Outcome {
    let mut ids = IdSource::new(SessionSeed(3), 1)?;
    let mut document = Document::create(DocumentKey(ids.next()));
    let level = put(&mut document, ids.next(), None, Some("Level"), "a0")?;
    let props = put(
        &mut document,
        ids.next(),
        Some(level),
        Some("Props/Old"),
        "a0",
    )?;
    let crate_a = put(&mut document, ids.next(), Some(props), Some("Crate"), "a0")?;
    let crate_b = put(&mut document, ids.next(), Some(props), Some("Crate"), "a1")?;
    let unnamed = put(&mut document, ids.next(), Some(level), None, "a1")?;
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
    reparent(&mut document, crate_b, None)?;
    assert_eq!(document.descendants(level), Some(3));
    assert_eq!(document.descendants(props), Some(1));
    assert_eq!(
        reparent(&mut document, level, Some(crate_a)).map_err(|error| error.code()),
        Err(codes::HIERARCHY_CYCLE),
        "a cycle refused"
    );
    assert_eq!(remove(&mut document, props, &types(true)?)?.len(), 2);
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
    let first = put(&mut document, ids.next(), None, Some("A"), &order)?;
    document.order_key_for(None, Some(first), &mut order)?;
    let last = put(&mut document, ids.next(), None, Some("C"), &order)?;
    document.order_key_for(None, Some(first), &mut order)?;
    put(&mut document, ids.next(), None, Some("B"), &order)?;
    document.order_key_for(None, None, &mut order)?;
    put(&mut document, ids.next(), None, Some("Start"), &order)?;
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
        &mut Replaced::default(),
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
    let slot = put(&mut document, ids.next(), None, Some("Far"), "a0")?;
    document.set_component(
        slot,
        &types,
        &Placement {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        },
        &mut Replaced::default(),
    )?;
    document.set_component(
        slot,
        &types,
        &Path {
            points: vec![WorldPosition::from_array(position)],
            ..Path::default()
        },
        &mut Replaced::default(),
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
    let root = put(&mut document, ids.next(), None, Some("Menu"), "a0")?;
    let start = put(&mut document, ids.next(), Some(root), Some("Start"), "a0")?;
    let quit = put(&mut document, ids.next(), Some(root), Some("Quit"), "a1")?;
    let mut before = String::new();
    document.write_stable_path(quit, &mut before);
    let parts: Vec<&str> = before.split('/').collect();
    assert_eq!(
        parts.len(),
        3,
        "the screen, then its root, then the element"
    );
    // Reordered, renamed, written and read again: the same path.
    // To the head: a move to another place, by `move_object`; a key in its place, by
    // `set_order`.
    document.move_object(quit, Some(root), None, "V")?;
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

// ---- the first review of the lot ----

/// A document of identities drawn from `seed`, and its source of identities.
fn drawn(seed: u64) -> Result<(Document, IdSource), Box<dyn std::error::Error>> {
    let mut ids = IdSource::new(SessionSeed(seed), 1)?;
    let document = Document::create(DocumentKey(ids.next()));
    Ok((document, ids))
}

#[test]
fn a_source_under_another_is_copied_with_it_once() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(21)?;
    let parent = put(&mut document, ids.next(), None, Some("Parent"), "a0")?;
    let child = put(&mut document, ids.next(), Some(parent), Some("Child"), "a0")?;
    let mut copies = Vec::new();
    document.copy_subtrees(
        &[child, parent],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    )?;
    assert_eq!(copies.len(), 1);
    assert_eq!(document.len(), 4, "the parent and its child, once");
    let copy = *copies.first().ok_or("the copy")?;
    assert_eq!(document.name(copy), Some("Parent"));
    assert_eq!(document.descendants(copy), Some(1));
    Ok(())
}

#[test]
fn a_copy_holding_an_identity_twice_is_refused() -> Outcome {
    let types = types(true)?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Top\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n";
    let (mut document, _) = open(text)?;
    let top = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("top")?;
    let mut ids = IdSource::new(SessionSeed(22), 1)?;
    let mut copies = Vec::new();
    let refused = document.copy_subtrees(
        &[top],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    );
    assert_eq!(refused.map_err(|error| error.code()), Err(codes::READ_ONLY));
    assert_eq!(document.len(), 3);
    Ok(())
}

#[test]
fn a_copy_is_all_or_nothing() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(23)?;
    let top = put(&mut document, ids.next(), None, Some("Top"), "a0")?;
    let first = put(&mut document, ids.next(), Some(top), Some("First"), "a0")?;
    let second = put(&mut document, ids.next(), Some(top), Some("Second"), "a1")?;
    document.set_component(first, &types, &Crate::default(), &mut Replaced::default())?;
    document.set_component(
        second,
        &types,
        &Owned { level: 3 },
        &mut Replaced::default(),
    )?;
    let before = written(&document)?;
    let mut copies = Vec::new();
    let refused = document.copy_subtrees(
        &[top],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    );
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(EcsError::NotCopyable.code()),
        "a value that is never copied"
    );
    assert!(copies.is_empty());
    assert_eq!(document.len(), 3);
    assert_eq!(document.descendants(top), Some(2));
    assert_eq!(document.children(None).count(), 1);
    assert_eq!(written(&document)?, before);
    Ok(())
}

#[test]
fn a_free_name_ignores_numbers_out_of_reach() -> Outcome {
    let (mut document, mut ids) = drawn(24)?;
    put(
        &mut document,
        ids.next(),
        None,
        Some("Crate 4000000000"),
        "a0",
    )?;
    put(
        &mut document,
        ids.next(),
        None,
        Some("Crate 18446744073709551615"),
        "a1",
    )?;
    put(&mut document, ids.next(), None, Some("Crate"), "a2")?;
    let mut name = String::new();
    document.free_name(None, "Crate", &mut name);
    assert_eq!(name, "Crate 2");
    Ok(())
}

#[test]
fn a_corrected_invalid_value_does_not_come_back() -> Outcome {
    let types = types(true)?;
    let text = one_object(
        "\n[object.\"test.crate@2\"]\nlabel = \"x\"\nmass = \"heavy\"\nkind = \"fixed\"\ntags = []\ncount = 1\n",
    );
    let (mut document, _) = open(&text)?;
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the object")?;
    assert_eq!(document.kept_blocks(slot).count(), 1);
    document.set_component(
        slot,
        &types,
        &Crate {
            label: "x".to_owned(),
            mass: 2.0,
            count: 1,
            ..Crate::default()
        },
        &mut Replaced::default(),
    )?;
    let corrected = written(&document)?;
    assert_eq!(corrected, text.replace("\"heavy\"", "2.0"));
    let (again, report) = open(&corrected)?;
    assert_eq!(report.kept, 0);
    let slot = again
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("read back")?;
    assert_eq!(again.kept_blocks(slot).count(), 0);
    Ok(())
}

#[test]
fn a_replaced_value_drops_the_unknown_fields_inside_it() -> Outcome {
    let types = types(true)?;
    let text = one_object(
        "\n[object.\"test.rack@1\"]\nall = [\n  { x = 1.0 },\n  { x = 2.0, extra = 1 },\n]\n",
    );
    assert_eq!(canonical(&text)?, text);
    let (mut document, _) = open(&text)?;
    assert_eq!(written(&document)?, text, "put back in its place");
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("the rack")?;
    document.set_component(
        slot,
        &types,
        &Rack {
            all: vec![Slot { x: 2.0 }],
        },
        &mut Replaced::default(),
    )?;
    assert_eq!(
        written(&document)?,
        one_object("\n[object.\"test.rack@1\"]\nall = [\n  { x = 2.0 },\n]\n"),
        "never put back in another place"
    );
    Ok(())
}

#[test]
fn a_loose_block_stays_in_its_place() -> Outcome {
    let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
    for rank in 1..=10_u32 {
        if rank == 2 {
            text.push_str("\n[[object]]\nid = \"not an identity\"\nname = \"Second\"\n");
        } else {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\nname = \"Object {rank}\"\n"
            ));
        }
    }
    let (document, _) = open(&text)?;
    assert_eq!(document.loose_blocks().count(), 1);
    assert_eq!(written(&document)?, text);
    // Before any object: written in the header, in its place.
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"not an identity\"\nname = \"First\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Second\"\n";
    let (document, _) = open(text)?;
    assert_eq!(document.loose_blocks().count(), 1);
    assert_eq!(written(&document)?, text);
    Ok(())
}

#[test]
fn a_copy_has_no_key_of_source() -> Outcome {
    let types = types(true)?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\nname = \"Imported\"\nsource_key = \"2O2Fr$t4X7Zf8NOew3FLOH\"\n";
    let (mut document, _) = open(text)?;
    let source = document
        .find(id("1f2c4a1b7e3d5f60-000000000000002a")?)
        .ok_or("source")?;
    let mut ids = IdSource::new(SessionSeed(25), 1)?;
    let mut copies = Vec::new();
    document.copy_subtrees(
        &[source],
        None,
        last_child(&document, None),
        &types,
        &mut ids,
        &mut copies,
    )?;
    let copy = *copies.first().ok_or("the copy")?;
    assert_eq!(document.source_key(copy), None);
    assert_eq!(written(&document)?.matches("source_key").count(), 1);
    Ok(())
}

#[test]
fn a_read_only_object_neither_gains_nor_loses_children() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Twin\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Twin again\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Child\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"Free\"\n";
    let (mut document, _) = open(text)?;
    let twin = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("twin")?;
    let child = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000002")?)
        .ok_or("child")?;
    let free = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000003")?)
        .ok_or("free")?;
    let read_only = Err(codes::READ_ONLY);
    assert_eq!(
        document
            .set_parent(free, Some(twin), None)
            .map_err(|error| error.code()),
        read_only,
        "moved under a read-only object"
    );
    assert_eq!(
        document
            .set_parent(child, None, None)
            .map_err(|error| error.code()),
        read_only,
        "moved out of a read-only object"
    );
    let new = id("1f2c4a1b7e3d5f60-0000000000000009")?;
    assert_eq!(
        document
            .insert_object(new, Some(twin), None, None, "a0")
            .map(|_| ())
            .map_err(|error| error.code()),
        read_only
    );
    assert_eq!(document.descendants(twin), Some(1));
    Ok(())
}

#[test]
fn lookups_a_free_name_and_a_removal_into_a_kept_buffer_allocate_nothing() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(26)?;
    let level = put(&mut document, ids.next(), None, Some("Level"), "a0")?;
    let mut items = Vec::new();
    for rank in 0..20_u32 {
        let order = format!("a{rank}");
        items.push(put(
            &mut document,
            ids.next(),
            Some(level),
            Some("Item"),
            &order,
        )?);
    }
    let mut found = Vec::with_capacity(32);
    let mut name = String::with_capacity(64);
    let mut removed = Removed::default();
    document.find_path("/Level/Item", &mut found)?;
    document.free_name(Some(level), "Item", &mut name);
    let first = *items.first().ok_or("an item")?;
    let second = *items.get(1).ok_or("an item")?;
    // Warm: the buffer of the removal takes its capacity from the first one.
    document.remove_subtree(first, &types, &mut removed)?;
    let mut result = Ok(());
    let counted = allocation_counter::measure(|| {
        let _ = document.find_path("/Level/Item", &mut found);
        document.free_name(Some(level), "Item", &mut name);
        result = document.remove_subtree(second, &types, &mut removed);
    })
    .count_total;
    result?;
    assert_eq!(removed.len(), 1);
    assert_eq!(found.len(), 19);
    assert_eq!(name, "Item 2");
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn an_asset_path_inside_a_structure_is_refused_on_its_line() -> Outcome {
    let text =
        one_object("\n[object.\"test.model@1\"]\nmesh = { asset = \"meshes/crate.mesh\" }\n");
    let (_, report) = open(&text)?;
    let refused: Vec<(String, u32)> = report
        .remarks
        .of(format_codes::ASSET_PATH_REFUSED)
        .map(|remark| (report.remarks.subject(remark).to_owned(), remark.spot.line))
        .collect();
    assert_eq!(refused, vec![("asset".to_owned(), 7)]);
    Ok(())
}

#[test]
fn a_link_between_twin_files_follows_its_hint() -> Outcome {
    let key = "1f2c4a1b7e3d5f60-0000000000000001";
    let mut files = Files(vec![
        ("scenes/level.scene.toml".to_owned(), scene_file(key)),
        ("scenes/level copy.scene.toml".to_owned(), scene_file(key)),
    ]);
    let mut index = DocumentIndex::new();
    index.build(&["scenes"], &mut files);
    let key = DocumentKey(id(key)?);
    assert_eq!(
        index.resolve(key, Some("scenes/level.scene.toml"), &mut files)?,
        "scenes/level.scene.toml"
    );
    assert_eq!(
        index.resolve(key, Some("scenes/level copy.scene.toml"), &mut files)?,
        "scenes/level copy.scene.toml"
    );
    Ok(())
}

#[test]
fn siblings_after_whole_keys_are_never_tied() -> Outcome {
    let (mut document, mut ids) = drawn(27)?;
    let a = put(&mut document, ids.next(), None, Some("A"), "a0")?;
    put(&mut document, ids.next(), None, Some("C"), "b0")?;
    let mut order = String::new();
    assert_eq!(
        document.order_key_for(None, Some(a), &mut order)?,
        OrderPlacement::Between
    );
    let b = put(&mut document, ids.next(), None, Some("B"), &order)?;
    assert_eq!(
        document.order_key_for(None, Some(b), &mut order)?,
        OrderPlacement::Between
    );
    put(&mut document, ids.next(), None, Some("B2"), &order)?;
    let text = written(&document)?;
    let names: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("name = "))
        .collect();
    assert_eq!(names, vec!["\"A\"", "\"B\"", "\"B2\"", "\"C\""]);
    Ok(())
}

#[test]
fn keys_added_at_the_end_stay_short() -> Outcome {
    let mut last = String::new();
    let mut next = String::new();
    for _ in 0..1000 {
        order_key_between(&last, None, &mut next);
        core::mem::swap(&mut last, &mut next);
    }
    assert!(last.len() <= 4, "{last}");
    Ok(())
}

#[test]
fn tied_siblings_get_new_keys_in_their_order() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"First\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Second\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"Third\"\n";
    let (mut document, _) = open(text)?;
    let first = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("first")?;
    let mut order = String::new();
    assert_eq!(
        document.order_key_for(None, Some(first), &mut order)?,
        OrderPlacement::Renewed
    );
    let mut renewed: Vec<(Option<StableId>, String)> = document
        .renewed_order_keys()
        .map(|(slot, old)| (document.id(slot), old.to_owned()))
        .collect();
    renewed.sort_unstable();
    let former = |rank: u64| -> Result<(Option<StableId>, String), t3dd_base::BaseError> {
        Ok((
            Some(id(&format!("1f2c4a1b7e3d5f60-{rank:016x}"))?),
            String::new(),
        ))
    };
    assert_eq!(
        renewed,
        vec![former(1)?, former(2)?, former(3)?],
        "no key before"
    );
    let new = id("1f2c4a1b7e3d5f60-00000000000000ff")?;
    put(&mut document, new, None, Some("Inserted"), &order)?;
    let (again, _) = open(&written(&document)?)?;
    let text = written(&again)?;
    let names: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix("name = "))
        .collect();
    assert_eq!(
        names,
        vec!["\"First\"", "\"Inserted\"", "\"Second\"", "\"Third\""]
    );
    Ok(())
}

#[test]
fn an_empty_name_is_a_path_by_identity() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"\"\n";
    let (document, _) = open(text)?;
    let slot = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("the object")?;
    let mut path = String::new();
    document.write_path(slot, &mut path);
    assert_eq!(path, "/1f2c4a1b7e3d5f60-0000000000000001");
    assert_eq!(document.resolve(&ObjectRef::parse(&path)?), Ok(slot));
    assert_eq!(written(&document)?, text, "the empty name written back");
    // Named empty by an edit: the same.
    let (mut document, mut ids) = drawn(29)?;
    let slot = put(&mut document, ids.next(), None, Some("Named"), "a0")?;
    document.set_name(slot, Some(""))?;
    path.clear();
    document.write_path(slot, &mut path);
    assert_eq!(document.resolve(&ObjectRef::parse(&path)?), Ok(slot));
    Ok(())
}

#[test]
fn an_order_key_outside_the_digits_is_said_and_kept() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Odd\"\norder = \"a_1\"\n";
    let (mut document, report) = open(text)?;
    assert_eq!(said(&report, format_codes::VALUE_INVALID), vec!["order"]);
    let odd = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("odd")?;
    let mut order = String::new();
    document.order_key_for(None, Some(odd), &mut order)?;
    put(
        &mut document,
        id("1f2c4a1b7e3d5f60-0000000000000002")?,
        None,
        Some("Next"),
        &order,
    )?;
    let written = written(&document)?;
    assert!(written.contains("order = \"a_1\""), "kept as it is");
    assert!(written.find("\"Odd\"") < written.find("\"Next\""));
    Ok(())
}

#[test]
fn the_index_reads_no_object() -> Outcome {
    // A file read whole: the header is cut at its first object, whatever follows.
    let header = scene_file("1f2c4a1b7e3d5f60-0000000000000001");
    let objects = |count: u32| {
        let mut text = header.clone();
        for rank in 0..count {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\n"
            ));
        }
        text
    };
    let counted = |text: String| -> Result<u64, Box<dyn std::error::Error>> {
        let mut files = Files(vec![("scenes/level.scene.toml".to_owned(), text)]);
        let mut index = DocumentIndex::new();
        let counted = allocation_counter::measure(|| {
            index.build(&["scenes"], &mut files);
        })
        .count_total;
        assert_eq!(index.len(), 1);
        Ok(counted)
    };
    assert_eq!(counted(objects(1000))?, counted(objects(1))?);
    Ok(())
}

#[test]
fn the_next_key_without_its_last_character_lies_between() -> Outcome {
    let mut key = String::new();
    assert_eq!(
        order_key_between("a", Some("a00"), &mut key),
        OrderPlacement::Between
    );
    assert_eq!(key, "a0");
    Ok(())
}

#[test]
fn siblings_of_one_key_are_written_by_identity_whatever_their_order() -> Outcome {
    let make = |first: &str, second: &str| -> Result<String, Box<dyn std::error::Error>> {
        let (mut document, _) = drawn(28)?;
        put(&mut document, id(first)?, None, Some(first), "a0")?;
        put(&mut document, id(second)?, None, Some(second), "a0")?;
        written(&document)
    };
    let low = "1f2c4a1b7e3d5f60-0000000000000001";
    let high = "1f2c4a1b7e3d5f60-0000000000000002";
    let one = make(low, high)?;
    assert_eq!(make(high, low)?, one);
    assert!(one.find(low) < one.find(high));
    Ok(())
}

/// The names of the objects of `text`, in the order of the file.
fn names_in(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.strip_prefix("name = "))
        .collect()
}

/// The objects of `text`, whose names and order keys are given, opened; `name` inserted right
/// after the object named `after`; the names in the order of the file written then read again.
fn inserted_after(
    objects: &[(&str, Option<&str>)],
    after: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
    for (rank, (name, order)) in objects.iter().enumerate() {
        text.push_str(&format!(
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{:016x}\"\nname = \"{name}\"\n",
            rank + 1
        ));
        if let Some(order) = order {
            text.push_str(&format!("order = \"{order}\"\n"));
        }
    }
    let (mut document, _) = open(&text)?;
    let after = document
        .slots()
        .find(|&slot| document.name(slot) == Some(after))
        .ok_or("the object to insert after")?;
    let mut order = String::new();
    let placement = document.order_key_for(None, Some(after), &mut order)?;
    assert_ne!(placement, OrderPlacement::Tied, "a key found");
    put(
        &mut document,
        id("1f2c4a1b7e3d5f60-00000000000000ff")?,
        None,
        Some("New"),
        &order,
    )?;
    let (again, _) = open(&written(&document)?)?;
    let text = written(&again)?;
    Ok(names_in(&text).into_iter().map(str::to_owned).collect())
}

#[test]
fn a_renewal_takes_in_the_siblings_above_until_the_keys_fit() -> Outcome {
    let names = inserted_after(
        &[
            ("First", None),
            ("Second", None),
            ("Third", None),
            ("Fourth", Some("b0")),
        ],
        "First",
    )?;
    assert_eq!(
        names,
        [
            "\"First\"",
            "\"New\"",
            "\"Second\"",
            "\"Third\"",
            "\"Fourth\""
        ]
    );
    let names = inserted_after(
        &[
            ("A", Some("x")),
            ("B", Some("x0")),
            ("C", Some("x0")),
            ("D", Some("x00")),
        ],
        "B",
    )?;
    assert_eq!(names, ["\"A\"", "\"B\"", "\"New\"", "\"C\"", "\"D\""]);
    Ok(())
}

#[test]
fn renewed_keys_stay_short() -> Outcome {
    let (mut document, mut ids) = drawn(31)?;
    for rank in 0..500_u32 {
        put(
            &mut document,
            ids.next(),
            None,
            Some(&format!("Root {rank}")),
            "",
        )?;
    }
    let mut order = String::new();
    let named = |document: &Document, name: &str| {
        document
            .slots()
            .find(|&slot| document.name(slot) == Some(name))
            .ok_or("a root")
    };
    let last = named(&document, "Root 499")?;
    document.order_key_for(None, Some(last), &mut order)?;
    put(&mut document, ids.next(), None, Some("Appended"), &order)?;
    let first = named(&document, "Root 0")?;
    assert_eq!(
        document.order_key_for(None, Some(first), &mut order)?,
        OrderPlacement::Renewed
    );
    put(&mut document, ids.next(), None, Some("Inserted"), &order)?;
    let longest = document
        .slots()
        .filter_map(|slot| document.order(slot))
        .map(str::len)
        .max()
        .unwrap_or_default();
    assert!(longest <= 6, "{longest}");
    Ok(())
}

#[test]
fn set_order_refuses_a_key_outside_the_digits() -> Outcome {
    let (mut document, mut ids) = drawn(32)?;
    let slot = put(&mut document, ids.next(), None, Some("Keyed"), "a0")?;
    assert_eq!(
        document
            .set_order(slot, "a_1")
            .map_err(|error| error.code()),
        Err(t3dd_base::codes::TEXT_INVALID)
    );
    assert_eq!(document.order(slot), Some("a0"), "nothing changed");
    assert!(!document.set_order(slot, "a0")?, "the same key");
    assert!(document.set_order(slot, "a1")?, "a new key");
    assert_eq!(document.order(slot), Some("a1"));
    Ok(())
}

#[test]
fn an_unknown_field_inside_an_optional_item_is_kept() -> Outcome {
    let text = one_object(
        "\n[object.\"test.shelf@1\"]\nall = [\n  { slot = { x = 1.0 } },\n  { slot = { x = 2.0, extra = 1 } },\n]\n",
    );
    assert_eq!(canonical(&text)?, text);
    let (document, _) = open(&text)?;
    assert_eq!(written(&document)?, text, "never lost");
    Ok(())
}

#[test]
fn an_asset_path_inside_an_optional_item_is_refused() -> Outcome {
    let text = one_object(
        "\n[object.\"test.gallery@1\"]\nmeshes = [\n  { asset = \"meshes/crate.mesh\" },\n]\n",
    );
    let (_, report) = open(&text)?;
    assert_eq!(
        said(&report, format_codes::ASSET_PATH_REFUSED),
        vec!["asset"]
    );
    Ok(())
}

#[test]
fn an_asset_path_in_a_list_inside_a_list_or_an_option_is_refused() -> Outcome {
    let text = one_object(
        "\n[object.\"test.album@1\"]\nmaybe = [\"meshes/a.mesh\"]\nrows = [[\"meshes/b.mesh\"]]\n",
    );
    let (_, report) = open(&text)?;
    let mut refused = said(&report, format_codes::ASSET_PATH_REFUSED);
    refused.sort_unstable();
    assert_eq!(refused, vec!["maybe", "rows"]);
    Ok(())
}

#[test]
fn keys_made_after_a_key_outside_the_digits_are_of_the_digits() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"A\"\norder = \"a_1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"B\"\norder = \"b\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"C\"\norder = \"b\"\n";
    let (mut document, _) = open(text)?;
    let slot = |document: &Document, rank: u64| -> Result<ObjectSlot, Box<dyn std::error::Error>> {
        let found = document.find(id(&format!("1f2c4a1b7e3d5f60-{rank:016x}"))?);
        Ok(found.ok_or("an object")?)
    };
    let (a, b) = (slot(&document, 1)?, slot(&document, 2)?);
    // A probe under another parent takes each key made: `set_order` refuses any other.
    let probe = put(
        &mut document,
        id("1f2c4a1b7e3d5f60-00000000000000ee")?,
        Some(b),
        None,
        "",
    )?;
    let mut order = String::new();
    document.order_key_for(None, Some(a), &mut order)?;
    document.set_order(probe, &order)?;
    assert_eq!(
        document.order_key_for(None, Some(b), &mut order)?,
        OrderPlacement::Renewed
    );
    document.set_order(probe, &order)?;
    let renewed: Vec<String> = document
        .renewed_order_keys()
        .filter_map(|(slot, _)| document.order(slot).map(str::to_owned))
        .collect();
    assert!(!renewed.is_empty());
    for key in renewed {
        document.set_order(probe, &key)?;
    }
    Ok(())
}

#[test]
fn no_key_is_renewed_under_a_parent_read_only() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000007\"\nname = \"Parent\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000007\"\nname = \"Twin\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"One\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000007\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Two\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000007\"\n";
    let (mut document, _) = open(text)?;
    let parent = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000007")?)
        .ok_or("the parent")?;
    let one = document
        .find(id("1f2c4a1b7e3d5f60-0000000000000001")?)
        .ok_or("the first child")?;
    let before = written(&document)?;
    let mut order = String::new();
    let refused = document.order_key_for(Some(parent), Some(one), &mut order);
    assert_eq!(refused.map_err(|error| error.code()), Err(codes::READ_ONLY));
    assert_eq!(document.renewed_order_keys().count(), 0, "nothing renewed");
    assert_eq!(written(&document)?, before, "the document unchanged");
    Ok(())
}

// ---- conformity of the lot: siblings, removals given back, infinities, read only ----

/// The sibling under `parent` after which the key `order` of the object `id` goes, found by a
/// walk of the children (`moving` left out): what a tool that does not know the place does
/// before it puts an object; the document itself is always given the place.
fn place_for(
    document: &Document,
    parent: Option<ObjectSlot>,
    (order, id): (&str, StableId),
    moving: Option<ObjectSlot>,
) -> Option<ObjectSlot> {
    document
        .children(parent)
        .filter(|&slot| Some(slot) != moving)
        .filter(|&slot| {
            (
                document.order(slot).unwrap_or(""),
                document.id(slot).unwrap_or(id),
            ) < (order, id)
        })
        .last()
}

/// Adds the object `id` under `parent`, in the place of its key.
fn put(
    document: &mut Document,
    id: StableId,
    parent: Option<ObjectSlot>,
    name: Option<&str>,
    order: &str,
) -> Result<ObjectSlot, DocumentError> {
    let after = place_for(document, parent, (order, id), None);
    document.insert_object(id, parent, after, name, order)
}

/// Moves `slot` under `parent`, in the place of its key.
fn reparent(
    document: &mut Document,
    slot: ObjectSlot,
    parent: Option<ObjectSlot>,
) -> Result<(), DocumentError> {
    let id = document.id(slot).ok_or(DocumentError::Stale)?;
    let order = document.order(slot).unwrap_or("").to_owned();
    let after = place_for(document, parent, (&order, id), Some(slot));
    document.set_parent(slot, parent, after)
}

/// The last child of `parent`: where copies go after.
fn last_child(document: &Document, parent: Option<ObjectSlot>) -> Option<ObjectSlot> {
    document.children(parent).last()
}

/// Removes `slot` and what is under it; all it took.
fn remove(
    document: &mut Document,
    slot: ObjectSlot,
    types: &FrozenTypes,
) -> Result<Removed, DocumentError> {
    let mut removed = Removed::default();
    document.remove_subtree(slot, types, &mut removed)?;
    Ok(removed)
}

/// The sibling a removed subtree came after, still in the document.
fn after_of(document: &Document, removed: &Removed) -> Option<ObjectSlot> {
    removed.after().and_then(|id| document.find(id))
}

/// The slot of the object of identity `rank` (`1f2c4a1b7e3d5f60-<rank>`) of `document`.
fn object(document: &Document, rank: u64) -> Result<ObjectSlot, Box<dyn std::error::Error>> {
    let found = document.find(id(&format!("1f2c4a1b7e3d5f60-{rank:016x}"))?);
    Ok(found.ok_or("an object")?)
}

#[test]
fn a_restore_that_fails_changes_nothing_and_can_be_played_again() -> Outcome {
    let types = types(true)?;
    let (mut document, _) = open(WAREHOUSE)?;
    let floor = object(&document, 0x07)?;
    let removed = remove(&mut document, floor, &types)?;
    // An empty document, then types that do not hold the values given back: refused at the
    // first value, before any object comes back.
    document.clear();
    let empty = written(&document)?;
    let mut registry = TypeRegistry::new();
    registry.declare(&UI_TYPES);
    let others = registry.freeze()?;
    assert!(document.restore_subtree(&removed, None, &others).is_err());
    assert_eq!(document.len(), 0, "no object came back");
    assert_eq!(written(&document)?, empty, "the same bytes");
    // Played again with its types: all of it comes back.
    document.restore_subtree(&removed, None, &types)?;
    assert_eq!(document.len(), 3);
    Ok(())
}

#[test]
fn dangling_references_follow_the_edits() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(37)?;
    let x = put(&mut document, ids.next(), None, Some("X"), "a0")?;
    let y = put(&mut document, ids.next(), None, Some("Y"), "a1")?;
    let holder = put(&mut document, ids.next(), None, Some("Holder"), "a2")?;
    let pointing =
        |document: &mut Document, at: ObjectSlot| -> Result<Crate, Box<dyn std::error::Error>> {
            let target = document.id(at).ok_or("an object")?;
            Ok(Crate {
                target: Some(document.reference_to(target)),
                ..Crate::default()
            })
        };
    // Named X, then Y: X removed leaves nothing dangling, Y removed does.
    let to_x = pointing(&mut document, x)?;
    document.set_component(holder, &types, &to_x, &mut Replaced::default())?;
    let to_y = pointing(&mut document, y)?;
    document.set_component(holder, &types, &to_y, &mut Replaced::default())?;
    assert_eq!(remove(&mut document, x, &types)?.dangling().count(), 0);
    let removed = remove(&mut document, y, &types)?;
    let dangling: Vec<(Option<StableId>, String)> = removed
        .dangling()
        .map(|reference| (Some(reference.owner), reference.field.to_owned()))
        .collect();
    assert_eq!(
        dangling,
        vec![(document.id(holder), "test.crate.target".to_owned())]
    );
    Ok(())
}

#[test]
fn a_sibling_of_another_parent_anchors_nothing() -> Outcome {
    let (mut document, mut ids) = drawn(38)?;
    let a = put(&mut document, ids.next(), None, Some("A"), "a0")?;
    let child = put(&mut document, ids.next(), Some(a), Some("Child"), "a0")?;
    let mut order = String::new();
    assert_eq!(
        document
            .order_key_for(None, Some(child), &mut order)
            .map_err(|error| error.code()),
        Err(codes::ORDER_ANCHOR_INVALID),
        "a child of A is no sibling of the roots"
    );
    Ok(())
}

#[test]
fn a_move_checks_the_object_before_its_key() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(39)?;
    let gone = put(&mut document, ids.next(), None, Some("Gone"), "a0")?;
    drop(remove(&mut document, gone, &types)?);
    assert_eq!(
        document
            .move_object(gone, None, None, "a_1")
            .map_err(|error| error.code()),
        Err(codes::OBJECT_STALE),
        "as set_order says it"
    );
    Ok(())
}

#[test]
fn removing_then_restoring_gives_the_same_bytes() -> Outcome {
    let types = types(true)?;
    let (mut document, _) = open(WAREHOUSE)?;
    let before = written(&document)?;
    // The floor with both crates under it, a crate with a block of an absent module, an
    // unknown field, comments and a track, a crate with a key of source and metadata.
    for rank in [0x07_u64, 0x2a, 0x2b] {
        let slot = object(&document, rank)?;
        let removed = remove(&mut document, slot, &types)?;
        assert_ne!(written(&document)?, before, "{rank:x} removed");
        // The numbers of the references change at a compaction: the removal keeps its own.
        document.compact();
        let after = after_of(&document, &removed);
        let restored = document.restore_subtree(&removed, after, &types)?;
        assert_eq!(
            document.id(restored),
            Some(id(&format!("1f2c4a1b7e3d5f60-{rank:016x}"))?)
        );
        assert_eq!(written(&document)?, before, "{rank:x} given back");
    }
    Ok(())
}

#[test]
fn a_removal_lists_the_references_it_leaves_dangling() -> Outcome {
    let types = types(true)?;
    let (mut document, _) = open(WAREHOUSE)?;
    let gone = object(&document, 0x2b)?;
    let removed = remove(&mut document, gone, &types)?;
    let dangling: Vec<(StableId, String, StableId)> = removed
        .dangling()
        .map(|reference| {
            (
                reference.owner,
                reference.field.to_owned(),
                reference.target,
            )
        })
        .collect();
    assert_eq!(
        dangling,
        vec![(
            id("1f2c4a1b7e3d5f60-000000000000002a")?,
            "test.crate.target".to_owned(),
            id("1f2c4a1b7e3d5f60-000000000000002b")?
        )]
    );
    Ok(())
}

#[test]
fn replacing_then_restoring_a_component_gives_the_same_bytes() -> Outcome {
    let types = types(true)?;
    // An unknown field inside the value.
    let text = one_object(
        "\n[object.\"test.rack@1\"]\nall = [\n  { x = 1.0 },\n  { x = 2.0, extra = 1 },\n]\n",
    );
    let (mut document, _) = open(&text)?;
    let slot = object(&document, 0x2a)?;
    let key = types.key_of::<Rack>().ok_or("the key of a rack")?;
    let old = document
        .component(slot, key)
        .and_then(|value| value_as::<Rack>(value))
        .cloned()
        .ok_or("the rack")?;
    let mut replaced = Replaced::default();
    document.set_component(slot, &types, &Rack::default(), &mut replaced)?;
    assert_eq!(replaced.fields().count(), 1);
    document.set_component(slot, &types, &old, &mut Replaced::default())?;
    document.restore_component(slot, &replaced)?;
    assert_eq!(written(&document)?, text, "the unknown field given back");
    // A value kept as it was, invalid.
    let text = one_object("\n[object.\"test.rack@1\"]\nall = \"none\"\n");
    let (mut document, _) = open(&text)?;
    let slot = object(&document, 0x2a)?;
    let mut replaced = Replaced::default();
    document.set_component(slot, &types, &Rack::default(), &mut replaced)?;
    assert_eq!(replaced.blocks().count(), 1);
    document.remove_component(slot, key, &mut Replaced::default())?;
    document.restore_component(slot, &replaced)?;
    assert_eq!(written(&document)?, text, "the kept block given back");
    Ok(())
}

#[test]
fn a_kept_block_is_removed_by_its_name_and_given_back() -> Outcome {
    let (mut document, _) = open(WAREHOUSE)?;
    let before = written(&document)?;
    let slot = object(&document, 0x2a)?;
    let mut replaced = Replaced::default();
    document.remove_kept_blocks(slot, "audio.emitter", &mut replaced)?;
    assert_eq!(replaced.blocks().count(), 1);
    assert!(!written(&document)?.contains("audio.emitter"));
    document.restore_component(slot, &replaced)?;
    assert_eq!(written(&document)?, before);
    Ok(())
}

#[test]
fn infinities_in_a_component_round_trip() -> Outcome {
    let text = one_object(
        "\n[object.\"test.numbers@1\"]\nsingle = -inf\ndouble = inf\nbig = 0\nsmall = 0\n",
    );
    assert_eq!(canonical(&text)?, text);
    let (document, report) = open(&text)?;
    assert_eq!(report.remarks.list().len(), 0, "read without a remark");
    let key = types(true)?
        .key_of::<Numbers>()
        .ok_or("the key of numbers")?;
    let numbers = document
        .component(object(&document, 0x2a)?, key)
        .and_then(|value| value_as::<Numbers>(value))
        .cloned()
        .ok_or("the numbers")?;
    assert_eq!(
        (numbers.single, numbers.double),
        (f32::NEG_INFINITY, f64::INFINITY)
    );
    assert_eq!(written(&document)?, text, "written again to the byte");
    // Not a number stays refused.
    let text = one_object(
        "\n[object.\"test.numbers@1\"]\nsingle = nan\ndouble = 0.0\nbig = 0\nsmall = 0\n",
    );
    let (_, report) = open(&text)?;
    assert!(report.remarks.of(format_codes::VALUE_INVALID).count() > 0);
    Ok(())
}

#[test]
fn a_parent_cycle_read_from_a_file_is_broken_and_said() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
    let (document, report) = open(text)?;
    assert_eq!(said(&report, format_codes::VALUE_INVALID), vec!["parent"]);
    assert_eq!(
        document.children(None).count(),
        1,
        "one object of the cycle made a root"
    );
    assert_eq!(
        written(&document)?,
        canonical(text)?,
        "both parents kept as written"
    );
    Ok(())
}

#[test]
fn warm_lookups_and_a_copy_allocate_nothing() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(33)?;
    let level = put(&mut document, ids.next(), None, Some("Level"), "a0")?;
    let mut items = Vec::new();
    for rank in 0..8_u32 {
        let order = format!("a{rank}");
        items.push(put(
            &mut document,
            ids.next(),
            Some(level),
            Some(&format!("Item {rank}")),
            &order,
        )?);
    }
    // Values on each: one that names the level, one that names nothing.
    let level_id = document.id(level).ok_or("the level")?;
    for &item in &items {
        let target = Some(document.reference_to(level_id));
        document.set_component(
            item,
            &types,
            &Crate {
                target,
                ..Crate::default()
            },
            &mut Replaced::default(),
        )?;
        document.set_component(item, &types, &Numbers::default(), &mut Replaced::default())?;
    }
    let reference = ObjectRef::parse("/Level/Item 3")?;
    let first = *items.first().ok_or("an item")?;
    let second = *items.get(1).ok_or("an item")?;
    let mut path = String::with_capacity(256);
    let mut copies = Vec::with_capacity(4);
    // Warm: each once, and a copy taken away, its slot and room left free.
    document.resolve(&reference)?;
    document.write_path(first, &mut path);
    document.write_stable_path(first, &mut path);
    document.copy_subtrees(
        &[first],
        Some(level),
        last_child(&document, Some(level)),
        &types,
        &mut ids,
        &mut copies,
    )?;
    let copy = *copies.first().ok_or("a copy")?;
    drop(remove(&mut document, copy, &types)?);
    copies.clear();
    let mut outcome = Ok(());
    let counted = allocation_counter::measure(|| {
        let found = document.resolve(&reference).map(|_| ());
        path.clear();
        document.write_path(second, &mut path);
        path.clear();
        document.write_stable_path(second, &mut path);
        let copied = document.copy_subtrees(
            &[second],
            Some(level),
            last_child(&document, Some(level)),
            &types,
            &mut ids,
            &mut copies,
        );
        outcome = found
            .map_err(|error| error.code())
            .and(copied.map_err(|error| error.code()));
    })
    .count_total;
    assert_eq!(outcome, Ok(()));
    assert_eq!(copies.len(), 1);
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn renewed_keys_include_the_groups_taken_in() -> Outcome {
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"A\"\norder = \"x\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"B\"\norder = \"x0\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"C\"\norder = \"x0\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000004\"\nname = \"D\"\norder = \"x00\"\n";
    let (mut document, _) = open(text)?;
    let b = object(&document, 2)?;
    let mut order = String::new();
    assert_eq!(
        document.order_key_for(None, Some(b), &mut order)?,
        OrderPlacement::Renewed
    );
    let renewed: Vec<(Option<&str>, String)> = document
        .renewed_order_keys()
        .map(|(slot, old)| (document.name(slot), old.to_owned()))
        .collect();
    assert!(
        renewed.contains(&(Some("D"), "x00".to_owned())),
        "the group above taken in: {renewed:?}"
    );
    Ok(())
}

#[test]
fn nothing_is_removed_under_nor_copied_under_an_object_read_only() -> Outcome {
    let types = types(true)?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000007\"\nname = \"Parent\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000007\"\nname = \"Twin\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"Child\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000007\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"Other\"\n";
    let (mut document, _) = open(text)?;
    let before = written(&document)?;
    let child = object(&document, 1)?;
    let parent = object(&document, 7)?;
    let other = object(&document, 2)?;
    assert_eq!(
        document
            .remove_subtree(child, &types, &mut Removed::default())
            .map_err(|error| error.code()),
        Err(codes::READ_ONLY),
        "a child of an object read only"
    );
    let mut ids = IdSource::new(SessionSeed(34), 1)?;
    let mut copies = Vec::new();
    assert_eq!(
        document
            .copy_subtrees(&[other], Some(parent), None, &types, &mut ids, &mut copies)
            .map_err(|error| error.code()),
        Err(codes::READ_ONLY),
        "a copy under an object read only"
    );
    assert_eq!(written(&document)?, before);
    Ok(())
}

#[test]
fn an_identity_taken_is_refused_as_a_conflict() -> Outcome {
    let (mut document, mut ids) = drawn(35)?;
    let taken = ids.next();
    put(&mut document, taken, None, None, "a0")?;
    assert_eq!(
        document
            .insert_object(taken, None, None, None, "a1")
            .map(|_| ())
            .map_err(|error| error.code()),
        Err(t3dd_command::codes::ID_CONFLICT),
        "an error of a change, not the warning of an opening"
    );
    Ok(())
}

// ---- the keys of order given back, the places refused, the components taken away ----

/// The order keys a renewal replaced: each sibling and its key of before.
type KeysBefore = Vec<(ObjectSlot, String)>;

/// Undoes the insertion of `inserted`, which renewed the keys `renewed` gave: the object
/// removed, then the keys of before given back in one call.
fn undo_insertion(
    document: &mut Document,
    inserted: ObjectSlot,
    renewed: &KeysBefore,
    types: &FrozenTypes,
) -> Outcome {
    drop(remove(document, inserted, types)?);
    let mut keys = OrderKeys::default();
    for (slot, key) in renewed {
        keys.push(*slot, key);
    }
    document.restore_order_keys(&keys)?;
    Ok(())
}

/// Inserts an object right after `after`, its key made by a renewal; the keys of before.
fn inserted_with_renewal(
    document: &mut Document,
    after: ObjectSlot,
) -> Result<(ObjectSlot, KeysBefore), Box<dyn std::error::Error>> {
    let mut order = String::new();
    assert_eq!(
        document.order_key_for(None, Some(after), &mut order)?,
        OrderPlacement::Renewed
    );
    let renewed: KeysBefore = document
        .renewed_order_keys()
        .map(|(slot, key)| (slot, key.to_owned()))
        .collect();
    let inserted = document.insert_object(
        id("1f2c4a1b7e3d5f60-00000000000000ff")?,
        None,
        Some(after),
        Some("Inserted"),
        &order,
    )?;
    Ok((inserted, renewed))
}

#[test]
fn an_insertion_among_tied_keys_outside_the_digits_is_undone_to_the_same_bytes() -> Outcome {
    let types = types(true)?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"A\"\norder = \"a_1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"B\"\norder = \"a_1\"\n";
    let (mut document, _) = open(text)?;
    let before = written(&document)?;
    let first = object(&document, 1)?;
    let (inserted, renewed) = inserted_with_renewal(&mut document, first)?;
    assert!(!renewed.is_empty());
    assert_ne!(written(&document)?, before, "keys renewed");
    undo_insertion(&mut document, inserted, &renewed, &types)?;
    assert_eq!(written(&document)?, before, "the same bytes");
    Ok(())
}

#[test]
fn an_insertion_that_took_in_a_group_above_is_undone_to_the_same_bytes() -> Outcome {
    let types = types(true)?;
    let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = \"A\"\norder = \"x\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"B\"\norder = \"x0\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\nname = \"C\"\norder = \"x0\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000004\"\nname = \"D\"\norder = \"x00\"\n";
    let (mut document, _) = open(text)?;
    let before = written(&document)?;
    let b = object(&document, 2)?;
    let (inserted, renewed) = inserted_with_renewal(&mut document, b)?;
    let d = object(&document, 4)?;
    assert!(
        renewed.iter().any(|(slot, _)| *slot == d),
        "the group above taken in"
    );
    undo_insertion(&mut document, inserted, &renewed, &types)?;
    assert_eq!(written(&document)?, before, "the same bytes");
    Ok(())
}

#[test]
fn a_key_that_does_not_sort_at_its_place_is_refused_and_changes_nothing() -> Outcome {
    let types = types(true)?;
    let (mut document, mut ids) = drawn(40)?;
    let a0 = put(&mut document, ids.next(), None, Some("A0"), "a0")?;
    let a1 = put(&mut document, ids.next(), None, Some("A1"), "a1")?;
    let a2 = put(&mut document, ids.next(), None, Some("A2"), "a2")?;
    let kid = put(&mut document, ids.next(), Some(a1), Some("Kid"), "a9")?;
    let before = written(&document)?;
    let count = document.len();
    let refused = |outcome: Result<(), DocumentError>| outcome.map_err(|error| error.code());
    // A key past its next sibling.
    assert_eq!(
        refused(document.set_order(a1, "a3").map(drop)),
        Err(codes::ORDER_ANCHOR_INVALID)
    );
    assert_eq!(document.order(a1), Some("a1"));
    // A new object whose key sorts after the sibling it would come before.
    let new_id = ids.next();
    assert_eq!(
        refused(
            document
                .insert_object(new_id, None, Some(a0), Some("New"), "a5")
                .map(drop)
        ),
        Err(codes::ORDER_ANCHOR_INVALID)
    );
    assert_eq!(document.len(), count, "no object added");
    assert_eq!(document.find(new_id), None, "no identity taken");
    // A move keeping a key that sorts after the sibling it would come before.
    assert_eq!(
        refused(document.set_parent(kid, None, Some(a0))),
        Err(codes::ORDER_ANCHOR_INVALID)
    );
    assert_eq!(document.parent(kid), Some(a1));
    assert_eq!(written(&document)?, before, "the same bytes");
    // A subtree given back at a place its key does not fit.
    let removed = remove(&mut document, a1, &types)?;
    let without = written(&document)?;
    assert_eq!(
        refused(
            document
                .restore_subtree(&removed, Some(a2), &types)
                .map(drop)
        ),
        Err(codes::ORDER_ANCHOR_INVALID)
    );
    assert_eq!(written(&document)?, without, "the same bytes");
    // At its own place, it comes back.
    document.restore_subtree(&removed, Some(a0), &types)?;
    assert_eq!(written(&document)?, before);
    Ok(())
}

#[test]
fn a_replaced_value_into_a_buffer_used_again_allocates_nothing() -> Outcome {
    let types = types(true)?;
    let text = one_object("\n[object.\"test.rack@1\"]\nall = [\n  { x = 1.0, extra = 1 },\n]\n");
    let (mut document, _) = open(&text)?;
    let slot = object(&document, 0x2a)?;
    let old = Rack {
        all: vec![Slot { x: 1.0 }],
    };
    let empty = Rack::default();
    let (mut replaced, mut back) = (Replaced::default(), Replaced::default());
    // Replaced, then given back, several times: the buffers of the document and of the
    // buffer warm, the last replacement is counted.
    let mut counted = 0;
    for round in 0..8 {
        let mut outcome = Ok(());
        let measured = allocation_counter::measure(|| {
            outcome = document.set_component(slot, &types, &empty, &mut replaced);
        })
        .count_total;
        outcome?;
        assert_eq!(replaced.fields().count(), 1, "the unknown field taken away");
        counted = measured;
        if round < 7 {
            document.set_component(slot, &types, &old, &mut back)?;
            document.restore_component(slot, &replaced)?;
        }
    }
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn a_component_removed_takes_its_unknown_fields_and_comments_and_gives_them_back() -> Outcome {
    let types = types(true)?;
    let (mut document, _) = open(WAREHOUSE)?;
    let before = written(&document)?;
    let slot = object(&document, 0x2a)?;
    let key = types.key_of::<Crate>().ok_or("the key of a crate")?;
    let old = document
        .component(slot, key)
        .and_then(|value| value_as::<Crate>(value))
        .cloned()
        .ok_or("the crate")?;
    let mut replaced = Replaced::default();
    assert!(document.remove_component(slot, key, &mut replaced)?);
    assert_eq!(
        replaced.fields().count(),
        1,
        "the unknown field of the block"
    );
    assert!(replaced.comment_count() > 0, "its comments");
    // Another crate in its place has none of them.
    document.set_component(slot, &types, &Crate::default(), &mut Replaced::default())?;
    let other = written(&document)?;
    assert!(!other.contains("kilograms"), "{other}");
    assert!(!other.contains("color"), "{other}");
    // The undo: the value of before — its reference taken again, the numbers of the document
    // change at a compaction — then what went with it.
    let old = Crate {
        target: Some(document.reference_to(id("1f2c4a1b7e3d5f60-000000000000002b")?)),
        ..old
    };
    document.set_component(slot, &types, &old, &mut Replaced::default())?;
    document.restore_component(slot, &replaced)?;
    assert_eq!(written(&document)?, before, "the same bytes");
    Ok(())
}
