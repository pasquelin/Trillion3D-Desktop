//! A bound on the new names one source puts in the table of names, which lets none go.

use crate::names::{NameError, NameId, find_name, intern};

/// The new names a source may still put in the table of names of the process: a source whose
/// names come without end (the tracks a command opens, the stages a module adds) never fills it.
/// A name the process knows already is given without counting. Each source holds its own, from
/// its own setting.
///
/// One owner at a time (`&mut`). A text another thread interns while `name` runs may count as
/// new here: the source then gives fewer new names than its bound, never more.
#[derive(Debug)]
pub struct NewNames {
    left: u32,
}

/// Why `NewNames::name` gave no name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewNameError {
    /// The text is new, and the source gave every new name it may.
    NoneLeft,
    /// The table of names refused the text; nothing was counted.
    Refused(NameError),
}

impl NewNames {
    /// A source that gives `limit` new names at most.
    pub const fn at_most(limit: u32) -> Self {
        Self { left: limit }
    }

    /// The name of `text`: the one it has, or a new one while some are left. Past them the text
    /// is not interned. Takes the locks of `find_name` and `intern`: never in a frame.
    pub fn name(&mut self, text: &str) -> Result<NameId, NewNameError> {
        if let Some(known) = find_name(text) {
            return Ok(known);
        }
        let left = self.left.checked_sub(1).ok_or(NewNameError::NoneLeft)?;
        let name = intern(text).map_err(NewNameError::Refused)?;
        self.left = left;
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::{NewNameError, NewNames};
    use crate::names::{NameError, find_name, intern};
    use crate::settings::DEFAULT_NAME_MAX_BYTES;

    #[test]
    fn a_new_name_past_the_bound_is_never_interned() -> Result<(), NewNameError> {
        let mut names = NewNames::at_most(2);
        let first = names.name("test.new_names.first")?;
        assert_eq!(find_name("test.new_names.first"), Some(first));
        names.name("test.new_names.second")?;
        for _ in 0..2 {
            assert_eq!(
                names.name("test.new_names.past"),
                Err(NewNameError::NoneLeft)
            );
        }
        assert_eq!(find_name("test.new_names.past"), None);
        Ok(())
    }

    #[test]
    fn a_known_name_is_given_without_counting() -> Result<(), NewNameError> {
        let known = intern("test.new_names.known").map_err(NewNameError::Refused)?;
        let mut names = NewNames::at_most(1);
        assert_eq!(names.name("test.new_names.known"), Ok(known));
        let new = names.name("test.new_names.one")?;
        // None left: both are known now.
        assert_eq!(names.name("test.new_names.known"), Ok(known));
        assert_eq!(names.name("test.new_names.one"), Ok(new));
        Ok(())
    }

    #[test]
    fn a_text_the_table_refuses_counts_for_nothing() -> Result<(), NewNameError> {
        let too_long = "n".repeat(DEFAULT_NAME_MAX_BYTES as usize + 1);
        let mut names = NewNames::at_most(1);
        assert_eq!(
            names.name(&too_long),
            Err(NewNameError::Refused(NameError::TooLong {
                bytes: too_long.len(),
                max_bytes: DEFAULT_NAME_MAX_BYTES,
            }))
        );
        names.name("test.new_names.after_a_refusal")?;
        Ok(())
    }
}
