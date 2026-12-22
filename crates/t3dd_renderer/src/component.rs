//! What a game writes to have an entity drawn: the component `RenderedMesh`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.4),
//! authored, reflected, written by the commands of the world like any other.

use t3dd_base::{AssetId, NameKey};
use t3dd_ecs::{AssetRef, Component, ComponentSet, SameBits, component_set};
use t3dd_geometry::ShapeDesc;
use t3dd_reflect::Reflect;

/// Fixed (structure): the segments around a basic shape made without saying them, a value of the
/// component each entity writes.
const DEFAULT_SEGMENTS: u16 = 32;

/// Fixed (structure): half a side of the box a component made without a mesh draws, in metres: a
/// cube of one metre, which each entity replaces.
const DEFAULT_HALF_SIDE_M: f32 = 0.5;

/// A basic shape, by its dimensions in metres and its subdivisions: the reflected twin of
/// [`ShapeDesc`], which lives in a library without reflection.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, SameBits)]
#[reflect(name = "render.mesh_shape")]
pub enum MeshShape {
    /// A box, by its half extent on each axis.
    Box {
        /// The half extents.
        half: [f32; t3dd_math::AXES],
    },
    /// A sphere: `segments` around, half as many from pole to pole.
    Sphere {
        /// The radius.
        radius: f32,
        /// The segments around.
        segments: u16,
    },
    /// A plane in `x` and `z`, facing `+y`, cut in `cells` × `cells`.
    Plane {
        /// The half extents along `x` and `z`.
        half: [f32; t3dd_math::PAIR_PARTS],
        /// The cells along each side.
        cells: u16,
    },
    /// A cylinder along `y`, closed at both ends.
    Cylinder {
        /// The radius.
        radius: f32,
        /// The half height.
        half_height: f32,
        /// The segments around.
        segments: u16,
    },
    /// A cone along `y`, its apex above, closed at its base.
    Cone {
        /// The radius of the base.
        radius: f32,
        /// The height, from the base to the apex.
        height: f32,
        /// The segments around.
        segments: u16,
    },
    /// A capsule along `y`.
    Capsule {
        /// The radius.
        radius: f32,
        /// The half height of the cylinder between the half spheres.
        half_height: f32,
        /// The segments around.
        segments: u16,
    },
    /// A torus around `y`.
    Torus {
        /// The radius of the circle of the centres of the tube.
        major: f32,
        /// The radius of the tube.
        minor: f32,
        /// The segments around the axis and around the tube.
        segments: u16,
    },
}

impl Default for MeshShape {
    fn default() -> Self {
        Self::Box {
            half: [DEFAULT_HALF_SIDE_M; t3dd_math::AXES],
        }
    }
}

impl MeshShape {
    /// A sphere of `radius`, its segments those of a shape made without saying them.
    pub const fn sphere(radius: f32) -> Self {
        Self::Sphere {
            radius,
            segments: DEFAULT_SEGMENTS,
        }
    }

    /// The shape as the builder of the meshes takes it.
    pub const fn desc(self) -> ShapeDesc {
        match self {
            Self::Box { half } => ShapeDesc::Box { half },
            Self::Sphere { radius, segments } => ShapeDesc::Sphere { radius, segments },
            Self::Plane { half, cells } => ShapeDesc::Plane { half, cells },
            Self::Cylinder {
                radius,
                half_height,
                segments,
            } => ShapeDesc::Cylinder {
                radius,
                half_height,
                segments,
            },
            Self::Cone {
                radius,
                height,
                segments,
            } => ShapeDesc::Cone {
                radius,
                height,
                segments,
            },
            Self::Capsule {
                radius,
                half_height,
                segments,
            } => ShapeDesc::Capsule {
                radius,
                half_height,
                segments,
            },
            Self::Torus {
                major,
                minor,
                segments,
            } => ShapeDesc::Torus {
                major,
                minor,
                segments,
            },
        }
    }
}

/// Where the mesh of an entity comes from.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, SameBits)]
#[reflect(name = "render.mesh_source")]
pub enum MeshSource {
    /// A mesh asset, by its identity. Not loaded, so not drawn and counted, until the assets are
    /// there.
    Asset(AssetRef),
    /// A basic shape, built from its dimensions.
    Shape(MeshShape),
    /// A mesh registered by a command, by its name.
    Named(NameKey),
}

impl Default for MeshSource {
    fn default() -> Self {
        Self::Shape(MeshShape::default())
    }
}

impl MeshSource {
    /// The source that names the mesh asset `id`.
    pub const fn asset(id: AssetId) -> Self {
        Self::Asset(AssetRef(id))
    }
}

/// The set of materials of an entity, one per part of its mesh; none: the plain light draws it
/// with its tint alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, SameBits)]
#[reflect(name = "render.material_set_ref")]
pub struct MaterialSetRef {
    /// The asset of the set.
    pub set: Option<AssetRef>,
}

/// How an entity is drawn, each answer said by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect, SameBits)]
#[reflect(name = "render.draw_flags")]
pub struct DrawFlags {
    /// Whether it is drawn at all.
    pub visible: bool,
    /// Whether it casts a shadow.
    pub casts_shadow: bool,
    /// Whether the back of its faces is drawn too.
    pub two_sided: bool,
    /// Whether it may hide others.
    pub occluder: bool,
    /// Whether it is tested against what may hide it.
    pub occludee: bool,
}

impl Default for DrawFlags {
    fn default() -> Self {
        Self {
            visible: true,
            casts_shadow: true,
            two_sided: false,
            occluder: true,
            occludee: true,
        }
    }
}

/// What the author knows of the motion of an entity: where the culling keeps its instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, SameBits)]
#[reflect(name = "render.motion_hint")]
pub enum MotionHint {
    /// Observed: ranged by what it does.
    #[default]
    Observe,
    /// Always ranged with the still ones.
    Still,
    /// Always ranged with the movers.
    Moving,
}

/// The level of detail an author asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, SameBits)]
#[reflect(name = "render.lod_choice")]
pub struct LodChoice {
    /// The bias, in eighths of a level.
    pub bias_eighths: i8,
    /// The one level drawn, whatever the distance.
    pub forced: Option<u8>,
}

/// Between which distances of the camera an entity is drawn, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect, SameBits)]
#[reflect(name = "render.distance_range")]
pub struct DistanceRange {
    /// Nearer than this, it is not drawn; zero: no bound.
    #[reflect(unit = "m")]
    pub min_m: f32,
    /// Farther than this, it is not drawn; zero: no bound.
    #[reflect(unit = "m")]
    pub max_m: f32,
}

/// Fixed (structure): the layer of an entity made without saying one: the first.
const FIRST_LAYER: u32 = 1;

/// An entity drawn by the render: its mesh, and how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Reflect, Component)]
#[reflect(name = "render.rendered_mesh")]
#[component(role = "authored")]
pub struct RenderedMesh {
    /// Its mesh.
    pub mesh: MeshSource,
    /// Its materials.
    pub materials: MaterialSetRef,
    /// The linear colour its surface is multiplied by, each channel from zero to one.
    #[reflect(color_space = "linear_srgb")]
    pub tint: [f32; t3dd_math::AXES],
    /// The layers it is in, one bit each: a view draws it when they share one.
    pub layers: u32,
    /// How it is drawn.
    pub flags: DrawFlags,
    /// What its author knows of its motion.
    pub motion: MotionHint,
    /// The level of detail asked.
    pub lod: LodChoice,
    /// The distances it is drawn between.
    pub draw_distance: DistanceRange,
}

impl Default for RenderedMesh {
    fn default() -> Self {
        Self {
            mesh: MeshSource::default(),
            materials: MaterialSetRef::default(),
            tint: [1.0; t3dd_math::AXES],
            layers: FIRST_LAYER,
            flags: DrawFlags::default(),
            motion: MotionHint::default(),
            lod: LodChoice::default(),
            draw_distance: DistanceRange::default(),
        }
    }
}

/// The components of the module `render`.
pub static RENDER_COMPONENTS: ComponentSet = component_set!(render: RenderedMesh);
