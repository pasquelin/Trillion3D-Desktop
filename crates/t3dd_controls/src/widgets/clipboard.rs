//! The clipboard every field of text copies to and pastes from: the system's, once the host gives
//! it ([`use_system_clipboard`]), so that a text copied in the editor is pasted in another
//! application and the other way round; until then, a clipboard of the thread that draws the
//! controls. It is read and written only when a key asks it (Command-C, Command-X, Command-V in a
//! field edited), never while an image is drawn; nothing is allocated unless a text is copied or
//! pasted, and a paste reads no more of the clipboard than the field can take.
//!
//! The controls name no system: the host reads and writes the clipboard of its own, with the
//! bounds [`kept_units`] gives (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.2, « Sur toutes les plateformes »). The
//! tests never touch the system's clipboard (the maintainer's, on the machine they run on): they
//! give none, and use the clipboard of their thread.

use std::sync::OnceLock;

/// Fixed (standard): the first and the last unit of the first half of a pair of UTF-16, which a
/// cut must never leave alone at its end.
const LEADING_HALF: std::ops::RangeInclusive<u16> = 0xD800..=0xDBFF;

/// The clipboard of the system, as the host reads and writes it.
#[derive(Clone, Copy, Debug)]
pub struct SystemClipboard {
    /// Puts a text on the clipboard, in place of what it held.
    pub put: fn(&str),
    /// The text the clipboard holds, at most so many units of UTF-16 of it, never cut inside a
    /// character; with the second argument, the spaces and the breaks at its start left out before
    /// it is bounded; none when it holds no text (an image, a file, nothing) or nothing past them.
    /// [`kept_units`] gives what to keep.
    pub text: fn(usize, bool) -> Option<String>,
}

/// The clipboard of the system the host gave, if it gave one.
static SYSTEM: OnceLock<SystemClipboard> = OnceLock::new();

thread_local! {
    /// The clipboard of the thread, until the host gives the system's: what it last copied.
    static HELD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Gives the clipboard of the system to every field, once, at the opening: off the images. Whether
/// it was taken (a second one is not).
pub fn use_system_clipboard(clipboard: SystemClipboard) -> bool {
    SYSTEM.set(clipboard).is_ok()
}

/// Puts `text` on the clipboard, in place of what it held.
pub(crate) fn put(text: &str) {
    match SYSTEM.get() {
        Some(system) => (system.put)(text),
        None => HELD.with(|held| *held.borrow_mut() = Some(text.to_owned())),
    }
}

/// The text the clipboard holds, at most `most` units of UTF-16 of it (each unit is at least a
/// byte of the text: a field that holds `most` bytes more needs no more), never cut inside a
/// character; with `past_blanks`, the spaces and the breaks at its start left out before it is
/// bounded, so that they never take the room of what follows them; none when it holds no text or
/// nothing past them.
pub(crate) fn text(most: usize, past_blanks: bool) -> Option<String> {
    if let Some(system) = SYSTEM.get() {
        return (system.text)(most, past_blanks);
    }
    HELD.with(|held| {
        let held = held.borrow();
        let whole = held.as_deref()?;
        // The blanks are of ASCII, a byte and a unit each: left out on the text itself. Then no
        // more units are made than the bound and one, which says whether the text runs past it.
        let lead = if past_blanks {
            whole
                .bytes()
                .take_while(|byte| blank(u16::from(*byte)))
                .count()
        } else {
            0
        };
        let units: Vec<u16> = whole[lead..]
            .encode_utf16()
            .take(most.saturating_add(1))
            .collect();
        let (_, end) = kept_units(units.len(), (most, false), &|at| units[at]);
        let text = String::from_utf16_lossy(&units[..end]);
        (!text.is_empty()).then_some(text)
    })
}

/// Whether the unit of UTF-16 `unit` is a blank at the start of a text: a space, a tab, a break.
fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09 | 0x0A | 0x0D)
}

/// The units of a text of `length` units of UTF-16 that are read, `unit` reading one: the blanks
/// at its start with `past_blanks` (left out), then at most `most` units, one less when the last
/// one kept is the first half of a pair. Gives where what is kept starts and where it ends: a host
/// reads the clipboard of its system through it.
pub fn kept_units(
    length: usize,
    (most, past_blanks): (usize, bool),
    unit: &dyn Fn(usize) -> u16,
) -> (usize, usize) {
    let lead = if past_blanks {
        (0..length).take_while(|at| blank(unit(*at))).count()
    } else {
        0
    };
    let end = lead.saturating_add(most).min(length);
    let end = if end < length && end > lead && LEADING_HALF.contains(&unit(end - 1)) {
        end - 1
    } else {
        end
    };
    (lead, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_read_is_bounded_never_cut_inside_a_character_and_an_empty_one_is_none() {
        put("forêt 🌲 haute");
        assert_eq!(text(100, false).as_deref(), Some("forêt 🌲 haute"));
        assert_eq!(text(3, false).as_deref(), Some("for"));
        // The tree is two units: cut after its first, it is left out whole.
        assert_eq!(text(7, false).as_deref(), Some("forêt "));
        assert_eq!(text(8, false).as_deref(), Some("forêt 🌲"));
        put("");
        assert_eq!(text(100, false), None);
    }

    #[test]
    fn a_long_text_is_read_no_further_than_its_bound() {
        put(&format!("   {}", "é".repeat(100_000)));
        let counted = allocation_counter::measure(|| {
            assert_eq!(text(4, true).as_deref(), Some("éééé"));
        });
        assert!(counted.bytes_total < 1_024, "{counted:?}");
    }

    #[test]
    fn the_blanks_at_the_start_never_take_the_room_of_what_follows_them() {
        put("      \n2.5 et plus");
        assert_eq!(text(4, true).as_deref(), Some("2.5 "));
        assert_eq!(text(4, false).as_deref(), Some("    "));
        put(" \t\r\n ");
        assert_eq!(text(4, true), None, "nothing past the blanks");
    }
}
