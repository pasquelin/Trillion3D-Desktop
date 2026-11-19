//! What the tests that build an example of this crate share: reading, in the messages
//! Cargo prints for a build, where it put the executable.

use std::error::Error;
use std::path::PathBuf;

/// What marks, among the messages Cargo prints for a build, the one that reports a
/// compiled target, and in it the path of the executable. Fixed by the format of those
/// messages.
const ARTIFACT_MESSAGE: &str = r#""reason":"compiler-artifact""#;
const EXECUTABLE_FIELD: &str = r#""executable":""#;

/// Finds, in the messages Cargo printed for a build, where it put the executable of the
/// example `example`.
pub fn built_executable(messages: &str, example: &str) -> Result<PathBuf, Box<dyn Error>> {
    let target = format!(r#""name":"{example}""#);
    for message in messages.lines() {
        if !message.contains(ARTIFACT_MESSAGE) || !message.contains(&target) {
            continue;
        }
        if let Some((_, path)) = message.split_once(EXECUTABLE_FIELD) {
            return json_string(path).map(PathBuf::from);
        }
    }
    Err(format!("Cargo reported no executable for `{example}`:\n{messages}").into())
}

/// Reads a JSON string from just past its opening quote.
///
/// Only the escapes a path can need are read. Any other stops the test: a path read wrong
/// could be the path of another file.
pub fn json_string(text: &str) -> Result<String, Box<dyn Error>> {
    let mut value = String::new();
    let mut characters = text.chars();
    loop {
        match characters.next() {
            Some('"') => return Ok(value),
            Some('\\') => match characters.next() {
                Some(escaped @ ('"' | '\\' | '/')) => value.push(escaped),
                other => return Err(format!("escape {other:?} not read in `{text}`").into()),
            },
            Some(character) => value.push(character),
            None => return Err(format!("string without an end: `{text}`").into()),
        }
    }
}
