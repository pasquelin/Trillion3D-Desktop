//! What is asked of the desktop for a box of files, and what is read of its answers. The boxes over a
//! real window and a portal are in `tests/desktop_file_dialog.rs`.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use zbus::fdo;

use super::portal::{paths_of, pattern_of, refusal_of_bus};
use super::ways;
use super::zenity::{arguments, paths_in};
use crate::codes;
use crate::file_dialog::{FileDialogKind, FileDialogRequest, FileFilter};
use crate::settings::LinuxFileBox::{Auto, Portal, Zenity};

fn paths(paths: &[&str]) -> Option<Vec<PathBuf>> {
    Some(paths.iter().map(PathBuf::from).collect())
}

/// The choice of the person is kept: a way alone is never followed by the other.
#[test]
fn a_box_takes_the_ways_the_person_chose() {
    assert_eq!(ways(Auto), [Portal, Zenity]);
    assert_eq!(ways(Portal), [Portal]);
    assert_eq!(ways(Zenity), [Zenity]);
}

/// The addresses the portal gives are paths again, whatever their letters.
#[test]
fn the_address_of_a_file_is_its_path() {
    let of = |files: &[&str]| paths_of(files.iter().copied());
    assert_eq!(
        of(&["file:///a/for%C3%AAt%20%25.png", "file://localhost/b"]),
        paths(&["/a/forêt %.png", "/b"])
    );
    for wrong in [
        "https://a/b.png",
        "file://other/b.png",
        "file:///a%2",
        "file:///a%zz",
    ] {
        assert_eq!(of(&["file:///a", wrong]), None, "{wrong}");
    }
    assert_eq!(of(&[]), None, "no file is no choice");
}

/// A name in capitals is one of the same files; a letter the desktop reads as a rule is itself.
#[test]
fn a_filter_takes_small_letters_and_capitals() {
    assert_eq!(pattern_of("t3dd"), "*.[tT]3[dD][dD]");
    assert_eq!(pattern_of("[1"), "*.[[]1");
}

#[test]
fn zenity_is_asked_all_that_the_box_says() {
    let asked = |dialog: &FileDialogRequest, window| {
        let asked = arguments(dialog, window);
        asked.join(&OsString::from("\n"))
    };
    let open = FileDialogRequest {
        many: true,
        title: "Choose".to_owned(),
        filters: vec![FileFilter {
            name: "Images | all".to_owned(),
            extensions: vec!["png".to_owned(), "jpg".to_owned()],
        }],
        ..FileDialogRequest::default()
    };
    assert_eq!(
        asked(&open, Some(42)),
        "--file-selection\n--modal\n--attach=42\n--title=Choose\n--multiple\n--separator=//\n\
         --file-filter=Images   all | *.[pP][nN][gG] *.[jJ][pP][gG]"
    );
    let save = FileDialogRequest {
        kind: FileDialogKind::Save,
        start_dir: Some("/levels".into()),
        name: "Forest.t3dd".to_owned(),
        ..FileDialogRequest::default()
    };
    assert_eq!(
        asked(&save, None),
        "--file-selection\n--save\n--confirm-overwrite\n--filename=/levels/Forest.t3dd"
    );
    let folder = FileDialogRequest {
        kind: FileDialogKind::Folder,
        start_dir: Some("/levels".into()),
        ..FileDialogRequest::default()
    };
    assert_eq!(
        asked(&folder, None),
        "--file-selection\n--directory\n--filename=/levels/"
    );
}

#[test]
fn what_zenity_writes_is_read_whole() {
    let two = b"/a b/c|d//" as &[u8];
    let two = [two, b"/e\n"].concat();
    assert_eq!(paths_in(&two, true), paths(&["/a b/c|d", "/e"]));
    assert_eq!(paths_in(b"/a\n\n", false), paths(&["/a\n"]), "one line end");
    for wrong in [b"" as &[u8], b"\n", b"a\n"] {
        assert_eq!(paths_in(wrong, true), None, "{wrong:?}");
    }
}

/// A portal that is not here, one that does not answer and one that refuses have each their name.
#[test]
fn each_refusal_of_the_portal_has_its_name() {
    let of = |error| refusal_of_bus(&zbus::Error::FDO(Box::new(error)));
    let why = String::new;
    for absent in [
        fdo::Error::ServiceUnknown(why()),
        fdo::Error::UnknownInterface(why()),
        fdo::Error::SpawnChildExited(why()),
    ] {
        assert_eq!(of(absent), codes::FILE_DIALOG_NO_DESKTOP_BOX);
    }
    let late = std::io::Error::from(std::io::ErrorKind::TimedOut);
    let late = zbus::Error::InputOutput(Arc::new(late));
    assert_eq!(refusal_of_bus(&late), codes::FILE_DIALOG_PORTAL_SILENT);
    assert_eq!(of(fdo::Error::ZBus(late)), codes::FILE_DIALOG_PORTAL_SILENT);
    assert_eq!(
        of(fdo::Error::AccessDenied(why())),
        codes::FILE_DIALOG_PORTAL_REFUSED
    );
}
