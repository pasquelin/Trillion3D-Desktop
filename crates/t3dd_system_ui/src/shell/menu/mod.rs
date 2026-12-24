//! The menus of the system on the main thread: what follows the tables asked (`line`), and the calls
//! of AppKit (`appkit`).

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
pub(crate) mod line;
#[cfg(test)]
mod tests;
