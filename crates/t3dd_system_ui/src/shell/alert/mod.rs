//! The alerts of the system on the main thread.

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
pub(crate) mod line;
#[cfg(test)]
mod tests;
