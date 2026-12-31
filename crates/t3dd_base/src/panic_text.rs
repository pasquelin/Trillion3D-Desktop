//! The text of a caught panic, read in one place for every crate (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/011-core-api-publique.md`, §4).

use core::any::Any;

/// What a panic whose payload carries no text reads as.
const WITHOUT_MESSAGE: &str = "a panic without a message";

/// The text of a caught panic: the text of a `panic!` of a literal (`&'static str`) or of a
/// format (`String`), otherwise a fixed text saying it has none. It allocates nothing and
/// takes no lock.
///
/// It reads the payload itself, never its box: given the `Box<dyn Any + Send>` that
/// `std::panic::catch_unwind` returns, pass `payload.as_ref()`; `&payload` would be the box,
/// read as a panic without a message.
#[must_use]
pub fn panic_text(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or(WITHOUT_MESSAGE)
}

#[cfg(test)]
mod tests {
    use super::panic_text;

    /// The text of the panic `make` raises; `None` when it does not panic.
    fn caught(make: fn()) -> Option<String> {
        std::panic::catch_unwind(make)
            .err()
            .map(|payload| panic_text(payload.as_ref()).to_owned())
    }

    #[test]
    fn a_panic_reads_its_text() {
        assert_eq!(
            caught(|| panic!("a literal text")).as_deref(),
            Some("a literal text")
        );
        // A value, not a literal: a literal would be written into the text at compilation,
        // and the panic would carry a `&'static str`.
        assert_eq!(
            caught(|| {
                let count = std::hint::black_box(7);
                panic!("a formatted text: {count}")
            })
            .as_deref(),
            Some("a formatted text: 7")
        );
        assert_eq!(
            caught(|| std::panic::panic_any(7_u32)).as_deref(),
            Some("a panic without a message")
        );
    }
}
