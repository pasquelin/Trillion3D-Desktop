//! The view in space drawn by the render of the engine
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.10).
//!
//! [`EngineView`] holds the view of the render the pane of the scene shows: open while the pane is
//! shown, as large as it, seen from the camera of the editor. [`SceneMirror`] brings the entities
//! the editor shows into the world the render reads. Both take plain values, so that the thread of
//! the window and that of the engine share nothing else.
//!
//! It is shown once it has an image. The view drawn by the processor (`space.rs`) shows before it,
//! on a machine without a card, and when `editor.view.drawn_by_engine` is off.

use std::sync::Arc;

use t3dd_base::NameKey;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{Component as _, EcsError, EntityHandle, ReflectedValues, World};
use t3dd_math::color::{TransferCurve, TransferMath as _};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_present::{Area, ViewPlace};
use t3dd_render_graph::RenderOutputId;
use t3dd_renderer::component::{DrawFlags, MeshShape, MeshSource, RenderedMesh};
use t3dd_renderer::{
    CameraPlace, HelperBatch, Pane, PaneView, Projection, RenderError, RenderViews, ViewOutputId,
};

use crate::numbers::AXES;
use crate::space::Camera;
use crate::swarm::Seen;

/// The view of the pane of the scene, as the commands of the render name it.
const VIEW: NameKey = match NameKey::new("editor_scene") {
    Ok(key) => key,
    Err(_) => panic!("`editor_scene` is a name key"),
};

/// Fixed (structure): the box every entity is drawn with, by its half extents, in metres: the half
/// size of the entity is its scale, so that all share one mesh.
const UNIT_BOX: MeshShape = MeshShape::Box { half: [1.0; AXES] };

/// `at`, in metres, in the world the render reads.
pub(crate) fn in_world(at: Vec3) -> WorldPosition {
    WorldPosition::from_array(at.to_array().map(f64::from))
}

/// Where the camera of the editor is, and what it sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneCamera {
    /// Where it stands, in metres.
    pub eye: Vec3,
    /// How it is turned: it looks along minus z, y up.
    pub rotation: Quat,
    /// Its vertical field of view, in radians.
    pub field: f32,
}

impl From<&Camera> for PaneCamera {
    fn from(camera: &Camera) -> Self {
        Self {
            eye: camera.eye(),
            rotation: camera.rotation(),
            field: camera.field(),
        }
    }
}

/// The view of the render the pane of the scene shows.
#[derive(Debug)]
pub struct EngineView {
    pane: PaneView,
    /// The refusal said last: the same one again is not said at each image.
    said: Option<RenderError>,
    /// The refusal of the aids said last.
    aids_said: Option<RenderError>,
    /// `editor.view.visible_capacity`.
    visible_capacity: Option<u32>,
}

impl Default for EngineView {
    fn default() -> Self {
        Self {
            pane: PaneView::new(VIEW),
            said: None,
            aids_said: None,
            visible_capacity: None,
        }
    }
}

impl EngineView {
    /// The room of its list of the visible meshlets from the next image of the window on: that of
    /// every view for `None`.
    pub fn set_visible_capacity(&mut self, visible_capacity: Option<u32>) {
        self.visible_capacity = visible_capacity;
    }

    /// Follows the pane at an image of the window: `shown` is its output and its rectangle, in pixels
    /// of the window, `None` while it is hidden. Where to show the view under the interface, for
    /// `PaintedLayer::hand`; `None` while the render has no image of it, and the interface paints the
    /// view drawn by the processor there. Allocates nothing while the pane keeps its size.
    pub fn follow(
        &mut self,
        views: &RenderViews,
        shown: Option<(RenderOutputId, Area)>,
        camera: &PaneCamera,
    ) -> Option<ViewPlace> {
        let pane = shown.map(|(output, area)| Pane {
            output,
            extent: [area.w, area.h],
            projection: Projection::Perspective {
                vertical_fov_rad: camera.field,
                // The near plane of the settings of the render.
                near_m: 0.0,
            },
            visible_capacity: self.visible_capacity,
        });
        let place = CameraPlace::new(in_world(camera.eye), camera.rotation);
        let refused = self.pane.follow(views, pane.as_ref(), place).err();
        if self.said != refused {
            match &refused {
                // A window made larger, whose output follows a little later: asked again at the
                // next image.
                None | Some(RenderError::ViewOverCapacity) => {}
                Some(error) => t3dd_base::say_error!("t3dd-editor: the view in space: {error}"),
            }
            self.said = refused;
        }
        // The part of its texture the render draws is as large as the pane, from its first corner.
        self.pane.image(views)?;
        shown.map(|(_, area)| ViewPlace::new(area))
    }

    /// Lays `aids` over the image of the view: the grid of the floor, the outline and the handles of
    /// the entity chosen. Asks nothing of the render while they stay the same.
    pub fn lay(&mut self, views: &RenderViews, aids: &[HelperBatch]) {
        let Some(view) = self.pane.view() else {
            return;
        };
        let refused = views.set_helpers(view, aids).err();
        if self.aids_said != refused {
            if let Some(error) = &refused {
                t3dd_base::say_error!("t3dd-editor: the grid and the handles: {error}");
            }
            self.aids_said = refused;
        }
    }

    /// Whether the render took the last aids laid.
    pub fn takes_aids(&self) -> bool {
        self.aids_said.is_none()
    }

    /// Closes the view unless it is one of `views`, those there are now.
    pub fn keep_to(&mut self, views: Option<&RenderViews>) {
        self.pane.keep_to(views);
    }

    /// The view, while it is open.
    pub fn opened(&self) -> Option<ViewOutputId> {
        self.pane.view()
    }

    /// Closes the view, with its window.
    pub fn close(&mut self) {
        self.pane.close();
    }
}

/// An entity as the editor shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownObject {
    /// The entity, in the world of the editor.
    pub key: EntityHandle,
    /// Its centre, in metres.
    pub at: Vec3,
    /// Its half size on each axis, in metres.
    pub half: Vec3,
    /// How it is turned about its centre.
    pub turn: t3dd_math::Quat,
    /// Its linear colour.
    pub tint: [f32; AXES],
    /// Whether it is drawn.
    pub shown: bool,
}

/// What the view shows no box of: a light, a camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoShape;

impl TryFrom<(EntityHandle, &Seen)> for ShownObject {
    type Error = NoShape;

    /// An entity as the view shows it.
    fn try_from((key, seen): (EntityHandle, &Seen)) -> Result<Self, NoShape> {
        if !seen.kind.has_shape() {
            return Err(NoShape);
        }
        let linear =
            |channel: u8| TransferCurve::Srgb.decode(f32::from(channel) / f32::from(u8::MAX));
        Ok(Self {
            key,
            at: seen.at,
            half: seen.half,
            turn: seen.turn,
            tint: [seen.tint.red, seen.tint.green, seen.tint.blue].map(linear),
            shown: seen.shown,
        })
    }
}

impl ShownObject {
    /// Where the render draws it.
    fn placement(&self) -> Placement {
        Placement {
            position: in_world(self.at),
            rotation: self.turn,
            scale: self.half,
        }
    }

    /// What the render draws.
    fn mesh(&self) -> RenderedMesh {
        RenderedMesh {
            mesh: MeshSource::Shape(UNIT_BOX),
            tint: self.tint,
            flags: DrawFlags {
                visible: self.shown,
                ..DrawFlags::default()
            },
            ..RenderedMesh::default()
        }
    }

    /// Its rank among the objects of a list.
    fn rank(&self) -> u64 {
        self.key.raw().to_word()
    }
}

/// The lists of objects the thread of the window hands to the engine, their room used again.
#[derive(Debug, Default)]
pub struct ObjectLists {
    made: Vec<Arc<Vec<ShownObject>>>,
}

impl ObjectLists {
    /// A list `fill` wrote, in the order [`SceneMirror::follow`] reads. Allocates nothing once
    /// warm, while as many objects are there: the list being filled, the one waiting and the one
    /// being read are the most there are.
    ///
    /// # Errors
    ///
    /// Those of `fill`.
    pub fn filled<E>(
        &mut self,
        fill: impl FnOnce(&mut Vec<ShownObject>) -> Result<(), E>,
    ) -> Result<Arc<Vec<ShownObject>>, E> {
        let free = self
            .made
            .iter_mut()
            .position(|list| Arc::get_mut(list).is_some());
        let at = free.unwrap_or_else(|| {
            self.made.push(Arc::default());
            self.made.len() - 1
        });
        let list = &mut self.made[at];
        if let Some(objects) = Arc::get_mut(list) {
            objects.clear();
            fill(objects)?;
            objects.sort_unstable_by_key(ShownObject::rank);
        }
        Ok(Arc::clone(list))
    }
}

/// An object of the editor in the world the render reads.
#[derive(Clone, Copy, Debug)]
struct Mirrored {
    object: ShownObject,
    entity: EntityHandle,
}

/// The entities of the editor, in the world the render reads.
#[derive(Debug)]
pub struct SceneMirror {
    /// Those there, by rank.
    kept: Vec<Mirrored>,
    /// Those there after the list being followed: its room comes back from one list to the next.
    next: Vec<Mirrored>,
    writing: QueryState<(&'static mut Placement, &'static mut RenderedMesh)>,
}

impl SceneMirror {
    /// Nothing yet in `world`.
    ///
    /// # Errors
    ///
    /// A world that does not know what the render draws.
    pub fn new(world: &World) -> Result<Self, EcsError> {
        Ok(Self {
            kept: Vec::new(),
            next: Vec::new(),
            writing: QueryState::new(world.types())?,
        })
    }

    /// How many objects `world` holds of them.
    pub fn objects(&self) -> usize {
        self.kept.len()
    }

    /// Makes `world` hold `objects`, in the order [`ObjectLists`] gives them, and nothing else of
    /// the editor: writes what changed alone, makes what is new, destroys what is gone. Allocates
    /// nothing while the objects stay the same ones. Whether anything changed: the same list given
    /// again, as the view passes from the processor to the engine, asks no step.
    ///
    /// # Errors
    ///
    /// The first refusal of the world. The other objects are there all the same, and the next call
    /// tries again.
    pub fn follow(&mut self, world: &mut World, objects: &[ShownObject]) -> Result<bool, EcsError> {
        self.next.clear();
        let (mut refused, mut changed) = (Ok(()), false);
        let mut kept = self.kept.drain(..).peekable();
        for object in objects {
            while let Some(gone) = kept.next_if(|held| held.object.rank() < object.rank()) {
                remove(world, gone);
                changed = true;
            }
            let held = kept.next_if(|held| held.object.key == object.key);
            changed |= held.is_none_or(|held| held.object != *object);
            let entity = match held {
                Some(held) if held.object == *object => Ok(held.entity),
                Some(held) => world
                    .query(&mut self.writing, WorldVersion(0))
                    .and_then(|mut rows| {
                        rows.get_mut(held.entity, |(mut placement, mut mesh)| {
                            *placement = object.placement();
                            *mesh = object.mesh();
                        })
                    })
                    .map(|()| held.entity)
                    // Destroyed by another: made again.
                    .or_else(|_| create(world, object)),
                None => create(world, object),
            };
            match entity {
                Ok(entity) => self.next.push(Mirrored {
                    object: *object,
                    entity,
                }),
                Err(error) => refused = refused.and(Err(error)),
            }
        }
        for gone in kept {
            remove(world, gone);
            changed = true;
        }
        core::mem::swap(&mut self.kept, &mut self.next);
        refused.map(|()| changed)
    }
}

/// Makes `object` in `world`.
fn create(world: &mut World, object: &ShownObject) -> Result<EntityHandle, EcsError> {
    world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &object.placement()),
        (RenderedMesh::DECL, &object.mesh()),
    ]))
}

/// Takes `gone` out of `world`.
fn remove(world: &mut World, gone: Mirrored) {
    // Destroyed by another: nothing left to destroy.
    let _ = world.destroy_now(gone.entity);
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, allocations_of};
    use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry};
    use t3dd_renderer::component::RENDER_COMPONENTS;

    use super::*;
    use crate::swarm::Swarm;

    /// A world that knows what the render draws.
    fn engine_world() -> Result<World, EcsError> {
        let facts = EcsFacts {
            l1d_bytes: None,
            page_bytes: 4096,
            allowed_bytes: 1 << 30,
            returns_to_system: true,
            memory_budget_bytes: 1 << 28,
            max_backlog_ticks: 8,
            step_nanos: t3dd_base::NS_PER_SECOND / 60,
        };
        let mut types = TypeRegistry::new();
        types.declare(&RENDER_COMPONENTS);
        World::new(&types.freeze()?, &EcsRules::with_rules(facts))
    }

    /// What `swarm` shows.
    fn shown(swarm: &mut Swarm) -> Result<Vec<ShownObject>, String> {
        let list = ObjectLists::default().filled(|objects| {
            swarm.visit(|entity, seen| objects.extend(ShownObject::try_from((entity, &seen))))
        })?;
        Ok(list.to_vec())
    }

    /// What `mirror` drew in `world`, by rank.
    fn drawn(
        mirror: &SceneMirror,
        world: &mut World,
    ) -> Result<Vec<(Placement, RenderedMesh)>, EcsError> {
        let mut reading = QueryState::<(&Placement, &RenderedMesh)>::new(world.types())?;
        let rows = world.query(&mut reading, WorldVersion(0))?;
        mirror
            .kept
            .iter()
            .map(|held| rows.get(held.entity).map(|(place, mesh)| (*place, *mesh)))
            .collect()
    }

    /// The scene the editor opens on is in the world of the render: its floor and its box, where and
    /// as large as the view drawn by the processor shows them, and neither lights nor camera. Fault
    /// to see failing: the box drawn with its half size as its size.
    #[test]
    fn the_opening_scene_is_there_for_the_render() -> Outcome {
        let mut swarm = Swarm::new(0, None)?;
        let mut world = engine_world()?;
        let mut mirror = SceneMirror::new(&world)?;
        mirror.follow(&mut world, &shown(&mut swarm)?)?;
        let drawn = drawn(&mirror, &mut world)?;
        let sizes: Vec<_> = drawn
            .iter()
            .map(|(place, _)| (place.position.to_array()[1] as f32, place.scale.to_array()))
            .collect();
        assert_eq!(sizes, [(-0.05, [10.0, 0.05, 10.0]), (0.5, [0.5; AXES])]);
        for (_, mesh) in drawn {
            assert_eq!(mesh.mesh, MeshSource::Shape(UNIT_BOX));
            assert!(mesh.flags.visible);
        }
        Ok(())
    }

    /// An entity moved, hidden, removed or added is so for the render; one the engine lost is made
    /// again. Fault to see failing: the entity removed that stays in the image.
    #[test]
    fn the_edits_of_the_scene_reach_the_render() -> Outcome {
        let mut swarm = Swarm::new(0, None)?;
        let mut world = engine_world()?;
        let mut mirror = SceneMirror::new(&world)?;
        let objects = shown(&mut swarm)?;
        mirror.follow(&mut world, &objects)?;
        let [floor, cube] = objects[..] else {
            return Err("a floor and a box".into());
        };

        assert!(swarm.place(cube.key, Vec3::new(2.0, 1.0, 0.0)));
        assert!(swarm.show(floor.key, false));
        mirror.follow(&mut world, &shown(&mut swarm)?)?;
        let edited = drawn(&mirror, &mut world)?;
        assert!(!edited[0].1.flags.visible);
        assert_eq!(edited[1].0.position.to_array(), [2.0, 1.0, 0.0]);

        world.destroy_now(mirror.kept[1].entity)?;
        assert!(swarm.place(cube.key, Vec3::new(3.0, 1.0, 0.0)));
        mirror.follow(&mut world, &shown(&mut swarm)?)?;
        assert_eq!(
            drawn(&mirror, &mut world)?[1].0.position.to_array(),
            [3.0, 1.0, 0.0]
        );

        let lost = mirror.kept[0].entity;
        assert!(swarm.remove(floor.key)?.is_some());
        mirror.follow(&mut world, &shown(&mut swarm)?)?;
        assert_eq!(drawn(&mirror, &mut world)?.len(), 1);
        assert!(world.destroy_now(lost).is_err(), "destroyed already");
        Ok(())
    }

    /// The same objects given again change nothing, and ask no step; one hidden, then one gone, do.
    /// Fault to see failing: a step played each time the view passes from one that draws it to the
    /// other.
    #[test]
    fn the_same_objects_again_change_nothing() -> Outcome {
        let mut swarm = Swarm::new(64, None)?;
        let mut world = engine_world()?;
        let mut mirror = SceneMirror::new(&world)?;
        let mut objects = shown(&mut swarm)?;
        assert!(mirror.follow(&mut world, &objects)?, "made");
        assert!(!mirror.follow(&mut world, &objects)?, "the same again");
        objects[0].shown = !objects[0].shown;
        assert!(mirror.follow(&mut world, &objects)?, "one hidden");
        objects.truncate(1);
        assert!(mirror.follow(&mut world, &objects)?, "one gone");
        assert!(!mirror.follow(&mut world, &objects)?);
        Ok(())
    }

    /// The boxes that move are written without an allocation. Fault to see failing: the list made
    /// again at each call.
    #[test]
    fn a_scene_that_moves_allocates_nothing() -> Outcome {
        // Fixed (test): the calls that give every list its room.
        const WARM: u32 = 4;
        // Fixed (test): the calls counted.
        const COUNTED: u32 = 4;
        let mut swarm = Swarm::new(64, None)?;
        let mut world = engine_world()?;
        let mut mirror = SceneMirror::new(&world)?;
        let mut objects = shown(&mut swarm)?;
        let mut lists = ObjectLists::default();
        let mut waiting = None;
        for turn in 0..WARM + COUNTED {
            for object in &mut objects {
                object.at.x += 0.25;
            }
            let mut followed = Ok(());
            let made = allocations_of!(|| {
                let read = waiting.take();
                followed = lists
                    .filled(|list| {
                        list.extend_from_slice(&objects);
                        Ok(())
                    })
                    .and_then(|list| {
                        let followed = mirror.follow(&mut world, &list).map(drop);
                        waiting = Some(list);
                        followed
                    });
                drop(read);
            });
            followed?;
            if turn >= WARM {
                assert_eq!(made, 0, "turn {turn}");
            }
        }
        Ok(())
    }
}
