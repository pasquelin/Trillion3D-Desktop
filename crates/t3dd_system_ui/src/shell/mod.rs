//! What the module does with the windows of the system, on the main thread.

pub(crate) mod alert;
#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(target_os = "macos")]
pub(crate) mod bundle;
pub(crate) mod file_dialog;
pub(crate) mod header;
#[cfg(target_os = "macos")]
pub(crate) mod line;
pub(crate) mod sheet;
