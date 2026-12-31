//! What a view is asked with
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, `…/007-api-publique.md`).

use t3dd_base::{NameKey, TrackId};
use t3dd_ecs::EntityHandle;
use t3dd_gpu::EXTENT_AXES;
use t3dd_reflect::Reflect;
use t3dd_render_graph::{ImageBlockId, RenderOutputId};

use super::camera::Projection;
use crate::cull::{LEAST_VISIBLE, MOST_VISIBLE};
use crate::error::RenderError;

/// Fixed (structure): every layer.
pub const ALL_LAYERS: u32 = u32::MAX;

t3dd_base::define_handle! {
    /// A view, for its whole life: a closed one is refused (`render.unknown_view`).
    pub struct ViewOutputId;
}

/// What a view is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
#[reflect(name = "render.view_kind")]
pub enum ViewKind {
    /// The image of a window: the final pass shows it.
    #[default]
    Main,
    /// A view of the editor, shown by its interface; by the final pass where its output has no
    /// main view.
    Editor,
}

impl ViewKind {
    /// Its name, as the commands say it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Editor => "editor",
        }
    }
}

/// What moves the camera of a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraSource {
    /// An entity of the world the view shows: its placement, at each step published.
    Entity(EntityHandle),
    /// A block of the image, written at the last moment.
    Block(ImageBlockId),
    /// The hand of who asked the view (`RenderViews::hold_camera`), read by the head of each image.
    Held,
}

/// The size of the image of a view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewExtent {
    /// That of its output, followed.
    #[default]
    Output,
    /// Pixels, at most those of its output: a change asks nothing of the graph.
    Pixels([u32; EXTENT_AXES]),
}

impl ViewExtent {
    /// The size drawn on an output of `output` pixels: never past it.
    pub fn within(self, output: [u32; EXTENT_AXES]) -> [u32; EXTENT_AXES] {
        match self {
            Self::Output => output,
            Self::Pixels(asked) => core::array::from_fn(|axis| asked[axis].min(output[axis])),
        }
    }
}

/// The rules of a view.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(name = "render.view_rules", default)]
pub struct ViewRules {
    /// Whether what is hidden may be left out.
    pub occlusion: bool,
    /// The error of the levels of detail, in pixels; that of the settings when absent.
    #[reflect(range(0.0..=64.0), unit = "px")]
    pub lod_error_px: Option<f32>,
    /// The bias of the levels of detail, in eighths of a level.
    #[reflect(range(-64..=64))]
    pub lod_bias_eighths: i8,
    /// The level of detail forced.
    #[reflect(range(0..=15))]
    pub forced_lod: Option<u8>,
    /// Whether the entity under a pixel may be asked.
    pub picking: bool,
    /// The room of its list of the visible meshlets: those past it are counted, not drawn. That of
    /// `render.cull.visible_capacity` when absent.
    #[reflect(range(1_024..=33_554_432), unit = "count(meshlets)")]
    pub visible_capacity: Option<u32>,
}

impl Default for ViewRules {
    fn default() -> Self {
        Self {
            occlusion: true,
            lod_error_px: None,
            lod_bias_eighths: 0,
            forced_lod: None,
            picking: false,
            visible_capacity: None,
        }
    }
}

/// The description of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDesc {
    /// Its name, for the tools.
    pub name: NameKey,
    /// The output of the graph that draws it.
    pub output: RenderOutputId,
    /// The world it shows, by its track: two worlds never mix.
    pub world: TrackId,
    /// What it is for.
    pub kind: ViewKind,
    /// Its projection.
    pub projection: Projection,
    /// Its camera.
    pub camera: CameraSource,
    /// Its size.
    pub extent: ViewExtent,
    /// The layers it shows.
    pub layers: u32,
    /// Its rules.
    pub rules: ViewRules,
}

/// What a view changes: each part absent stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewChange {
    /// Another projection.
    pub projection: Option<Projection>,
    /// Another camera.
    pub camera: Option<CameraSource>,
    /// Another size.
    pub extent: Option<ViewExtent>,
    /// Other layers.
    pub layers: Option<u32>,
    /// Other rules.
    pub rules: Option<ViewRules>,
}

impl ViewDesc {
    /// This description with `change`.
    #[must_use]
    pub fn with(self, change: &ViewChange) -> Self {
        Self {
            projection: change.projection.unwrap_or(self.projection),
            camera: change.camera.unwrap_or(self.camera),
            extent: change.extent.unwrap_or(self.extent),
            layers: change.layers.unwrap_or(self.layers),
            rules: change.rules.unwrap_or(self.rules),
            ..self
        }
    }

    /// The entity of its camera.
    pub fn camera_entity(&self) -> Option<EntityHandle> {
        match self.camera {
            CameraSource::Entity(entity) => Some(entity),
            CameraSource::Block(_) | CameraSource::Held => None,
        }
    }

    /// Whether this build of the render draws it as it is asked: what it cannot do is said, never
    /// left aside.
    ///
    /// # Errors
    ///
    /// `render.view_invalid`, `render.capability_missing`.
    pub fn check(&self) -> Result<(), RenderError> {
        let missing = |what| Err(RenderError::CapabilityMissing { what });
        if !self.projection.is_valid()
            || matches!(self.extent, ViewExtent::Pixels(extent) if extent.contains(&0))
        {
            return Err(RenderError::ViewInvalid);
        }
        let room = self.rules.visible_capacity;
        if room.is_some_and(|room| !(LEAST_VISIBLE..=MOST_VISIBLE).contains(&room)) {
            return Err(RenderError::ViewInvalid);
        }
        if matches!(self.camera, CameraSource::Block(_)) {
            return missing("camera read in a block of the image");
        }
        // The host serves the modules for the main track alone: nothing would fill the scene of
        // another one.
        if self.world != TrackId::MAIN {
            return missing("scene of a world other than the main one");
        }
        let rules = &self.rules;
        if rules.lod_error_px.is_some() || rules.lod_bias_eighths != 0 || rules.forced_lod.is_some()
        {
            return missing("level of detail");
        }
        if rules.picking {
            return missing("picking");
        }
        Ok(())
    }
}
