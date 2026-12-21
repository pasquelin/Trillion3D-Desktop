//! The three classes of documents that share the grammar of a scene, and the version of
//! their format: `t3dd.scene.v1` (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4), `t3dd.cell_delta.v1` (the
//! changes of a cell of a world, §3.22.1) and `t3dd.save.v1` (a game save, §3.22.6).

use t3dd_base::read_unsigned_decimal;

use crate::format::syntax::scalars::write_i64;

/// Fixed (format): the version of each format this engine reads and writes: the first. A
/// version past it is refused (`scene.format_too_new`); the steps that bring an older one up
/// will live beside it.
const FIRST_VERSION: u32 = 1;

/// The prefix of every format of the engine.
const PREFIX: &str = "t3dd.";

/// What separates the name of a format from its version.
const VERSION_MARK: &str = ".v";

/// The class of a document.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DocumentClass {
    /// A scene: what an author edits and a game loads.
    Scene,
    /// The changes of the content of one cell of a world, against its cooked base.
    CellDelta,
    /// A game save: the saved fields of the authority, refused when newer than the game.
    Save,
}

impl DocumentClass {
    /// Fixed (structure): every class, the three kinds of document of the format.
    pub const ALL: [Self; 3] = [Self::Scene, Self::CellDelta, Self::Save];

    /// The name of the format, without its version: `scene`, `cell_delta`, `save`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Scene => "scene",
            Self::CellDelta => "cell_delta",
            Self::Save => "save",
        }
    }

    /// The version of the format this engine reads and writes.
    pub const fn current_version(self) -> u32 {
        match self {
            Self::Scene | Self::CellDelta | Self::Save => FIRST_VERSION,
        }
    }
}

/// The format of a document: its class and its version, as the `format` key writes them
/// (`t3dd.scene.v1`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DocumentFormat {
    /// The class.
    pub class: DocumentClass,
    /// The version.
    pub version: u32,
}

impl DocumentFormat {
    /// The current format of `class`.
    pub const fn current(class: DocumentClass) -> Self {
        Self {
            class,
            version: class.current_version(),
        }
    }

    /// Reads the text of a `format` key; `None` for a text that names no format of the
    /// engine.
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix(PREFIX)?;
        let (name, version) = rest.rsplit_once(VERSION_MARK)?;
        let class = DocumentClass::ALL
            .into_iter()
            .find(|class| class.name() == name)?;
        let version = u32::try_from(read_unsigned_decimal(version)?).ok()?;
        (version > 0).then_some(Self { class, version })
    }

    /// Writes the text of the format.
    pub fn write_text(self, out: &mut String) {
        out.push_str(PREFIX);
        out.push_str(self.class.name());
        out.push_str(VERSION_MARK);
        write_i64(i64::from(self.version), out);
    }

    /// Whether this engine is too old for the format.
    pub fn is_too_new(self) -> bool {
        self.version > self.class.current_version()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_read_and_write_their_text() {
        for class in DocumentClass::ALL {
            let format = DocumentFormat::current(class);
            let mut text = String::new();
            format.write_text(&mut text);
            assert_eq!(DocumentFormat::parse(&text), Some(format));
        }
        assert_eq!(
            DocumentFormat::parse("t3dd.scene.v2"),
            Some(DocumentFormat {
                class: DocumentClass::Scene,
                version: 2
            })
        );
        assert!(DocumentFormat::parse("t3dd.settings.v1").is_none());
        assert!(DocumentFormat::parse("t3dd.scene.v0").is_none());
        assert!(DocumentFormat::parse("scene.v1").is_none());
    }
}
