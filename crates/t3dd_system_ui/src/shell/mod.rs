//! What the module does with the windows of the system, on the main thread.

pub(crate) mod header;
#[cfg(target_os = "macos")]
pub(crate) mod line;
pub(crate) mod menu;
