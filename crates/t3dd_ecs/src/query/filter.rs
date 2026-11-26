//! What a query keeps of the rows besides what it reads (docs/design/ecs.md §3.7): the types an
//! entity must have (`With<T>`) or must not (`Without<T>`), the rows changed since the last run
//! (`RowsChanged<T>`, or `AnyRowsChanged<(A, B, …)>` when one mark of several suffices), the
//! rows whose switch is on (`Enabled<T>`); a tuple of filters keeps the rows all keep.

use core::marker::PhantomData;

use crate::registry::ComponentKey;
use crate::registry::decl::Component;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;

/// What a filter asks of a row of a chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TermKind {
    /// Its row of the type changed after the version of the walk.
    Changed,
    /// Its switch of the type is on.
    Enabled,
}

/// One test of the rows: a type, what is asked of it, and its group (the tests of a group
/// keep a row when one of them does; the groups, when all do).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Term {
    pub(crate) key: ComponentKey,
    pub(crate) kind: TermKind,
    pub(crate) group: u32,
}

/// What a filter declares: the types an archetype must have and must not have, and the tests
/// of its rows.
#[derive(Clone, Default, Debug)]
pub struct FilterTerms {
    pub(crate) required: Vec<ComponentKey>,
    pub(crate) excluded: Vec<ComponentKey>,
    pub(crate) terms: Vec<Term>,
    pub(crate) groups: u32,
}

impl FilterTerms {
    /// A new group of tests: the tests added to it keep a row when one of them does.
    fn group(&mut self) -> u32 {
        let group = self.groups;
        self.groups += 1;
        group
    }
}

/// A filter of the rows of a query: `()` (none), `With<T>`, `Without<T>`, `RowsChanged<T>`,
/// `AnyRowsChanged<(A, B, …)>`, `Enabled<T>`, or a tuple of them up to eight.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a filter of a query",
    note = "a filter is `With<T>`, `Without<T>`, `RowsChanged<T>`, `AnyRowsChanged<(A, B)>`, `Enabled<T>` or a tuple of them"
)]
pub trait RowFilter {
    /// What the filter asks.
    #[doc(hidden)]
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError>;
}

/// The key of `T`: `UnknownType` when the freeze does not know it.
pub(super) fn key_of<T: Component>(types: &FrozenTypes) -> Result<ComponentKey, EcsError> {
    types.key_of::<T>().ok_or(EcsError::UnknownType)
}

impl RowFilter for () {
    fn declare(_types: &FrozenTypes, _out: &mut FilterTerms) -> Result<(), EcsError> {
        Ok(())
    }
}

/// Keeps the entities that have the type `T`, without reading it: its store is not borrowed,
/// and the query declares no access of it.
pub struct With<T>(PhantomData<fn() -> T>);

impl<T: Component> RowFilter for With<T> {
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
        out.required.push(key_of::<T>(types)?);
        Ok(())
    }
}

/// Keeps the entities that do not have the type `T`: no access declared either.
pub struct Without<T>(PhantomData<fn() -> T>);

impl<T: Component> RowFilter for Without<T> {
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
        out.excluded.push(key_of::<T>(types)?);
        Ok(())
    }
}

/// Keeps the rows whose `T` changed since the last run of the query: the types, columns and
/// chunks that did not change are skipped without reading their rows; a type marked by chunk
/// keeps every row of a chunk that changed. A row created, or given `T`, counts as changed at
/// the version it was made; a row moved by a change of structure keeps its mark.
pub struct RowsChanged<T>(PhantomData<fn() -> T>);

impl<T: Component> RowFilter for RowsChanged<T> {
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
        let key = key_of::<T>(types)?;
        out.required.push(key);
        let group = out.group();
        out.terms.push(Term {
            key,
            kind: TermKind::Changed,
            group,
        });
        Ok(())
    }
}

/// Keeps the rows whose switch `T` is on: the chunks where none is are skipped in one
/// comparison; a walk by runs gives one run per stretch of rows switched on.
pub struct Enabled<T>(PhantomData<fn() -> T>);

impl<T: Component> RowFilter for Enabled<T> {
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
        let key = key_of::<T>(types)?;
        if !types.decl(key)?.toggle {
            return Err(EcsError::QueryRefused {
                ty: types.name_of(key),
                reason: "`Enabled` asks for a type declared `toggle`",
            });
        }
        out.required.push(key);
        let group = out.group();
        out.terms.push(Term {
            key,
            kind: TermKind::Enabled,
            group,
        });
        Ok(())
    }
}

/// Adds to `out` the test of the rows a client predicts, `Enabled<Predicted>`: what the setup of
/// a resimulation adds to the queries of a system `predicted` (docs/design/ecs.md §3.17.1).
pub(crate) fn predicted_rows(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
    Enabled::<crate::identity::Predicted>::declare(types, out)
}

/// Keeps the rows where one of the types of the tuple changed since the last run (one mark
/// of several suffices): `AnyRowsChanged<(GlobalPlacement, LatePresented)>`. A type an
/// archetype lacks counts for nothing; an archetype without any of them keeps no row.
pub struct AnyRowsChanged<Types>(PhantomData<fn() -> Types>);

/// The types of an `AnyRowsChanged`: a tuple of components, up to eight.
pub trait ComponentTuple {
    /// Adds a test `Changed` of each type to the group `group`.
    #[doc(hidden)]
    fn declare_changed(
        types: &FrozenTypes,
        group: u32,
        out: &mut FilterTerms,
    ) -> Result<(), EcsError>;
}

impl<Types: ComponentTuple> RowFilter for AnyRowsChanged<Types> {
    fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
        let group = out.group();
        Types::declare_changed(types, group, out)
    }
}

/// The tuples of components, up to eight.
macro_rules! component_tuple {
    ($($ty:ident),+) => {
        impl<$($ty: Component),+> ComponentTuple for ($($ty,)+) {
            fn declare_changed(
                types: &FrozenTypes,
                group: u32,
                out: &mut FilterTerms,
            ) -> Result<(), EcsError> {
                $(
                    out.terms.push(Term {
                        key: key_of::<$ty>(types)?,
                        kind: TermKind::Changed,
                        group,
                    });
                )+
                Ok(())
            }
        }
    };
}

component_tuple!(A);
component_tuple!(A, B);
component_tuple!(A, B, C);
component_tuple!(A, B, C, D);
component_tuple!(A, B, C, D, E);
component_tuple!(A, B, C, D, E, F);
component_tuple!(A, B, C, D, E, F, G);
component_tuple!(A, B, C, D, E, F, G, H);

/// The tuples of filters, up to eight: a row is kept when every filter keeps it.
macro_rules! filter_tuple {
    ($($ty:ident),+) => {
        impl<$($ty: RowFilter),+> RowFilter for ($($ty,)+) {
            fn declare(types: &FrozenTypes, out: &mut FilterTerms) -> Result<(), EcsError> {
                $($ty::declare(types, out)?;)+
                Ok(())
            }
        }
    };
}

filter_tuple!(A);
filter_tuple!(A, B);
filter_tuple!(A, B, C);
filter_tuple!(A, B, C, D);
filter_tuple!(A, B, C, D, E);
filter_tuple!(A, B, C, D, E, F);
filter_tuple!(A, B, C, D, E, F, G);
filter_tuple!(A, B, C, D, E, F, G, H);
