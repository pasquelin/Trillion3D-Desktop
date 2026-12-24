//! The sections of the contribution of an output, and what another module adds to one
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.9).

use std::sync::Arc;

use t3dd_render_graph::{OutputExtent, PassSetBuilder};

use crate::error::RenderError;
use crate::view::desc::{ViewKind, ViewOutputId};
use crate::view::resources::ViewResources;

/// A section of the contribution of an output: an empty one declares nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ViewSection {
    /// The scene, once per output and world, whatever its views: its first view is given.
    Scene,
    /// The constants of the view.
    Setup,
    /// Its elimination and its visibility buffer.
    Geometry,
    /// What reads the visibility buffer: the materials, the velocities.
    AfterGeometry,
    /// Its light: the plain light when nobody fills it.
    Lighting,
    /// Its shadows.
    Shadows,
    /// Clouds and fog.
    Atmosphere,
    /// What light goes through.
    Translucent,
    /// What brings its image to the size shown.
    Resolve,
    /// The drawings that help an author.
    Helpers,
    /// Its image, ready to be read.
    Export,
}

impl ViewSection {
    /// Fixed (structure): every section, in the order of an image.
    pub const ALL: [Self; 11] = [
        Self::Scene,
        Self::Setup,
        Self::Geometry,
        Self::AfterGeometry,
        Self::Lighting,
        Self::Shadows,
        Self::Atmosphere,
        Self::Translucent,
        Self::Resolve,
        Self::Helpers,
        Self::Export,
    ];

    /// Its name, as the commands say it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Scene => "scene",
            Self::Setup => "setup",
            Self::Geometry => "geometry",
            Self::AfterGeometry => "after_geometry",
            Self::Lighting => "lighting",
            Self::Shadows => "shadows",
            Self::Atmosphere => "atmosphere",
            Self::Translucent => "translucent",
            Self::Resolve => "resolve",
            Self::Helpers => "helpers",
            Self::Export => "export",
        }
    }
}

/// What a hook knows of the view it declares passes for.
#[derive(Clone, Debug)]
pub struct ViewFacts {
    /// The view.
    pub view: ViewOutputId,
    /// What it is for.
    pub kind: ViewKind,
    /// The size of its image, read by each recording: it changes without a new declaration.
    pub extent: OutputExtent,
    /// Its rank among the views of its output, to name the passes and the resources of the hook.
    pub rank: u32,
}

/// Passes another module adds to a section of every view.
pub trait SectionHook: Send + Sync + 'static {
    /// The section.
    fn section(&self) -> ViewSection;

    /// Whether what its passes write for a view stays right while the view has nothing new to show:
    /// they read the resources of the view and the scene, nothing else that changes, and each one
    /// that writes what leaves the graph keeps its output. The passes of the view are off then, those
    /// of the hook with them. Not written by its author: a view with the hook is drawn at each image.
    fn rests(&self) -> bool {
        false
    }

    /// Declares the passes of the hook for one view, in the contribution of its output. Off the
    /// image.
    ///
    /// # Errors
    ///
    /// Any refusal: the view is then drawn without this hook, and it is said
    /// (`render.view_section_failed`).
    fn declare(
        &self,
        view: &ViewFacts,
        resources: &ViewResources,
        set: &mut PassSetBuilder,
    ) -> Result<(), RenderError>;
}

/// A hook in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HookId(u64);

impl HookId {
    /// Its number, never given twice.
    pub const fn number(self) -> u64 {
        self.0
    }
}

/// The hooks in place, in the order they came.
#[derive(Clone, Default)]
pub(crate) struct SectionHooks {
    held: Vec<(HookId, Arc<dyn SectionHook>)>,
    /// The number of the last hook; what is declared with it changes when a hook comes or leaves.
    last: u64,
    version: u64,
}

impl core::fmt::Debug for SectionHooks {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list()
            .entries(self.held.iter().map(|(id, hook)| (id, hook.section())))
            .finish()
    }
}

impl SectionHooks {
    pub(crate) fn add(&mut self, hook: Box<dyn SectionHook>) -> HookId {
        self.last += 1;
        self.version += 1;
        let id = HookId(self.last);
        self.held.push((id, Arc::from(hook)));
        id
    }

    pub(crate) fn remove(&mut self, hook: HookId) -> Result<(), RenderError> {
        let rank = self
            .held
            .iter()
            .position(|(id, _)| *id == hook)
            .ok_or(RenderError::UnknownHook)?;
        self.held.remove(rank);
        self.version += 1;
        Ok(())
    }

    /// Raised when a hook comes or leaves.
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (HookId, &dyn SectionHook)> {
        self.held.iter().map(|(id, hook)| (*id, &**hook))
    }
}
