//! The contribution of an output: the section of the scene of each world it shows, the elimination of
//! its views, one for all of a world, then the sections of each view, those another module fills
//! among them, and the final pass that shows one of them in the window
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, §3.9). One contribution per output: made again off the image, compiled in the background.

use std::sync::Arc;

use t3dd_base::{ColorSpace, HasErrorCode};
use t3dd_present::{OutputShared, declare_painted};
use t3dd_render_graph::{ContributionId, OutputExtent, OutputOutcome, PassSet, PassSetBuilder};
use t3dd_screen_pass::{ScreenPassPlan, ScreenSource, SourceExtent};

use crate::error::RenderError;
use crate::helpers::card::HelperCard;
use crate::helpers::passes::declare_helpers;
use crate::pipelines::Pipelines;
use crate::scene::card::Generation;
use crate::scene::intake::ImagesMade;
use crate::scene::lot::SceneLink;
use crate::scene::passes::{SceneShape, declare_scene};
use crate::view::counts::{CountsReader, Followed, ReadView, ViewColor, declare_reading};
use crate::view::culling::{CullShape, MeshletPart, declare_culling};
use crate::view::desc::{ViewKind, ViewOutputId};
use crate::view::hooks::{HookId, SectionHooks, ViewFacts, ViewSection};
use crate::view::passes::{ViewRanks, ViewValues, names, of_rank};
use crate::view::resources::{ViewResources, declare_resources};
use crate::view::sections::{ShownNote, ViewShape, declare_geometry, declare_lighting};
use crate::view::table::ShownView;

/// Fixed (structure): the space of the colour of the views (`render.working_color_space`).
pub const WORKING_COLOR_SPACE: ColorSpace = ColorSpace::LinearSrgb;
/// Fixed (structure): the contribution of the render in an output, the first four letters of its
/// name: no other module takes the same number.
pub const CONTRIBUTION: ContributionId = ContributionId(u32::from_be_bytes(*b"rend"));
/// Fixed (structure): its rank among the contributions of an output: those drawn over its image come
/// after.
const CONTRIBUTION_RANK: u16 = 0;

/// One view of an output.
#[derive(Clone, Debug)]
pub(crate) struct ShownPart {
    pub(crate) view: ViewOutputId,
    pub(crate) kind: ViewKind,
    pub(crate) values: Arc<ViewValues>,
    pub(crate) extent: OutputExtent,
    pub(crate) shown: Arc<ShownView>,
    /// Its room in the list of the visible meshlets its world shares.
    pub(crate) room: u32,
    /// Its aids; none while there is none to draw.
    pub(crate) helpers: Option<Arc<HelperCard>>,
}

/// One world an output shows, and its views.
#[derive(Clone, Debug)]
pub(crate) struct ShownWorld {
    pub(crate) scene: SceneShape,
    pub(crate) cull: CullShape,
    pub(crate) generation: Arc<Generation>,
    pub(crate) link: Arc<SceneLink>,
    pub(crate) images: Arc<ImagesMade>,
    /// How the images of its output end, and whether the form that follows is refused.
    pub(crate) outcome: OutputOutcome,
    pub(crate) reader: Arc<CountsReader>,
    pub(crate) views: Vec<ShownPart>,
}

/// A hook left out of a view, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LeftOut {
    pub(crate) view: ViewOutputId,
    pub(crate) hook: HookId,
    pub(crate) section: ViewSection,
    pub(crate) error: RenderError,
}

/// What the contribution of an output is made of.
pub(crate) struct Contribution<'c> {
    pub(crate) worlds: &'c [ShownWorld],
    pub(crate) hooks: &'c SectionHooks,
    pub(crate) pipelines: &'c Pipelines,
    /// The window, when its interface is painted by the processor: the view goes under it.
    pub(crate) painted: Option<&'c Arc<OutputShared>>,
}

/// One hook for one view.
type Pair = (ViewOutputId, HookId);

/// A refusal of the graph or of the final pass, as one of the render.
fn refused(error: impl HasErrorCode) -> RenderError {
    RenderError::PassesRefused {
        cause: error.code(),
    }
}

/// The view a window shows among `views`, in the order of its worlds: its main view, or that of the
/// editor when its interface is `painted`, the view of its pane; else the first one.
pub(crate) fn shown_in_window(
    mut views: impl Iterator<Item = (ViewOutputId, ViewKind)> + Clone,
    painted: bool,
) -> Option<ViewOutputId> {
    let first = views.clone().next();
    let wanted = if painted {
        ViewKind::Editor
    } else {
        ViewKind::Main
    };
    views
        .find(|(_, kind)| *kind == wanted)
        .or(first)
        .map(|(view, _)| view)
}

impl Contribution<'_> {
    /// The contribution, and the hooks left out of it: a hook that fails, or whose passes the graph
    /// refuses as they are declared or as it orders them (`PassSet::check`), never takes the image of a
    /// view with it. A hook leans on the passes of the render alone, never on another contribution: an
    /// anchor on a pass outside leaves it out too. `screen` plans the
    /// final pass of the window at each trial; without a plan the window keeps its image. Off the
    /// image.
    ///
    /// # Errors
    ///
    /// What the graph refuses of the passes of the render.
    pub(crate) fn build(
        &self,
        screen: &mut dyn FnMut() -> Option<ScreenPassPlan>,
    ) -> Result<(PassSet, Vec<LeftOut>), RenderError> {
        let every: Vec<Pair> = self
            .worlds
            .iter()
            .flat_map(|world| &world.views)
            .flat_map(|part| self.hooks.iter().map(|(hook, _)| (part.view, hook)))
            .collect();
        if let Ok(set) = self.declare(&every, screen()) {
            return Ok((set, Vec::new()));
        }
        // One of them is at fault: each is tried with those that held, in the order of an image, so that
        // one that reads what another writes comes after it. The final pass is there each time: it may
        // be the only one to read what a hook left unwritten.
        let section_of = |hook: HookId| {
            let mut hooks = self.hooks.iter();
            hooks
                .find(|(id, _)| *id == hook)
                .map_or(ViewSection::Export, |(_, hook)| hook.section())
        };
        let mut every: Vec<(ViewSection, Pair)> = every
            .into_iter()
            .map(|(view, hook)| (section_of(hook), (view, hook)))
            .collect();
        every.sort_by_key(|(section, _)| *section);
        let mut kept: Vec<Pair> = Vec::with_capacity(every.len());
        let mut left_out = Vec::new();
        for (section, (view, hook)) in every {
            kept.push((view, hook));
            if let Err(error) = self.declare(&kept, screen()) {
                kept.pop();
                left_out.push(LeftOut {
                    view,
                    hook,
                    section,
                    error,
                });
            }
        }
        Ok((self.declare(&kept, screen())?, left_out))
    }

    /// Declares every pass, the hooks `active` alone among those in place.
    fn declare(
        &self,
        active: &[Pair],
        screen: Option<ScreenPassPlan>,
    ) -> Result<PassSet, RenderError> {
        let mut set = PassSetBuilder::new(CONTRIBUTION, CONTRIBUTION_RANK);
        let views = self.worlds.iter().flat_map(|world| &world.views);
        let shown = shown_in_window(
            views.map(|part| (part.view, part.kind)),
            self.painted.is_some(),
        );
        let mut source = None;
        let mut rank = 0;
        for world in self.worlds {
            let table = declare_scene(
                &mut set,
                &world.scene,
                &world.generation,
                (&world.link, &world.images, &world.outcome),
                &self.pipelines.scene,
            );
            // A hook that draws at each image keeps its view on, and the elimination with it.
            let rests = |part: &ShownPart| {
                !self
                    .hooks
                    .iter()
                    .any(|(id, hook)| !hook.rests() && active.contains(&(part.view, id)))
            };
            let mut first = 0_u32;
            let shapes: Vec<ViewShape> = (0_u32..)
                .zip(&world.views)
                .map(|(part_rank, part)| {
                    let room = part.room;
                    let meshlets = MeshletPart { first, room };
                    // Within `culling::shared_room`: never past 32 bits.
                    first = first.saturating_add(room);
                    ViewShape {
                        rank: rank + part_rank,
                        part: part_rank,
                        meshlets,
                        extent: part.extent.clone(),
                        values: Arc::clone(&part.values),
                        rests: rests(part),
                    }
                })
                .collect();
            rank += t3dd_base::saturated_u32(shapes.len());
            let culled = declare_culling(
                &mut set,
                table,
                &world.cull,
                &shapes,
                (&world.link.reach, &world.images),
                &self.pipelines.views,
            )
            .map_err(refused)?;
            let mut views = Vec::with_capacity(world.views.len());
            for (shape, part) in shapes.into_iter().zip(&world.views) {
                let resources = declare_resources(&mut set, &culled, &shape).map_err(refused)?;
                if shown == Some(part.view) {
                    source = Some((resources.color, part.extent.clone()));
                }
                let note = ShownNote {
                    generation: part.view.raw().generation(),
                    shown: Arc::clone(&part.shown),
                    link: Arc::clone(&world.link),
                    ranks: ViewRanks {
                        view: shape.rank,
                        world: world.cull.world,
                    },
                };
                let color = self.view(&mut set, (part, note), &shape, &resources, active)?;
                views.push(ReadView { color, shape });
            }
            declare_reading(
                &mut set,
                world.cull.world,
                (culled.counts, views),
                &world.link,
                &world.reader,
            )
            .map_err(refused)?;
        }
        let mut under = None;
        if let (Some(plan), Some((texture, extent))) = (screen, source) {
            if self.painted.is_some() {
                let drawn = plan.declare_under_interface(&mut set, texture, WORKING_COLOR_SPACE);
                under = Some(drawn.map_err(refused)?);
            } else {
                let source = ScreenSource {
                    texture,
                    color_space: WORKING_COLOR_SPACE,
                    extent: SourceExtent::Published(extent),
                };
                plan.declare(&mut set, source).map_err(refused)?;
            }
        }
        if let Some(window) = self.painted {
            // Last, and without a view as well: nothing else fills the window.
            declare_painted(&mut set, window, under);
        }
        let set = set.finish().map_err(refused)?;
        set.check().map_err(refused)?;
        Ok(set)
    }

    /// The sections of one view, whose image is said by `note`: how it is followed after them.
    fn view(
        &self,
        set: &mut PassSetBuilder,
        (part, note): (&ShownPart, ShownNote),
        shape: &ViewShape,
        resources: &ViewResources,
        active: &[Pair],
    ) -> Result<Followed, RenderError> {
        let facts = ViewFacts {
            view: part.view,
            kind: part.kind,
            extent: part.extent.clone(),
            rank: shape.rank,
        };
        let hooks = |section: ViewSection| {
            self.hooks.iter().filter(move |(id, hook)| {
                hook.section() == section && active.contains(&(part.view, *id))
            })
        };
        // A hook of the view may write its colour, after the passes of the render.
        let is_hooked = self
            .hooks
            .iter()
            .any(|(id, _)| active.contains(&(part.view, id)));
        let mut last = None;
        for section in ViewSection::ALL {
            match section {
                ViewSection::Geometry => {
                    declare_geometry(set, shape, resources, &self.pipelines.views);
                }
                // Another module lights the view: nothing of the plain light is declared.
                ViewSection::Lighting if hooks(section).next().is_none() => {
                    let views = &self.pipelines.views;
                    declare_lighting(set, shape, resources, views, note.clone());
                    last = Some(of_rank(names::SHADE_PASS, shape.rank));
                }
                ViewSection::Helpers => {
                    if let (Some(card), Some(pipelines)) = (&part.helpers, &self.pipelines.helpers)
                    {
                        declare_helpers(set, shape, resources, pipelines, card);
                        last = last.and(Some(of_rank(names::HELPERS_PASS, shape.rank)));
                    }
                }
                // The scene is declared once: its hooks too, with its first view.
                ViewSection::Scene if shape.part != 0 => continue,
                _ => {}
            }
            for (_, hook) in hooks(section) {
                hook.declare(&facts, resources, set)?;
            }
        }
        Ok(match last {
            Some(last) if !is_hooked => Followed::Pass(last),
            _ => Followed::Color(ViewColor {
                color: resources.color,
                note,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under an interface, the pane keeps the view of the editor when another opens on the window: a
    /// command opens a main view by default. Fault to see failing: the main view under the interface.
    #[test]
    fn the_pane_keeps_the_view_of_the_editor() {
        let id = |place| ViewOutputId::from_raw(t3dd_base::test_support::handle_at(place));
        let views = [(id(0), ViewKind::Main), (id(1), ViewKind::Editor)];
        assert_eq!(shown_in_window(views.into_iter(), true), Some(id(1)));
        assert_eq!(shown_in_window(views.into_iter(), false), Some(id(0)));
        let alone = views.into_iter().take(1);
        assert_eq!(shown_in_window(alone, true), Some(id(0)));
    }
}
