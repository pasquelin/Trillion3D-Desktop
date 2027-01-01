//! The table of the declarations of one kind (resources, events), frozen with the types of
//! components: each declaration with the module that made it, in their order, found by its
//! type and by its names. A type, a stable name or a former name declared twice is refused,
//! naming the module of the first and of the second.

use core::any::TypeId;

use t3dd_collections::FastMap;
use t3dd_reflect::TypeDesc;

use crate::registry::KeyTable;
use crate::registry::error::{EcsError, RekeyRefusal};
use crate::registry::frozen::{
    check_identity, match_by_name, matched_by_name, ranks_by_name, same_shape,
};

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
    /// The rank of each stable name and of each former name.
    by_name: FastMap<&'static str, u16>,
}

impl<D> Clone for FrozenTable<D> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
            by_type: self.by_type.clone(),
            by_name: self.by_name.clone(),
        }
    }
}

impl<D> Default for FrozenTable<D> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            by_type: FastMap::default(),
            by_name: FastMap::default(),
        }
    }
}

impl<D: Declared> FrozenTable<D> {
    /// The declarations of `entries` (declaration, module), in this order. A type met twice is
    /// refused, and a name as for the components (`ranks_by_name`): `DuplicateType`.
    pub(crate) fn new(entries: Vec<(&'static D, &'static str)>) -> Result<Self, EcsError> {
        let mut by_type: FastMap<TypeId, u16> = FastMap::default();
        by_type.reserve(entries.len());
        for (rank, &(decl, module)) in entries.iter().enumerate() {
            let at = u16::try_from(rank).map_err(|_| EcsError::Full)?;
            let desc = decl.desc();
            let value_type = decl.value_type();
            check_identity(desc, value_type, module)?;
            // Inserted at once: a refusal ends the table, the rank left in it does not matter.
            if let Some(first) = by_type.insert(value_type, at) {
                return Err(EcsError::DuplicateType {
                    name: desc.stable_name,
                    first: entries
                        .get(usize::from(first))
                        .map_or("", |(_, module)| module),
                    second: module,
                });
            }
        }
        let by_name = ranks_by_name(entries.iter().map(|&(decl, module)| (decl.desc(), module)))?;
        Ok(Self {
            entries,
            by_type,
            by_name,
        })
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

    /// The stable name of the declaration of rank `rank` when `new` forgets its type, as
    /// `ranks_in` judges it (`matched_by_name`): what the dry run of a reload reads, the names
    /// of `new` walked, nothing allocated.
    pub(crate) fn forgotten_in(&self, rank: usize, new: &Self) -> Option<&'static str> {
        let name = self.decl(rank)?.desc().stable_name;
        let named = |table: &Self, at: usize| {
            table
                .entries
                .get(at)
                .map(|(decl, _)| decl.desc().stable_name)
        };
        let matched = matched_by_name(
            rank,
            (self.entries.len(), |at| named(self, at)),
            |at| named(new, at),
            |name| new.find_by_name(name),
            |old_at, new_at| self.same_type(old_at, new, new_at),
        );
        matched.is_none().then_some(name)
    }

    /// The rank of the declaration of `name`, its stable name or a former name: of one type
    /// only, the freeze made sure of it.
    fn find_by_name(&self, name: &str) -> Option<usize> {
        self.rank_by_name(name).map(usize::from)
    }

    /// `find_by_name`, the rank as a key writes it.
    pub(crate) fn rank_by_name(&self, name: &str) -> Option<u16> {
        self.by_name.get(name).copied()
    }

    /// Whether the declaration of rank `at` and that of rank `new_at` in `new` are of one type of
    /// value.
    fn same_type(&self, at: usize, new: &Self, new_at: usize) -> bool {
        self.decl(at)
            .zip(new.decl(new_at))
            .is_some_and(|(was, is)| was.value_type() == is.value_type())
    }

    /// The rank in `new` of each declaration of `self`, by its rank, and the rank in `self` of
    /// each of `new`: found by stable name, then by a former name (`World::rekey`). A type
    /// found of another type of value, shape or version is refused (`LayoutChanged`), one
    /// declared otherwise too (`DeclarationChanged`). Out of a frame: it allocates.
    pub(crate) fn ranks_in(&self, new: &Self) -> Result<KeyTable<usize>, EcsError> {
        let names = |table: &Self| -> Vec<&'static str> {
            table
                .entries
                .iter()
                .map(|(decl, _)| decl.desc().stable_name)
                .collect()
        };
        match_by_name(
            &names(self),
            &names(new),
            |name| new.find_by_name(name),
            |old_at, new_at| self.same_type(old_at, new, new_at),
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

#[cfg(test)]
mod tests {
    use core::any::TypeId;

    use t3dd_reflect::{TypeDesc, ValueKind};

    use super::{Declared, FrozenTable};
    use crate::registry::error::EcsError;

    /// A declaration of a test: a stable name and a type.
    struct TestDecl {
        desc: &'static TypeDesc,
        value_type: fn() -> TypeId,
    }

    impl Declared for TestDecl {
        fn desc(&self) -> &'static TypeDesc {
            self.desc
        }

        fn value_type(&self) -> TypeId {
            (self.value_type)()
        }

        fn same_declaration(&self, _other: &Self) -> bool {
            true
        }
    }

    static FIRST_DESC: TypeDesc =
        TypeDesc::opaque(TypeId::of::<u8>(), "test.first", ValueKind::Composite, None);
    static SECOND_DESC: TypeDesc = TypeDesc::opaque(
        TypeId::of::<u16>(),
        "test.second",
        ValueKind::Composite,
        None,
    );

    static FIRST: TestDecl = TestDecl {
        desc: &FIRST_DESC,
        value_type: TypeId::of::<u8>,
    };
    static SECOND: TestDecl = TestDecl {
        desc: &SECOND_DESC,
        value_type: TypeId::of::<u16>,
    };
    /// The description of `FIRST_NAME_AGAIN`.
    static FIRST_NAME_AGAIN_DESC: TypeDesc = TypeDesc::opaque(
        TypeId::of::<u32>(),
        "test.first",
        ValueKind::Composite,
        None,
    );
    /// Another type under the name of `FIRST`.
    static FIRST_NAME_AGAIN: TestDecl = TestDecl {
        desc: &FIRST_NAME_AGAIN_DESC,
        value_type: TypeId::of::<u32>,
    };
    /// The description of `SECOND_TYPE_AGAIN`.
    static SECOND_TYPE_AGAIN_DESC: TypeDesc = TypeDesc::opaque(
        TypeId::of::<u16>(),
        "test.first",
        ValueKind::Composite,
        None,
    );
    /// The type of `SECOND` under another name.
    static SECOND_TYPE_AGAIN: TestDecl = TestDecl {
        desc: &SECOND_TYPE_AGAIN_DESC,
        value_type: TypeId::of::<u16>,
    };

    #[test]
    fn a_type_or_a_name_declared_twice_is_refused() -> Result<(), EcsError> {
        let table = FrozenTable::new(vec![(&FIRST, "one"), (&SECOND, "two")])?;
        assert_eq!(table.rank_of(TypeId::of::<u16>()), Some(1));
        // The same name for another type, far from the first: the module of each named.
        let refused = FrozenTable::new(vec![
            (&FIRST, "one"),
            (&SECOND, "two"),
            (&FIRST_NAME_AGAIN, "three"),
        ]);
        assert_eq!(
            refused.err(),
            Some(EcsError::DuplicateType {
                name: "test.first",
                first: "one",
                second: "three",
            })
        );
        // The same type under another name: found by its type, first.
        let refused = FrozenTable::new(vec![(&SECOND, "two"), (&SECOND_TYPE_AGAIN, "four")]);
        assert_eq!(
            refused.err(),
            Some(EcsError::DuplicateType {
                name: "test.first",
                first: "two",
                second: "four",
            })
        );
        // The type of one declaration under the name of another: the type is found before
        // the name, so the first is the module of the same type.
        let refused = FrozenTable::new(vec![
            (&FIRST, "one"),
            (&SECOND, "two"),
            (&SECOND_TYPE_AGAIN, "three"),
        ]);
        assert_eq!(
            refused.err(),
            Some(EcsError::DuplicateType {
                name: "test.first",
                first: "two",
                second: "three",
            })
        );
        Ok(())
    }
}
