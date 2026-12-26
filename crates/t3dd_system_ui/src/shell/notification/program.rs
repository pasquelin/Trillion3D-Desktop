//! The identity of a program without a bundle.

use t3dd_base::Fnv;

/// Fixed (format): the start of the identity of a program that chooses none.
const OWN_IDENTITY: &str = "Trillion3D.";

/// The identity `chosen` in the settings; with none, one made of the name of the file of the program, with
/// the fingerprint of that name when a sign of it is left out: two programs never share one.
/// None when it holds a character that has another meaning in the registry of Windows, or in the name of a
/// file.
pub(crate) fn identity(chosen: &str, program: &str) -> Option<String> {
    let plain = |one: char| one.is_ascii_alphanumeric() || matches!(one, '.' | '-' | '_');
    if chosen.is_empty() {
        let own: String = program.chars().filter(|&one| plain(one)).collect();
        if own == program {
            return Some(format!("{OWN_IDENTITY}{own}"));
        }
        let print = Fnv::start().bytes(program.as_bytes()).value();
        return Some(format!("{OWN_IDENTITY}{own}-{print:016x}"));
    }
    chosen.chars().all(plain).then(|| chosen.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A separator would register the program elsewhere in the registry of Windows, and name another file
    /// of the desktop of Linux.
    #[test]
    fn an_identity_never_leaves_its_place() {
        assert_eq!(
            identity("", "my-game").as_deref(),
            Some("Trillion3D.my-game")
        );
        let own = |program| identity("", program).unwrap_or_default();
        assert!(own("my game").starts_with("Trillion3D.mygame-"));
        assert_ne!(own("my game"), own("mygame"));
        assert_ne!(own("игра"), own("ゲーム"), "no sign of either is kept");
        assert_eq!(
            identity("dev.studio.game", "x").as_deref(),
            Some("dev.studio.game")
        );
        for chosen in [r"a\b", "a/b", "a b", "é"] {
            assert_eq!(identity(chosen, "x"), None, "{chosen}");
        }
    }
}
