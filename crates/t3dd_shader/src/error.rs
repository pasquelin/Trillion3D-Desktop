//! The refusals of the module `shader`, each with its stable code (§9).

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_shader_package::PackageError;

/// The codes of the domain `shader` the module declares, besides those of the format of a
/// package (`t3dd_shader_package::codes`).
pub mod codes {
    t3dd_base::error_codes! {
        /// A recipe no loaded package declares, or of a package unloaded. What to do: list the
        /// recipes (`shader.recipe.list`) and load the package that declares it.
        pub UNKNOWN_RECIPE = "shader.unknown_recipe";
        /// A package no load gave, or already unloaded. What to do: list the packages
        /// (`shader.package.list`).
        pub UNKNOWN_PACKAGE = "shader.unknown_package";
        /// A pipeline a compiled shape holds that the module did not give. What to do: ask every
        /// pipeline of a pass from the module (`ShaderSystem::request`).
        pub UNKNOWN_PIPELINE = "shader.unknown_pipeline";
        /// A shared structure whose layout in the package differs from the one compiled in the
        /// game: the package is refused at its loading, never at a draw. What to do: generate
        /// the structures again and prepare the package again (`shader_build.run`).
        pub LAYOUT_MISMATCH = "shader.layout_mismatch";
        /// A package whose pipelines still have owners. What to do: release them first, then
        /// unload it.
        pub PACKAGE_IN_USE = "shader.package_in_use";
        /// The layer refused the seal of a package, or a recipe names a format, a stage or an
        /// artifact the engine does not read. Nothing of it was declared. What to do: prepare it
        /// again (`shader_build.run`) with the key of this build.
        pub PACKAGE_REFUSED = "shader.package_refused";
        /// `wait_offline` asked under a clock of real time: a creation would make an image wait.
        /// What to do: keep `never`, or run an output whose clock is not real time.
        pub WAIT_OFFLINE_REFUSED = "shader.wait_offline_refused";
        /// No device of the module `gpu` to create on. What to do: turn the module `gpu` on, with
        /// an adapter at the floor.
        pub NO_DEVICE = "shader.no_device";
        /// A combination of values its recipe does not declare, asked after the loading: drawn by
        /// the variant with branches, captured, never created. What to do: export the capture
        /// (`shader.inventory.export`) and pour it into the inventory.
        pub NOT_PREPARED = "shader.not_prepared";
        /// A scope of preparation whose way is not written yet (`scene`, `recipe`,
        /// `reconfigure`). What to do: prepare the whole inventory (`build`).
        pub SCOPE_BLOCKED = "shader.scope_blocked";
        /// An entry point the code declares for a recipe that no variant of the loaded package
        /// holds at that stage. What to do: prepare the package again from the same manifest
        /// (`shader_build.run`).
        pub UNKNOWN_ENTRY = "shader.unknown_entry";
        /// A file the command would write exists, and `replace` is false: nothing is overwritten
        /// in silence. What to do: name another path, or pass `"replace": true`.
        pub FILE_EXISTS = "shader.file_exists";
    }

    /// The rank of `code` among the codes of the module, then those of the format, plus one: the
    /// word an event of refusal carries; 0 for a code of neither.
    pub fn rank_of(code: t3dd_base::ErrorCode) -> u64 {
        LIST.codes
            .iter()
            .chain(t3dd_shader_package::codes::LIST.codes.iter())
            .position(|known| **known == code)
            .map_or(0, |rank| {
                u64::try_from(rank).map_or(u64::MAX, |rank| rank + 1)
            })
    }
}

/// Why the module refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShaderError {
    /// `shader.unknown_recipe`.
    UnknownRecipe,
    /// `shader.unknown_package`.
    UnknownPackage,
    /// `shader.unknown_pipeline`, with the owner of the shape that holds it.
    UnknownPipeline {
        /// The owner of the shape.
        owner: u64,
    },
    /// `shader.layout_mismatch`, with the rank of the structure in its interface.
    LayoutMismatch {
        /// The rank of the interface in the package.
        interface: u32,
        /// The rank of the structure in it.
        structure: u32,
    },
    /// `shader.package_in_use`, with what still holds it.
    PackageInUse {
        /// How many hold it: owners of its pipelines, and recipes of other packages that draw
        /// with a neutral matter only it holds.
        holders: u32,
    },
    /// `shader.package_refused`, naming the part.
    PackageRefused {
        /// What was refused.
        part: &'static str,
    },
    /// A refusal of the format of the package.
    Package(PackageError),
    /// `shader.wait_offline_refused`.
    WaitOfflineRefused,
    /// `shader.no_device`.
    NoDevice,
    /// `shader.not_prepared`.
    NotPrepared,
    /// `shader.unknown_entry`, naming the stage.
    UnknownEntry {
        /// The stage whose entry point is missing.
        stage: &'static str,
    },
}

impl HasErrorCode for ShaderError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::UnknownRecipe => codes::UNKNOWN_RECIPE,
            Self::UnknownPackage => codes::UNKNOWN_PACKAGE,
            Self::UnknownPipeline { .. } => codes::UNKNOWN_PIPELINE,
            Self::LayoutMismatch { .. } => codes::LAYOUT_MISMATCH,
            Self::PackageInUse { .. } => codes::PACKAGE_IN_USE,
            Self::PackageRefused { .. } => codes::PACKAGE_REFUSED,
            Self::Package(error) => error.code(),
            Self::WaitOfflineRefused => codes::WAIT_OFFLINE_REFUSED,
            Self::NoDevice => codes::NO_DEVICE,
            Self::NotPrepared => codes::NOT_PREPARED,
            Self::UnknownEntry { .. } => codes::UNKNOWN_ENTRY,
        }
    }
}

impl From<PackageError> for ShaderError {
    fn from(error: PackageError) -> Self {
        Self::Package(error)
    }
}

impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRecipe => f.write_str("no loaded package declares that recipe"),
            Self::UnknownPackage => f.write_str("no loaded package has that identifier"),
            Self::UnknownPipeline { owner } => write!(
                f,
                "the shape of owner {owner} holds a pipeline the module did not give"
            ),
            Self::LayoutMismatch {
                interface,
                structure,
            } => write!(
                f,
                "structure {structure} of interface {interface} has another layout than the one compiled in the game"
            ),
            Self::PackageInUse { holders } => write!(
                f,
                "{holders} owners of its pipelines or recipes drawing with its neutral matter still hold the package"
            ),
            Self::PackageRefused { part } => write!(f, "the package was refused: {part}"),
            Self::Package(error) => fmt::Display::fmt(error, f),
            Self::WaitOfflineRefused => {
                f.write_str("wait_offline is refused under a clock of real time")
            }
            Self::NoDevice => f.write_str("the module gpu has no device"),
            Self::NotPrepared => f.write_str("that combination of values was not prepared"),
            Self::UnknownEntry { stage } => write!(
                f,
                "the package holds no such entry point at the stage {stage}"
            ),
        }
    }
}

impl std::error::Error for ShaderError {}
