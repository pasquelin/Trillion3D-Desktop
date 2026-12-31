//! The headers whose buttons the interface draws: the line the loop of the windows calls ([`line`]),
//! the thread that follows the desktop (`portal`),
//! and what the buttons of a system that draws its own in our header are asked by ([`caption`]).

pub(crate) mod caption;
pub(crate) mod line;
#[cfg(target_os = "linux")]
pub(crate) mod portal;
#[cfg(test)]
mod tests;
#[cfg(windows)]
pub(crate) mod win32;
