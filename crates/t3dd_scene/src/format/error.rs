//! The errors of the reading and the writing of a scene file, and where they lie.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode, StableId};

use crate::format::codes;
use crate::format::syntax::SHARD_COUNT_REASON;

/// Where something lies in a scene file: its line and its column, both from 1 (the column
/// in characters), and the object whose block holds it when it is known. The file itself is
/// named by the caller, which read it: the format reads bytes, never a path. In a document in
/// shards, the line is the one of the shard file, named by its rank: `save::shard_path` gives its
/// path.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SourceSpot {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, in characters.
    pub column: u32,
    /// The object whose block holds the spot.
    pub object: Option<StableId>,
    /// The rank of the shard file it lies in, from 0; `None` for the file of the document.
    pub shard: Option<u32>,
}

/// What made a text unreadable.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ParseProblem {
    /// The text is not TOML.
    Syntax,
    /// A conflict marker that a text merge left in the file (`<<<<<<<`): the merge is to be
    /// settled first.
    ConflictMarker,
    /// The same key, or the same table, given twice.
    Duplicate,
    /// A block that breaks the grammar of the format: what was expected.
    Grammar(&'static str),
}

impl ParseProblem {
    /// What went wrong, in a sentence.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Syntax => "the text is not valid TOML",
            Self::ConflictMarker => {
                "a conflict marker of a text merge is left in the file: settle the merge first"
            }
            Self::Duplicate => "a key or a table is given twice",
            Self::Grammar(expected) => expected,
        }
    }
}

/// What the writer cannot put in TOML.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unwritable {
    /// An empty optional value inside a list: TOML has no empty value.
    EmptyInList,
    /// A reference to an entity that no object of the document holds.
    EntityOutsideDocument,
    /// A component whose type is not a structure: a block of a file is a table of fields.
    NotAStructure,
    /// A count of shards that is not a power of two within the bounds of the format.
    ShardCount,
    /// Two blocks kept as they were read that would end one file, each with a text of several
    /// lines left open: the second would end the text of the first, and be lost in it.
    TextsLeftOpen {
        /// Where the block whose text would be ended was read.
        first: SourceSpot,
        /// Where the one that would end it was read.
        second: SourceSpot,
    },
}

impl Unwritable {
    /// What went wrong, in a sentence.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::EmptyInList => "an empty optional value inside a list has no TOML form",
            Self::EntityOutsideDocument => {
                "a reference to an entity that no object of the document holds"
            }
            Self::NotAStructure => "a component written to a file must be a structure",
            Self::ShardCount => SHARD_COUNT_REASON,
            Self::TextsLeftOpen { .. } => {
                "two unreadable blocks each leave a text open, and cannot be written in one file: close the text of one of them, or keep the shards"
            }
        }
    }
}

/// What the reading or the writing of a scene file refuses. Small and `Copy`: it never
/// allocates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SceneError {
    /// `scene.format_too_new`: the version read and the most recent the engine reads.
    FormatTooNew {
        /// The version of the file.
        read: u32,
        /// The version of the engine.
        engine: u32,
    },
    /// `scene.format_unknown`: no `format` key, or one that names no format of the engine.
    FormatUnknown(SourceSpot),
    /// `scene.parse_failed`.
    ParseFailed(SourceSpot, ParseProblem),
    /// `scene.type_version_too_new`.
    TypeVersionTooNew(SourceSpot),
    /// `scene.migration_missing`.
    MigrationMissing(SourceSpot),
    /// `scene.save_newer_than_game`: a game save, or one of its blocks, more recent than the
    /// game that opens it.
    SaveNewerThanGame {
        /// The version of the file or of the block.
        file: u32,
        /// The version of the game.
        game: u32,
        /// Where: the `format` key, or the block.
        spot: SourceSpot,
    },
    /// `scene.value_unwritable`.
    ValueUnwritable(Unwritable),
    /// `scene.file_too_large`.
    FileTooLarge,
}

impl HasErrorCode for SceneError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::FormatTooNew { .. } => codes::FORMAT_TOO_NEW,
            Self::FormatUnknown(_) => codes::FORMAT_UNKNOWN,
            Self::ParseFailed(..) => codes::PARSE_FAILED,
            Self::TypeVersionTooNew(_) => codes::TYPE_VERSION_TOO_NEW,
            Self::MigrationMissing(_) => codes::MIGRATION_MISSING,
            Self::SaveNewerThanGame { .. } => codes::SAVE_NEWER_THAN_GAME,
            Self::ValueUnwritable(_) => codes::VALUE_UNWRITABLE,
            Self::FileTooLarge => codes::FILE_TOO_LARGE,
        }
    }
}

impl SceneError {
    /// The error, in the shard file `shard`.
    #[cfg(feature = "engine")]
    pub(crate) fn in_shard(mut self, shard: u32) -> Self {
        match &mut self {
            Self::FormatUnknown(spot)
            | Self::ParseFailed(spot, _)
            | Self::TypeVersionTooNew(spot)
            | Self::MigrationMissing(spot)
            | Self::SaveNewerThanGame { spot, .. } => spot.shard = Some(shard),
            Self::FormatTooNew { .. } | Self::ValueUnwritable(_) | Self::FileTooLarge => {}
        }
        self
    }

    /// Where the error lies, when it lies somewhere in a file.
    pub const fn spot(&self) -> Option<SourceSpot> {
        match self {
            Self::FormatUnknown(spot)
            | Self::ParseFailed(spot, _)
            | Self::TypeVersionTooNew(spot)
            | Self::MigrationMissing(spot)
            | Self::SaveNewerThanGame { spot, .. } => Some(*spot),
            Self::FormatTooNew { .. } | Self::ValueUnwritable(_) | Self::FileTooLarge => None,
        }
    }
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        t3dd_base::write_code_head(f, self.code())?;
        match self {
            Self::FormatTooNew { read, engine } => write!(
                f,
                "the file is of version {read} of its format, the engine reads up to version {engine}"
            )?,
            Self::FormatUnknown(_) => {
                f.write_str("the header has no `format` key that names a format of the engine")?
            }
            Self::ParseFailed(_, problem) => f.write_str(problem.reason())?,
            Self::TypeVersionTooNew(_) => f.write_str("the block is more recent than the code")?,
            Self::MigrationMissing(_) => {
                f.write_str("no declared step brings the block to the version of the code")?;
            }
            Self::SaveNewerThanGame { file, game, .. } => write!(
                f,
                "the save is of version {file}, more recent than the game, of version {game}"
            )?,
            Self::ValueUnwritable(what) => {
                f.write_str(what.reason())?;
                if let Unwritable::TextsLeftOpen { first, second } = what {
                    write_spot(f, *first)?;
                    write_spot(f, *second)?;
                }
            }
            Self::FileTooLarge => {
                f.write_str("the file is larger than 4 GiB: cut the scene into shards")?;
            }
        }
        if let Some(spot) = self.spot() {
            write_spot(f, spot)?;
        }
        Ok(())
    }
}

/// Writes ` (shard <rank>, line <line>, column <column>)`, the shard when it lies in one.
fn write_spot(f: &mut fmt::Formatter<'_>, spot: SourceSpot) -> fmt::Result {
    f.write_str(" (")?;
    if let Some(shard) = spot.shard {
        write!(f, "shard {shard}, ")?;
    }
    write!(f, "line {}, column {})", spot.line, spot.column)
}

impl std::error::Error for SceneError {}
