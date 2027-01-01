//! What the commands of the world read, on the cells the world shares with the share of its
//! storage (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md §3.16, `011-api-publique.md` precision 26 point 1): the same reads at node 1, on the
//! world, and at node 2, on a share, several at once. Every borrow is shared and taken without
//! waiting: a read that meets a write answers `Busy`, never waits. A page is read in the world
//! of its step: between two pages, the entities may move.

use t3dd_collections::{BitSet, NameId};
use t3dd_reflect::{Reflect, value_as};

use crate::change::WorldVersion;
use crate::entity::EntityHandle;
use crate::entity::observer::StructureKind;
use crate::entity::world::{WorldCells, index_of};
use crate::identity::{Name, WorldSeed};
use crate::registry::decl::{Component, Storage};
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::{ArchetypeId, ComponentKey};

/// What a list of entities keeps: the archetypes that hold every type of `with` and none of
/// `without`; of their rows, those a row of a type of `with` of which changed (`changed`, by
/// the index of the entity), those whose switch of `enabled` is on.
pub(crate) struct EntityFilter<'f> {
    /// The types every entity listed has.
    pub(crate) with: &'f [ComponentKey],
    /// The types no entity listed has.
    pub(crate) without: &'f [ComponentKey],
    /// The entities a row of a type of `with` of which changed, by index.
    pub(crate) changed: Option<&'f BitSet>,
    /// The switch every entity listed has on.
    pub(crate) enabled: Option<ComponentKey>,
}

/// A page of a list: the rank of its first entry among those the filter keeps, and the most
/// entries it holds.
#[derive(Clone, Copy)]
pub(crate) struct Page {
    /// The entries kept before the page.
    pub(crate) skip: u64,
    /// The entries of the page at most.
    pub(crate) limit: usize,
}

impl WorldCells {
    /// Whether the type of `key` lives in the columns of the archetypes, the only types a
    /// filter of entities reads: `QueryRefused` otherwise, naming it.
    pub(crate) fn in_archetypes(&self, key: ComponentKey) -> Result<(), EcsError> {
        let decl = self.types.decl(key)?;
        if decl.storage != Storage::Dense || decl.relation.is_some() {
            return Err(EcsError::QueryRefused {
                ty: decl.desc.stable_name,
                reason: "its values are not in the archetypes: keyed by entity, or a link",
            });
        }
        Ok(())
    }

    /// The entities a row of a type of `with` of which changed after `since`, by index.
    pub(crate) fn changed_entities(
        &self,
        with: &[ComponentKey],
        since: WorldVersion,
    ) -> Result<BitSet, EcsError> {
        let mut changed = BitSet::with_capacity(0);
        for &key in with {
            self.changed_rows(key, since).for_each(&mut |entity, _| {
                changed.insert(index_of(entity));
            })?;
        }
        Ok(changed)
    }

    /// The entities `filter` keeps, the page `page` of them written into `out`, archetype after
    /// archetype in their order of creation, then in the order of their rows; returns how many
    /// the filter keeps in all.
    pub(crate) fn list_entities(
        &self,
        filter: &EntityFilter<'_>,
        page: Page,
        out: &mut Vec<EntityHandle>,
    ) -> Result<u64, EcsError> {
        let archetypes = self.archetypes.shared()?;
        let layouts = self.stores.read_layouts()?;
        // The store of the switch, borrowed once: each chunk then gives its words of switches.
        let switches = filter
            .enabled
            .map(|key| self.stores.borrow_store(key))
            .transpose()?;
        let per_row = filter.changed.is_some() || filter.enabled.is_some();
        let mut kept = 0_u64;
        for (archetype, described) in archetypes.iter() {
            let holds = filter.with.iter().all(|&key| described.has(key))
                && !filter.without.iter().any(|&key| described.has(key))
                && filter.enabled.is_none_or(|key| described.has(key));
            if !holds {
                continue;
            }
            let rows = u64::from(layouts.rows(archetype)?);
            // A whole archetype before or after the page, without a row filter: counted, not
            // walked.
            if !per_row && (kept.saturating_add(rows) <= page.skip || out.len() >= page.limit) {
                kept = kept.saturating_add(rows);
                continue;
            }
            let mut failed = None;
            layouts.chunks_from(archetype, 0, &mut |block, _| {
                let found = layouts.chunk_entities(archetype, block).and_then(|chunk| {
                    let meta = switches
                        .as_ref()
                        .map(|store| store.chunk_meta(archetype, block))
                        .transpose()?;
                    Ok((chunk, meta))
                });
                let (chunk, meta) = match found {
                    Ok(found) => found,
                    Err(error) => {
                        failed = Some(error);
                        return false;
                    }
                };
                for (offset, &entity) in chunk.iter().enumerate() {
                    if let Some(changed) = filter.changed
                        && !changed.contains(index_of(entity))
                    {
                        continue;
                    }
                    if let Some(meta) = &meta
                        && !meta.switch(t3dd_base::saturated_u32(offset))
                    {
                        continue;
                    }
                    if kept >= page.skip && out.len() < page.limit {
                        out.push(entity);
                    }
                    kept = kept.saturating_add(1);
                }
                true
            })?;
            if let Some(error) = failed {
                return Err(error);
            }
        }
        Ok(kept)
    }

    /// The entities whose readable name is `name`, at most `limit` written into `out`; whether
    /// more were found.
    pub(crate) fn entities_named(
        &self,
        name: NameId,
        limit: usize,
        out: &mut Vec<EntityHandle>,
    ) -> Result<bool, EcsError> {
        let key = self
            .types
            .key_of_decl(Name::DECL)
            .ok_or(EcsError::UnknownType)?;
        let archetypes = self.archetypes.shared()?;
        let layouts = self.stores.read_layouts()?;
        let store = self.stores.borrow_store(key)?;
        let mut more = false;
        let mut failed = None;
        for (archetype, described) in archetypes.iter() {
            if !described.has(key) {
                continue;
            }
            layouts.chunks_from(archetype, 0, &mut |block, _| {
                let found = layouts
                    .chunk_entities(archetype, block)
                    .and_then(|chunk| Ok((chunk, store.block::<Name>(archetype, block)?)));
                let (chunk, names) = match found {
                    Ok(found) => found,
                    Err(error) => {
                        failed = Some(error);
                        return false;
                    }
                };
                for (&entity, held) in chunk.iter().zip(names.iter()) {
                    if held.0 != name {
                        continue;
                    }
                    if out.len() == limit {
                        more = true;
                        return false;
                    }
                    out.push(entity);
                }
                true
            })?;
            if let Some(error) = failed {
                return Err(error);
            }
            if more {
                break;
            }
        }
        Ok(more)
    }

    /// Whether the readable name of `entity` is `name`: one read of its row.
    pub(crate) fn is_named(&self, entity: EntityHandle, name: NameId) -> Result<bool, EcsError> {
        let key = self
            .types
            .key_of_decl(Name::DECL)
            .ok_or(EcsError::UnknownType)?;
        let at = self.entities()?.locate(entity)?;
        if !self.archetypes.shared()?.get(at.archetype)?.has(key) {
            return Ok(false);
        }
        let mut named = false;
        self.stores.read(key, at.archetype, at.row, &mut |value| {
            named = value_as::<Name>(value).is_some_and(|held| held.0 == name);
        })?;
        Ok(named)
    }

    /// Calls `f` with the component `key` of `entity`, a type that is not a link, borrowed in
    /// shared mode: `NoComponent` when the entity does not have it. A type without a value (a
    /// marker) gives its starting value, made for the call; `NotCopyable` when the entity has it
    /// and it declares none: there is nothing to give.
    pub(crate) fn with_component(
        &self,
        entity: EntityHandle,
        key: ComponentKey,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        let at = self.entities()?.locate(entity)?;
        let decl = self.types.decl(key)?;
        if decl.relation.is_some() {
            return Err(EcsError::WrongType);
        }
        if decl.storage == Storage::Keyed {
            let store = self.keyed(key)?.shared()?;
            f(store.value(entity).ok_or(EcsError::NoComponent)?);
            return Ok(());
        }
        if !self.archetypes.shared()?.get(at.archetype)?.has(key) {
            return Err(EcsError::NoComponent);
        }
        if self.stores.has_store(key) {
            return self.stores.read(key, at.archetype, at.row, f);
        }
        let made = decl.desc.default_value.ok_or(EcsError::NotCopyable)?;
        f(&*made());
        Ok(())
    }

    /// Calls `f` with each pair `entity` is on the side `side` of, by the type of link `key`:
    /// its targets (it is their source) or its sources (it is their target), each with the
    /// payload of the pair.
    pub(crate) fn pairs_of(
        &self,
        key: ComponentKey,
        entity: EntityHandle,
        side: Side,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        let pairs = self.pairs(key)?.shared()?;
        match side {
            Side::Source => pairs.targets_of(entity, f),
            Side::Target => pairs.sources_of(entity, f),
        }
        Ok(())
    }

    /// Calls `f` with each pair of the hierarchy `entity` is on the side `side` of: its parent
    /// (it is the source of the link `spatial.parent`) or its children (their target).
    pub(crate) fn hierarchy_of(
        &self,
        entity: EntityHandle,
        side: Side,
        f: &mut dyn FnMut(EntityHandle),
    ) -> Result<(), EcsError> {
        match side {
            Side::Source => {
                if let Some(parent) = self.parent_of(entity)? {
                    f(parent);
                }
                Ok(())
            }
            Side::Target => self.for_each_child(entity, &mut |child, _| f(child)),
        }
    }

    /// What `world.archetype.list` says of `archetype`, from the counts the world keeps: no
    /// walk of its rows.
    pub(crate) fn archetype_counts(
        &self,
        archetype: ArchetypeId,
    ) -> Result<ArchetypeCounts, EcsError> {
        let layouts = self.stores.read_layouts()?;
        let tail = self.stores.tail_of(archetype)?;
        Ok(ArchetypeCounts {
            rows: layouts.rows(archetype)?,
            chunks: u64::try_from(self.stores.chunk_count(archetype)?).unwrap_or(u64::MAX),
            used_bytes: tail.used,
            empty_bytes: tail.empty(),
        })
    }

    /// The version at which the resource of rank `rank` last changed.
    pub(crate) fn resource_version_at(&self, rank: crate::resource::ResourceKey) -> WorldVersion {
        WorldVersion(self.resources.version(rank))
    }

    /// The seed of the world.
    /// `Busy` while it is written; the seed zero of a world whose seed was never set.
    pub(crate) fn seed_now(&self) -> Result<WorldSeed, EcsError> {
        let key = self.types.resources().key_or_unknown::<WorldSeed>()?;
        match self.read_resource::<WorldSeed>(key) {
            Ok(seed) => Ok(*seed),
            Err(EcsError::NoComponent) => Ok(WorldSeed::default()),
            Err(error) => Err(error),
        }
    }

    /// The identity of the machine that owns `entity`, read in its row of `Authority`, and
    /// whether it is predicted here: `None` for an entity without one.
    pub(crate) fn owner_of(
        &self,
        entity: EntityHandle,
    ) -> Result<Option<(crate::identity::MachineId, bool)>, EcsError> {
        let Some(authority) = self.authority_key else {
            return Ok(None);
        };
        let at = self.entities()?.locate(entity)?;
        let archetypes = self.archetypes.shared()?;
        let described = archetypes.get(at.archetype)?;
        if !described.has(authority) {
            return Ok(None);
        }
        let predicted = match self.predicted_key {
            Some(key) if described.has(key) => self.stores.switch(key, at.archetype, at.row)?,
            _ => false,
        };
        let mut owner = None;
        self.stores
            .read(authority, at.archetype, at.row, &mut |value| {
                owner = value_as::<crate::identity::Authority>(value).map(|held| held.owner);
            })?;
        Ok(owner.map(|owner| (owner, predicted)))
    }
}

/// Which side of a pair an entity is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    /// The source: its targets are listed.
    Source,
    /// The target: its sources are listed.
    Target,
}

/// What the world keeps of one archetype, without a walk.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArchetypeCounts {
    /// Its rows.
    pub(crate) rows: u32,
    /// Its chunks, used or kept in reserve.
    pub(crate) chunks: u64,
    /// The bytes of the columns of its chunks that hold rows.
    pub(crate) used_bytes: u64,
    /// The bytes of the rows left empty.
    pub(crate) empty_bytes: u64,
}

/// The text of a kind of record of the structure log, as `world.change.list` writes and reads
/// it.
pub(crate) const fn kind_text(kind: StructureKind) -> &'static str {
    match kind {
        StructureKind::Create => "create",
        StructureKind::Destroy => "destroy",
        StructureKind::Add => "add",
        StructureKind::Remove => "remove",
        StructureKind::Relate => "relate",
        StructureKind::Unrelate => "unrelate",
        StructureKind::LinkTarget => "link_target",
        StructureKind::Replace => "replace",
    }
}

/// Fixed (structure): every kind of record, in the order of `kind_text`.
pub(crate) const KINDS: [StructureKind; 8] = [
    StructureKind::Create,
    StructureKind::Destroy,
    StructureKind::Add,
    StructureKind::Remove,
    StructureKind::Relate,
    StructureKind::Unrelate,
    StructureKind::LinkTarget,
    StructureKind::Replace,
];
