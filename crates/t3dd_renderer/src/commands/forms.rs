//! What the commands of the views, of the meshes and of the state take and give.

use t3dd_base::HasErrorCode as _;
use t3dd_gpu::{EXTENT_AXES, TextureId};
use t3dd_shader::ShaderError;

use crate::component::MeshShape;
use crate::pipelines::LineState;
use crate::scene::delta::{MeshKey, SourceKind};
use crate::scene::meshes::MeshState;
use crate::state::{MeshReport, OutputDrawing, OutputReport};
use crate::view::camera::Projection;
use crate::view::desc::{ViewDesc, ViewExtent, ViewKind, ViewOutputId, ViewRules};
use crate::view::hooks::{SectionHooks, ViewSection};
use crate::view::passes::names;
use crate::view::table::ViewImage;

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
}

impl PathEntry {
    /// The choices of this build.
    pub(crate) fn all() -> Vec<Self> {
        [
            ("raster", "instances", "the path every graphics card has"),
            (
                "visibility",
                "two_planes",
                "the storage every graphics card has",
            ),
            (
                "occlusion",
                "off",
                "this build leaves nothing out for being hidden",
            ),
        ]
        .map(|(choice, path, reason)| Self {
            choice: choice.to_owned(),
            path: path.to_owned(),
            reason: reason.to_owned(),
        })
        .into()
    }
}

/// The passes recorded at each image, whatever changed.
pub(crate) fn always_recorded() -> Vec<String> {
    [names::SETUP_PASS, names::SHADE_PASS, names::READ_PASS]
        .map(|name| name.as_str().to_owned())
        .into()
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
    /// The passes recorded at each image, whatever changed.
    pub always_recorded: Vec<String>,
    /// The instances of the scenes.
    pub instances: u64,
    /// Those that wait for a slot.
    pub waiting: u64,
    /// Those whose mesh is not on the card yet.
    pub mesh_pending: u64,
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
            mesh: report.mesh,
            source: source_name(&report.key).to_owned(),
            state: state.to_owned(),
            cause,
            meshlets: report.meshlets,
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
        view: ViewOutputId,
        desc: &ViewDesc,
        (image, texture): (Option<ViewImage>, Option<TextureId>),
        hooks: &SectionHooks,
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
            layers: desc.layers,
            rules: desc.rules,
            sections: sections.into(),
            last_image: image.map(|image| image.timeline),
            image_texture: texture.map(|texture| {
                let raw = texture.raw();
                format!("texture:{}v{}", raw.index(), raw.generation())
            }),
            image_index: image.map(|image| image.bind.0),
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

    /// Each shape is said by its own name. Fault to see failing: every shape said `shape`.
    #[test]
    fn a_mesh_says_its_source() {
        let name = |shape| source_name(&MeshKey::of(&crate::component::MeshSource::Shape(shape)));
        assert_eq!(name(MeshShape::default()), "box");
        assert_eq!(name(MeshShape::sphere(1.0)), "sphere");
    }
}
