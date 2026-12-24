//! The boxes of files of the system, made and read back through AppKit on the main thread, without the
//! harness: no window, no box shown
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`).

/// The `main` of a program of one test on the main thread.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "system_file_dialogs";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use objc2_app_kit::NSOpenPanel;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_system_ui::file_dialog_test_support::unshown_file_dialog;
    use t3dd_system_ui::{FileDialogKind, FileDialogRequest, FileFilter};

    /// What an open box lets choose: files, folders, several.
    fn chooses(dialog: &FileDialogRequest) -> Result<Option<[bool; 3]>, String> {
        let panel = unshown_file_dialog(dialog).ok_or("off the main thread")?;
        Ok(panel.downcast_ref::<NSOpenPanel>().map(|open| {
            [
                open.canChooseFiles(),
                open.canChooseDirectories(),
                open.allowsMultipleSelection(),
            ]
        }))
    }

    fn same<T: PartialEq + core::fmt::Debug>(what: &str, is: &T, wanted: &T) -> Result<(), String> {
        if is == wanted {
            return Ok(());
        }
        Err(format!("{what}: {is:?} instead of {wanted:?}"))
    }

    pub(crate) fn run() -> Ran {
        let of = |kind| FileDialogRequest {
            kind,
            ..FileDialogRequest::default()
        };
        let many = FileDialogRequest {
            many: true,
            ..FileDialogRequest::default()
        };
        for (dialog, wanted) in [
            (of(FileDialogKind::Open), Some([true, false, false])),
            (many, Some([true, false, true])),
            (of(FileDialogKind::Folder), Some([false, true, false])),
            (of(FileDialogKind::Save), None),
        ] {
            same(dialog.kind.name(), &chooses(&dialog)?, &wanted)?;
        }

        let folder = std::env::temp_dir()
            .canonicalize()
            .map_err(|error| error.to_string())?;
        let save = FileDialogRequest {
            kind: FileDialogKind::Save,
            title: "Enregistrer le niveau « Forêt »".to_owned(),
            filters: vec![FileFilter {
                name: "Images".to_owned(),
                // An end the system knows, and one of ours, which it does not.
                extensions: vec!["png".to_owned(), "t3ddtest".to_owned()],
            }],
            start_dir: Some(folder.clone()),
            name: "Forêt.png".to_owned(),
            ..FileDialogRequest::default()
        };
        let panel = unshown_file_dialog(&save).ok_or("off the main thread")?;
        same("the words", &panel.message().to_string(), &save.title)?;
        let name = panel.nameFieldStringValue().to_string();
        same("the first name", &name, &save.name)?;
        let types = panel.allowedContentTypes().to_vec();
        let ends: Vec<_> = types
            .iter()
            .map(|one| one.preferredFilenameExtension().map(|end| end.to_string()))
            .collect();
        let wanted = ["png", "t3ddtest"].map(|end| Some(end.to_owned()));
        same("the files allowed", &ends, &wanted.to_vec())?;
        let shown = panel
            .directoryURL()
            .and_then(|url| url.path())
            .and_then(|path| {
                std::path::PathBuf::from(path.to_string())
                    .canonicalize()
                    .ok()
            });
        same("the first folder", &shown, &Some(folder))?;
        Ok(None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
