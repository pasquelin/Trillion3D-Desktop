//! The comparison of a document with a world it is projected into (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md
//! §3.11, §9 `scene.projection.diff`): the fields of the components of role `authored` that
//! differ between the document, its compositions resolved, and the world — what the
//! simulation moved, what `scene.world.import` would bring back. Nothing is changed, on
//! either side.
//!
//! Each object of the resolution is found in the world by its final identity (the
//! `StableIdentity` its entity carries). Each component it has is written as the document
//! holds it, overrides applied, and as the world holds it, both in canonical text through the
//! walk of the reflection, into two trees of one object; their fields are paired by one walk
//! of the trees (`diff::tree`) per object, and those whose texts differ are given. A
//! reference to an entity is written as the identity of the object it names, on both sides.
//! A component of role `authored` only the entity carries is said too, but the identity and
//! the name, which the projection derives from the keys of the object. An entity of the world
//! that no object of the document names (made by the simulation) is not listed
//! (`005-projection-chargement-et-enregistrement.md` A18.4).
//!
//! What cannot be compared stays local: a component that cannot be read or written is said
//! `Unwritable` and the comparison goes on; a reference, in the world, to an entity without
//! identity makes only its field `Unwritable`, the other fields of the component compared.

use core::cell::RefCell;

use t3dd_base::{RawHandle, StableId};
use t3dd_collections::{FastMap, FastSet};
use t3dd_ecs::{ComponentKey, EntityHandle, Name, ReferenceJudgments, Role, StableIdentity, World};
use t3dd_reflect::{Reflect, value_as};

use crate::compose::{ComposeError, CompositionSources, Resolution, ValueScratch};
use crate::diff::tree::{
    COMPARED_SIDES, EntrySides, ObjectSides, TableSides, TreeVisitor, TreeWalk,
};
use crate::document::walk::{each_handle_at, unexpected_refusal};
use crate::format::syntax::tree::{SourceTree, TableKind};
use crate::format::{ComponentWriter, EntityIds};

/// What differs between a document and a world.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProjectionDifferenceKind {
    /// No entity of the world carries the identity of the object.
    EntityMissing,
    /// The entity lacks a component the object has.
    ComponentMissing,
    /// The entity carries a component of role `authored` the object does not have.
    ComponentExtra,
    /// A field differs: its texts on each side.
    FieldChanged,
    /// A component, or a field, could not be compared: a reference to an object the world
    /// does not hold, or to an entity without identity (the field alone); a value the
    /// canonical writer refuses; a component the world refuses to read.
    Unwritable,
}

impl ProjectionDifferenceKind {
    /// Its name in the answer of the command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::EntityMissing => "entity_missing",
            Self::ComponentMissing => "component_missing",
            Self::ComponentExtra => "component_extra",
            Self::FieldChanged => "field_changed",
            Self::Unwritable => "unwritable",
        }
    }
}

/// One difference. Its texts live for the call of the sink.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProjectionDifference<'d> {
    /// What it is.
    pub kind: ProjectionDifferenceKind,
    /// The final identity of the object.
    pub object: StableId,
    /// Its entity in the world, when one carries its identity.
    pub entity: Option<EntityHandle>,
    /// The stable type name of the component.
    pub component: Option<&'d str>,
    /// The field, for a field that differs or cannot be compared.
    pub field: Option<&'d str>,
    /// The value in the document, in canonical text.
    pub document: Option<&'d str>,
    /// The value in the world, in canonical text.
    pub world: Option<&'d str>,
}

/// What a comparison of a projection counted.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ProjectionDiffReport {
    /// The objects compared.
    pub objects: u64,
    /// The differences given.
    pub differences: u64,
}

/// What a reference to an entity without identity is written as, in the world: never
/// compared, since its field is said `Unwritable` instead.
const STAND_IN: StableId = StableId::from_parts(0, 0);

/// The comparison of a document with a world: its buffers kept from one comparison to the
/// next.
#[derive(Default)]
pub struct ProjectionDiff {
    /// The components of the object compared.
    keys: Vec<ComponentKey>,
    /// The types of role `authored` an entity may carry beyond its object, for one comparison.
    authored: Vec<ComponentKey>,
    /// One value per type, written from the document: made once, reused while the types of
    /// the build are the same (`stamp`).
    values: FastMap<ComponentKey, Box<dyn Reflect>>,
    /// The stamp of the frozen types the values were made for: another registry, whose keys
    /// may name other types, empties them.
    stamp: Option<u64>,
    scratch: ValueScratch,
    writer: ComponentWriter,
    /// The components of the object, as the document holds them.
    document: SourceTree,
    /// The same, as the world holds them.
    world: SourceTree,
    walk: TreeWalk,
    /// The fields of the object whose value, in the world, names an entity without identity:
    /// by stable type name and field.
    unidentified: Vec<(&'static str, &'static str)>,
    /// The entities without identity one value of the world names, met as it was written.
    missing: FastSet<RawHandle>,
    /// The buffer of the walk of the references of a value.
    path: String,
}

impl ProjectionDiff {
    /// A comparison with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Compares the objects of `resolution` (of documents `sources` holds) with `world`,
    /// their components of `types` (every one when `None`), giving each difference to
    /// `sink`. Only an error of the resolution itself stops it.
    pub fn diff(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        world: &World,
        types: Option<&[ComponentKey]>,
        sink: &mut dyn FnMut(&ProjectionDifference<'_>),
    ) -> Result<ProjectionDiffReport, ComposeError> {
        let frozen = world.types();
        if self.stamp != Some(frozen.stamp()) {
            self.values.clear();
            self.stamp = Some(frozen.stamp());
        }
        let derived = [frozen.key_of::<StableIdentity>(), frozen.key_of::<Name>()];
        let mut ids = WorldIds {
            world,
            identity: derived[0],
        };
        let mut report = ProjectionDiffReport::default();
        let wanted = |key: ComponentKey| types.is_none_or(|types| types.contains(&key));
        // The types an entity may carry beyond its object: asked for, of role `authored`, not
        // derived from the keys of the object. Found once, not per object.
        self.authored.clear();
        for key in frozen.keys() {
            if wanted(key)
                && !derived.contains(&Some(key))
                && matches!(frozen.decl(key)?.role, Role::Authored)
            {
                self.authored.push(key);
            }
        }
        for index in 0..t3dd_base::saturated_u32(resolution.len()) {
            let Some(object) = resolution.object(index) else {
                break;
            };
            let id = object.id();
            report.objects += 1;
            let mut given = |difference: ProjectionDifference<'_>| {
                report.differences += 1;
                sink(&difference);
            };
            let Some(entity) = world.find_stable(id) else {
                given(difference(
                    ProjectionDifferenceKind::EntityMissing,
                    id,
                    None,
                ));
                continue;
            };
            self.keys.clear();
            let keys = &mut self.keys;
            // Only the components of role `authored`: the projection gives no other, and only
            // they are the author's (§3.11). A type the world does not know is kept, and said
            // `Unwritable` below, never dropped in silence.
            resolution.each_component(index, sources, &mut self.scratch, &mut |key| {
                let authored = frozen
                    .decl(key)
                    .ok()
                    .is_none_or(|decl| matches!(decl.role, Role::Authored));
                if authored && wanted(key) {
                    keys.push(key);
                }
            })?;
            let object = Compared {
                resolution,
                sources,
                index,
                entity,
            };
            self.unidentified.clear();
            for tree in [&mut self.document, &mut self.world] {
                tree.clear();
                tree.begin_object(id);
            }
            for at in 0..self.keys.len() {
                let Some(&key) = self.keys.get(at) else {
                    break;
                };
                let kind = match world.has(entity, key) {
                    Ok(true) => {
                        if self.write_pair(&object, key, &mut ids).is_some() {
                            continue;
                        }
                        ProjectionDifferenceKind::Unwritable
                    }
                    Ok(false) => ProjectionDifferenceKind::ComponentMissing,
                    Err(_) => ProjectionDifferenceKind::Unwritable,
                };
                given(ProjectionDifference {
                    component: Some(frozen.name_of(key)),
                    ..difference(kind, id, Some(entity))
                });
            }
            for tree in [&mut self.document, &mut self.world] {
                tree.end_object();
            }
            // One walk for every component of the object.
            let mut fields = Fields {
                id,
                entity,
                unidentified: &self.unidentified,
                given: &mut given,
            };
            self.walk.walk_two(&self.document, &self.world, &mut fields);
            for &key in &self.authored {
                if self.keys.contains(&key) {
                    continue;
                }
                let kind = match world.has(entity, key) {
                    Ok(true) => ProjectionDifferenceKind::ComponentExtra,
                    Ok(false) => continue,
                    Err(_) => ProjectionDifferenceKind::Unwritable,
                };
                given(ProjectionDifference {
                    component: Some(frozen.name_of(key)),
                    ..difference(kind, id, Some(entity))
                });
            }
        }
        Ok(report)
    }

    /// Writes the component `key` of `object` into the tree of the document, then that of its
    /// entity into the tree of the world; `None` when either side cannot give it, which is
    /// then said `Unwritable` and left out of the walk (a table one tree holds is not
    /// compared).
    fn write_pair(
        &mut self,
        object: &Compared<'_>,
        key: ComponentKey,
        ids: &mut WorldIds<'_>,
    ) -> Option<()> {
        let world = ids.world;
        let make = world.types().decl(key).ok()?.desc.default_value?;
        let value = self.values.entry(key).or_insert_with(make);
        let has = object
            .resolution
            .write_component(
                (object.index, key),
                world.types(),
                object.sources,
                &mut self.scratch,
                &mut **value,
                ids,
            )
            .ok()?;
        if !has {
            return Some(());
        }
        let held = world.read_reflected(object.entity, key).ok()?;
        // Before either tree is written, the depth of the references of the value of the world
        // read once, nothing else: a reference deeper than a path can name leaves both trees
        // as they were, the component said `Unwritable` alone.
        if world.types().may_hold_references(key) {
            each_handle_at(
                &*held,
                (&mut ReferenceJudgments::new(), &mut self.path),
                &mut |_, _| {},
            )
            .ok()?;
        }
        // A value the writer refuses leaves its tree as it was.
        self.writer
            .write_component(&**value, ids, &mut self.document)
            .ok()?;
        self.write_world_side(&*held, ids)
    }

    /// Writes `held`, a value of the world, into the tree of the world; `None` when the writer
    /// refuses it, which leaves the tree as it was. Each reference is resolved once, by `ids`,
    /// while it is written: an entity without identity is written by a stand-in and kept in
    /// `missing`, and the fields that hold one go to `unidentified`, said `Unwritable`, never
    /// compared.
    fn write_world_side(&mut self, held: &dyn Reflect, ids: &dyn EntityIds) -> Option<()> {
        self.missing.clear();
        let stand_in = WithStandIn {
            ids,
            missing: RefCell::new(core::mem::take(&mut self.missing)),
        };
        let written = self
            .writer
            .write_component(held, &stand_in, &mut self.world);
        self.missing = stand_in.missing.into_inner();
        written.ok()?;
        // A component the writer gave is a structure (`ComponentWriter::write_component` refuses
        // any other kind, the whole component then said `Unwritable`): the first piece of a path
        // is one of its own fields. A field the writer skips has no entry in the tree: what is
        // said of it is never read.
        if !self.missing.is_empty() {
            let desc = held.type_desc();
            let (missing, unidentified) = (&self.missing, &mut self.unidentified);
            // Read before with fresh verdicts, which refuse exactly what this walk refuses:
            // never refused here.
            unexpected_refusal(each_handle_at(
                held,
                (&mut ReferenceJudgments::new(), &mut self.path),
                &mut |handle, path| {
                    if !missing.contains(&handle) {
                        return;
                    }
                    let top = path.split('.').next().unwrap_or(path);
                    let field = desc.fields.iter().find(|field| field.name == top);
                    if let Some(field) = field
                        && !unidentified.contains(&(desc.stable_name, field.name))
                    {
                        unidentified.push((desc.stable_name, field.name));
                    }
                },
            ));
        }
        Some(())
    }
}

/// The object whose components are compared: where the resolution holds it, its entity.
struct Compared<'r> {
    resolution: &'r Resolution,
    sources: &'r dyn CompositionSources,
    index: u32,
    entity: EntityHandle,
}

/// A difference of `kind` about the object `object`, nothing else filled in.
const fn difference<'d>(
    kind: ProjectionDifferenceKind,
    object: StableId,
    entity: Option<EntityHandle>,
) -> ProjectionDifference<'d> {
    ProjectionDifference {
        kind,
        object,
        entity,
        component: None,
        field: None,
        document: None,
        world: None,
    }
}

/// The handles of a world, both ways: an object by the entity that carries its identity.
struct WorldIds<'w> {
    world: &'w World,
    identity: Option<ComponentKey>,
}

impl WorldIds<'_> {
    /// The handle of the entity that carries the identity `id`.
    fn handle(&self, id: StableId) -> Option<RawHandle> {
        self.world.find_stable(id).map(EntityHandle::raw)
    }
}

impl EntityIds for WorldIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        self.handle(id)
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        let value = self
            .world
            .read_reflected(EntityHandle::from_raw(handle), self.identity?)
            .ok()?;
        value_as::<StableIdentity>(&*value).map(|identity| identity.0)
    }
}

/// The identities of a world, for its side of a comparison: an entity without identity is
/// written as `STAND_IN` rather than refused, and kept in `missing`.
struct WithStandIn<'i> {
    ids: &'i dyn EntityIds,
    missing: RefCell<FastSet<RawHandle>>,
}

impl EntityIds for WithStandIn<'_> {
    /// Never asked: a writer only turns handles into identities.
    fn handle_of(&mut self, _id: StableId) -> Option<RawHandle> {
        None
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        self.ids.id_of(handle).or_else(|| {
            self.missing.borrow_mut().insert(handle);
            Some(STAND_IN)
        })
    }
}

/// The visitor of the fields of the components of one object, written on both sides.
struct Fields<'g, 'u> {
    id: StableId,
    entity: EntityHandle,
    unidentified: &'u [(&'static str, &'static str)],
    given: &'g mut dyn FnMut(ProjectionDifference<'_>),
}

impl<'t> TreeVisitor<'t> for Fields<'_, '_> {
    fn object(&mut self, _trees: &[&'t SourceTree], _object: &ObjectSides) -> bool {
        true
    }

    fn table(&mut self, _trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool {
        // A component one side could not give is already said.
        table.address.kind == TableKind::Component
            && table
                .tables
                .iter()
                .take(COMPARED_SIDES)
                .all(Option::is_some)
    }

    fn entry(&mut self, trees: &[&'t SourceTree], table: &TableSides<'t>, entry: &EntrySides<'t>) {
        let value = |rank: usize| {
            let tree = trees.get(rank)?;
            entry
                .entries
                .get(rank)
                .copied()
                .flatten()
                .map(|found| tree.value(&found))
        };
        let component = table.address.name(0);
        let (document, world) = (value(0), value(1));
        let unidentified = self
            .unidentified
            .iter()
            .any(|&(name, field)| name == component && field == entry.key);
        let kind = if unidentified {
            ProjectionDifferenceKind::Unwritable
        } else if document != world {
            ProjectionDifferenceKind::FieldChanged
        } else {
            return;
        };
        (self.given)(ProjectionDifference {
            kind,
            object: self.id,
            entity: Some(self.entity),
            component: Some(component),
            field: Some(entry.key),
            document,
            world: world.filter(|_| !unidentified),
        });
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::*;

    /// A component of three references, in two fields.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.links")]
    struct Links {
        near: Option<RawHandle>,
        others: Vec<Option<RawHandle>>,
    }

    /// Identities of which only the entity 1 has one, the questions counted.
    struct Counted(Cell<u32>);

    impl EntityIds for Counted {
        fn handle_of(&mut self, _id: StableId) -> Option<RawHandle> {
            None
        }

        fn id_of(&self, handle: RawHandle) -> Option<StableId> {
            self.0.set(self.0.get() + 1);
            (handle.index() == 1).then_some(StableId::from_parts(1, 1))
        }
    }

    #[test]
    fn each_reference_is_resolved_once_even_when_a_stand_in_serves() {
        let generation = core::num::NonZeroU32::MIN;
        let links = Links {
            near: Some(RawHandle::new(1, generation)),
            others: vec![
                Some(RawHandle::new(2, generation)),
                Some(RawHandle::new(3, generation)),
            ],
        };
        let ids = Counted(Cell::new(0));
        let mut diff = ProjectionDiff::new();
        diff.world.begin_object(StableId::from_parts(1, 9));
        assert!(diff.write_world_side(&links, &ids).is_some());
        assert_eq!(ids.0.get(), 3, "one resolution per reference");
        assert_eq!(diff.unidentified, [("test.links", "others")]);
    }
}
