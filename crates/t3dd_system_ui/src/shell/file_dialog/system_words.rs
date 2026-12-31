//! What a box of files of Windows shows, written the way the system takes it. Reads nothing on the disk.

#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use t3dd_base::{DiskForm, in_disk_form};

use crate::file_dialog::FileFilter;

/// The kinds of files `filters` list, as Windows writes them: the words, then the files. One without
/// words says its files.
pub(crate) fn types_of(filters: &[FileFilter]) -> Vec<(String, String)> {
    let of = |filter: &FileFilter| {
        let ends: Vec<_> = filter
            .extensions
            .iter()
            .map(|end| format!("*.{end}"))
            .collect();
        let files = ends.join(";");
        let words = if crate::asked::says_nothing(&filter.name) {
            files.clone()
        } else {
            filter.name.clone()
        };
        (words, files)
    };
    filters.iter().map(of).collect()
}

/// The whole path `folder` as the folders of Windows are named: with its own separators, and in the
/// short form of its disk, for a box refuses the long one, which `canonicalize` writes.
#[cfg(windows)]
pub(crate) fn folder_name(folder: &str) -> String {
    let folder = folder.replace('/', r"\");
    let short = in_disk_form(Path::new(&folder), DiskForm::Short);
    short.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_lists_its_files_and_says_them_when_it_has_no_words() {
        let filter = |name: &str, ends: &[&str]| FileFilter {
            name: name.to_owned(),
            extensions: ends.iter().map(|&end| end.to_owned()).collect(),
        };
        let types = types_of(&[
            filter("Images", &["png", "jpg"]),
            filter(" ", &["t3dd", "zip"]),
        ]);
        let wanted = [("Images", "*.png;*.jpg"), ("*.t3dd;*.zip", "*.t3dd;*.zip")];
        assert_eq!(
            types,
            wanted.map(|(words, files)| (words.to_owned(), files.to_owned()))
        );
    }

    #[test]
    #[cfg(windows)]
    fn a_folder_is_named_as_the_boxes_of_windows_take_it() {
        for (folder, named) in [
            (r"C:\Projects\Forest", r"C:\Projects\Forest"),
            ("C:/Projects/Forest", r"C:\Projects\Forest"),
            (r"\\?\C:\Projects", r"C:\Projects"),
            (r"\\?\UNC\server\share\a", r"\\server\share\a"),
            (r"\\server\share\a", r"\\server\share\a"),
            (r"\\?\UNC\server\share", r"\\server\share"),
            // Its root, which this writing implies, is written.
            (r"\\server\share", "\\\\server\\share\\"),
        ] {
            assert_eq!(folder_name(folder), named, "{folder}");
        }
    }
}
