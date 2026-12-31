//! The bundle of the application (`--app-bundle <folder>`): the program copied into
//! `<folder>/<name>.app` with the tool of the terminal, by which the editor connects an AI, and with
//! the list of facts the system reads from it, so that the system names
//! the program by its one name (the bar of menus, the dock, the switcher of applications) when it
//! is opened from that bundle. Nothing is written outside the folder given, nothing installed.

use std::path::{Path, PathBuf};

use crate::command::tool_beside;
use crate::labels::PROGRAM_NAME;

/// The name of the program inside the bundle.
const EXECUTABLE: &str = "trillion3d-editor";

/// The identity of the application for the system, reverse domain.
pub(crate) const IDENTIFIER: &str = "dev.trillion3d.editor";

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

/// Fixed (format): the extension of a program of the bundle while it is copied.
const COPYING: &str = "copying";

/// Fixed (format): the folder of the bundle that holds the licences of the fonts the program ships.
const LICENCES: &str = "Resources/licences";

/// Writes under `contents` the licence of each font the program ships, by its name: whoever has the
/// program reads it, as the licence asks.
fn write_licences(contents: &Path) -> Result<(), (PathBuf, std::io::Error)> {
    let folder = contents.join(LICENCES);
    std::fs::create_dir_all(&folder).map_err(|error| (folder.clone(), error))?;
    for font in t3dd_fonts::FONTS {
        let file = folder.join(format!("{}.txt", font.name));
        std::fs::write(&file, font.notice()).map_err(|error| (file, error))?;
    }
    Ok(())
}

/// Makes the bundle of `program` in `folder` (made if missing): `<folder>/<name>.app`, the program
/// copied into it, the tool of the terminal beside it, where the text that connects an AI names it
/// ([`tool_beside`]), the licences of the fonts it ships, and its facts; gives its path. An error
/// says what could not be written, or that the tool is not beside `program`: nothing is made then.
pub(crate) fn make(folder: &Path, program: &Path) -> Result<PathBuf, String> {
    let tool = tool_beside(program);
    if !tool.is_file() {
        return Err(format!(
            "{}: the tool that connects an AI is not beside the program: build it first, as the \
             editor (`cargo build -p t3dd_cli`, with the same `--release`)",
            tool.display()
        ));
    }
    let bundle = folder.join(format!("{PROGRAM_NAME}.app"));
    let contents = bundle.join("Contents");
    let programs = contents.join("MacOS");
    let failed = |what: &Path, error: std::io::Error| format!("{}: {error}", what.display());
    std::fs::create_dir_all(&programs).map_err(|error| failed(&programs, error))?;
    let copy = programs.join(EXECUTABLE);
    let copied_tool = tool_beside(&copy);
    for (from, to) in [(program, &copy), (&tool, &copied_tool)] {
        // Never written over: macOS ends a signed program whose file changes under it, and an AI may
        // hold the tool of the bundle before. Copied beside, then put in its place whole: the program
        // may be the one of this very bundle.
        let beside = to.with_extension(COPYING);
        std::fs::copy(from, &beside)
            .and_then(|_| std::fs::rename(&beside, to))
            .map_err(|error| failed(to, error))?;
    }
    write_licences(&contents).map_err(|(what, error)| failed(&what, error))?;
    let list = contents.join("Info.plist");
    std::fs::write(&list, facts()).map_err(|error| failed(&list, error))?;
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faults this test is made to see: the tool of the terminal left out of the bundle, the text that
    /// connects an AI naming it where it is not; a bundle made without it and nothing said; the tool in
    /// use written over; the program of the bundle, asked to make it again, removed.
    #[test]
    fn the_bundle_names_the_program_by_its_one_name_and_holds_it_with_its_tool() {
        let kept = t3dd_base::test_support::TestFolder::new("t3dd-editor-bundle");
        let folder = kept.path();
        let program = folder.join("program");
        if let Err(error) = std::fs::write(&program, b"the program") {
            panic!("{error}");
        }
        let refused = make(folder, &program);
        assert!(refused.is_err_and(|why| why.contains("t3dd_cli")));
        assert!(!folder.join("Trillion3D.app").exists(), "nothing made");
        assert!(std::fs::write(tool_beside(&program), b"the tool").is_ok());
        let made = make(folder, &program);
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap_or_default();
        let bundle = folder.join("Trillion3D.app");
        let facts = read(bundle.join("Contents/Info.plist"));
        let inside = bundle.join("Contents/MacOS").join(EXECUTABLE);
        assert_eq!(read(tool_beside(&inside)), "the tool");
        let copied = read(inside.clone());
        assert_eq!(made, Ok(bundle));
        assert!(facts.contains("<key>CFBundleName</key>\n\t<string>Trillion3D</string>"));
        assert!(facts.contains(&format!("<string>{EXECUTABLE}</string>")));
        // Made again while an AI holds the tool: its file is left as it is.
        let held = std::fs::File::open(tool_beside(&inside));
        assert!(std::fs::write(tool_beside(&program), b"a new tool").is_ok());
        assert!(make(folder, &program).is_ok());
        assert_eq!(read(tool_beside(&inside)), "a new tool");
        assert!(
            held.is_ok_and(|held| std::io::read_to_string(held).is_ok_and(|old| old == "the tool"))
        );
        assert_eq!(copied, "the program");
        // Made again by the program of the bundle itself, over itself.
        assert!(make(folder, &inside).is_ok());
        assert_eq!(read(tool_beside(&inside)), "a new tool");
        assert_eq!(read(inside), "the program");
    }
}
