//! A box of files of Windows made of its request, and its end read.

use std::path::Path;
use std::sync::Arc;

use t3dd_win32_bridge::{FileBox, FileBoxEnd, FileBoxKind, show_file_box};

use super::system_words::{folder_name, types_of};
use crate::asked::AnswerOrigin;
use crate::file_dialog::{FileDialogKind, FileDialogRequest};
use crate::settings::OsDialogSettings;
use crate::shell::win32::{Shows, Win32Box};

impl Win32Box for FileDialogRequest {
    fn shows(&self, _: &OsDialogSettings, _: &Arc<str>) -> Option<Shows<Self>> {
        let kind = match self.kind {
            FileDialogKind::Open if self.many => FileBoxKind::OpenMany,
            FileDialogKind::Open => FileBoxKind::Open,
            FileDialogKind::Save => FileBoxKind::Save,
            FileDialogKind::Folder => FileBoxKind::Folder,
        };
        // The one of the first filter, which the system changes with the filter the person takes.
        let first = self.filters.first().filter(|_| kind == FileBoxKind::Save);
        let extension = first.and_then(|filter| filter.extensions.first());
        let folder = self.start_dir.as_deref().and_then(Path::to_str);
        let asked = FileBox {
            kind,
            title: self.title.clone(),
            types: types_of(&self.filters),
            extension: extension.cloned().unwrap_or_default(),
            folder: folder.map(folder_name).unwrap_or_default(),
            name: self.name.clone(),
        };
        Some(Box::new(move |owner| match show_file_box(owner, &asked) {
            FileBoxEnd::Chosen(paths) => (Some(Ok(paths)), AnswerOrigin::Person),
            FileBoxEnd::Closed => (None, AnswerOrigin::Person),
            FileBoxEnd::Failed => (None, AnswerOrigin::System),
        }))
    }
}
