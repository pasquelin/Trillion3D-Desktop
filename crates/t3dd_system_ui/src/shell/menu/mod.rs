//! The menus of the system on the main thread: what follows the tables asked (`line`), the menus made of
//! them (`made`), the keys that open that of the application (`keys`), and the calls of each system:
//! AppKit (`appkit`), and Windows (`win32`).

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
mod keys;
pub(crate) mod line;
#[cfg(any(target_os = "macos", windows))]
pub(crate) mod made;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub(crate) mod win32;
