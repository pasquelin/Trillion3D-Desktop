//! The table of the declarations of one kind (resources, events), frozen with the types of
//! components: each declaration with the module that made it, in their order, found by its
//! type. A type or a stable name declared twice is refused, naming the module of the first and
//! of the second.

use core::any::TypeId;

use t3dd_collections::FastMap;
use t3dd_reflect::TypeDesc;

use crate::registry::KeyTable;
use crate::registry::error::{EcsError, RekeyRefusal};
use crate::registry::frozen::{match_by_name, same_shape};

/// What a frozen table reads of a declaration.
pub(crate) trait Declared: 'static {
    /// The description of the type: its stable name.
    fn desc(&self) -> &'static TypeDesc;
    /// The identity of the type in this binary.
    fn value_type(&self) -> TypeId;
    /// Whether `other`, of the same type, is declared as `self`: what the world made for it
    /// holds for `other` too.
    fn same_declaration(&self, other: &Self) -> bool;
}

/// The declarations of one kind, in their order, found by their type.
#[derive(Debug)]
pub(crate) struct FrozenTable<D: 'static> {
    entries: Vec<(&'static D, &'static str)>,
    /// The rank of each type.
    by_type: FastMap<TypeId, u16>,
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
        let mut by_type: FastMap<TypeId, u16> = FastMap::default();
        for (rank, &(decl, module)) in entries.iter().enumerate() {
            let at = u16::try_from(rank).map_err(|_| EcsError::Full)?;
            let first = by_type
                .get(&decl.value_type())
                .map(|&first| usize::from(first))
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
            by_type.insert(decl.value_type(), at);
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

    /// The rank of the declaration of the type `id`.
    pub(crate) fn rank_of(&self, id: TypeId) -> Option<u16> {
        self.by_type.get(&id).copied()
    }

    /// The rank in `new` of each declaration of `self`, by its rank, and the rank in `self` of
    /// each of `new`: found by stable name, then by a former name (`World::rekey`). A type
    /// found of another type of value, shape or version is refused (`LayoutChanged`), one
    /// declared otherwise too (`DeclarationChanged`). Out of a frame: the table of the names of
    /// `new` is made for the call.
    pub(crate) fn ranks_in(&self, new: &Self) -> Result<KeyTable<usize>, EcsError> {
        let names = |table: &Self| -> Vec<&'static str> {
            table
                .entries
                .iter()
                .map(|(decl, _)| decl.desc().stable_name)
                .collect()
        };
        let mut found: FastMap<&'static str, usize> = FastMap::default();
        for (at, (decl, _)) in new.entries.iter().enumerate() {
            let desc = decl.desc();
            found.insert(desc.stable_name, at);
            for alias in desc.aliases {
                found.entry(alias).or_insert(at);
            }
        }
        match_by_name(
            &names(self),
            &names(new),
            |name| found.get(name).copied(),
            |old_at, new_at| {
                let (Some(&(was, _)), Some(&(is, _))) =
                    (self.entries.get(old_at), new.entries.get(new_at))
                else {
                    return Err(EcsError::UnknownType);
                };
                let refused = |reason| {
                    Err(EcsError::RekeyRefused {
                        ty: Some(was.desc().stable_name),
                        reason,
                    })
                };
                if was.value_type() != is.value_type() || !same_shape(was.desc(), is.desc()) {
                    return refused(RekeyRefusal::LayoutChanged);
                }
                if !was.same_declaration(is) {
                    return refused(RekeyRefusal::DeclarationChanged);
                }
                Ok(())
            },
        )
    }
}
