//! Whether two paths name one folder, written once for every crate that asks it.

use std::path::Path;

/// Whether `one` and `other` are the same folder, their links followed when they can be. One that
/// cannot be read is known by its path alone.
#[cfg_attr(
    all(
        t3dd_web_analysis,
        not(all(target_arch = "wasm32", target_os = "unknown"))
    ),
    expect(
        clippy::disallowed_methods,
        reason = "the folders of the host side: never compiled for the browser"
    )
)]
pub fn same_folder(one: &Path, other: &Path) -> bool {
    let followed = |path: &Path| std::fs::canonicalize(path);
    one == other || matches!((followed(one), followed(other)), (Ok(one), Ok(other)) if one == other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    /// A folder written another way is the same; one that cannot be read is known by its path, a
    /// separator at its end aside; two folders are two.
    #[test]
    fn a_folder_written_two_ways_is_one() {
        let held = TestFolder::new("same-folder");
        let around = held
            .path()
            .join("..")
            .join(held.path().file_name().unwrap_or_else(|| panic!("a name")));
        assert!(same_folder(held.path(), &around));
        assert!(same_folder(
            Path::new("/gone/demo/"),
            Path::new("/gone/demo")
        ));
        assert!(!same_folder(
            Path::new("/gone/demo"),
            Path::new("/gone/other")
        ));
        assert!(!same_folder(held.path(), Path::new("/gone/demo")));
    }
}
