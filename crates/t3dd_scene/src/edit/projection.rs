//! What the world of the edit track learns of an edit (docs/design/scene.md §3.15): the
//! document marks what it changed, by an edit, an undo or a redo (`Mark`); the next projection
//! copies the values of what is marked into a buffer the document keeps (`Projection`), taken
//! out of the document, applied to the world, then given back emptied, its room kept. The world
//! and the document are never borrowed together, and no buffer is made again once warm.

use core::num::NonZeroU32;

use t3dd_base::{RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::spatial::ParentLink;
use t3dd_ecs::{ComponentKey, DetachedColumn, EntityHandle, FrozenTypes, World};
use t3dd_reflect::Reflect;

use crate::document::walk::renumber_held;
use crate::document::{Document, DocumentKey};
use crate::edit::changes::ChangeSet;
use crate::edit::error::EditError;
use crate::project::{TrackWork, deposit, with_projection_map, written_by_projection};

/// What an edit, an undo or a redo changed of one object, for the world to follow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mark {
    /// A component set, replaced or removed.
    Component {
        object: StableId,
        component: ComponentKey,
    },
    /// The name.
    Name(StableId),
    /// The parent.
    Parent(StableId),
    /// An object added, with what lies under it.
    Created(StableId),
    /// An object taken away, with what lies under it.
    Removed(StableId),
    /// The overrides of an instance: its composition is resolved again.
    Composition(StableId),
    /// The header of the document, or the identities of its objects: the document is taken
    /// again whole.
    Document,
}

/// What the world does for one object.
enum What {
    /// The component, a row of a column of the buffer.
    Value {
        component: ComponentKey,
        column: u32,
        row: u32,
    },
    /// The component is gone.
    Absent(ComponentKey),
    /// The name: projected by the scene node of the track, since the table of names takes a
    /// lock, which a frame never does.
    Name,
    /// The parent, or none: the object at the top.
    Parent(Option<StableId>),
    /// Added: projected by the scene node of the track, not by the boundary.
    Created,
    /// Taken away, with what lies under it: by the scene node of the track, by slices.
    Removed,
    /// The composition of an instance, resolved again by the scene node of the track: a
    /// resolution is no work of a boundary.
    Composition,
    /// The document, taken again whole by the scene node of the track: its inclusions, its
    /// settings, the identities of its objects.
    Document,
}

/// One change for the world.
struct Op {
    object: StableId,
    what: What,
    /// Its entity in the world, read before the world changes.
    entity: Option<EntityHandle>,
    /// The entity of its new parent, for a change of parent.
    parent: Option<EntityHandle>,
}

/// Fixed (structure): the generation of the references a value holds while it waits in the
/// buffer: each names, by its index, an identity of `Projection::ids`.
const BUFFERED: NonZeroU32 = NonZeroU32::MIN;

/// The buffer of the projection of a document's changes: what the world must take, the values
/// copied out of the document, their references numbered in the buffer.
#[derive(Default)]
pub(crate) struct Projection {
    /// What the edit under way changes: its plan.
    pub(crate) changes: ChangeSet,
    /// The document the changes belong to.
    document: Option<DocumentKey>,
    ops: Vec<Op>,
    /// One column per type of the values copied, and by column the rows in use: the rows
    /// past them are kept from one projection to the next, a copy assigned over one, its texts
    /// and lists keeping their room.
    columns: Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    used: Vec<u32>,
    /// The rows a column keeps at the least past a projection (`scene.edit.projection_kept_rows`).
    kept_rows: u32,
    /// The identities the values copied refer to.
    ids: Vec<StableId>,
    /// The rank in `ids` of each identity there.
    id_ranks: FastMap<StableId, u32>,
    /// The handle in the world of each identity of `ids`.
    handles: Vec<RawHandle>,
    /// The objects taken away, for the scene node.
    removed: Vec<StableId>,
}

/// What a projection did.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Projected {
    /// The changes the world took.
    pub applied: u32,
    /// The changes left to the scene node of the track (amendment 29 points 14 and 19): an
    /// object added (`TrackWork::Add` once the edited document is its source), a name (the
    /// table of names takes a lock), a parent not projected yet.
    pub waiting: u32,
}

impl Projection {
    /// Copies into the buffer what `marks` say of `document`, then forgets the marks. A
    /// value is copied as the document holds it now: two marks of one component cost one copy
    /// when they follow each other. A copy refused empties the buffer and sets its mark
    /// aside, the others kept: nothing reached the world, the next fill takes them again.
    pub(crate) fn fill(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        marks: &mut Vec<Mark>,
    ) -> Result<(), EditError> {
        match self.fill_from(document, types, marks) {
            Ok(()) => {
                marks.clear();
                Ok(())
            }
            Err((rank, error)) => {
                // The mark refused is set aside, with its repeats: the same document would
                // refuse it again, and every later edit with it; the others are followed at
                // the next edit.
                if let Some(&refused) = marks.get(rank) {
                    marks.retain(|mark| *mark != refused);
                }
                self.clear();
                Err(error)
            }
        }
    }

    /// `fill`, the marks left as they are; a refusal comes back with the rank of its mark.
    fn fill_from(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        marks: &[Mark],
    ) -> Result<(), (usize, EditError)> {
        self.document = document.key();
        for (rank, &mark) in marks.iter().enumerate() {
            let (object, what) = match mark {
                Mark::Component { object, component } => (
                    object,
                    self.copy(document, types, object, component)
                        .map_err(|error| (rank, error))?,
                ),
                Mark::Name(object) => (object, What::Name),
                Mark::Parent(object) => {
                    let parent = document
                        .find(object)
                        .and_then(|slot| document.parent(slot))
                        .and_then(|parent| document.id(parent));
                    (object, What::Parent(parent))
                }
                Mark::Created(object) => (object, What::Created),
                Mark::Removed(object) => (object, What::Removed),
                Mark::Composition(object) => (object, What::Composition),
                Mark::Document => (
                    self.document
                        .map_or(StableId::from_bits(0), |document| document.0),
                    What::Document,
                ),
            };
            self.ops.push(Op {
                object,
                what,
                entity: None,
                parent: None,
            });
        }
        Ok(())
    }

    /// The value of `component` of `object` in a column of the buffer, its references
    /// numbered in the buffer; `Absent` when the object has none.
    fn copy(
        &mut self,
        document: &Document,
        types: &FrozenTypes,
        object: StableId,
        component: ComponentKey,
    ) -> Result<What, EditError> {
        let Some(value) = document
            .find(object)
            .and_then(|slot| document.component(slot, component))
        else {
            return Ok(What::Absent(component));
        };
        let (column, held) = column_for(&mut self.columns, types, component)?;
        if self.used.len() <= column {
            self.used.resize(column + 1, 0);
        }
        let used = self.used.get_mut(column).ok_or(EditError::StepLost)?;
        let row = copy_over(held, *used, value)?;
        *used = row.saturating_add(1);
        if types.may_hold_references(component)
            && let Some(copy) = held.row_mut(row)
        {
            let (ids, id_ranks) = (&mut self.ids, &mut self.id_ranks);
            renumber_held(copy, true, &mut |handle| {
                document
                    .referenced(handle)
                    .map_or(EntityHandle::DANGLING.raw(), |id| {
                        let index = *id_ranks.entry(id).or_insert_with(|| {
                            ids.push(id);
                            t3dd_base::saturated_u32(ids.len() - 1)
                        });
                        RawHandle::new(index, BUFFERED)
                    })
            });
        }
        Ok(What::Value {
            component,
            column: t3dd_base::saturated_u32(column),
            row,
        })
    }

    /// Applies the buffer to `world`, where the document is projected, then empties it. A
    /// world that does not hold the document's projection takes nothing: nothing of it is
    /// shown there.
    pub(crate) fn apply(&mut self, world: &mut World) -> Result<Projected, EditError> {
        let done = self.apply_held(world);
        self.clear();
        done
    }

    /// Empties the buffer for a track without a world of entities: nothing to show.
    pub(crate) fn apply_nowhere(&mut self) -> Projected {
        self.clear();
        Projected::default()
    }

    fn apply_held(&mut self, world: &mut World) -> Result<Projected, EditError> {
        let mut projected = Projected::default();
        let Some(document) = self.document else {
            return Ok(projected);
        };
        // The entities, read before the world changes, from the map of the document found once.
        self.handles.clear();
        let (ids, handles, ops) = (&self.ids, &mut self.handles, &mut self.ops);
        with_projection_map(world, document, |map| {
            let entity_of = |id: StableId| map.and_then(|map| map.entity(id));
            for id in ids {
                handles.push(entity_of(*id).unwrap_or(EntityHandle::DANGLING).raw());
            }
            for op in ops.iter_mut() {
                op.entity = entity_of(op.object);
                if let What::Parent(Some(parent)) = op.what {
                    op.parent = entity_of(parent);
                }
            }
        });
        let parent_key = world.types().key_of::<ParentLink>();
        for op in &self.ops {
            let Some(entity) = op.entity else {
                if matches!(op.what, What::Created | What::Document) {
                    projected.waiting = projected.waiting.saturating_add(1);
                }
                continue;
            };
            match op.what {
                What::Value {
                    component,
                    column,
                    row,
                } => {
                    if !projects(world.types(), component) {
                        continue;
                    }
                    let Some((_, held)) = self.columns.get_mut(column as usize) else {
                        continue;
                    };
                    let Some(value) = held.row_mut(row) else {
                        continue;
                    };
                    let handles = &self.handles;
                    renumber_held(
                        value,
                        world.types().may_hold_references(component),
                        &mut |handle| {
                            handles
                                .get(handle.index() as usize)
                                .copied()
                                .unwrap_or(EntityHandle::DANGLING.raw())
                        },
                    );
                    world.insert_reflected(entity, component, &*value)?;
                }
                What::Absent(component) => {
                    if projects(world.types(), component) && world.has(entity, component)? {
                        world.remove_now(entity, component)?;
                    }
                }
                What::Name | What::Composition | What::Document => {
                    projected.waiting = projected.waiting.saturating_add(1);
                    continue;
                }
                What::Parent(parent) => match (parent, op.parent, parent_key) {
                    (Some(_), Some(entity_of_parent), _) => world.insert_now(
                        entity,
                        ParentLink {
                            parent: entity_of_parent,
                        },
                    )?,
                    // A parent not projected yet (deferred): the link waits for it.
                    (Some(_), None, _) => {
                        projected.waiting = projected.waiting.saturating_add(1);
                        continue;
                    }
                    (None, _, Some(key)) if world.has(entity, key)? => {
                        world.remove_now(entity, key)?;
                    }
                    (None, _, _) => {}
                },
                // Still in the world: taken away before (an undo then a redo, a coming back to
                // the file) and not yet gone. The scene node brings it back: it waits.
                What::Created => {
                    projected.waiting = projected.waiting.saturating_add(1);
                    continue;
                }
                What::Removed => self.removed.push(op.object),
            }
            projected.applied = projected.applied.saturating_add(1);
        }
        if !self.removed.is_empty() {
            // A structural change: the list goes to the scene node, which takes the entities
            // out by slices under its budget.
            let objects = core::mem::take(&mut self.removed);
            deposit(world, TrackWork::Remove { document, objects })?;
        }
        Ok(projected)
    }

    /// The buffer of a document, its columns keeping `kept_rows` rows at the least from one
    /// projection to the next.
    pub(crate) fn new(kept_rows: u32) -> Self {
        Self {
            kept_rows,
            ..Self::default()
        }
    }

    /// Empties the buffer, its room kept: each column keeps twice the rows this projection
    /// used, or `kept_rows`, whichever is more; the rows past them go, with what they hold.
    fn clear(&mut self) {
        self.ops.clear();
        for ((_, column), used) in self.columns.iter_mut().zip(&self.used) {
            let window = used.saturating_mul(2).max(self.kept_rows);
            if column.len() > window {
                column.truncate(window);
            }
        }
        self.used.fill(0);
        self.ids.clear();
        self.id_ranks.clear();
        self.handles.clear();
        self.removed.clear();
        self.changes.clear();
    }
}

/// The column of `columns` that holds values of the type `component`, made when there is none,
/// with its rank.
pub(crate) fn column_for<'c>(
    columns: &'c mut Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    types: &FrozenTypes,
    component: ComponentKey,
) -> Result<(usize, &'c mut dyn DetachedColumn), EditError> {
    let rank = match columns.iter().position(|(key, _)| *key == component) {
        Some(rank) => rank,
        None => {
            columns.push((component, types.decl(component)?.detached()));
            columns.len() - 1
        }
    };
    let (_, column) = columns.get_mut(rank).ok_or(EditError::StepLost)?;
    Ok((rank, column.as_mut()))
}

/// Copies `value` into the row `row` of `column`, assigned over the copy kept there (its texts
/// and lists keeping their room), or pushed as a new row when `row` is past the last: the row
/// written.
pub(crate) fn copy_over(
    column: &mut dyn DetachedColumn,
    row: u32,
    value: &dyn Reflect,
) -> Result<u32, EditError> {
    match column.row_mut(row) {
        Some(kept) => {
            kept.set_from(value)?;
            Ok(row)
        }
        None => Ok(column.push_reflected(value)?),
    }
}

/// Whether the world holds components of the type of `key` for the objects of a document: a
/// type the document authors, with a starting value, and no type of link (what the projection
/// of a document writes too).
fn projects(types: &FrozenTypes, key: ComponentKey) -> bool {
    types.decl(key).is_ok_and(written_by_projection)
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{IdSource, SessionSeed};
    use t3dd_ecs::test_support::types_of;
    use t3dd_ecs::{Component, ComponentDecl, ComponentSet, Role, TypeRegistry};

    use super::*;
    use crate::document::{DocumentKey, Replaced};

    /// A value of one number, authored.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.weight")]
    struct Weight {
        grams: u32,
    }

    impl Component for Weight {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Weight>().with_role(Role::Authored);
    }

    static WEIGHTS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Weight::DECL],
    };

    #[test]
    fn a_mark_always_refused_is_set_aside() -> Outcome {
        let types = types_of(&[&WEIGHTS])?;
        let key = types.key_of::<Weight>().ok_or("a weight")?;
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(46), 1)?;
        let object = ids.next();
        let mut order = String::new();
        document.order_key_for(None, None, &mut order)?;
        let slot = document.insert_object(object, None, None, None, &order)?;
        document.set_component(slot, &types, &Weight::default(), &mut Replaced::default())?;
        // Types that know nothing of the component: its copy is refused at each fill.
        let unknown = TypeRegistry::new().freeze()?;
        let mut marks = vec![
            Mark::Component {
                object,
                component: key,
            },
            Mark::Name(object),
            Mark::Component {
                object,
                component: key,
            },
        ];
        let mut projection = Projection::default();
        assert!(projection.fill(&document, &unknown, &mut marks).is_err());
        assert_eq!(marks, vec![Mark::Name(object)]);
        projection.fill(&document, &unknown, &mut marks)?;
        assert!(marks.is_empty());
        Ok(())
    }

    /// A large projection, then small ones: the rows past what the small ones use, and past
    /// the rows kept at the least, go (`scene.edit.projection_kept_rows`).
    #[test]
    fn a_large_projection_then_small_ones_give_their_rows_back() -> Outcome {
        let types = types_of(&[&WEIGHTS])?;
        let key = types.key_of::<Weight>().ok_or("a weight")?;
        let mut document = Document::create(DocumentKey(StableId::from_parts(1, 1)));
        let mut ids = IdSource::new(SessionSeed(47), 1)?;
        let mut order = String::new();
        let mut objects = Vec::new();
        for _ in 0..200 {
            let object = ids.next();
            document.order_key_for(None, None, &mut order)?;
            let slot = document.insert_object(object, None, None, None, &order)?;
            document.set_component(slot, &types, &Weight::default(), &mut Replaced::default())?;
            objects.push(object);
        }
        let mark = |object| Mark::Component {
            object,
            component: key,
        };
        let rows = |projection: &Projection| -> u32 {
            projection
                .columns
                .iter()
                .map(|(_, column)| column.len())
                .sum()
        };
        let mut projection = Projection::new(4);
        let mut marks: Vec<Mark> = objects.iter().copied().map(mark).collect();
        projection.fill(&document, &types, &mut marks)?;
        projection.apply_nowhere();
        assert_eq!(rows(&projection), 200, "the large one keeps what it used");
        let first = *objects.first().ok_or("an object")?;
        marks.push(mark(first));
        projection.fill(&document, &types, &mut marks)?;
        projection.apply_nowhere();
        assert_eq!(rows(&projection), 4, "a small one gives the others back");
        Ok(())
    }
}
