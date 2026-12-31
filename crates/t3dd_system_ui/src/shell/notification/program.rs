//! The identity of a program without a bundle.

use std::path::Path;

use t3dd_base::Fnv;

/// Fixed (format): the start of the identity of a program that chooses none.
const OWN_IDENTITY: &str = "Trillion3D.";

/// The name of the file `program`, without the end Windows gives to a program. Elsewhere a program has none:
/// what follows a dot is of its name.
pub(crate) fn file_name(program: &Path) -> String {
    let ends = cfg!(windows)
        && program
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("exe"));
    let name = if ends {
        program.file_stem()
    } else {
        program.file_name()
    };
    name.map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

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

    /// Fault seen failing: what follows the last dot cut, so that two programs of one studio were one.
    #[test]
    fn a_name_with_dots_is_kept_whole() {
        let end = if cfg!(windows) { ".exe" } else { "" };
        for name in ["org.studio.Game", "org.studio.Editor", "my-game-1.2"] {
            assert_eq!(file_name(Path::new(&format!("{name}{end}"))), name);
        }
        assert_eq!(file_name(Path::new("")), "");
    }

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
