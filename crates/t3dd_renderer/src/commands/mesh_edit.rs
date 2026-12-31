//! What the commands of one mesh take and give: read it, register one by its name, forget it.

use t3dd_base::NameKey;
use t3dd_command::CommandError;
use t3dd_geometry::check_shape;
use t3dd_math::{HALF, draw};
use t3dd_reflect::Reflect;

use super::forms::MeshEntry;
use crate::codes::{MESH_INVALID, MESH_NAME_FINGERPRINT, UNKNOWN_MESH};
use crate::component::MeshShape;
use crate::scene::delta::MeshKey;
use crate::state::{MeshReport, RenderModule};

/// Fixed (format): the longest name of a mesh a command takes, in bytes.
const NAME_BYTES: u32 = 128;
/// Fixed (structure): the segments a generated shape has at least, for a call that says none: a mesh
/// of a few meshlets. An argument of the generator and not a setting: the same call makes the same
/// mesh.
const USUAL_LEAST_SEGMENTS: u16 = 12;
/// Fixed (structure): how many counts of segments a seed chooses among, for a call that says none:
/// up to a mesh of some hundreds of meshlets.
const USUAL_MORE_SEGMENTS: u16 = 84;
/// Fixed (structure): the least part of its size a generated shape keeps on an axis its seed
/// narrows, for a call that says none.
const USUAL_LEAST_PART: f32 = 0.4;
/// Fixed (structure): the kinds a varied mesh is drawn among.
const KINDS: u32 = 5;

/// How a mesh is generated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(name = "render.mesh_recipe")]
pub enum MeshRecipe {
    /// A sphere, a cylinder, a cone, a capsule or a torus, its kind, its proportions and its
    /// segments drawn from the seed.
    #[default]
    Varied,
    /// A sphere, its segments drawn from the seed.
    Ball,
}

/// A mesh made from a seed: the same one everywhere, for a bench or a test scene.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(name = "render.mesh_generator", default)]
pub struct MeshGenerator {
    /// How it is made.
    pub recipe: MeshRecipe,
    /// Its seed: another one, another mesh.
    pub seed: u32,
    /// Its scale, in metres: half its height at most, the height of a cone; no part of it is farther from its origin than twice that.
    pub size: f32,
    /// The segments it has at least: 12, a mesh of a few meshlets.
    #[reflect(range(3..=1_024), unit = "count(segments)")]
    pub least_segments: u16,
    /// How many counts of segments its seed chooses among, from the least one: 84, up to a mesh of
    /// some hundreds of meshlets.
    #[reflect(range(1..=4_096), unit = "count(segments)")]
    pub more_segments: u16,
    /// The least part of its size it keeps on an axis its seed narrows; one, no seed narrows it.
    #[reflect(range(0.05..=1.0), unit = "ratio")]
    pub least_part: f32,
}

impl Default for MeshGenerator {
    fn default() -> Self {
        Self {
            recipe: MeshRecipe::default(),
            seed: 0,
            size: 1.0,
            least_segments: USUAL_LEAST_SEGMENTS,
            more_segments: USUAL_MORE_SEGMENTS,
            least_part: USUAL_LEAST_PART,
        }
    }
}

impl MeshGenerator {
    /// The shape it makes.
    pub fn shape(&self) -> MeshShape {
        let size = self.size;
        let [kind, segments, narrow, ..]: [u32; draw::BLOCK_WORDS] =
            draw::block(u64::from(self.seed), 0);
        // A code of the engine may give no more segment at all: the least ones then.
        let more = segments % u32::from(self.more_segments).max(1);
        let segments = self
            .least_segments
            .saturating_add(t3dd_base::saturated_u16_of_u32(more));
        let part = self.least_part + (1.0 - self.least_part) * draw::unit_f32(narrow);
        let sphere = MeshShape::Sphere {
            radius: size,
            segments,
        };
        if self.recipe == MeshRecipe::Ball {
            return sphere;
        }
        let radius = size * part;
        match kind % KINDS {
            0 => sphere,
            1 => MeshShape::Cylinder {
                radius,
                half_height: size,
                segments,
            },
            2 => MeshShape::Cone {
                radius,
                height: size,
                segments,
            },
            3 => MeshShape::Capsule {
                radius: radius * HALF,
                half_height: size * HALF,
                segments,
            },
            _ => MeshShape::Torus {
                major: size,
                minor: radius * HALF,
                segments,
            },
        }
    }
}

/// The arguments of `render.mesh.get`: the place, the name, the key, or several of them. A place is that of one world:
/// two worlds shown may each have it, and the first one answers.
#[t3dd_command::command_args]
#[reflect(name = "render.mesh_get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshGetArgs {
    /// Its place, as `render.mesh.list` gives it.
    pub mesh: Option<u32>,
    /// The name it is registered under.
    #[reflect(length(1..=NAME_BYTES))]
    pub name: Option<String>,
    /// Its key, as `render.mesh.create` gives it.
    pub key: Option<u64>,
}

/// A level of a mesh.
#[t3dd_command::command_result]
#[reflect(name = "render.mesh_level", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshLevel {
    /// The largest distance between it and the mesh as it was given, in metres.
    pub error_m: f32,
    /// Its meshlets.
    pub meshlets: u32,
    /// Its triangles.
    pub triangles: u32,
}

/// All that is known of a mesh.
#[t3dd_command::command_result]
#[reflect(name = "render.mesh_detail", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshDetail {
    /// Its source, its state, its users.
    pub mesh: MeshEntry,
    /// The name it is registered under.
    pub name: Option<String>,
    /// The key of that name.
    pub key: Option<u64>,
    /// Its levels, the finest first: one alone until this build simplifies meshes; none before it is
    /// on the graphics card.
    pub levels: Vec<MeshLevel>,
    /// How full its meshlets are, in thousandths of `render.meshlet.max_triangles`, on average.
    pub fill_permille: u32,
    /// The bytes of its geometry on the graphics card.
    pub bytes: u64,
}

impl MeshDetail {
    fn of(report: &MeshReport, max_triangles: u32) -> Self {
        let there = report.meshlets > 0;
        let room = u64::from(report.meshlets) * u64::from(max_triangles);
        let filled = u64::from(report.triangles) * t3dd_base::PERMILLE;
        Self {
            mesh: MeshEntry::of(report),
            name: report.name.map(|name| name.as_str().to_owned()),
            key: report.name.and_then(key_of),
            levels: there
                .then_some(MeshLevel {
                    error_m: 0.0,
                    meshlets: report.meshlets,
                    triangles: report.triangles,
                })
                .into_iter()
                .collect(),
            fill_permille: t3dd_base::saturated_u32_of(filled / room.max(1)),
            bytes: report.bytes,
        }
    }
}

/// The mesh `args` asks.
pub(crate) fn detail(
    render: &RenderModule,
    args: &MeshGetArgs,
) -> Result<MeshDetail, CommandError> {
    let is_asked = |mesh: &&MeshReport| {
        let by_place = args.mesh.is_none_or(|place| place == mesh.mesh);
        let by_name = args
            .name
            .as_deref()
            .is_none_or(|name| mesh.name.is_some_and(|held| held.as_str() == name));
        let by_key = args
            .key
            .is_none_or(|key| mesh.name.and_then(key_of) == Some(key));
        by_place && by_name && by_key
    };
    let is_said = args.mesh.is_some() || args.name.is_some() || args.key.is_some();
    let mut meshes = render.meshes().iter().filter(|_| is_said);
    let found = meshes.find(is_asked);
    found
        .map(|mesh| MeshDetail::of(mesh, render.report().max_triangles))
        .ok_or_else(unknown_mesh)
}

/// The key of the mesh registered under `name`.
fn key_of(name: NameKey) -> Option<u64> {
    MeshKey::of_name(name).number()
}

/// The refusal of a mesh nobody knows.
fn unknown_mesh() -> CommandError {
    CommandError::new(
        UNKNOWN_MESH,
        t3dd_base::message!("no mesh of the scenes has this place, this name or this key"; hint = "render.mesh.list gives the meshes; one registered enters a scene once a view shows it"),
    )
}

/// The arguments of `render.mesh.create`: a shape or a generator.
#[t3dd_command::command_args]
#[reflect(name = "render.mesh_create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshCreateArgs {
    /// Its name: the entities whose mesh is `Named` with it draw it.
    #[reflect(length(1..=NAME_BYTES))]
    pub name: String,
    /// A basic shape.
    pub shape: Option<MeshShape>,
    /// A shape made from a seed, when no shape is given.
    pub generator: Option<MeshGenerator>,
    /// The key an answer gave with the name; nothing to give for a new mesh, the name makes it.
    pub key: Option<u64>,
}

/// The arguments of `render.mesh.destroy`.
#[t3dd_command::command_args]
#[reflect(name = "render.mesh_destroy_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshDestroyArgs {
    /// The name it is registered under.
    #[reflect(length(1..=NAME_BYTES))]
    pub name: String,
}

/// A mesh registered: `render.mesh.create` takes it as it is.
#[t3dd_command::command_result]
#[reflect(name = "render.named_mesh", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NamedMesh {
    /// Its name.
    pub name: String,
    /// Its shape.
    pub shape: MeshShape,
    /// Its key: the number `render.mesh.get` finds it by, the same in every world and at every launch.
    pub key: Option<u64>,
}

/// The refusal of a mesh nothing can be made of.
fn invalid(why: &str) -> CommandError {
    CommandError::new(MESH_INVALID, t3dd_base::message!("{why}", why = why))
}

/// The name `text`.
fn name_of(text: &str) -> Result<NameKey, CommandError> {
    NameKey::new(text).map_err(|error| invalid(&error.to_string()))
}

/// The mesh `args` asks, and its name as a key. A shape the build would refuse, `most` being the most
/// triangles it takes, is refused here.
fn asked(args: &MeshCreateArgs, most: Option<u32>) -> Result<(NameKey, NamedMesh), CommandError> {
    let shape = match (args.shape, args.generator) {
        (Some(shape), None) => shape,
        (None, Some(generator)) if generator.size.is_finite() && generator.size > 0.0 => {
            generator.shape()
        }
        (None, Some(_)) => return Err(invalid("the size of a generated mesh is over zero")),
        _ => return Err(invalid("a mesh has a shape or a generator, one of the two")),
    };
    check_shape(&shape.desc(), most.unwrap_or(u32::MAX))
        .map_err(|error| invalid(&error.to_string()))?;
    let name = name_of(&args.name)?;
    let key = key_of(name);
    if args.key.is_some() && args.key != key {
        return Err(invalid("this key is not that of the name: leave it out"));
    }
    let mesh = NamedMesh {
        name: args.name.clone(),
        shape,
        key,
    };
    Ok((name, mesh))
}

/// The refusal of a name whose fingerprint is that of `held`.
fn same_fingerprint(held: NameKey) -> CommandError {
    CommandError::new(
        MESH_NAME_FINGERPRINT,
        t3dd_base::message!("the name {held} has the same fingerprint", held = held.as_str(); hint = "choose another name"),
    )
}

/// Registers the mesh `args` asks.
pub(crate) fn create(
    render: &mut RenderModule,
    args: &MeshCreateArgs,
) -> Result<NamedMesh, CommandError> {
    let (name, mesh) = asked(args, render.report().max_shape_triangles)?;
    render
        .ask_mesh(name, mesh.shape)
        .map_err(same_fingerprint)?;
    Ok(mesh)
}

/// What [`create`] would register; nothing is changed.
pub(crate) fn planned(
    render: &RenderModule,
    args: &MeshCreateArgs,
) -> Result<NamedMesh, CommandError> {
    let (name, mesh) = asked(args, render.report().max_shape_triangles)?;
    render
        .named_meshes()
        .check(name)
        .map_err(same_fingerprint)?;
    Ok(mesh)
}

/// The mesh registered under the name `args` gives.
pub(crate) fn registered(
    render: &RenderModule,
    args: &MeshDestroyArgs,
) -> Result<(NameKey, NamedMesh), CommandError> {
    let name = name_of(&args.name)?;
    let shape = render.named_meshes().get(name).ok_or_else(unknown_mesh)?;
    let held = NamedMesh {
        name: args.name.clone(),
        shape,
        key: key_of(name),
    };
    Ok((name, held))
}

/// Forgets the mesh of the name `args` gives: what it was.
pub(crate) fn destroy(
    render: &mut RenderModule,
    args: &MeshDestroyArgs,
) -> Result<NamedMesh, CommandError> {
    let (name, held) = registered(render, args)?;
    let _ = render.unregister_mesh(name);
    Ok(held)
}

#[cfg(test)]
mod tests {
    use t3dd_geometry::build_shape;

    use super::*;
    use crate::settings::{RenderMeshSettings, RenderMeshletSettings, build_params};

    /// A seed gives the same shape each time, two seeds rarely the same one, and each can be built.
    /// Faults to see failing: the seed left out; a proportion of zero.
    #[test]
    fn a_generated_mesh_follows_its_seed() {
        let made = |seed| MeshGenerator {
            seed,
            ..MeshGenerator::default()
        };
        let params = build_params(
            &RenderMeshletSettings::default(),
            &RenderMeshSettings::default(),
        );
        let shapes: Vec<MeshShape> = (0..64).map(|seed| made(seed).shape()).collect();
        for (seed, shape) in (0..).zip(&shapes) {
            assert_eq!(made(seed).shape(), *shape);
            let built = build_shape(&shape.desc(), &params);
            assert!(built.is_ok(), "the seed {seed}: {shape:?}");
        }
        let same = shapes.windows(2).filter(|pair| pair[0] == pair[1]).count();
        assert!(same < 4, "{same} seeds give the shape of the one before");
    }

    /// The bounds given to a generator hold whatever the seed, and those of today are the default:
    /// the meshes of a seed stay the same. Fault to see failing: the segments of the default for a
    /// generator that says its own.
    #[test]
    fn a_generator_follows_its_bounds() {
        let fixed = |seed| MeshGenerator {
            recipe: MeshRecipe::Ball,
            seed,
            least_segments: 5,
            more_segments: 1,
            ..MeshGenerator::default()
        };
        let whole = |seed| MeshGenerator {
            seed,
            least_part: 1.0,
            ..MeshGenerator::default()
        };
        for seed in 0..64 {
            let ball = MeshShape::Sphere {
                radius: 1.0,
                segments: 5,
            };
            assert_eq!(fixed(seed).shape(), ball);
            if let MeshShape::Cylinder { radius, .. } = whole(seed).shape() {
                assert_eq!(radius, 1.0, "the seed {seed} narrows nothing");
            }
        }
        let first = MeshGenerator {
            recipe: MeshRecipe::Ball,
            ..MeshGenerator::default()
        };
        let MeshShape::Sphere { segments, .. } = first.shape() else {
            panic!("a ball is a sphere");
        };
        assert!((12..96).contains(&segments), "{segments}");
    }

    /// A mesh has one origin, and a size over zero. Fault to see failing: a generator of no size
    /// registered, whose build fails later.
    #[test]
    fn a_mesh_without_one_origin_is_refused() {
        let shape = Some(MeshShape::default());
        let generator = Some(MeshGenerator::default());
        let of = |shape, generator| {
            let args = MeshCreateArgs {
                name: "rock".to_owned(),
                shape,
                generator,
                key: None,
            };
            asked(&args, None)
        };
        assert!(of(shape, None).is_ok() && of(None, generator).is_ok());
        assert!(of(None, None).is_err() && of(shape, generator).is_err());
        let flat = MeshGenerator {
            size: 0.0,
            ..MeshGenerator::default()
        };
        assert!(of(None, Some(flat)).is_err());
    }

    /// A shape nothing can be built of is refused by the command, for the reason of the build: a
    /// radius of zero, a torus whose tube fills its circle, more triangles than the setting allows.
    /// The key of the answer is taken back with its name alone. Fault to see failing: the shape
    /// registered unchecked, its build failing later.
    #[test]
    fn a_shape_the_build_refuses_is_refused_at_once() {
        let mut args = MeshCreateArgs {
            name: "rock".to_owned(),
            shape: Some(MeshShape::sphere(1.0)),
            ..MeshCreateArgs::default()
        };
        let made = asked(&args, None);
        let Ok((_, NamedMesh { key: Some(key), .. })) = made else {
            panic!("{made:?}");
        };
        assert!(asked(&args, Some(12)).is_err(), "too many triangles");
        args.key = Some(key);
        assert!(asked(&args, None).is_ok());
        args.key = Some(key ^ 1);
        assert!(asked(&args, None).is_err(), "the key of another name");
        args.key = None;
        let torus = MeshShape::Torus {
            major: 1.0,
            minor: 1.0,
            segments: 12,
        };
        for shape in [MeshShape::sphere(0.0), MeshShape::sphere(f32::NAN), torus] {
            args.shape = Some(shape);
            let refused = asked(&args, None).map(drop);
            assert_eq!(
                refused.map_err(|error| error.code()),
                Err(MESH_INVALID),
                "{shape:?}"
            );
        }
    }
}
