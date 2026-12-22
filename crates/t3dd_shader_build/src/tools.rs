//! The programs the build launches: where each is, and what it is
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`
//! §3.11). The identity of one is the hash of its file and what it says of its version: it is in
//! the key of every job it takes part in, so that a new compiler compiles again.

use std::path::{Path, PathBuf};

use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_shader_package::format::PackageApi;

use crate::BuildError;
use crate::closure::{hash_bytes, hash_text};
use crate::codes::TOOL_MISSING;
use crate::request::ToolPaths;

/// A program of the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Tool {
    /// The compiler of Slang.
    Slangc,
    /// The validation of SPIR-V.
    SpirvVal,
    /// From SPIR-V to a text of Metal.
    SpirvCross,
    /// `xcrun`, which launches the compiler and the archiver of Metal.
    Metal,
}

impl Tool {
    /// Fixed (structure): every tool.
    pub(crate) const ALL: [Self; 4] = [Self::Slangc, Self::SpirvVal, Self::SpirvCross, Self::Metal];

    /// Its program in the path of the system.
    pub(crate) const fn program(self) -> &'static str {
        match self {
            Self::Slangc => "slangc",
            Self::SpirvVal => "spirv-val",
            Self::SpirvCross => "spirv-cross",
            Self::Metal => "xcrun",
        }
    }

    /// The one API whose chain takes it; `None` for the compiler every API takes.
    pub(crate) const fn api(self) -> Option<PackageApi> {
        match self {
            Self::Slangc => None,
            Self::SpirvVal => Some(PackageApi::Vulkan),
            Self::SpirvCross | Self::Metal => Some(PackageApi::Metal),
        }
    }

    /// The setting that names it.
    pub(crate) const fn setting(self) -> &'static str {
        match self {
            Self::Slangc => "shader_build.tools.slangc",
            Self::SpirvVal => "shader_build.tools.spirv_val",
            Self::SpirvCross => "shader_build.tools.spirv_cross",
            Self::Metal => "shader_build.tools.metal",
        }
    }

    /// The arguments that make it say its version.
    pub(crate) const fn version_args(self) -> &'static [&'static str] {
        match self {
            Self::Slangc => &["-v"],
            Self::SpirvVal => &["--version"],
            Self::SpirvCross => &["--revision"],
            Self::Metal => &["metal", "--version"],
        }
    }

    fn value(self, paths: &ToolPaths) -> &str {
        match self {
            Self::Slangc => &paths.slangc,
            Self::SpirvVal => &paths.spirv_val,
            Self::SpirvCross => &paths.spirv_cross,
            Self::Metal => &paths.metal,
        }
    }

    /// Its file: the setting, read from `root` when it is relative; then, for `slangc` alone, the
    /// variable; then the path of the system.
    ///
    /// # Errors
    ///
    /// `shader_build.tool_missing`, naming the setting, when nothing is there.
    pub(crate) fn find(self, root: &Path, paths: &ToolPaths) -> Result<PathBuf, BuildError> {
        // Only `slangc` has a variable of its own: every other tool shares the rest of the search.
        let named = self.value(paths);
        let found = if self == Self::Slangc {
            crate::signing::find_slangc(
                root,
                (named, self.setting()),
                paths.slangc_variable.as_deref(),
                paths.search.as_deref(),
            )
            .map_err(|error| BuildError::new(TOOL_MISSING, error.to_string()))?
        } else if named.is_empty() {
            paths
                .search
                .as_deref()
                .and_then(|search| crate::signing::first_on_path(search, self.program()))
        } else {
            Some(root.join(named)).filter(|path| path.is_file())
        };
        found.ok_or_else(|| {
            BuildError::new(
                TOOL_MISSING,
                format!(
                    "`{}` is not found: install it, or name it with `{}`",
                    self.program(),
                    self.setting()
                ),
            )
        })
    }
}

/// What is said of a program stopped after `waited_ms`, past the deadline the setting `setting`
/// gives.
pub(crate) fn past_deadline(waited_ms: u64, setting: &str) -> String {
    format!("stopped after {waited_ms} ms, the deadline of `{setting}`")
}

/// What is said of `program`, asked its version and silent, for the reason `what`.
pub(crate) fn without_version(program: &str, what: &str) -> String {
    format!("`{program}` does not say its version: {what}")
}

/// What a program of the chain says of its version, in `out` or, when that says nothing, in `err`,
/// its two streams.
pub(crate) fn version_said<'t>(out: &'t str, err: &'t str) -> Option<&'t str> {
    crate::signing::slangc_version_of(out).or_else(|| crate::signing::slangc_version_of(err))
}

/// A program found, its version read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownTool {
    /// Its file.
    pub(crate) path: PathBuf,
    /// What it says of its version, its first line.
    pub(crate) version: String,
    /// Its identity.
    pub(crate) identity: ContentHash,
}

impl KnownTool {
    /// The tool `tool` of the file `path`, which wrote `out` and `err` when asked its version.
    ///
    /// # Errors
    ///
    /// `shader_build.tool_missing` when its file does not read or it said nothing.
    pub(crate) fn new(tool: Tool, path: PathBuf, out: &str, err: &str) -> Result<Self, BuildError> {
        let missing = |why: String| {
            BuildError::new(
                TOOL_MISSING,
                format!("`{}` ({}) {why}", tool.program(), path.display()),
            )
        };
        let version = version_said(out, err)
            .ok_or_else(|| missing("says no version".to_owned()))?
            .to_owned();
        let file =
            std::fs::read(&path).map_err(|error| missing(format!("does not read: {error}")))?;
        let mut hasher = ContentHasher::new();
        hash_text(&mut hasher, tool.program());
        hash_bytes(&mut hasher, &file);
        // Everything it says: under `xcrun`, the compiler that answers is another file.
        hash_text(&mut hasher, out);
        hash_text(&mut hasher, err);
        Ok(Self {
            path,
            version,
            identity: hasher.finish(),
        })
    }
}
