//! The bundle of the application (`--app-bundle <folder>`): the program copied into
//! `<folder>/<name>.app`, with the list of facts the system reads from it, so that the system names
//! the program by its one name (the bar of menus, the dock, the switcher of applications) when it
//! is opened from that bundle. Nothing is written outside the folder given, nothing installed.

use std::path::{Path, PathBuf};

use crate::labels::PROGRAM_NAME;

/// The name of the program inside the bundle.
const EXECUTABLE: &str = "trillion3d-editor";

/// The identity of the application for the system, reverse domain.
const IDENTIFIER: &str = "dev.trillion3d.editor";

/// The facts the system reads from the bundle: its name, its program, its identity, its version,
/// and that it draws at the density of the screen.
fn facts() -> String {
    let version = env!("CARGO_PKG_VERSION");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>CFBundleName</key>\n\t<string>{PROGRAM_NAME}</string>\n\
         \t<key>CFBundleDisplayName</key>\n\t<string>{PROGRAM_NAME}</string>\n\
         \t<key>CFBundleExecutable</key>\n\t<string>{EXECUTABLE}</string>\n\
         \t<key>CFBundleIdentifier</key>\n\t<string>{IDENTIFIER}</string>\n\
         \t<key>CFBundlePackageType</key>\n\t<string>APPL</string>\n\
         \t<key>CFBundleShortVersionString</key>\n\t<string>{version}</string>\n\
         \t<key>CFBundleVersion</key>\n\t<string>{version}</string>\n\
         \t<key>NSHighResolutionCapable</key>\n\t<true/>\n\
         </dict>\n</plist>\n"
    )
}

/// Makes the bundle of `program` in `folder` (made if missing): `<folder>/<name>.app`, the program
/// copied into it, its facts beside; gives its path. An error says what could not be written.
pub(crate) fn make(folder: &Path, program: &Path) -> Result<PathBuf, String> {
    let bundle = folder.join(format!("{PROGRAM_NAME}.app"));
    let contents = bundle.join("Contents");
    let programs = contents.join("MacOS");
    let failed = |what: &Path, error: std::io::Error| format!("{}: {error}", what.display());
    std::fs::create_dir_all(&programs).map_err(|error| failed(&programs, error))?;
    let copy = programs.join(EXECUTABLE);
    std::fs::copy(program, &copy).map_err(|error| failed(&copy, error))?;
    let list = contents.join("Info.plist");
    std::fs::write(&list, facts()).map_err(|error| failed(&list, error))?;
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundle_names_the_program_by_its_one_name_and_holds_it() {
        let folder =
            std::env::temp_dir().join(format!("t3dd-editor-bundle-{}", std::process::id()));
        let program = folder.join("program");
        if let Err(error) =
            std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&program, b"the program"))
        {
            panic!("{error}");
        }
        let made = make(&folder, &program);
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap_or_default();
        let bundle = folder.join("Trillion3D.app");
        let facts = read(bundle.join("Contents/Info.plist"));
        let copied = read(bundle.join("Contents/MacOS").join(EXECUTABLE));
        let _removed = std::fs::remove_dir_all(&folder);
        assert_eq!(made, Ok(bundle));
        assert!(facts.contains("<key>CFBundleName</key>\n\t<string>Trillion3D</string>"));
        assert!(facts.contains(&format!("<string>{EXECUTABLE}</string>")));
        assert_eq!(copied, "the program");
    }
}
