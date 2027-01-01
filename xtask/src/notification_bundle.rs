//! `dev.notification_bundle.create` and `.clear`: the program of the editor in a small application bundle,
//! signed on this machine alone, for the notifications of macOS, which shows none of a bare program
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! The editor writes its own bundle (`--app-bundle <folder>`): the list of facts is written there alone.
//! The tool chooses the folder, always the same one under the target directory, signs the bundle without
//! an identity (`codesign --sign -`) and checks the signature. It never opens the bundle, and writes
//! nothing outside that folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use t3dd_command::grammar::TOOL_NAME;

use crate::error::{Error, Result};
use crate::process::{capture, cargo};
use crate::provenance::fingerprint;
use crate::words::action;

/// Fixed (structure): the folder of the bundle, under the target directory.
const FOLDER: &str = "notification-bundle";
/// Fixed (structure): what was read of the program the bundle was made of, beside it.
const STAMP: &str = "program";
/// Fixed (format): the end of the name of an application bundle.
const BUNDLE_EXTENSION: &str = "app";
/// Fixed (structure): the crates of the programs of the bundle: the tool of the terminal, which the
/// editor puts in its bundle, then the editor.
const PACKAGES: [&str; 2] = ["t3dd_cli", "t3dd_editor"];
/// Fixed (structure): the name of the program, as Cargo builds it.
const PROGRAM: &str = "t3dd-editor";
/// Fixed (format): the folder of the programs built for delivery, as Cargo names it.
const RELEASE: &str = "release";
/// Fixed (format): the folder of the programs built for development, as Cargo names it.
const DEBUG: &str = "debug";
/// Fixed (format): the option by which the editor writes its bundle.
const BUNDLE_OPTION: &str = "--app-bundle";
/// Fixed (structure): the program of macOS that signs.
const SIGN_PROGRAM: &str = "/usr/bin/codesign";
/// Fixed (format): the identity of a signature made on this machine alone, without a certificate.
const NO_IDENTITY: &str = "-";

/// The bundle, once `create` ran.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    /// The bundle.
    pub bundle: PathBuf,
    /// Whether it was made now; else the program did not change since.
    pub changed: bool,
    /// How long it took to write it, sign it and check it; zero when it was there.
    pub took: Duration,
}

/// The folder the bundle is in, under `target_directory`.
pub fn folder(target_directory: &Path) -> PathBuf {
    target_directory.join(FOLDER)
}

/// Builds the program of the editor from `root` and the tool it puts in its bundle, in their profile
/// of delivery with `release`: the path of the editor. One after the other, each as it is built alone.
pub fn build(root: &Path, target_directory: &Path, release: bool) -> Result<PathBuf> {
    for package in PACKAGES {
        let mut command = cargo();
        command
            .current_dir(root)
            .args(["build", "--locked", "--package", package]);
        if release {
            command.arg("--release");
        }
        capture(&mut command)?;
    }
    let profile = if release { RELEASE } else { DEBUG };
    Ok(target_directory.join(profile).join(PROGRAM))
}

/// What tells that `program` changed: the fingerprint of its content. Built again to the same content, it
/// did not.
fn stamp_of(program: &Path) -> Result<String> {
    let content = fs::read(program).map_err(Error::io(action::READ, program))?;
    Ok(fingerprint(&content) + "\n")
}

/// The bundle in `folder`; none when there is none.
pub fn bundle_in(folder: &Path) -> Result<Option<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io(action::READ_DIRECTORY, folder)(error)),
    };
    for entry in entries {
        let path = entry
            .map_err(Error::io(action::READ_DIRECTORY, folder))?
            .path();
        if path.extension().is_some_and(|end| end == BUNDLE_EXTENSION) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// Makes the bundle of `program` in `folder`, signs it and checks it. Nothing when it is there, whole, and
/// the program did not change: the person is not asked again to allow it.
///
/// The bundle before is removed first: macOS ends a signed program whose file is written over.
pub fn create(program: &Path, folder: &Path) -> Result<Made> {
    let stamp = stamp_of(program)? + &stamp_of(&program.with_file_name(TOOL_NAME))?;
    let stamp_file = folder.join(STAMP);
    if let Some(bundle) = bundle_in(folder)?
        && fs::read_to_string(&stamp_file).is_ok_and(|kept| kept == stamp)
        && check(&bundle).is_ok()
    {
        return Ok(Made {
            bundle,
            changed: false,
            took: Duration::ZERO,
        });
    }
    let start = Instant::now();
    clear(folder)?;
    fs::create_dir_all(folder).map_err(Error::io(action::CREATE_DIRECTORY, folder))?;
    capture(Command::new(program).arg(BUNDLE_OPTION).arg(folder))?;
    let bundle = bundle_in(folder)?.ok_or_else(|| Error::Failed {
        message: format!("{} wrote no bundle", program.display()),
    })?;
    capture(
        Command::new(SIGN_PROGRAM)
            // The tool inside too: a bundle that holds a program not signed cannot be signed.
            .args(["--force", "--deep", "--sign", NO_IDENTITY])
            .arg(&bundle),
    )?;
    check(&bundle)?;
    // Written last: a bundle left half made is made again.
    fs::write(&stamp_file, stamp).map_err(Error::io(action::WRITE, &stamp_file))?;
    Ok(Made {
        bundle,
        changed: true,
        took: start.elapsed(),
    })
}

/// Checks the signature of `bundle`.
fn check(bundle: &Path) -> Result<()> {
    capture(Command::new(SIGN_PROGRAM).arg("--verify").arg(bundle)).map(|_| ())
}

/// Removes the folder of the bundle: whether there was one.
pub fn clear(folder: &Path) -> Result<bool> {
    match fs::remove_dir_all(folder) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(Error::io(action::REMOVE, folder)(error)),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::test_support::{TemporaryDirectory, executable_script};

    /// A program that writes its bundle as the editor does, itself inside with the tool beside it, and
    /// counts its runs.
    fn program(folder: &TemporaryDirectory) -> Result<PathBuf> {
        executable_script(folder, TOOL_NAME, "exit 0\n")?;
        executable_script(
            folder,
            "program",
            &format!(
                "[ \"$1\" = {BUNDLE_OPTION} ] || exit 1\n\
                 echo run >> '{runs}'\n\
                 mkdir -p \"$2/One.app/Contents/MacOS\"\n\
                 cp \"$0\" \"$2/One.app/Contents/MacOS/one\"\n\
                 cp \"$(dirname \"$0\")/{TOOL_NAME}\" \"$2/One.app/Contents/MacOS/{TOOL_NAME}\"\n\
                 cat > \"$2/One.app/Contents/Info.plist\" <<'P'\n\
                 <?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <plist version=\"1.0\"><dict>\n\
                 <key>CFBundleExecutable</key><string>one</string>\n\
                 <key>CFBundleIdentifier</key><string>test.one</string>\n\
                 </dict></plist>\nP\n",
                runs = folder.path().join("runs").display()
            ),
        )
    }

    /// Made and signed once, then only when the program changed or the bundle was touched; nothing beside
    /// its folder. The bundle is never opened. Faults posed: the stamp left out, the second call makes it
    /// again; the tool inside not signed, the bundle refused; the tool changed alone, the old one kept.
    #[test]
    fn the_bundle_is_signed_and_made_once() -> Result<()> {
        let kept = TemporaryDirectory::create("notification-bundle");
        let program = program(&kept)?;
        let target = kept.path().join("target");
        let folder = folder(&target);
        let runs = || kept.read("runs").map(|runs| runs.lines().count());

        let made = create(&program, &folder)?;
        assert!(made.changed);
        assert_eq!(made.bundle, folder.join("One.app"));
        assert!(made.bundle.join("Contents/_CodeSignature").is_dir());
        assert!(made.took > Duration::ZERO);
        // Built again to the same content.
        let text = kept.read("program")?;
        fs::write(&program, text).map_err(Error::io(action::WRITE, &program))?;
        let again = create(&program, &folder)?;
        assert_eq!((again.changed, again.took), (false, Duration::ZERO));
        assert_eq!(runs()?, 1);

        // A bundle whose signature no longer holds is made again.
        let list = made.bundle.join("Contents/Info.plist");
        fs::write(&list, "touched").map_err(Error::io(action::WRITE, &list))?;
        assert!(create(&program, &folder)?.changed);
        assert_eq!(runs()?, 2);

        // The program changed.
        let mut text = kept.read("program")?;
        text.push_str("# changed\n");
        fs::write(&program, text).map_err(Error::io(action::WRITE, &program))?;
        assert!(create(&program, &folder)?.changed);
        assert_eq!(runs()?, 3);

        // The tool changed alone.
        let tool = program.with_file_name(TOOL_NAME);
        fs::write(&tool, "#!/bin/sh\nexit 1\n").map_err(Error::io(action::WRITE, &tool))?;
        assert!(create(&program, &folder)?.changed);
        assert_eq!(runs()?, 4);
        Ok(())
    }

    /// The clear removes the bundle and its folder, and nothing beside it.
    #[test]
    fn dev_bundle_removed_by_clear() -> Result<()> {
        let kept = TemporaryDirectory::create("notification-bundle-clear");
        let program = program(&kept)?;
        let target = kept.path().join("target");
        let folder = folder(&target);
        create(&program, &folder)?;
        assert!(clear(&folder)?);
        assert!(!folder.exists() && target.exists());
        assert!(!clear(&folder)?, "nothing left to remove");
        Ok(())
    }

    /// A program that writes no bundle is said, and nothing is taken as made.
    #[test]
    fn a_program_without_a_bundle_is_said() -> Result<()> {
        let kept = TemporaryDirectory::create("notification-bundle-none");
        let program = executable_script(&kept, "program", "exit 0\n")?;
        executable_script(&kept, TOOL_NAME, "exit 0\n")?;
        let folder = folder(kept.path());
        assert!(create(&program, &folder).is_err());
        assert_eq!(bundle_in(&folder)?, None);
        Ok(())
    }
}
