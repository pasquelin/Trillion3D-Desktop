//! The walk of Tab between the fields typed in of a window, written once for every window: the
//! main one, the window of settings, the window of a new document (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.5:
//! the field left is validated, as a press away validates it).
//!
//! Tab alone goes to the next field, Shift and Tab to the one before; Tab with Command, Control or
//! Option is no walk (other commands hold it), and no field takes it either. Past the last field,
//! the first; a field alone keeps the keys. With no field holding them, the walk can give them to
//! the first field (Shift and Tab: the last), but only the window of settings starts from there: in
//! the main window, Tab walks only once a field holds the keys.

use super::{Key, Mods};

/// Whether `key` held with `mods` walks between the fields, and which way: `Some(false)` for Tab
/// alone, `Some(true)` for Shift and Tab (back), `None` for any other key or Tab with Command,
/// Control or Option.
pub const fn tab_way(key: Key, mods: Mods) -> Option<bool> {
    if matches!(key, Key::Tab) && !mods.command && !mods.control && !mods.alt {
        Some(mods.shift)
    } else {
        None
    }
}

/// The place of a field in the order Tab walks, the smaller first: its row, then its column (a
/// window whose fields stand in one column gives each its rank as its row, and 0 as its column).
pub type TabPlace = (i64, i64);

/// The field Tab gives the keys to among `fields`, each with its place in the order Tab walks
/// ([`TabPlace`]) and the number the caller knows it by: the next after the place `from` of the
/// field that holds them (the one before when `backward`); past the end, the first from the other
/// end, so that a field alone keeps them; with no field holding them (`from` none), the first, or
/// the last going back. None when there is no field. Reads the fields once, without allocating;
/// gives the number of the field.
pub fn tab_target(
    fields: &mut dyn Iterator<Item = (TabPlace, usize)>,
    from: Option<TabPlace>,
    backward: bool,
) -> Option<usize> {
    // Whether `at` comes first in the way Tab goes, before `seen`.
    let first = |at: TabPlace, seen: TabPlace| if backward { at > seen } else { at < seen };
    let (mut next, mut round) = (None::<(TabPlace, usize)>, None::<(TabPlace, usize)>);
    for (at, field) in fields {
        if from.is_some_and(|here| first(here, at)) && next.is_none_or(|(seen, _)| first(at, seen))
        {
            next = Some((at, field));
        }
        if round.is_none_or(|(seen, _)| first(at, seen)) {
            round = Some((at, field));
        }
    }
    next.or(round).map(|(_, field)| field)
}

#[cfg(test)]
mod tests {
    use super::{Key, Mods, TabPlace, tab_target, tab_way};

    #[test]
    fn only_tab_alone_or_with_shift_walks() {
        assert_eq!(tab_way(Key::Tab, Mods::NONE), Some(false));
        assert_eq!(tab_way(Key::Tab, Mods::NONE.with_shift(true)), Some(true));
        for held in [
            Mods::NONE.with_command(true),
            Mods::NONE.with_control(true),
            Mods::NONE.with_alt(true),
            Mods::NONE.with_shift(true).with_control(true),
        ] {
            assert_eq!(tab_way(Key::Tab, held), None, "{held:?}");
        }
        assert_eq!(tab_way(Key::Enter, Mods::NONE), None);
    }

    #[test]
    fn tab_walks_in_order_turns_round_keeps_a_field_alone_and_starts_at_the_ends() {
        // Given out of their order, in one column: each its rank, and its number.
        let fields = [((30, 0), 3), ((10, 0), 1), ((20, 0), 2)];
        let target = |fields: &[(TabPlace, usize)], from: Option<i64>, backward| {
            tab_target(
                &mut fields.iter().copied(),
                from.map(|row| (row, 0)),
                backward,
            )
        };
        assert_eq!(target(&fields, Some(10), false), Some(2));
        assert_eq!(target(&fields, Some(30), false), Some(1), "round");
        assert_eq!(target(&fields, Some(10), true), Some(3), "round back");
        assert_eq!(target(&fields, Some(20), true), Some(1));
        // From a place between two fields (a control that is not a field held the keys).
        assert_eq!(target(&fields, Some(15), false), Some(2));
        assert_eq!(target(&fields, Some(15), true), Some(1));
        assert_eq!(target(&fields, None, false), Some(1), "the first");
        assert_eq!(target(&fields, None, true), Some(3), "the last");
        assert_eq!(target(&[((5, 0), 9)], Some(5), false), Some(9), "alone");
        assert_eq!(target(&[((5, 0), 9)], Some(5), true), Some(9), "alone");
        assert_eq!(target(&[], None, false), None);
        // A row, then a column: the field to the right on the same row comes first.
        let grid = [((1, 50), 2), ((2, 0), 3), ((1, 10), 1)];
        assert_eq!(target(&grid, None, false), Some(1));
        assert_eq!(
            tab_target(&mut grid.iter().copied(), Some((1, 10)), false),
            Some(2)
        );
    }
}
