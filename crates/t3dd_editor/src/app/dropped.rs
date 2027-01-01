//! What a person drops on a window of the editor opens as by the menu: the folder of a project as File ›
//! Open Project, a scene as File › Open File. What it is is read off the images.

use std::path::{Path, PathBuf};

use super::*;

/// Fixed (structure): the name of the thread that reads what was dropped.
const DROP_READER: &str = "drop-reader";

/// What a path dropped opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opens {
    /// A folder: the project in it.
    Project,
    /// The file of a scene.
    Scene,
    /// Nothing the editor opens.
    Nothing,
}

/// What `path` opens, read on the disk.
fn opens(path: &Path) -> Opens {
    if path.is_dir() {
        Opens::Project
    } else if crate::scene_file::is_scene(path) {
        Opens::Scene
    } else {
        Opens::Nothing
    }
}

/// What was dropped, until what it is is known.
#[derive(Default)]
pub(super) struct Dropped {
    reading: Option<(Receiver<Opens>, PathBuf)>,
}

impl Running {
    /// `path` was dropped on a window: read, then opened at a next turn ([`Self::follow_dropped`]). One
    /// at a time: of several dropped together, the others are said not opened.
    pub(super) fn drop_file(&mut self, path: &Path) {
        if self.dropped.reading.is_some() {
            self.say_not_opened(Label::DropOneAtATime, path);
            return;
        }
        let proxy = self.proxy.clone();
        let wake = move || {
            proxy.send(Wake::DropRead);
        };
        let held = path.to_path_buf();
        let read = held.clone();
        match crate::answering::start(DROP_READER, wake, move || opens(&read)) {
            Ok(answered) => self.dropped.reading = Some((answered, held)),
            Err(error) => self.log_scene_refused(Label::MenuOpenFile, &error.to_string()),
        }
    }

    /// Opens what was dropped, once what it is is read: as the menu opens it, its questions comprised.
    pub(super) fn follow_dropped(&mut self) {
        let Some((answer, path)) = crate::answering::taken(&mut self.dropped.reading) else {
            return;
        };
        self.woken = true;
        match answer.unwrap_or(Opens::Nothing) {
            Opens::Scene => self.open_file(path),
            Opens::Project => match path.to_str() {
                Some(folder) => self.open_another(folder.to_owned(), Source::Mouse),
                None => self.log_project_refused(&path.display().to_string()),
            },
            Opens::Nothing => self.say_not_opened(Label::DropOpensNothing, &path),
        }
    }

    /// Says in the log, by `why`, that `path` is not opened.
    fn say_not_opened(&mut self, why: Label, path: &Path) {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let why = labels::filled(why.text(self.language), &[&name.to_string_lossy()]);
        self.log_scene_refused(Label::MenuOpenFile, &why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder dropped opens as a project, whatever its name; a file, only when it is a scene. Fault
    /// posed: the name read before the disk → a folder named as a scene is read as a file.
    #[test]
    fn a_folder_dropped_is_a_project_and_a_file_a_scene_or_nothing() {
        let host = crate::test_kit::HostTestFolder::new(None);
        let folder = host.project();
        let named = folder.join("Castle.scene.toml");
        std::fs::create_dir_all(&named).expect("a folder named as a scene");
        let (scene, image) = (folder.join("Hall.scene.toml"), folder.join("Wall.png"));
        std::fs::write(&scene, "").expect("a scene");
        std::fs::write(&image, "").expect("an image");
        assert_eq!(opens(&folder), Opens::Project);
        assert_eq!(opens(&named), Opens::Project);
        assert_eq!(opens(&scene), Opens::Scene);
        assert_eq!(opens(&image), Opens::Nothing);
        assert_eq!(opens(&folder.join("Gone")), Opens::Nothing);
    }
}
