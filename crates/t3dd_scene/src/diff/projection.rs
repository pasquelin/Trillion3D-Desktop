//! The comparison of a document with a world it is projected into (docs/design/scene.md
//! §3.11, §9 `scene.projection.diff`): the fields of the components of role `authored` that
//! differ between the document, its compositions resolved, and the world — what the
//! simulation moved, what `scene.world.import` would bring back. Nothing is changed, on
//! either side.
//!
//! Each object of the resolution is found in the world by its final identity (the
//! `StableIdentity` its entity carries). Each component it has is written as the document
//! holds it, overrides applied, and as the world holds it, both in canonical text through the
//! walk of the reflection; their fields are paired by the walk of the trees (`diff::tree`)
//! and those whose texts differ are given. A reference to an entity is written as the
//! identity of the object it names, on both sides. A component of role `authored` only the
//! entity carries is said too, but the identity and the name, which the projection derives
//! from the keys of the object.

use t3dd_base::{RawHandle, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, EntityHandle, Name, Role, StableIdentity, World};
use t3dd_reflect::{Reflect, value_as};

use crate::compose::{ComposeError, CompositionSources, Resolution, ValueScratch};
use crate::diff::tree::{EntrySides, ObjectSides, TableSides, TreeVisitor, TreeWalk};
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
    /// A value could not be written to be compared: a reference to an object the world does
    /// not hold, a value the canonical writer refuses.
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
    /// The field, for a field that differs.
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

/// The comparison of a document with a world: its buffers kept from one comparison to the
/// next.
#[derive(Default)]
pub struct ProjectionDiff {
    /// The components of the object compared.
    keys: Vec<ComponentKey>,
    /// The types of role `authored` an entity may carry beyond its object, for one comparison.
    authored: Vec<ComponentKey>,
    /// One value per type, written from the document: made once, reused.
    values: FastMap<ComponentKey, Box<dyn Reflect>>,
    scratch: ValueScratch,
    writer: ComponentWriter,
    document: SourceTree,
    world: SourceTree,
    walk: TreeWalk,
}

impl ProjectionDiff {
    /// A comparison with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Compares the objects of `resolution` (of documents `sources` holds) with `world`,
    /// their components of `types` (every one when `None`), giving each difference to
    /// `sink`.
    pub fn diff(
        &mut self,
        resolution: &Resolution,
        sources: &dyn CompositionSources,
        world: &World,
        types: Option<&[ComponentKey]>,
        sink: &mut dyn FnMut(&ProjectionDifference<'_>),
    ) -> Result<ProjectionDiffReport, ComposeError> {
        let frozen = world.types();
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
        for index in 0..u32::try_from(resolution.len()).unwrap_or(u32::MAX) {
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
            resolution.each_component(index, sources, &mut self.scratch, &mut |key| {
                if wanted(key) {
                    keys.push(key);
                }
            })?;
            let object = Compared {
                resolution,
                sources,
                index,
                id,
                entity,
            };
            for at in 0..self.keys.len() {
                let Some(&key) = self.keys.get(at) else {
                    break;
                };
                if !world.has(entity, key)? {
                    let mut missing =
                        difference(ProjectionDifferenceKind::ComponentMissing, id, Some(entity));
                    missing.component = Some(frozen.name_of(key));
                    given(missing);
                    continue;
                }
                self.compare(&object, key, &mut ids, &mut given)?;
            }
            for &key in &self.authored {
                if !self.keys.contains(&key) && world.has(entity, key)? {
                    let mut found =
                        difference(ProjectionDifferenceKind::ComponentExtra, id, Some(entity));
                    found.component = Some(frozen.name_of(key));
                    given(found);
                }
            }
        }
        Ok(report)
    }

    /// Compares the component `key` of `object` with that of its entity.
    fn compare(
        &mut self,
        object: &Compared<'_>,
        key: ComponentKey,
        ids: &mut WorldIds<'_>,
        given: &mut dyn FnMut(ProjectionDifference<'_>),
    ) -> Result<(), ComposeError> {
        let world = ids.world;
        let (id, entity) = (object.id, object.entity);
        let name = world.types().name_of(key);
        let mut unwritable = difference(ProjectionDifferenceKind::Unwritable, id, Some(entity));
        unwritable.component = Some(name);
        if !self.values.contains_key(&key) {
            let Some(make) = world.types().decl(key)?.desc.default_value else {
                given(unwritable);
                return Ok(());
            };
            self.values.insert(key, make());
        }
        let Some(value) = self.values.get_mut(&key) else {
            return Ok(());
        };
        let written = object.resolution.write_component(
            object.index,
            key,
            object.sources,
            &mut self.scratch,
            &mut **value,
            ids,
        );
        match written {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(ComposeError::ReferenceUnmapped(_)) => {
                given(unwritable);
                return Ok(());
            }
            Err(error) => return Err(error),
        }
        for tree in [&mut self.document, &mut self.world] {
            tree.clear();
            tree.begin_object(id);
        }
        let in_document = self
            .writer
            .write_component(&**value, ids, &mut self.document);
        let in_world = {
            let held = world.read_reflected(entity, key)?;
            self.writer.write_component(&*held, ids, &mut self.world)
        };
        for tree in [&mut self.document, &mut self.world] {
            tree.end_object();
        }
        if in_document.is_err() || in_world.is_err() {
            given(unwritable);
            return Ok(());
        }
        let mut fields = Fields {
            id,
            entity,
            component: name,
            given,
        };
        self.walk.walk_two(&self.document, &self.world, &mut fields);
        Ok(())
    }
}

/// The object a component is compared for: where the resolution holds it, its entity.
struct Compared<'r> {
    resolution: &'r Resolution,
    sources: &'r dyn CompositionSources,
    index: u32,
    id: StableId,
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

impl EntityIds for WorldIds<'_> {
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle> {
        self.world.find_stable(id).map(EntityHandle::raw)
    }

    fn id_of(&self, handle: RawHandle) -> Option<StableId> {
        let value = self
            .world
            .read_reflected(EntityHandle::from_raw(handle), self.identity?)
            .ok()?;
        value_as::<StableIdentity>(&*value).map(|identity| identity.0)
    }
}

/// The visitor of the fields of one component, written on both sides.
struct Fields<'g> {
    id: StableId,
    entity: EntityHandle,
    component: &'static str,
    given: &'g mut dyn FnMut(ProjectionDifference<'_>),
}

impl<'t> TreeVisitor<'t> for Fields<'_> {
    fn object(&mut self, _trees: &[&'t SourceTree], _object: &ObjectSides) -> bool {
        true
    }

    fn table(&mut self, _trees: &[&'t SourceTree], table: &TableSides<'t>) -> bool {
        table.address.kind == TableKind::Component
    }

    fn entry(&mut self, trees: &[&'t SourceTree], _table: &TableSides<'t>, entry: &EntrySides<'t>) {
        let value = |rank: usize| {
            let tree = trees.get(rank)?;
            entry
                .entries
                .get(rank)
                .copied()
                .flatten()
                .map(|found| tree.value(&found))
        };
        let (document, world) = (value(0), value(1));
        if document != world {
            (self.given)(ProjectionDifference {
                kind: ProjectionDifferenceKind::FieldChanged,
                object: self.id,
                entity: Some(self.entity),
                component: Some(self.component),
                field: Some(entry.key),
                document,
                world,
            });
        }
    }
}
