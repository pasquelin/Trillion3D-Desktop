//! The readable path of an object (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md §3.8): `/Level/Props/Crate`, from the
//! root of its document, one segment per name, separated by `/`; `\/` and `\\` stand for a
//! `/` and a `\` inside a name. A path is computed on demand, never stored: renaming or moving
//! an object changes its path, never its identity. An object without a name is written by its
//! identity, the only text that names it.

use t3dd_base::BaseError;

/// What separates two segments.
const SEPARATOR: u8 = b'/';

/// What escapes a separator or itself inside a name.
const ESCAPE: u8 = b'\\';

/// Fixed (format): the bytes of an escaped separator or escape: the escape, then the byte it
/// escapes.
const ESCAPED_BYTES: usize = 2;

/// The form named by `base.text_invalid` when a path cannot be read.
const PATH_FORM: &str = "a path `/<name>/<name>…`: no empty segment, `\\/` and `\\\\` the only \
     escapes";

/// Writes `name` as a segment of a path: its separators and escapes escaped.
pub fn write_segment(name: &str, out: &mut String) {
    // Both marks are ASCII: a byte equal to one is that character, never inside another.
    let mut start = 0;
    for (at, byte) in name.bytes().enumerate() {
        if byte == SEPARATOR || byte == ESCAPE {
            out.push_str(name.get(start..at).unwrap_or_default());
            out.push(char::from(ESCAPE));
            start = at;
        }
    }
    out.push_str(name.get(start..).unwrap_or_default());
}

/// The segments of a path, as written (their escapes kept): what `segment_is` compares.
#[derive(Clone, Debug)]
pub struct PathSegments<'p> {
    rest: &'p str,
    done: bool,
    /// The count of segments, counted by the check.
    count: usize,
}

/// Cuts `path` into its segments; refused when it does not start with `/`, holds an empty
/// segment, or an escape of anything but `/` and `\`.
pub fn path_segments(path: &str) -> Result<PathSegments<'_>, BaseError> {
    let invalid = BaseError::TextInvalid {
        expected: PATH_FORM,
    };
    let rest = path.strip_prefix(char::from(SEPARATOR)).ok_or(invalid)?;
    let mut segments = PathSegments {
        rest,
        done: false,
        count: 0,
    };
    let mut check = segments.clone();
    while let Some(segment) = check.next_checked() {
        if segment?.is_empty() {
            return Err(invalid);
        }
        segments.count += 1;
    }
    Ok(segments)
}

impl<'p> PathSegments<'p> {
    /// The count of segments of the whole path, whatever was read of it: known from the
    /// check, never counted again.
    pub(crate) fn segment_count(&self) -> usize {
        self.count
    }

    /// The next segment, checked; the last one runs to the end of the path.
    fn next_checked(&mut self) -> Option<Result<&'p str, BaseError>> {
        if self.done {
            return None;
        }
        let bytes = self.rest.as_bytes();
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            match byte {
                ESCAPE => match bytes.get(at + 1) {
                    Some(&(SEPARATOR | ESCAPE)) => at += ESCAPED_BYTES,
                    _ => {
                        self.done = true;
                        return Some(Err(BaseError::TextInvalid {
                            expected: PATH_FORM,
                        }));
                    }
                },
                SEPARATOR => {
                    let (segment, rest) = self.rest.split_at(at);
                    self.rest = rest.get(1..).unwrap_or_default();
                    return Some(Ok(segment));
                }
                _ => at += 1,
            }
        }
        self.done = true;
        Some(Ok(self.rest))
    }
}

impl<'p> Iterator for PathSegments<'p> {
    type Item = &'p str;

    fn next(&mut self) -> Option<&'p str> {
        // A checked path: every segment reads.
        self.next_checked().and_then(Result::ok)
    }
}

/// Whether the segment `segment`, as written, names `name`.
pub fn segment_is(segment: &str, name: &str) -> bool {
    // Byte by byte: an escape is ASCII, never a byte of another character.
    let mut written = segment.bytes();
    let mut named = name.bytes();
    loop {
        let read = match written.next() {
            Some(ESCAPE) => written.next(),
            other => other,
        };
        match (read, named.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a == b => {}
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_cut_at_separators_not_escaped() -> Result<(), BaseError> {
        let segments: Vec<&str> = path_segments("/Level/A\\/B/C\\\\")?.collect();
        assert_eq!(segments, vec!["Level", "A\\/B", "C\\\\"]);
        assert!(segment_is("A\\/B", "A/B"));
        assert!(segment_is("C\\\\", "C\\"));
        assert!(!segment_is("A\\/B", "A/C"));
        let mut written = String::new();
        write_segment("A/B\\", &mut written);
        assert_eq!(written, "A\\/B\\\\");
        Ok(())
    }

    #[test]
    fn malformed_paths_are_refused() {
        for path in ["", "Level", "/", "//A", "/A//B", "/A/", "/A\\x", "/A\\"] {
            assert!(path_segments(path).is_err(), "{path:?}");
        }
    }
}
