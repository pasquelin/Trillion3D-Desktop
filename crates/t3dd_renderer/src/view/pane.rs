//! A view shown in a pane of an interface: a part of an output the interface leaves empty and lays
//! the image of the view in
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.20). It is open while its pane is shown, and follows its size and its camera: neither compiles
//! anything.

use t3dd_base::{NameKey, TrackId};
use t3dd_gpu::EXTENT_AXES;
use t3dd_render_graph::RenderOutputId;

use crate::error::RenderError;
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{
    ALL_LAYERS, CameraSource, ViewChange, ViewDesc, ViewExtent, ViewKind, ViewOutputId, ViewRules,
};
use crate::view::held::HeldCamera;
use crate::view::table::{RenderViews, ViewImage};

/// A pane shown now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    /// The output it is a part of.
    pub output: RenderOutputId,
    /// Its size, width then height, in pixels of the output, whatever the density of the screen.
    pub extent: [u32; EXTENT_AXES],
    /// How it is seen.
    pub projection: Projection,
    /// The room of its list of the visible meshlets; that of `render.cull.visible_capacity` when
    /// absent.
    pub visible_capacity: Option<u32>,
}

/// The image to lay in a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaneImage {
    /// Where a shader reads it.
    pub image: ViewImage,
    /// The part of it to lay, from its first corner, width then height, in pixels: its texture is as
    /// large as the output.
    pub extent: [u32; EXTENT_AXES],
}

/// The view open.
#[derive(Debug)]
struct Opened {
    /// The views it is one of: those of a render started again are others.
    views: RenderViews,
    camera: HeldCamera,
    /// The pane, as the render took it last.
    pane: Pane,
}

/// The view of a pane, from an image of the interface to the next.
#[derive(Debug)]
pub struct PaneView {
    name: NameKey,
    opened: Option<Opened>,
}

impl PaneView {
    /// The view `name`, not open.
    pub const fn new(name: NameKey) -> Self {
        Self { name, opened: None }
    }

    /// Follows the pane as it is now, `None` while it is hidden, seen from `place`. Call it at each
    /// image of the interface: nothing is asked of the render while nothing changed, and a camera
    /// that moves alone takes no lock and allocates nothing. A pane without a pixel is hidden.
    ///
    /// # Errors
    ///
    /// Those of `RenderViews::open_view` and `RenderViews::set_view`. The view stays as it was: the
    /// next call asks again, a window made larger being known of the render a little later.
    pub fn follow(
        &mut self,
        views: &RenderViews,
        pane: Option<&Pane>,
        place: CameraPlace,
    ) -> Result<(), RenderError> {
        let Some(pane) = pane.filter(|pane| !pane.extent.contains(&0)) else {
            self.close();
            return Ok(());
        };
        let kept = |opened: &Opened| {
            opened.pane.output == pane.output
                && opened.views.is_same(views)
                && views.is_open(opened.camera.view())
        };
        if !self.opened.as_ref().is_some_and(kept) {
            self.close();
        }
        let opened = match &mut self.opened {
            Some(opened) => opened,
            none => none.insert(open(self.name, views, pane)?),
        };
        opened.camera.place(place);
        if opened.pane != *pane {
            let view = opened.camera.view();
            // A command may have changed the rules of the view since: this one alone moves.
            let rules = if opened.pane.visible_capacity == pane.visible_capacity {
                None
            } else {
                let desc = views.board().with(|table| table.get(view).copied())?;
                Some(ViewRules {
                    visible_capacity: pane.visible_capacity,
                    ..desc.rules
                })
            };
            views.set_view(
                view,
                ViewChange {
                    rules,
                    projection: Some(pane.projection),
                    extent: Some(ViewExtent::Pixels(pane.extent)),
                    ..ViewChange::default()
                },
            )?;
            opened.pane = *pane;
        }
        Ok(())
    }

    /// Closes the view: its passes leave the output.
    pub fn close(&mut self) {
        if let Some(opened) = self.opened.take() {
            // Closed with its window, or by a command: nothing left to close.
            let _ = opened.views.close_view(opened.camera.view());
        }
    }

    /// Closes the view unless it is one of `views`, those there are now: a view no longer followed,
    /// because who gave its output left, would keep the scene on the card.
    pub fn keep_to(&mut self, views: Option<&RenderViews>) {
        let stays = |opened: &Opened| views.is_some_and(|views| opened.views.is_same(views));
        if !self.opened.as_ref().is_some_and(stays) {
            self.close();
        }
    }

    /// The view, while it is open.
    pub fn view(&self) -> Option<ViewOutputId> {
        self.opened.as_ref().map(|opened| opened.camera.view())
    }

    /// The image to lay in the pane; `None` while the view is not open or has no image yet: what the
    /// interface shows meanwhile is its own choice.
    pub fn image(&self, views: &RenderViews) -> Option<PaneImage> {
        let opened = self.opened.as_ref()?;
        Some(PaneImage {
            image: views.image(opened.camera.view())?,
            extent: opened.pane.extent,
        })
    }
}

/// Opens the view `name` of `pane`, its camera in the hand.
fn open(name: NameKey, views: &RenderViews, pane: &Pane) -> Result<Opened, RenderError> {
    let view = views.open_view(ViewDesc {
        name,
        output: pane.output,
        world: TrackId::MAIN,
        kind: ViewKind::Editor,
        projection: pane.projection,
        camera: CameraSource::Held,
        extent: ViewExtent::Pixels(pane.extent),
        layers: ALL_LAYERS,
        rules: ViewRules {
            visible_capacity: pane.visible_capacity,
            ..ViewRules::default()
        },
    })?;
    Ok(Opened {
        views: views.clone(),
        camera: views.hold_camera(view)?,
        pane: *pane,
    })
}
