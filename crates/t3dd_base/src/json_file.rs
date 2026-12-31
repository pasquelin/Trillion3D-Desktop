//! The extension of a file of JSON, written once for every crate that names one: the files of
//! settings of the player, the announcements of a host, the catalogues a tool keeps, the results
//! of the tooling.

/// Fixed (format): the extension of a file of JSON, as a path gives it, without its dot.
pub const JSON_EXTENSION_NAME: &str = "json";
/// Fixed (format): the extension of a file of JSON, its dot written: the end of its name.
pub const JSON_EXTENSION: &str = crate::joined_text!(".", JSON_EXTENSION_NAME);
