//! What the commands of the views, of the meshes and of the state take and give.

use t3dd_base::HasErrorCode as _;
use t3dd_gpu::{EXTENT_AXES, TextureId};
use t3dd_render_graph::PolicyChoice;
use t3dd_render_graph::card::CardEntry;
use t3dd_shader::ShaderError;

use crate::component::MeshShape;
use crate::pipelines::LineState;
use crate::policy::{PolicyKey, RenderPolicy};
use crate::scene::delta::{MeshKey, SourceKind};
use crate::scene::meshes::MeshState;
use crate::state::{MeshReport, OutputDrawing, OutputReport, SceneReport};
use crate::view::camera::Projection;
use crate::view::culling::{VISIBLE_INSTANCE_BYTES, VISIBLE_MESHLET_BYTES};
use crate::view::desc::{ViewDesc, ViewExtent, ViewKind, ViewOutputId, ViewRules};
use crate::view::hooks::{SectionHooks, ViewSection};
use crate::view::passes::names;
use crate::view::resources::VIEW_TEXTURES;
use crate::view::table::{ViewImage, ViewSizes};

/// Fixed (format): the longest identifier a command takes, in bytes: that of a stable identity is
/// under it.
pub(crate) const ID_BYTES: u32 = 64;

/// The arguments of `render.status`.
#[t3dd_command::command_args]
#[reflect(name = "render.status_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatusArgs {}

/// A pipeline of the render.
#[t3dd_command::command_result]
#[reflect(name = "render.pipeline_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PipelineEntry {
    /// Its recipe.
    pub recipe: String,
    /// `waiting`, `ready` or `refused`.
    pub state: String,
    /// Why it is refused; `shader.unknown_recipe` when no package gives it.
    pub cause: Option<String>,
}

impl PipelineEntry {
    pub(crate) fn of(recipe: &str, line: LineState) -> Self {
        let cause = match line {
            LineState::Refused(code) => Some(code.as_str().to_owned()),
            LineState::Absent => Some(ShaderError::UnknownRecipe.code().as_str().to_owned()),
            LineState::Waiting | LineState::Asked(_) | LineState::Ready(_) => None,
        };
        Self {
            recipe: recipe.to_owned(),
            state: line.name().to_owned(),
            cause,
        }
    }
}

/// A choice among several ways to draw, and why it was made.
#[t3dd_command::command_result]
#[reflect(name = "render.path_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PathEntry {
    /// What is chosen.
    pub choice: String,
    /// The way taken.
    pub path: String,
    /// Why.
    pub reason: String,
    /// How the line of `render.policy.list` it follows was decided: `measured`, `forced`, or
    /// `unmeasured`, no time of this graphics card compared yet.
    pub policy: String,
}

impl PathEntry {
    /// The choices of this build, on a card whose table is `policy`.
    pub(crate) fn all(policy: Option<&RenderPolicy>) -> Vec<Self> {
        [
            (
                "raster",
                "the path every graphics card has",
                PolicyKey::RasterPath,
            ),
            (
                "visibility",
                "the storage every graphics card has",
                PolicyKey::VisibilityStorage,
            ),
            (
                "occlusion",
                "this build leaves nothing out for being hidden",
                PolicyKey::OcclusionShape,
            ),
        ]
        .map(|(choice, reason, key)| Self {
            choice: choice.to_owned(),
            path: key.drawn_with().unwrap_or("off").to_owned(),
            reason: reason.to_owned(),
            policy: policy
                .map_or(PolicyChoice::Unmeasured, |policy| policy.line(key).1)
                .as_str()
                .to_owned(),
        })
        .into()
    }
}

/// The passes recorded at each image, whatever changed: those of the views that one of `hooks`
/// keeps on; none without one.
pub(crate) fn always_recorded(hooks: &SectionHooks) -> Vec<String> {
    let kept_on = hooks.iter().any(|(_, hook)| !hook.rests());
    [names::SETUP_PASS, names::SHADE_PASS, names::READ_PASS]
        .into_iter()
        .filter(|_| kept_on)
        .map(|name| name.as_str().to_owned())
        .collect()
}

/// An output of a window.
#[t3dd_command::command_result]
#[reflect(name = "render.output_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DrawnOutputEntry {
    /// The output, by its identifier in the graph of rendering.
    pub output: String,
    /// The views it shows.
    pub views: u32,
    /// Where its passes stand: `without_view`, `waiting`, `given` or `refused`.
    pub state: String,
    /// Why they are refused.
    pub cause: Option<String>,
}

impl DrawnOutputEntry {
    pub(crate) fn of(report: &OutputReport) -> Self {
        Self {
            output: report.output.to_text(),
            views: report.views,
            state: report.drawing.name().to_owned(),
            cause: match report.drawing {
                OutputDrawing::Refused(code) => Some(code.as_str().to_owned()),
                _ => None,
            },
        }
    }
}

/// The state of the render.
#[t3dd_command::command_result]
#[reflect(name = "render.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StatusResult {
    /// The device served; absent without one.
    pub device: Option<u32>,
    /// The space of the colour of the views (`render.working_color_space`).
    pub working_color_space: String,
    /// The pipelines: a view is drawn once every one is ready.
    pub pipelines: Vec<PipelineEntry>,
    /// The ways taken to draw.
    pub paths: Vec<PathEntry>,
    /// The outputs.
    pub outputs: Vec<DrawnOutputEntry>,
    /// The passes recorded at each image, whatever changed: none, unless another module draws at
    /// each image in a view. A view that has nothing new to show records none of its passes.
    pub always_recorded: Vec<String>,
    /// The instances of the scenes.
    pub instances: u64,
    /// Those that wait for a slot.
    pub waiting: u64,
    /// Those whose mesh is not on the card yet.
    pub mesh_pending: u64,
    /// The instances added, changed or removed that the last image applied.
    pub changes_applied: u64,
    /// The meshes being built in the background.
    pub meshes_building: u32,
    /// The meshlets the last images had no room for.
    pub overflow: u64,
    /// The sections other modules fill that failed, since the module started.
    pub sections_failed: u64,
}

/// The arguments of `render.mesh.list`.
#[t3dd_command::command_args]
#[reflect(name = "render.mesh_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshListArgs {
    /// The `next_cursor` of the page before; 0 for the first.
    pub cursor: u32,
    /// The meshes of the page; every one when 0.
    pub limit: u32,
}

/// A mesh of a scene.
#[t3dd_command::command_result]
#[reflect(name = "render.mesh_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshEntry {
    /// The world of its scene, by its track.
    pub world: u32,
    /// Its place in its scene.
    pub mesh: u32,
    /// What it comes from: `box`, `sphere`, `plane`, `cylinder`, `cone`, `capsule`, `torus`,
    /// `asset` or `named`.
    pub source: String,
    /// `not_loaded`, `unregistered`, `wanted`, `building`, `ready` or `failed`.
    pub state: String,
    /// Why it failed.
    pub cause: Option<String>,
    /// The meshlets of its finest level.
    pub meshlets: u32,
    /// The triangles of its finest level.
    pub triangles: u32,
    /// The instances that name it.
    pub users: u32,
}

/// What a source is called.
fn source_name(key: &MeshKey) -> &'static str {
    match (key.kind, key.shape()) {
        (SourceKind::Asset, _) => "asset",
        (SourceKind::Named, _) => "named",
        (SourceKind::Shape, Some(shape)) => match shape {
            MeshShape::Box { .. } => "box",
            MeshShape::Sphere { .. } => "sphere",
            MeshShape::Plane { .. } => "plane",
            MeshShape::Cylinder { .. } => "cylinder",
            MeshShape::Cone { .. } => "cone",
            MeshShape::Capsule { .. } => "capsule",
            MeshShape::Torus { .. } => "torus",
        },
        (SourceKind::Shape, None) => "shape",
    }
}

impl MeshEntry {
    pub(crate) fn of(report: &MeshReport) -> Self {
        let (state, cause) = match report.state {
            MeshState::NotLoaded => ("not_loaded", None),
            MeshState::Unregistered => ("unregistered", None),
            MeshState::Wanted(_) => ("wanted", None),
            MeshState::Building(_) => ("building", None),
            MeshState::Ready => ("ready", None),
            MeshState::Failed(code) => ("failed", Some(code.as_str().to_owned())),
        };
        Self {
            world: report.world.to_raw().into(),
            mesh: report.mesh,
            source: source_name(&report.key).to_owned(),
            state: state.to_owned(),
            cause,
            meshlets: report.meshlets,
            triangles: report.triangles,
            users: report.users,
        }
    }
}

/// The meshes of the scenes.
#[t3dd_command::command_result]
#[reflect(name = "render.mesh_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MeshListResult {
    /// The meshes of the page.
    pub meshes: Vec<MeshEntry>,
    /// The cursor of the next page; 0 at the end.
    pub next_cursor: u32,
}

/// The arguments of `render.view.list`.
#[t3dd_command::command_args]
#[reflect(name = "render.view_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewListArgs {
    /// The output, by its identifier in the graph of rendering; every output when absent.
    #[reflect(length(1..=ID_BYTES))]
    pub output: Option<String>,
}

/// The arguments of a command on one view.
#[t3dd_command::command_args]
#[reflect(name = "render.view_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewArgs {
    /// The view, by its identifier.
    #[reflect(length(1..=ID_BYTES))]
    pub view: String,
}

/// The arguments of `render.view.open`.
#[t3dd_command::command_args]
#[reflect(name = "render.view_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewOpenArgs {
    /// The entity the view is seen from, by its handle or its stable identity: its placement moves
    /// the camera, which looks along its `-z`.
    #[reflect(length(1..=ID_BYTES))]
    pub camera: String,
    /// The output, by its identifier in the graph of rendering; the first one when absent.
    #[reflect(length(1..=ID_BYTES))]
    pub output: Option<String>,
    /// Its name; that of its kind when absent.
    #[reflect(length(1..=ID_BYTES))]
    pub name: Option<String>,
    /// What it is for: the image of a window, or a view of the editor.
    pub kind: ViewKind,
    /// Its projection; a field of view of 60 degrees when absent.
    pub projection: Option<Projection>,
    /// The size of its image, width then height, in pixels, at most that of its output; that of its
    /// output when absent.
    #[reflect(length(2..=2))]
    pub extent_px: Option<Vec<u32>>,
    /// The layers it shows, a bit each; every layer when absent.
    pub layers: Option<u32>,
    /// Its rules.
    pub rules: Option<ViewRules>,
}

/// The arguments of `render.view.set`: what is absent stays.
#[t3dd_command::command_args]
#[reflect(name = "render.view_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewSetArgs {
    /// The view, by its identifier.
    #[reflect(length(1..=ID_BYTES))]
    pub view: String,
    /// Another entity to see from.
    #[reflect(length(1..=ID_BYTES))]
    pub camera: Option<String>,
    /// Another projection.
    pub projection: Option<Projection>,
    /// Another size, width then height, in pixels, at most that of its output.
    #[reflect(length(2..=2))]
    pub extent_px: Option<Vec<u32>>,
    /// Other layers.
    pub layers: Option<u32>,
    /// Other rules.
    pub rules: Option<ViewRules>,
}

/// The size a command asks; the bounds of its argument hold it at two sides.
pub(crate) fn extent_of(asked: Option<&[u32]>) -> Option<ViewExtent> {
    let sides: [u32; EXTENT_AXES] = asked?.try_into().ok()?;
    Some(ViewExtent::Pixels(sides))
}

/// A section of a view.
#[t3dd_command::command_result]
#[reflect(name = "render.section_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SectionEntry {
    /// Its name.
    pub section: String,
    /// The hooks of other modules that fill it, by their numbers, in their order.
    pub hooks: Vec<u64>,
}

/// What a view draws in.
#[t3dd_command::command_result]
#[reflect(name = "render.view_resource_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewResourceEntry {
    /// Its name.
    pub resource: String,
    /// The format of a texture; absent for a list.
    pub format: Option<String>,
    /// The elements it has room for: pixels, instances or meshlets.
    pub capacity: u64,
    /// The bytes they take, without what the graph keeps around them.
    pub bytes: u64,
}

impl ViewResourceEntry {
    /// The textures of a view drawn at `sizes`, then its parts of the lists of `scene`, that of the
    /// visible meshlets as large as the scene comes with; those whose output or scene is not there
    /// yet are left out.
    pub(crate) fn all(sizes: Option<ViewSizes>, scene: Option<(&SceneReport, u32)>) -> Vec<Self> {
        let textures = sizes.into_iter().flat_map(|sizes| {
            let pixels: u64 = sizes.output.map(u64::from).iter().product();
            VIEW_TEXTURES.map(|(name, format)| Self {
                resource: name.as_str().to_owned(),
                format: Some(format!("{format:?}")),
                capacity: pixels,
                bytes: pixels * format.texel_bytes(),
            })
        });
        let lists = scene.into_iter().flat_map(|(scene, room)| {
            [
                (names::INSTANCES, scene.capacity, VISIBLE_INSTANCE_BYTES),
                (names::MESHLETS, room, VISIBLE_MESHLET_BYTES),
            ]
            .map(|(name, capacity, bytes)| Self {
                resource: name.as_str().to_owned(),
                format: None,
                capacity: capacity.into(),
                bytes: u64::from(capacity) * bytes,
            })
        });
        textures.chain(lists).collect()
    }
}

/// A view.
#[t3dd_command::command_result]
#[reflect(name = "render.view_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewEntry {
    /// Its identifier.
    pub view: String,
    /// Its name.
    pub name: String,
    /// Its output, by its identifier in the graph of rendering.
    pub output: String,
    /// The world it shows, by its track.
    pub world: u32,
    /// What it is for.
    pub kind: ViewKind,
    /// The entity it is seen from.
    pub camera: Option<String>,
    /// Its projection.
    pub projection: Projection,
    /// The size asked, width then height; absent when it follows its output.
    pub extent_px: Option<Vec<u32>>,
    /// The size it is drawn at, width then height: the part of its texture that shows it. Absent
    /// while its output is not open.
    pub drawn_px: Option<Vec<u32>>,
    /// What it draws in, each the size of its output or its part of a list of the scene.
    pub resources: Vec<ViewResourceEntry>,
    /// The layers it shows.
    pub layers: u32,
    /// Its rules.
    pub rules: ViewRules,
    /// Its sections, in the order of an image.
    pub sections: Vec<SectionEntry>,
    /// The number of its last image; absent before the first.
    pub last_image: Option<u64>,
    /// The texture that image was written in, as `gpu.texture.export` takes it.
    pub image_texture: Option<String>,
    /// Where a shader reads that image.
    pub image_index: Option<u32>,
    /// The times of the graphics card, by pass, of its last image that was timed; given by
    /// `render.view.get` alone.
    pub card: Option<CardEntry>,
}

/// The views open.
#[t3dd_command::command_result]
#[reflect(name = "render.view_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewListResult {
    /// One per view.
    pub views: Vec<ViewEntry>,
}

impl ViewEntry {
    pub(crate) fn of(
        (view, desc): (ViewOutputId, &ViewDesc),
        (image, texture): (Option<ViewImage>, Option<TextureId>),
        hooks: &SectionHooks,
        (sizes, scene): (Option<ViewSizes>, Option<(&SceneReport, u32)>),
    ) -> Self {
        let sections = ViewSection::ALL.map(|section| SectionEntry {
            section: section.name().to_owned(),
            hooks: hooks
                .iter()
                .filter(|(_, hook)| hook.section() == section)
                .map(|(id, _)| id.number())
                .collect(),
        });
        Self {
            view: view.to_string(),
            name: desc.name.as_str().to_owned(),
            output: desc.output.to_text(),
            world: desc.world.to_raw().into(),
            kind: desc.kind,
            camera: desc.camera_entity().map(|entity| entity.to_string()),
            projection: desc.projection,
            extent_px: match desc.extent {
                ViewExtent::Output => None,
                ViewExtent::Pixels(sides) => Some(sides.into()),
            },
            drawn_px: sizes.map(|sizes| sizes.drawn.into()),
            resources: ViewResourceEntry::all(sizes, scene),
            layers: desc.layers,
            rules: desc.rules,
            sections: sections.into(),
            last_image: image.map(|image| image.timeline),
            image_texture: texture.map(|texture| {
                let raw = texture.raw();
                format!("texture:{}v{}", raw.index(), raw.generation())
            }),
            image_index: image.map(|image| image.bind.0),
            card: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sides make a size; one, or none, asks nothing. Fault to see failing: a size of one side
    /// taken with the other at zero.
    #[test]
    fn a_size_has_two_sides() {
        assert_eq!(
            extent_of(Some(&[640, 360])),
            Some(ViewExtent::Pixels([640, 360]))
        );
        assert_eq!(extent_of(Some(&[640])), None);
        assert_eq!(extent_of(None), None);
    }

    /// A view smaller than its output is drawn in textures of the size of the output, and says
    /// both. Fault to see failing: the bytes of the size drawn.
    #[test]
    fn a_view_says_what_it_draws_in() {
        let output = [64, 32];
        let drawn = ViewExtent::Pixels([16, 100]).within(output);
        assert_eq!(drawn, [16, 32]);
        let all = ViewResourceEntry::all(Some(ViewSizes { drawn, output }), None);
        let bytes: Vec<u64> = all.iter().map(|held| held.bytes).collect();
        assert_eq!(bytes, [2_048 * 4, 2_048 * 4, 2_048 * 8]);
        assert_eq!(all[0].format.as_deref(), Some("R32Uint"));
        assert!(ViewResourceEntry::all(None, None).is_empty());
    }

    /// Each shape is said by its own name. Fault to see failing: every shape said `shape`.
    #[test]
    fn a_mesh_says_its_source() {
        let name = |shape| source_name(&MeshKey::of(&crate::component::MeshSource::Shape(shape)));
        assert_eq!(name(MeshShape::default()), "box");
        assert_eq!(name(MeshShape::sphere(1.0)), "sphere");
    }
}
