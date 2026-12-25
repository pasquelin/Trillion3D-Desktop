//! The menus of the system on the main thread: what follows the tables asked (`line`), the menus made of
//! them (`made`), and the calls of each system: AppKit (`appkit`), and Windows (`win32`, with the
//! `door` that closes its menu from another thread).

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(any(windows, test))]
pub(crate) mod door;
pub(crate) mod line;
#[cfg(any(target_os = "macos", windows))]
pub(crate) mod made;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub(crate) mod win32;
