//! A box of files of the system over a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`,
//! « Dossier de l'`unsafe` des boîtes de Windows »).
//!
//! The call holds its thread until the person answers: it is made on a thread of its own, never on the
//! one of the windows, and that thread enters the COM of the system for the box alone.

use core::ffi::c_void;
use core::marker::PhantomData;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
    IFileDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, Result};

use crate::BoxOwner;
use crate::box_thread::give_back;

/// What a person chooses in a box of files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileBoxKind {
    /// A file that exists.
    Open,
    /// Files that exist.
    OpenMany,
    /// The name and the place of a file to write; the system asks before one that exists is taken.
    Save,
    /// A folder.
    Folder,
}

/// What a box of files shows. An empty text leaves the words of the system.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileBox {
    /// What is chosen.
    pub kind: FileBoxKind,
    /// What the title bar says.
    pub title: String,
    /// The kinds of files listed, one at a time: its words, then its files, as `*.png;*.jpg`. Neither is
    /// empty.
    pub types: Vec<(String, String)>,
    /// The end given to a name written without one, without the point.
    pub extension: String,
    /// The folder shown first, as the system writes it; one that is not there is left out.
    pub folder: String,
    /// The name written first.
    pub name: String,
}

/// How a box of files ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileBoxEnd {
    /// The person chose these paths, whole.
    Chosen(Vec<PathBuf>),
    /// Closed without a choice.
    Closed,
    /// The system could not show it, or could not say what was chosen.
    Failed,
}

/// The COM of the system, entered by this thread until this drops.
struct Com {
    /// It leaves on the thread that entered.
    _here: PhantomData<*const ()>,
}

impl Com {
    fn enter() -> Result<Self> {
        // SAFETY: the pointer the call keeps for later versions is null, as it asks. Each entry that
        // succeeds, a second one of the same thread included, is left once, by the drop.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Self { _here: PhantomData })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: this thread entered, since the value is made by `enter` alone and does not leave its
        // thread. Every object of the box is made after it, and drops before it.
        unsafe { CoUninitialize() };
    }
}

/// The folder `path`, or the refusal of the system when it is not there.
fn folder_item(path: &str) -> Result<IShellItem> {
    let path = HSTRING::from(path);
    // SAFETY: the text ends with a zero and lives until the call returns, which keeps nothing of it. The
    // call gives an object of the kind asked, or an error.
    unsafe { SHCreateItemFromParsingName(&path, None) }
}

/// The whole path of `item`.
fn path_of(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: the object is alive, on the thread that made it; the text is ours once given.
    let text = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }?;
    // SAFETY: the system gave a text that ends with a zero, which nothing else writes or frees.
    let path = PathBuf::from(OsString::from_wide(unsafe { text.as_wide() }));
    // SAFETY: the text comes from the allocator of COM, is freed once, and is not read after.
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast::<c_void>())) };
    Ok(path)
}

/// The box `asked`, not shown.
fn made(asked: &FileBox) -> Result<IFileDialog> {
    let (class, more) = match asked.kind {
        FileBoxKind::Open => (&FileOpenDialog, FOS_FORCEFILESYSTEM),
        FileBoxKind::OpenMany => (&FileOpenDialog, FOS_FORCEFILESYSTEM | FOS_ALLOWMULTISELECT),
        FileBoxKind::Save => (&FileSaveDialog, FOS_FORCEFILESYSTEM),
        FileBoxKind::Folder => (&FileOpenDialog, FOS_FORCEFILESYSTEM | FOS_PICKFOLDERS),
    };
    // SAFETY: this thread is in COM (`show_file_box`); the class is one of the system, and the object
    // given is of the kind asked, or the call fails.
    let files: IFileDialog = unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) }?;
    // SAFETY: the object is alive, on the thread that made it; the call gives a number.
    let options = unsafe { files.GetOptions() }?;
    // SAFETY: the same; the call takes a number.
    unsafe { files.SetOptions(options | more) }?;
    if !asked.title.is_empty() {
        let title = HSTRING::from(&asked.title);
        // SAFETY: the same; the text ends with a zero and lives for the call, which copies it.
        unsafe { files.SetTitle(&title) }?;
    }
    if !asked.types.is_empty() {
        let texts: Vec<_> = asked
            .types
            .iter()
            .map(|(words, files)| (HSTRING::from(words), HSTRING::from(files)))
            .collect();
        let types: Vec<_> = texts
            .iter()
            .map(|(words, files)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(words.as_ptr()),
                pszSpec: PCWSTR(files.as_ptr()),
            })
            .collect();
        // SAFETY: the same; every text of the list ends with a zero and lives in `texts` until after the
        // call, which copies them.
        unsafe { files.SetFileTypes(&types) }?;
    }
    if !asked.extension.is_empty() {
        let extension = HSTRING::from(&asked.extension);
        // SAFETY: the same; the text ends with a zero and lives for the call, which copies it.
        unsafe { files.SetDefaultExtension(&extension) }?;
    }
    if !asked.name.is_empty() {
        let name = HSTRING::from(&asked.name);
        // SAFETY: the same.
        unsafe { files.SetFileName(&name) }?;
    }
    if !asked.folder.is_empty()
        && let Ok(folder) = folder_item(&asked.folder)
    {
        // SAFETY: both objects are alive, on the thread that made them; the box counts itself the folder
        // it keeps. One it does not take leaves the last folder of the person.
        let _taken = unsafe { files.SetFolder(&folder) };
    }
    Ok(files)
}

/// The paths chosen in `files`, which the person closed by a choice.
fn chosen_in(files: &IFileDialog, kind: FileBoxKind) -> Result<Vec<PathBuf>> {
    if kind != FileBoxKind::OpenMany {
        // SAFETY: the object is alive, on the thread that made it, and its box closed by a choice.
        let item = unsafe { files.GetResult() }?;
        return Ok(vec![path_of(&item)?]);
    }
    let files: IFileOpenDialog = files.cast()?;
    // SAFETY: the same.
    let items = unsafe { files.GetResults() }?;
    // SAFETY: the list is alive, on the thread that made it; the call gives a number.
    let count = unsafe { items.GetCount() }?;
    (0..count)
        .map(|at| {
            // SAFETY: the same; the system checks the place asked.
            let item = unsafe { items.GetItemAt(at) }?;
            path_of(&item)
        })
        .collect()
}

/// Shows the box `asked` over `owner` and holds the calling thread until it is closed, by the person or by
/// [`BoxThread::close_box`](crate::BoxThread::close_box), the question it may ask over itself included.
/// The window `owner` takes no key and no click meanwhile. It reads and writes no file.
pub fn show_file_box(owner: BoxOwner, asked: &FileBox) -> FileBoxEnd {
    let Ok(_com) = Com::enter() else {
        return FileBoxEnd::Failed;
    };
    let Ok(files) = made(asked) else {
        return FileBoxEnd::Failed;
    };
    // SAFETY: the object is alive, on the thread that made it. The system checks the number of the window,
    // which may be of another thread.
    let shown = unsafe { files.Show(Some(owner.hwnd())) };
    // As for an alert: one asked to close leaves its window held.
    give_back(owner);
    match shown {
        Ok(()) => chosen_in(&files, asked.kind).map_or(FileBoxEnd::Failed, FileBoxEnd::Chosen),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => FileBoxEnd::Closed,
        Err(_) => FileBoxEnd::Failed,
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Shell::FOS_NOCHANGEDIR;

    use super::*;

    /// Windows leaves the folder the program works in by default, which no act of a person shows: the
    /// options say it.
    #[test]
    fn every_box_takes_places_of_the_disk_and_leaves_the_folder_of_the_program() -> Result<()> {
        let _com = Com::enter()?;
        for (kind, own) in [
            (FileBoxKind::Open, None),
            (FileBoxKind::OpenMany, Some(FOS_ALLOWMULTISELECT)),
            (FileBoxKind::Save, None),
            (FileBoxKind::Folder, Some(FOS_PICKFOLDERS)),
        ] {
            let files = made(&FileBox {
                kind,
                title: String::new(),
                types: Vec::new(),
                extension: String::new(),
                folder: String::new(),
                name: String::new(),
            })?;
            // SAFETY: the object is alive, on the thread that made it; the call gives a number.
            let options = unsafe { files.GetOptions() }?;
            assert!(
                options.contains(FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR),
                "{kind:?}: {options:?}"
            );
            for one in [FOS_ALLOWMULTISELECT, FOS_PICKFOLDERS] {
                assert_eq!(
                    options.contains(one),
                    own == Some(one),
                    "{kind:?}: {options:?}"
                );
            }
        }
        Ok(())
    }
}
