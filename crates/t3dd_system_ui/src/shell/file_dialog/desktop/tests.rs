//! What is asked of the desktop for a box of files, and what is read of its answers. The boxes over a
//! real window and a portal are in `tests/desktop_file_dialog.rs`.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison as _;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};
use zbus::fdo;

use super::portal::{connection, paths_of, refusal_of_bus};
use super::zenity::{arguments, paths_in};
use super::{Answering, Ended, pattern_of, shown_filter, ways};
use crate::asked::AnswerOrigin;
use crate::codes;
use crate::file_dialog::{FileDialogKind, FileDialogRequest, FileFilter};
use crate::settings::LinuxFileBox::{Auto, Portal, Zenity};
use crate::sleeper::Sleeper;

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

/// A box whose thread never starts is answered all the same, by its name; one that ran says its own end.
#[test]
fn a_box_whose_thread_never_starts_is_answered() {
    let first = |says: fn(&Answering)| {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = Arc::clone(&heard);
        let answering = Answering(Box::new(move |choice, origin| {
            hears.locked().push((choice, origin));
        }));
        says(&answering);
        drop(answering);
        heard.locked().first().cloned()
    };
    let lost = Some(Err(codes::FILE_DIALOG_NOT_STARTED));
    assert_eq!(first(|_| ()), Some((lost, AnswerOrigin::System)));
    let given_up = first(|answering| answering.says(Ended::GivenUp));
    assert_eq!(given_up, Some((None, AnswerOrigin::Person)));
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
    // A name in the bytes of no text stays the same file.
    let bytes = PathBuf::from(OsString::from_vec(b"/a/\xff\n".to_vec()));
    assert_eq!(of(&["file:///a/%FF%0A"]), Some(vec![bytes]));
}

/// A name in capitals is one of the same files; a letter the desktop reads as a rule is itself.
#[test]
fn a_filter_takes_small_letters_and_capitals() {
    assert_eq!(pattern_of("t3dd"), "*.[tT]3[dD][dD]");
    assert_eq!(pattern_of("[1"), "*.[[]1");
}

/// The portal refuses the whole box for a filter without a name.
#[test]
fn a_filter_without_a_name_is_named_by_its_files() {
    let named = |name: &str| {
        let extensions = vec!["png".to_owned(), "jpg".to_owned()];
        let name = name.to_owned();
        shown_filter(&FileFilter { name, extensions }).0
    };
    assert_eq!(named("Images"), "Images");
    assert_eq!(named(" "), "*.png, *.jpg");
}

#[test]
fn zenity_is_asked_all_that_the_box_says() {
    let asked = |dialog: &FileDialogRequest, window| {
        let asked = arguments(dialog, window);
        asked.join(&OsString::from("\n"))
    };
    let open = FileDialogRequest {
        many: true,
        title: "-- \"$(id)\" ; *".to_owned(),
        filters: vec![FileFilter {
            name: "Images | all".to_owned(),
            extensions: vec!["png".to_owned(), "jpg".to_owned()],
        }],
        ..FileDialogRequest::default()
    };
    assert_eq!(
        asked(&open, Some(42)),
        "--file-selection\n--modal\n--attach=42\n--title=-- \"$(id)\" ; *\n--multiple\n--separator=//\n\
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

/// A bus that takes the connection and never speaks holds no box for ever: the delay of the portal is
/// that of the connection too.
/// Fault seen failing: the connection made without a delay.
#[test]
fn a_bus_that_never_speaks_is_given_up() {
    let place = std::env::temp_dir().join(format!("t3dd-silent-bus-{}", std::process::id()));
    let _left = std::fs::remove_file(&place);
    let bus = std::os::unix::net::UnixListener::bind(&place)
        .unwrap_or_else(|error| panic!("the bus: {error}"));
    let address = format!("unix:path={}", place.display());
    let (says, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let session = zbus::connection::Builder::address(address.as_str());
        let made = connection(session, &Sleeper::default(), || false, TEST_PAUSE);
        let why = made.map(|made| made.err().map(|error| refusal_of_bus(&error)));
        let _heard = says.send(why);
    });
    let why = heard.recv_timeout(TEST_WAIT_LIMIT);
    drop(bus);
    let _gone = std::fs::remove_file(&place);
    let silent = Some(Some(codes::FILE_DIALOG_PORTAL_SILENT));
    assert_eq!(why, Ok(silent), "given up in time");
}
