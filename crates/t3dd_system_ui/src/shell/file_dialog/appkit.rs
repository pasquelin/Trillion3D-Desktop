//! A box of files made of its request by AppKit, and its end read. Main thread only, no `unsafe`.
//!
//! AppKit draws the box in a process of its own, and gives this one the right to the files the person
//! chose.

use std::path::{Path, PathBuf};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSModalResponse, NSModalResponseCancel, NSModalResponseOK, NSOpenPanel, NSSavePanel,
};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_uniform_type_identifiers::UTType;
use t3dd_metal_bridge::{SheetEnded, SystemBox};

use crate::asked::AnswerOrigin;
use crate::file_dialog::{FileDialogKind, FileDialogRequest, FileFilter};
use crate::shell::appkit::AppKitBox;
use crate::shell::sheet::Chosen;

/// The types of the files `filters` let choose. AppKit makes one for an end it does not know.
fn types_of(filters: &[FileFilter]) -> Vec<Retained<UTType>> {
    filters
        .iter()
        .flat_map(|filter| &filter.extensions)
        .filter_map(|end| UTType::typeWithFilenameExtension(&NSString::from_str(end)))
        .collect()
}

/// The box of the system `dialog` asks, not shown.
pub(crate) fn made(dialog: &FileDialogRequest, main: MainThreadMarker) -> Retained<NSSavePanel> {
    let panel = match dialog.kind {
        FileDialogKind::Save => NSSavePanel::savePanel(main),
        FileDialogKind::Open | FileDialogKind::Folder => {
            let folder = dialog.kind == FileDialogKind::Folder;
            let panel = NSOpenPanel::openPanel(main);
            panel.setCanChooseFiles(!folder);
            panel.setCanChooseDirectories(folder);
            panel.setAllowsMultipleSelection(dialog.many);
            panel.into_super()
        }
    };
    // A folder to make a project in, or to save to, may not exist yet.
    panel.setCanCreateDirectories(dialog.kind != FileDialogKind::Open);
    if !dialog.title.is_empty() {
        let title = NSString::from_str(&dialog.title);
        panel.setTitle(Some(&title));
        // A sheet has no title bar: its words are the message.
        panel.setMessage(Some(&title));
    }
    let types = types_of(&dialog.filters);
    if !types.is_empty() {
        panel.setAllowedContentTypes(&NSArray::from_retained_slice(&types));
    }
    if let Some(folder) = dialog.start_dir.as_deref().and_then(Path::to_str) {
        let folder = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(folder), true);
        panel.setDirectoryURL(Some(&folder));
    }
    if !dialog.name.is_empty() {
        panel.setNameFieldStringValue(&NSString::from_str(&dialog.name));
    }
    panel
}

/// The paths chosen in `panel`, whole.
fn chosen_in(panel: &NSSavePanel) -> Vec<PathBuf> {
    let path = |url: &NSURL| url.path().map(|path| PathBuf::from(path.to_string()));
    match panel.downcast_ref::<NSOpenPanel>() {
        Some(open) => open
            .URLs()
            .to_vec()
            .iter()
            .filter_map(|url| path(url))
            .collect(),
        None => panel.URL().and_then(|url| path(&url)).into_iter().collect(),
    }
}

/// Who ended a box with `code`: its two buttons are of the person, any other end is of the system.
fn origin_of(code: NSModalResponse) -> AnswerOrigin {
    if code == NSModalResponseOK || code == NSModalResponseCancel {
        AnswerOrigin::Person
    } else {
        AnswerOrigin::System
    }
}

impl AppKitBox for FileDialogRequest {
    fn made_for(&self, main: MainThreadMarker, chosen: Chosen<Self>) -> (SystemBox, SheetEnded) {
        let panel = made(self, main);
        // AppKit lets the block go once it is called, and the box it holds with it.
        let read = panel.clone();
        let ended = Box::new(move |code| {
            let choice = (code == NSModalResponseOK).then(|| Ok(chosen_in(&read)));
            chosen(choice, origin_of(code));
        });
        (SystemBox::Files(panel), ended)
    }
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::{NSModalResponseAbort, NSModalResponseStop};

    use super::*;

    /// A box the system takes away is never said given up by the person.
    #[test]
    fn a_box_of_files_taken_away_is_said_ended_by_the_system() {
        for code in [NSModalResponseOK, NSModalResponseCancel] {
            assert_eq!(origin_of(code), AnswerOrigin::Person, "{code}");
        }
        for code in [NSModalResponseAbort, NSModalResponseStop] {
            assert_eq!(origin_of(code), AnswerOrigin::System, "{code}");
        }
    }
}
