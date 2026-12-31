//! The start of a path of Windows, written in one of its two forms, once for every crate that
//! compares or keeps such a path.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf, Prefix};

/// The two writings Windows takes for one disk, or for one share.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DiskForm {
    /// `C:` and `\\server\share`: what a person reads, and what a file of a project keeps.
    Short,
    /// `\\?\C:` and `\\?\UNC\server\share`: what the system gives a path whose links were followed.
    Long,
}

/// The start `prefix` of a path of Windows, in the form `form`, whichever it was written in: two
/// paths of one volume then begin the same. The letter of a disk is a capital. A device and a name
/// that has one writing only stay as they are.
pub fn disk_root(prefix: Prefix<'_>, form: DiskForm) -> OsString {
    let long = form == DiskForm::Long;
    let mut root = OsString::new();
    match prefix {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let letter = char::from(letter.to_ascii_uppercase());
            root.push(if long { r"\\?\" } else { "" });
            root.push(format!("{letter}:"));
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            root.push(if long { r"\\?\UNC\" } else { r"\\" });
            root.push(server);
            root.push(r"\");
            root.push(share);
        }
        Prefix::Verbatim(name) => {
            root.push(r"\\?\");
            root.push(name);
        }
        Prefix::DeviceNS(name) => {
            root.push(r"\\.\");
            root.push(name);
        }
    }
    root
}

/// `path` with its start in the form `form` ([`disk_root`]), its separators those of the system:
/// the same path on a system without disks in its paths.
pub fn in_disk_form(path: &Path, form: DiskForm) -> PathBuf {
    path.components()
        .map(|part| match part {
            Component::Prefix(prefix) => PathBuf::from(disk_root(prefix.kind(), form)),
            other => PathBuf::from(other.as_os_str()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    /// Each writing of a disk and of a share gives both forms; the rest has one.
    #[test]
    fn a_disk_has_two_forms_whichever_it_was_written_in() {
        let (server, share) = (OsStr::new("server"), OsStr::new("games"));
        let (disk, shared) = (
            ("C:", r"\\?\C:"),
            (r"\\server\games", r"\\?\UNC\server\games"),
        );
        for (prefix, (short, long)) in [
            (Prefix::Disk(b'c'), disk),
            (Prefix::VerbatimDisk(b'c'), disk),
            (Prefix::Disk(b'C'), disk),
            (Prefix::UNC(server, share), shared),
            (Prefix::VerbatimUNC(server, share), shared),
            (Prefix::Verbatim(server), (r"\\?\server", r"\\?\server")),
            (Prefix::DeviceNS(server), (r"\\.\server", r"\\.\server")),
        ] {
            assert_eq!(disk_root(prefix, DiskForm::Short), short, "{prefix:?}");
            assert_eq!(disk_root(prefix, DiskForm::Long), long, "{prefix:?}");
        }
    }

    /// The same rule on whole paths, as Windows reads them: a device is no disk, and a path
    /// without a disk has no start to write.
    #[test]
    #[cfg(windows)]
    fn a_path_of_windows_gives_the_forms_of_its_start() {
        let (disk, shared) = (
            ("C:", r"\\?\C:"),
            (r"\\server\games", r"\\?\UNC\server\games"),
        );
        for (path, forms) in [
            (r"c:\a", Some(disk)),
            (r"\\?\c:\a", Some(disk)),
            (r"\\server\games\a", Some(shared)),
            ("//server/games/a", Some(shared)),
            (r"\\?\UNC\server\games\a", Some(shared)),
            (r"\\.\C:\a", Some((r"\\.\C:", r"\\.\C:"))),
            (r"\a", None),
            (r"a\b", None),
        ] {
            let written = match Path::new(path).components().next() {
                Some(Component::Prefix(prefix)) => Some((
                    disk_root(prefix.kind(), DiskForm::Short),
                    disk_root(prefix.kind(), DiskForm::Long),
                )),
                _ => None,
            };
            let forms = forms.map(|(short, long)| (OsString::from(short), OsString::from(long)));
            assert_eq!(written, forms, "{path}");
        }
    }

    /// A whole path keeps what follows its start; one without a disk is the same.
    #[test]
    fn a_whole_path_takes_the_form_asked() {
        for path in ["/a/b.toml", "a/b.toml"] {
            assert_eq!(
                in_disk_form(Path::new(path), DiskForm::Long),
                Path::new(path)
            );
        }
        #[cfg(windows)]
        for (short, long) in [
            (r"C:\a\b", r"\\?\C:\a\b"),
            (r"\\server\games\a", r"\\?\UNC\server\games\a"),
        ] {
            for path in [short, long] {
                let written = |form| in_disk_form(Path::new(path), form).into_os_string();
                assert_eq!(written(DiskForm::Short), short, "{path}");
                assert_eq!(written(DiskForm::Long), long, "{path}");
            }
        }
    }
}
