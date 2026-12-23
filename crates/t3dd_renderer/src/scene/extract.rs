//! The extraction of the render: a system of the phase `publish`, which writes in the two channels
//! of the module what changed of `RenderedMesh`
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md` §3.4,
//! R2.1, R2.3, R2.10). It runs by blocks, in parallel; a step without a row changed writes the
//! head of the step alone.

use core::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::{NameKey, RawHandle};
use t3dd_ecs::query::RowsChanged;
use t3dd_ecs::spatial::GlobalPlacement;
use t3dd_ecs::{
    ComponentKey, EcsError, Query, Resource, ResourceRead, ResourceSet, StableIdentity,
    StructureKind, StructureRecord, system,
};
use t3dd_frame::publish::{ChannelOut, ChannelValue, PublishSince, TransformRecord, flags};
use t3dd_reflect::Reflect;

use crate::component::RenderedMesh;
use crate::scene::at;
use crate::scene::delta::DeltaKind;
use crate::shaders::generated::DrawDelta;

/// A name of a channel, checked at compile time.
const fn channel_name(text: &str) -> NameKey {
    match NameKey::new(text) {
        Ok(name) => name,
        Err(_) => panic!("the name of a channel of the render follows the rule of the names"),
    }
}

/// The channel of the changes: at most one value a row, one a removal, the head of each step.
pub struct DrawDeltas;

impl ChannelValue for DrawDeltas {
    type Value = DrawDelta;
    const NAME: NameKey = channel_name("render_draw_deltas");
    const ACCOUNT: &'static str = "render.draw_deltas";
    /// Fixed (structure): a row gives one value at most.
    const MOST_PER_ROW: u32 = 1;
    /// Fixed (structure): an entity gone gives one value.
    const PER_REMOVAL: u32 = 1;
    /// Fixed (structure): a step starts with one head.
    const HEAD: u32 = 1;
}

/// The channel of the placements of the instances added: at most one a row, the very record the
/// frame loop publishes.
pub struct AddedPlacements;

impl ChannelValue for AddedPlacements {
    type Value = TransformRecord;
    const NAME: NameKey = channel_name("render_added_placements");
    const ACCOUNT: &'static str = "render.added_placements";
    /// Fixed (structure): a row gives one value at most.
    const MOST_PER_ROW: u32 = 1;
}

/// Fixed (format): the generation no entity has.
const NOBODY: u32 = 0;

/// Fixed (structure): the generation of an index the room took in after rows were published: whether
/// its entity was is not known, so its removal is said; the intake leaves one it never held.
const UNKNOWN: u32 = u32::MAX;

/// Which entities the extraction already published: the generation of the entity of each index.
/// It tells a row new to the render, which goes with its placement, from a row that changed.
/// An index past its room counts as new: the intake takes an instance added twice as changed, so
/// nothing is lost. A resource of the world, grown at the point of service.
#[derive(Debug, Default, Reflect, Resource)]
#[reflect(name = "render.published_rows")]
pub struct PublishedRows {
    #[reflect(skip)]
    generations: Vec<AtomicU32>,
    /// The room the entities published so far ask, when it is more than there is.
    #[reflect(skip)]
    wanted: AtomicU32,
    /// The key of `RenderedMesh` in this world: a removal of another type is no removal here.
    #[reflect(skip)]
    key: Option<ComponentKey>,
    /// `ecs.spatial.shear_tolerance` of this world, as the frame loop reads it.
    #[reflect(skip)]
    shear_tolerance: f64,
}

/// The resources of the module in the world of a game.
pub static RENDER_RESOURCES: ResourceSet = ResourceSet {
    module: "render",
    resources: &[PublishedRows::DECL, crate::state::RenderModule::DECL],
    events: &[],
};

impl PublishedRows {
    /// Makes room for the entities published so far, and notes the key of the component in the
    /// world and its tolerance of a shear. Off the image and off the steps.
    pub fn serve(&mut self, key: Option<ComponentKey>, shear_tolerance: f64) {
        self.key = key;
        self.shear_tolerance = shear_tolerance;
        let wanted = at(*self.wanted.get_mut());
        if wanted > self.generations.len() {
            // More than asked, in proportion: a world that grows is not moved at each step.
            self.generations.reserve(wanted - self.generations.len());
            let room = self.generations.capacity();
            self.generations
                .resize_with(room, || AtomicU32::new(UNKNOWN));
        }
    }

    /// Notes that `entity` is published. What its row is for the render: added, or changed.
    fn publish(&self, entity: RawHandle, complete: bool) -> DeltaKind {
        let generation = entity.generation().get();
        // Relaxed: a word per entity, written by the one task that walks its row.
        let before = self.generations.get(at(entity.index())).map_or_else(
            || {
                let wanted = entity.index().saturating_add(1);
                self.wanted.fetch_max(wanted, Ordering::Relaxed);
                NOBODY
            },
            |held| held.swap(generation, Ordering::Relaxed),
        );
        if complete || before != generation {
            DeltaKind::Add
        } else {
            DeltaKind::Changed
        }
    }

    /// Whether `record` takes an instance from the render, forgotten then. Read beside the tasks
    /// of the rows: an entity given its component again in the same step may be told as added or
    /// as changed, and both are right for the intake.
    fn removes(&self, record: &StructureRecord) -> bool {
        let gone = match record.kind() {
            StructureKind::Destroy => true,
            StructureKind::Remove => self.key.is_some() && record.key() == self.key,
            _ => false,
        };
        if !gone {
            return false;
        }
        let entity = record.entity().raw();
        let generation = entity.generation().get();
        self.generations.get(at(entity.index())).is_none_or(|held| {
            [generation, UNKNOWN].into_iter().any(|known| {
                held.compare_exchange(known, NOBODY, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
            })
        })
    }
}

/// What the extraction reads of a row: its mesh, then its placement and its stable identity when it
/// has them.
type DrawnRow<'a> = (
    &'a RenderedMesh,
    Option<&'a GlobalPlacement>,
    Option<&'a StableIdentity>,
);

/// Writes the head of the step and the removals, then one value per row of `RenderedMesh` that
/// changed, and the placement of each row new to the render.
#[system(module = "render", phase = "publish")]
pub(crate) fn extract_rendered_meshes(
    mut rows: Query<'_, DrawnRow<'_>, RowsChanged<RenderedMesh>>,
    published: ResourceRead<'_, PublishedRows>,
    since: PublishSince,
    mut deltas: ChannelOut<'_, DrawDeltas>,
    mut added: ChannelOut<'_, AddedPlacements>,
) -> Result<(), EcsError> {
    let complete = since.since().is_none();
    let removals = deltas.removals();
    let mut read = Ok(());
    deltas.head(|fill| {
        fill.push(DrawDelta::header(complete));
        read = removals.read(&mut |record| {
            if published.removes(record) {
                fill.push(DrawDelta::removed(record.entity().raw()));
            }
        });
    });
    read?;
    rows.for_each_run(|view| {
        let block = view.block();
        let entities = view.entities();
        let (meshes, placements, identities) = view.split();
        deltas.fill(block, |deltas| {
            added.fill(block, |added| {
                for (row, (entity, mesh)) in entities.iter().zip(meshes).enumerate() {
                    let entity = entity.raw();
                    let kind = published.publish(entity, complete);
                    let identity = identities
                        .and_then(|identities| identities.get(row))
                        .map(|identity| identity.0);
                    deltas.push(DrawDelta::of_row(kind, entity, mesh, identity));
                    // Without a placement yet, its first one comes by the steps.
                    if kind == DeltaKind::Add
                        && let Some(placement) =
                            placements.and_then(|placements| placements.get(row))
                    {
                        added.push(placement_record(
                            entity.index(),
                            placement,
                            published.shear_tolerance,
                        ));
                    }
                }
            });
        });
    })
}

/// The record of the placement of the entity `index`, as the frame loop writes it: the nearest
/// rotation and scale, and the flag that says a shear was lost.
pub(crate) fn placement_record(
    index: u32,
    placement: &GlobalPlacement,
    shear_tolerance: f64,
) -> TransformRecord {
    let parts = placement.linear.to_scale_rotation(shear_tolerance);
    let flags = if parts.sheared { flags::SHEARED } else { 0 };
    TransformRecord::new(
        index,
        flags,
        placement.position,
        parts.rotation,
        parts.scale,
    )
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use super::*;

    /// An entity is new to the render once; another entity at its index is new again; a complete
    /// publication names every row as new. Fault to see failing: the generation compared by its
    /// presence alone.
    #[test]
    fn a_row_is_new_once() {
        let mut rows = PublishedRows::default();
        let first = RawHandle::new(2, NonZeroU32::MIN);
        assert_eq!(rows.publish(first, false), DeltaKind::Add);
        rows.serve(None, 0.0);
        assert_eq!(rows.generations.len(), rows.generations.capacity());
        let second = RawHandle::new(2, NonZeroU32::MIN.saturating_add(1));
        assert_eq!(rows.publish(first, false), DeltaKind::Add);
        assert_eq!(rows.publish(first, false), DeltaKind::Changed);
        assert_eq!(rows.publish(first, true), DeltaKind::Add);
        assert_eq!(rows.publish(second, false), DeltaKind::Add);
        // Past its room, always new: never lost.
        let past = t3dd_base::saturated_u32(rows.generations.len());
        let far = RawHandle::new(past, NonZeroU32::MIN);
        assert_eq!(rows.publish(far, false), DeltaKind::Add);
        assert_eq!(rows.publish(far, false), DeltaKind::Add);
        // Until the point of service gives it a place.
        rows.serve(None, 0.0);
        assert_eq!(rows.publish(far, false), DeltaKind::Add);
        assert_eq!(rows.publish(far, false), DeltaKind::Changed);
    }
}
