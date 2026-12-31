//! The headers drawn by the interface: the following of the buttons of the system
//! ([`system_buttons`]), the line the loop of the windows calls ([`line`]), and the calls of AppKit
//! (`appkit`).

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
pub(crate) mod line;
pub(crate) mod system_buttons;
#[cfg(test)]
mod tests;
