//! The columns of copies kept from one change to the next: one per type of component, made at
//! its first copy, a copy assigned over the one kept there (its texts and lists keeping their
//! room). `copy_over` serves the copy of a component a write that cannot be made in place goes
//! through (`Document::set_field`, its columns by the rank of their key) and the buffer of the
//! projection of an edited document, which also finds its columns by `column_for`.

use t3dd_ecs::{ComponentKey, DetachedColumn, EcsError, FrozenTypes};
use t3dd_reflect::Reflect;

/// The column of `columns` that holds values of the type `component`, made when there is none,
/// with its rank.
pub(crate) fn column_for<'c>(
    columns: &'c mut Vec<(ComponentKey, Box<dyn DetachedColumn>)>,
    types: &FrozenTypes,
    component: ComponentKey,
) -> Result<(usize, &'c mut dyn DetachedColumn), EcsError> {
    let rank = match columns.iter().position(|(key, _)| *key == component) {
        Some(rank) => rank,
        None => {
            columns.push((component, types.decl(component)?.detached()));
            columns.len() - 1
        }
    };
    let (_, column) = columns.get_mut(rank).ok_or(EcsError::NoComponent)?;
    Ok((rank, column.as_mut()))
}

/// Copies `value` into the row `row` of `column`, assigned over the copy kept there (its texts
/// and lists keeping their room), or pushed as a new row when `row` is past the last: the row
/// written.
pub(crate) fn copy_over(
    column: &mut dyn DetachedColumn,
    row: u32,
    value: &dyn Reflect,
) -> Result<u32, EcsError> {
    match column.row_mut(row) {
        Some(kept) => {
            kept.set_from(value)?;
            Ok(row)
        }
        None => column.push_reflected(value),
    }
}
