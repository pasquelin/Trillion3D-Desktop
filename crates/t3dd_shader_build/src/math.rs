//! How the compilers reckon the real numbers of an entry point, as its manifest asks: read whole by
//! the build, and alone by the seal of the test shaders, which compiles a source without its recipe.

#[cfg(feature = "signing")]
use std::path::Path;

#[cfg(feature = "signing")]
use toml_edit::{Document, Item, TableLike, Value};

#[cfg(feature = "signing")]
use crate::BuildError;
#[cfg(feature = "signing")]
use crate::codes::MANIFEST_INVALID;

/// Fixed (structure): the manifest of the shaders of a folder.
pub const MANIFEST_FILE: &str = "manifest.toml";

/// How the compiler reckons the real numbers of an entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MathMode {
    /// It may order the operations otherwise and take every number for a finite one.
    #[default]
    Fast,
    /// Each operation as it is written, in its order: what a difference of two large numbers
    /// asks. The word `precise` of a source does not say it: the compiler of Metal reads the mode
    /// of the whole library alone.
    Precise,
}

/// The words of a manifest, each with its mode.
pub(crate) const MATH_MODES: &[(&str, MathMode)] =
    &[("fast", MathMode::Fast), ("precise", MathMode::Precise)];

impl MathMode {
    /// The options of `slangc`: it hands the mode on to the compiler of Metal it launches, and
    /// marks each operation of a module of SPIR-V. The fast mode is what it does unasked.
    pub const fn slangc_args(self) -> &'static [&'static str] {
        match self {
            Self::Fast => &[],
            Self::Precise => &["-fp-mode", "precise"],
        }
    }

    /// The mode the source of the file `source` is compiled with outside its recipes, whole: that
    /// the manifest beside it asks of its entry points. One precise makes the source precise; no
    /// manifest, or none of its entry points: the fast mode.
    ///
    /// # Errors
    ///
    /// `shader_build.manifest_invalid` for a manifest that does not read, or another word.
    #[cfg(feature = "signing")]
    pub fn asked_beside(source: &Path) -> Result<Self, BuildError> {
        let file = source.with_file_name(MANIFEST_FILE);
        let shown = file.display().to_string();
        let refuse = |what: String| BuildError::new(MANIFEST_INVALID, what).at(shown.clone(), 0);
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::Fast),
            Err(error) => return Err(refuse(error.to_string())),
        };
        let document = Document::parse(text).map_err(|error| refuse(error.to_string()))?;
        let name = source.file_name().and_then(|name| name.to_str());
        let entries = document
            .get("recipe")
            .into_iter()
            .flat_map(tables)
            .filter_map(|recipe| recipe.get("entries"))
            .flat_map(tables)
            .filter(|entry| entry.get("source").and_then(Item::as_str) == name);
        let mut asked = Self::Fast;
        for entry in entries {
            let Some(word) = entry.get("math") else {
                continue;
            };
            let mode = MATH_MODES
                .iter()
                .find(|(known, _)| word.as_str() == Some(known))
                .ok_or_else(|| refuse(format!("`math` is `fast` or `precise`, not {word}")))?;
            if mode.1 == Self::Precise {
                asked = Self::Precise;
            }
        }
        Ok(asked)
    }
}

/// The tables of `item`, `[[item]]` or a list of tables in line, as the build reads both.
#[cfg(feature = "signing")]
fn tables(item: &Item) -> Vec<&dyn TableLike> {
    if let Some(tables) = item.as_array_of_tables() {
        return tables
            .iter()
            .map(|table| -> &dyn TableLike { table })
            .collect();
    }
    let values = item.as_array().into_iter().flatten();
    values
        .filter_map(Value::as_inline_table)
        .map(|table| -> &dyn TableLike { table })
        .collect()
}
