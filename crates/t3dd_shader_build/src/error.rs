//! What a build refuses.

use core::fmt;

use t3dd_base::ErrorCode;

/// A refusal of the build: its stable code, what it says, and the line of the source or of the
/// manifest it is about, when there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildError {
    /// Its code.
    code: ErrorCode,
    /// What it says.
    what: String,
    /// The file, and its line from 1; the line is 0 when the whole file is meant.
    place: Option<(String, u32)>,
}

impl BuildError {
    /// The refusal `code`, which says `what`.
    pub(crate) fn new(code: ErrorCode, what: impl Into<String>) -> Self {
        Self {
            code,
            what: what.into(),
            place: None,
        }
    }

    /// This refusal, about the line `line` of `file`.
    #[must_use]
    pub(crate) fn at(mut self, file: impl Into<String>, line: u32) -> Self {
        self.place = Some((file.into(), line));
        self
    }

    /// Its stable code.
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// The file it is about and its line, from 1 (0: the whole file).
    pub fn place(&self) -> Option<(&str, u32)> {
        self.place
            .as_ref()
            .map(|(file, line)| (file.as_str(), *line))
    }

    /// What it says, without its place.
    pub fn what(&self) -> &str {
        &self.what
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.place {
            Some((file, 0)) => write!(f, "{file}: {}", self.what),
            Some((file, line)) => write!(f, "{file}:{line}: {}", self.what),
            None => f.write_str(&self.what),
        }
    }
}

impl std::error::Error for BuildError {}
