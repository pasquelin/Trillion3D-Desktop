//! The table of the declarations of one kind (resources, events), frozen with the types of
//! components: each declaration with the module that made it, in their order, found by its
//! type. A type, a stable name, or a type another declaration is found by, declared twice is
//! refused, naming the module of the first and of the second.

use core::any::TypeId;

use t3dd_collections::FastMap;
use t3dd_reflect::TypeDesc;

use crate::registry::error::EcsError;

/// What a frozen table reads of a declaration.
pub(crate) trait Declared: 'static {
    /// The description of the type: its stable name.
    fn desc(&self) -> &'static TypeDesc;
    /// The identity of the type in this binary.
    fn value_type(&self) -> TypeId;
    /// Another type the declaration is found by, if any: the type a wrapper of the foundation
    /// wraps.
    fn found_by(&self) -> Option<TypeId> {
        None
    }
}

/// The declarations of one kind, in their order, found by their type.
#[derive(Debug)]
pub(crate) struct FrozenTable<D: 'static> {
    entries: Vec<(&'static D, &'static str)>,
    /// The rank of each type, and whether it is the type the declaration is found by rather
    /// than its own (`true`).
    by_type: FastMap<TypeId, (u16, bool)>,
}

impl<D> Clone for FrozenTable<D> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            by_type: self.by_type.clone(),
        }
    }
}

impl<D> Default for FrozenTable<D> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_type: FastMap::default(),
        }
    }
}

impl<D: Declared> FrozenTable<D> {
    /// The declarations of `entries` (declaration, module), in this order.
    pub(crate) fn new(entries: Vec<(&'static D, &'static str)>) -> Result<Self, EcsError> {
        let mut by_type: FastMap<TypeId, (u16, bool)> = FastMap::default();
        for (rank, &(decl, module)) in entries.iter().enumerate() {
            let at = u16::try_from(rank).map_err(|_| EcsError::Full)?;
            let types = [Some(decl.value_type()), decl.found_by()];
            let first = types
                .iter()
                .flatten()
                .find_map(|id| by_type.get(id))
                .map(|&(first, _)| usize::from(first))
                .or_else(|| {
                    let name = decl.desc().stable_name;
                    entries
                        .iter()
                        .take(rank)
                        .position(|(other, _)| other.desc().stable_name == name)
                });
            if let Some(first) = first {
                return Err(EcsError::DuplicateType {
                    name: decl.desc().stable_name,
                    first: entries.get(first).map_or("", |(_, module)| module),
                    second: module,
                });
            }
            by_type.insert(decl.value_type(), (at, false));
            if let Some(id) = decl.found_by() {
                by_type.insert(id, (at, true));
            }
        }
        Ok(Self { entries, by_type })
    }

    /// The count of declarations.
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The declaration of rank `rank`.
    pub(crate) fn decl(&self, rank: usize) -> Option<&'static D> {
        self.entries.get(rank).map(|(decl, _)| *decl)
    }

    /// The module that made the declaration of rank `rank`.
    pub(crate) fn module(&self, rank: usize) -> Option<&'static str> {
        self.entries.get(rank).map(|(_, module)| *module)
    }

    /// The declarations, in order.
    pub(crate) fn decls(&self) -> impl Iterator<Item = &'static D> + '_ {
        self.entries.iter().map(|(decl, _)| *decl)
    }

    /// Every rank, in order.
    pub(crate) fn ranks(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.entries.len()).filter_map(|at| u16::try_from(at).ok())
    }

    /// The rank found by `id`, and whether `id` is the type the declaration is found by
    /// rather than its own.
    pub(crate) fn find(&self, id: TypeId) -> Option<(u16, bool)> {
        self.by_type.get(&id).copied()
    }

    /// The rank of the declaration of the type `id` itself.
    pub(crate) fn rank_of(&self, id: TypeId) -> Option<u16> {
        self.find(id)
            .filter(|(_, found_by)| !found_by)
            .map(|(rank, _)| rank)
    }
}
