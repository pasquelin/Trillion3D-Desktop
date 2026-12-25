//! The headers whose buttons the interface draws: the line the loop of the windows calls ([`line`]),
//! and the thread that follows the desktop (`portal`).

pub(crate) mod line;
#[cfg(target_os = "linux")]
pub(crate) mod portal;
#[cfg(test)]
mod tests;
