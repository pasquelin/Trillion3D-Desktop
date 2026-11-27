//! The mark of a module a project takes, `only_in`, and the three outputs of a game it
//! decides between (docs/design/core.md §3.2).
//!
//! | Mark | Development | Output "test" | Output "production" |
//! |------|:-----------:|:-------------:|:-------------------:|
//! | `all` | present | present | present |
//! | `test` | present | present | absent |
//! | `development` | present | absent | absent |
//!
//! A marked module is an optional dependency of the game, turned on by one of the game's
//! two features: `t3dd-test` for `test`, `t3dd-development` for `development`. The
//! development feature implies the test feature; the production output turns on neither.

use core::fmt;

use t3dd_base::{EngineError, MessageTemplate};

use crate::codes;
use crate::error::{fail, text};

/// The feature of a game that every build for development turns on; it implies
/// [`TEST_FEATURE`].
pub const DEVELOPMENT_FEATURE: &str = "t3dd-development";

/// The feature of a game that the output "test" turns on alone; it also turns on the
/// explanations of the commands, through the entries that turn on the option
/// `descriptions` of each dependency that offers it.
pub const TEST_FEATURE: &str = "t3dd-test";

/// What a feature list writes to turn on an optional dependency without making a feature
/// of its name.
pub(crate) const DEPENDENCY_PREFIX: &str = "dep:";

/// The mark of a module a project takes: in which outputs of the game it stays.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum OnlyIn {
    /// In every output.
    All,
    /// In development and in the output "test"; absent from the output "production".
    Test,
    /// In development only.
    Development,
}

impl OnlyIn {
    /// Fixed (structure): every mark, widest first, each variant of the enumeration once.
    pub const ALL: [OnlyIn; 3] = [Self::All, Self::Test, Self::Development];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Test => "test",
            Self::Development => "development",
        }
    }

    /// Reads the text form.
    pub fn parse(text_form: &str) -> Result<Self, EngineError> {
        static TEMPLATE: MessageTemplate = MessageTemplate::checked(
            "unknown mark {mark}: expected \"all\", \"test\" or \"development\"",
            &["mark"],
            None,
            None,
        );
        Self::ALL
            .into_iter()
            .find(|mark| mark.as_str() == text_form)
            .ok_or_else(|| {
                fail(
                    codes::ONLY_IN_INVALID,
                    &TEMPLATE,
                    vec![("mark", text(format!("\"{text_form}\"")))],
                )
            })
    }

    /// The feature of the game that turns the module on; none for `all`, which is never
    /// optional.
    pub const fn feature(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Test => Some(TEST_FEATURE),
            Self::Development => Some(DEVELOPMENT_FEATURE),
        }
    }

    /// Whether a module of this mark is kept in at least every output a module of mark
    /// `other` is kept in.
    pub fn covers(self, other: OnlyIn) -> bool {
        self <= other
    }

    /// The wider of two marks.
    pub fn wider(self, other: OnlyIn) -> OnlyIn {
        self.min(other)
    }

    /// Whether a module of this mark is kept in `output`.
    pub const fn keeps(self, output: Output) -> bool {
        match (self, output) {
            (Self::All, _) | (Self::Test, Output::Development | Output::Test) => true,
            (Self::Development, Output::Development) => true,
            (Self::Test | Self::Development, _) => false,
        }
    }
}

impl fmt::Display for OnlyIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The output of a build of a game, given by the two features it is built with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Output {
    /// A build for development: `t3dd-development`, hence `t3dd-test`.
    Development,
    /// The output "test" of a shipped game: `t3dd-test` alone; the link to the tools is
    /// present and off at launch, the explanations of the commands are there through the
    /// entries of `t3dd-test` that turn on the option `descriptions` of each dependency that
    /// offers it, as its build mark reads in its graph.
    Test,
    /// The output "production": neither feature.
    Production,
}

impl Output {
    /// Fixed (structure): every output, in the order the generated list writes them, each
    /// variant of the enumeration once.
    pub const ALL: [Output; 3] = [Self::Development, Self::Test, Self::Production];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Production => "production",
        }
    }

    /// The output of a build whose game turns on `development` and `test`.
    pub const fn of_features(development: bool, test: bool) -> Self {
        if development {
            Self::Development
        } else if test {
            Self::Test
        } else {
            Self::Production
        }
    }
}

impl fmt::Display for Output {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_keep_their_outputs() {
        let kept = |mark: OnlyIn| -> Vec<&str> {
            Output::ALL
                .into_iter()
                .filter(|output| mark.keeps(*output))
                .map(Output::as_str)
                .collect()
        };
        assert_eq!(kept(OnlyIn::All), ["development", "test", "production"]);
        assert_eq!(kept(OnlyIn::Test), ["development", "test"]);
        assert_eq!(kept(OnlyIn::Development), ["development"]);
        assert!(OnlyIn::All.covers(OnlyIn::Test) && OnlyIn::Test.covers(OnlyIn::Test));
        assert!(!OnlyIn::Development.covers(OnlyIn::Test));
        assert_eq!(OnlyIn::Development.wider(OnlyIn::Test), OnlyIn::Test);
        assert_eq!(Output::of_features(true, true), Output::Development);
        assert_eq!(Output::of_features(false, true), Output::Test);
        assert_eq!(Output::of_features(false, false), Output::Production);
    }

    #[test]
    fn mark_texts_stable() {
        for mark in OnlyIn::ALL {
            assert_eq!(OnlyIn::parse(mark.as_str()), Ok(mark));
            assert_eq!(mark.to_string(), mark.as_str());
        }
        assert_eq!(
            OnlyIn::parse("shipped").map_err(|error| error.code),
            Err(codes::ONLY_IN_INVALID)
        );
        assert_eq!(OnlyIn::Test.feature(), Some(TEST_FEATURE));
        assert_eq!(OnlyIn::All.feature(), None);
    }
}
