//! The walk of Tab between the fields typed in of a window, written once for every window: the
//! main one, the window of settings, the window of a new document (`docs/specs/editeur.md`, 18.5:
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
pub(crate) const fn tab_way(key: Key, mods: Mods) -> Option<bool> {
    if matches!(key, Key::Tab) && !mods.command && !mods.control && !mods.alt {
        Some(mods.shift)
    } else {
        None
    }
}

/// The field Tab gives the keys to among `fields`, each with its place in the order Tab walks (the
/// smaller first): the next after the place `from` of the field that holds them (the one before
/// when `backward`); past the end, the first from the other end, so that a field alone keeps them;
/// with no field holding them (`from` none), the first, or the last going back. None when there is
/// no field. Reads the fields once, without allocating.
pub(crate) fn tab_target<P: Ord + Copy, F: Copy>(
    fields: impl IntoIterator<Item = (P, F)>,
    from: Option<P>,
    backward: bool,
) -> Option<F> {
    // Whether `at` comes first in the way Tab goes, before `seen`.
    let first = |at: P, seen: P| if backward { at > seen } else { at < seen };
    let (mut next, mut round) = (None::<(P, F)>, None::<(P, F)>);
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
    use super::{Key, Mods, tab_target, tab_way};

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
        // Given out of their order.
        let fields = [(30, 'c'), (10, 'a'), (20, 'b')];
        assert_eq!(tab_target(fields, Some(10), false), Some('b'));
        assert_eq!(tab_target(fields, Some(30), false), Some('a'), "round");
        assert_eq!(tab_target(fields, Some(10), true), Some('c'), "round back");
        assert_eq!(tab_target(fields, Some(20), true), Some('a'));
        // From a place between two fields (a control that is not a field held the keys).
        assert_eq!(tab_target(fields, Some(15), false), Some('b'));
        assert_eq!(tab_target(fields, Some(15), true), Some('a'));
        assert_eq!(tab_target(fields, None, false), Some('a'), "the first");
        assert_eq!(tab_target(fields, None, true), Some('c'), "the last");
        assert_eq!(tab_target([(5, 'x')], Some(5), false), Some('x'), "alone");
        assert_eq!(tab_target([(5, 'x')], Some(5), true), Some('x'), "alone");
        assert_eq!(
            tab_target(std::iter::empty::<(u8, char)>(), None, false),
            None
        );
    }
}
