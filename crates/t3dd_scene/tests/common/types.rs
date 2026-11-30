//! The component types of the tests, the steps of their module, a sink that keeps what a
//! reading gives, and the reading itself.

use t3dd_base::{AssetId, FieldPath, RawHandle, StableId};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentKey, ComponentSet, EcsError, FrozenTypes, Role, TypeRegistry,
};
use t3dd_math::WorldPosition;
use t3dd_reflect::{FieldDesc, Reflect, copy_value, value_as};
use t3dd_scene::format::{
    CommentPlace, KeptBlock, KeptReason, NoEntities, ObjectHead, ReadContext, ReadReport,
    RecordReader, RecordSink, SceneError,
};
use t3dd_scene::migrate::{
    BlockValue, MigrationError, MigrationRegistry, MigrationStep, ObjectValue,
};

/// A kind of body.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.kind")]
pub enum Kind {
    #[default]
    Fixed,
    #[reflect(alias("moving"))]
    Dynamic,
    Capsule {
        radius: f32,
        height: f32,
    },
}

/// A crate: every kind of field a block holds. Version 1 was named `test.box`, its label
/// `title`, its mass `weight` in grams.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2, alias("test.box"))]
pub struct Crate {
    #[reflect(alias("title"))]
    pub label: String,
    pub mass: f32,
    pub kind: Kind,
    pub tags: Vec<String>,
    pub count: u64,
    pub target: Option<RawHandle>,
    pub note: Option<String>,
}

/// Numbers at their limits.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.numbers")]
pub struct Numbers {
    pub single: f32,
    pub double: f64,
    pub big: u64,
    pub small: i64,
}

/// Where an object lies.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.placement")]
pub struct Placement {
    pub position: [f64; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

/// A speed that may be unknown, wrapped.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.speed")]
pub struct Speed(pub Option<f32>);

/// A path through the world.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.path")]
pub struct Path {
    pub speed: Speed,
    pub points: Vec<WorldPosition>,
}

/// A type without a starting value: it cannot be read.
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "test.raw")]
pub struct Raw {
    pub level: f32,
}

/// The mode of a lamp.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp_mode")]
pub enum LampMode {
    #[default]
    Off,
    Steady,
    Blink,
}

/// A lamp: version 1 named its steady mode `on`; version 2 gave its power as a ratio of
/// 100 W; version 3 gives watts.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp", version = 3)]
pub struct Lamp {
    pub power: f32,
    pub mode: LampMode,
}

/// A body; version 1 held its friction, which version 2 moved to its surface.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.body", version = 2)]
pub struct Body {
    pub mass: f32,
}

/// The surface of a body.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.surface")]
pub struct Surface {
    pub friction: f32,
}

/// An effect, saved by its seed (docs/design/scene.md §3.22.4).
#[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
#[reflect(name = "effects.instance")]
pub struct EffectInstance {
    #[reflect(default = AssetId::from_bits(0))]
    pub effect: AssetId,
    #[reflect(default)]
    pub seed: u64,
    #[reflect(default)]
    pub spawn_step: u64,
    /// The particles: never saved.
    #[reflect(default, saved = false)]
    pub particles: u32,
}

macro_rules! authored {
    ($($ty:ty),+) => {
        $(impl Component for $ty {
            const DECL: &'static ComponentDecl =
                &ComponentDecl::of_cloneable::<$ty>().with_role(Role::Authored);
        })+
    };
}

authored!(
    Crate,
    Numbers,
    Placement,
    Path,
    Raw,
    Lamp,
    Body,
    Surface,
    EffectInstance
);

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

/// The component types of the build of the tests, frozen.
pub fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TEST_TYPES);
    registry.declare(&EFFECT_TYPES);
    registry.freeze()
}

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
pub static STEPS: &[MigrationStep] = t3dd_scene::scene_migrations! {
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

/// The steps of the module `test`, declared.
pub fn migrations() -> Result<MigrationRegistry, MigrationError> {
    let mut registry = MigrationRegistry::new();
    registry.declare(STEPS)?;
    Ok(registry)
}

/// What a reading gave.
#[derive(Default)]
pub struct Records {
    /// Each object, with its name.
    pub objects: Vec<(StableId, Option<String>)>,
    /// Each component read, a copy of its value.
    values: Vec<Box<dyn Reflect>>,
    /// Each block kept: why, its type, its text.
    pub kept: Vec<(KeptReason, String, String)>,
    /// Each block kept: its type and the version it carries.
    pub kept_versions: Vec<(String, u32)>,
    /// Each field unknown to its type: its path in ranks (`#2/2`), its name, its text.
    pub unknown: Vec<(String, String, String)>,
    /// Each field filled.
    pub filled: Vec<&'static str>,
    /// Each comment of a component: its field, whether it ends a line, its text.
    pub comments: Vec<(Option<String>, bool, String)>,
    /// The objects ended.
    pub ended: u32,
}

impl Records {
    /// The components of type `T` read, in order.
    pub fn all<T: Reflect + Clone>(&self) -> Vec<T> {
        self.values
            .iter()
            .filter_map(|value| value_as::<T>(&**value).cloned())
            .collect()
    }
}

impl RecordSink for Records {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError> {
        self.objects.push((head.id, head.name.map(str::to_owned)));
        Ok(())
    }

    fn component(&mut self, _key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError> {
        // A component given is one the test can keep: never dropped in silence.
        let desc = value.type_desc();
        let Some(make) = desc.default_value else {
            panic!(
                "{}: a component given has a starting value",
                desc.stable_name
            );
        };
        let mut copy = make();
        if let Err(error) = copy_value(&mut *copy, value) {
            panic!(
                "{}: the copy of a component given fails: {error}",
                desc.stable_name
            );
        }
        self.values.push(copy);
        Ok(())
    }

    fn kept_block(&mut self, block: &KeptBlock<'_>) {
        self.kept.push((
            block.reason,
            block.type_name.to_owned(),
            block.text.to_owned(),
        ));
        self.kept_versions
            .push((block.type_name.to_owned(), block.version));
    }

    fn end_object(&mut self) {
        self.ended += 1;
    }

    fn unknown_field(&mut self, _key: ComponentKey, path: &FieldPath, name: &str, text: &str) {
        self.unknown
            .push((path.to_string(), name.to_owned(), text.to_owned()));
    }

    fn field_filled(&mut self, _key: ComponentKey, field: &'static FieldDesc) {
        self.filled.push(field.name);
    }

    fn comment(&mut self, place: CommentPlace<'_>, text: &str) {
        self.comments.push((
            place.field.map(str::to_owned),
            place.trailing,
            text.to_owned(),
        ));
    }
}

/// Reads `text` with the test types and the steps of `migrations`, no entity.
pub fn read_with(
    text: &str,
    migrations: &MigrationRegistry,
) -> Result<(Records, ReadReport), Box<dyn std::error::Error>> {
    let types = types()?;
    let mut entities = NoEntities;
    let mut context = ReadContext {
        types: &types,
        migrations,
        entities: &mut entities,
    };
    let mut records = Records::default();
    let mut report = ReadReport::new();
    RecordReader::new().read(text, &mut context, &mut records, &mut report)?;
    Ok((records, report))
}

/// Reads `text` with the test types and their steps, no entity.
pub fn read(text: &str) -> Result<(Records, ReadReport), Box<dyn std::error::Error>> {
    read_with(text, &migrations()?)
}

/// An object whose line is indented: the cut of the file does not see it, its block holds
/// two objects and is read through the tree.
pub const SECOND_OBJECT: &str = "\n  [[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002b\"\n";

/// A scene of one object holding `blocks`.
pub fn one_object(blocks: &str) -> String {
    format!(
        "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000002a\"\n{blocks}"
    )
}
