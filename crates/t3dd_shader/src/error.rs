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
        /// No device of the module `gpu` to create on, or a device the module does not serve. What
        /// to do: turn the module `gpu` on, with an adapter at the floor; name the device of the
        /// module `gpu` (`gpu.status`), or none.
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
        /// `shader.prepare.run` asked after the loading in a host that creates nothing after it:
        /// neither a host of development nor under a policy that creates (`background`,
        /// `wait_offline`) (C-3). What to do: prepare before the loading ends, in a host of
        /// development, or under a policy that creates.
        pub PREPARE_AFTER_LOAD = "shader.prepare_after_load";
        /// The table of the pipelines of the layer is full (`gpu.table_full`) and the chain of
        /// fallback of the request has nothing made: nothing was created nor kept, the creation
        /// waits, parked or in its queue, and is asked again once the layer gives a pipeline back;
        /// an entry of the gate that nothing can ever make a place for fails with it, the loading
        /// ending on its fallbacks. What to do: give pipelines back (`shader.trim`), or raise
        /// `gpu.objects.max_pipelines`.
        pub PIPELINES_FULL = "shader.pipelines_full";
    }

    use t3dd_shader_package::codes as format;

    /// Fixed (format): the number of each code, of the module and of the format of a package, the
    /// word an event of refusal carries. A number is never moved nor reused: a new code, of either
    /// list, takes the next free one, so that adding a code shifts none published.
    static NUMBERS: [(&t3dd_base::ErrorCode, u64); 17] = [
        (&UNKNOWN_RECIPE, 1),
        (&UNKNOWN_PACKAGE, 2),
        (&UNKNOWN_PIPELINE, 3),
        (&LAYOUT_MISMATCH, 4),
        (&PACKAGE_IN_USE, 5),
        (&PACKAGE_REFUSED, 6),
        (&WAIT_OFFLINE_REFUSED, 7),
        (&NO_DEVICE, 8),
        (&NOT_PREPARED, 9),
        (&SCOPE_BLOCKED, 10),
        (&FILE_EXISTS, 11),
        (&format::PACKAGE_UNREADABLE, 12),
        (&format::PACKAGE_MALFORMED, 13),
        (&format::PACKAGE_VERSION, 14),
        (&UNKNOWN_ENTRY, 15),
        (&PREPARE_AFTER_LOAD, 16),
        (&PIPELINES_FULL, 17),
    ];

    /// The number of `code` (`NUMBERS`): the word an event of refusal carries; 0 for a code of
    /// neither list.
    pub fn rank_of(code: t3dd_base::ErrorCode) -> u64 {
        NUMBERS
            .iter()
            .find(|(known, _)| **known == code)
            .map_or(0, |(_, number)| *number)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Every code of the module and of the format has its own number, and each number is the
        /// one published. Fault seen failing: a number that was the rank of the code in its list,
        /// moved by a code inserted before it.
        #[test]
        fn every_code_keeps_its_number() {
            let listed: Vec<&t3dd_base::ErrorCode> = LIST
                .codes
                .iter()
                .chain(format::LIST.codes.iter())
                .copied()
                .collect();
            assert_eq!(listed.len(), NUMBERS.len());
            for code in &listed {
                assert_ne!(rank_of(**code), 0, "{code:?} has no number");
            }
            let mut numbers: Vec<u64> = NUMBERS.iter().map(|(_, number)| *number).collect();
            numbers.sort_unstable();
            numbers.dedup();
            assert_eq!(numbers, (1..=17).collect::<Vec<u64>>());
            assert_eq!(rank_of(FILE_EXISTS), 11);
            assert_eq!(rank_of(format::PACKAGE_UNREADABLE), 12);
            assert_eq!(rank_of(UNKNOWN_ENTRY), 15);
            assert_eq!(rank_of(t3dd_base::codes::TEXT_INVALID), 0);
        }
    }
}

/// Fixed (format): the part of a package refused by its seal: no key the program trusts verifies
/// the signature of its table.
pub(crate) const SEAL_PART: &str = "seal";

/// What a person does of a package refused by its seal: the hint of the commands and the line of
/// the journal say it alike.
pub(crate) const SEAL_REMEDY: &str = t3dd_base::joined_text!(
    "build the program with ",
    t3dd_gpu_words::TRUST_KEY_VARIABLE,
    " set to the public key shader_build.key.create gives, or seal the package with the key the program trusts (shader_build.run)"
);

/// Fixed (format): the part of a package that declares a recipe a loaded package declares.
pub(crate) const LOADED_PART: &str = "recipe name loaded already";

/// What a person does of a loaded package whose bytes, read again, were refused: a loading alone
/// would be refused as loaded already.
pub(crate) const RELOAD_REMEDY: &str = "check its file, or prepare it again (shader_build.run); then unload the package (shader.package.unload) and load it again (shader.package.load)";

/// Fixed (format): the part of a package whose reading was lost, or not posted.
pub(crate) const READING_PART: &str = "reading";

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
    /// `shader.prepare_after_load`.
    PrepareAfterLoad,
    /// `shader.pipelines_full`: the table of the layer is full, for now.
    PipelinesFull,
    /// `shader.unknown_entry`, naming the stage.
    UnknownEntry {
        /// The stage whose entry point is missing.
        stage: &'static str,
    },
}

impl ShaderError {
    /// What a person does of a package so refused.
    pub(crate) fn remedy(self) -> &'static str {
        match self {
            Self::PackageRefused { part: SEAL_PART } => SEAL_REMEDY,
            Self::PackageRefused { part: LOADED_PART } => {
                "unload the package that declares its recipes (shader.package.unload), then load it again (shader.package.load)"
            }
            Self::PackageRefused { part: READING_PART } => "load it again (shader.package.load)",
            Self::NoDevice => {
                "turn the module gpu on, with an adapter at the floor, then load it again (shader.package.load)"
            }
            Self::LayoutMismatch { .. } => {
                "generate the structures again (shader_build.bindings.generate), build the program, then prepare the package again (shader_build.run)"
            }
            Self::Package(PackageError::TooLarge { .. }) => {
                "raise shader.package.max_bytes, then load it again (shader.package.load)"
            }
            Self::Package(PackageError::NotAFile) => {
                "give the path of a package or of a folder of packages (shader.package.load)"
            }
            Self::Package(PackageError::Unreadable { .. }) => {
                "check its path and the rights of the file, then load it again (shader.package.load)"
            }
            _ => "prepare it again (shader_build.run), then load it again (shader.package.load)",
        }
    }

    /// Why a package is so refused, in the few bytes a record of the journal holds; the commands
    /// give the whole text.
    pub(crate) fn cause(self) -> &'static str {
        match self {
            Self::PackageRefused { part } | Self::Package(PackageError::Malformed { part, .. }) => {
                part
            }
            Self::Package(PackageError::Unreadable { .. }) => "its file cannot be read",
            Self::Package(PackageError::NotAFile) => "not a file",
            Self::Package(PackageError::TooLarge { .. }) => "past shader.package.max_bytes",
            Self::Package(PackageError::Version { .. }) => "version of the format",
            Self::LayoutMismatch { .. } => "layout of a shared structure",
            Self::UnknownEntry { stage } => stage,
            Self::NoDevice => "no device",
            _ => "package",
        }
    }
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
            Self::PrepareAfterLoad => codes::PREPARE_AFTER_LOAD,
            Self::PipelinesFull => codes::PIPELINES_FULL,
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
            Self::NoDevice => {
                f.write_str("the module gpu has no device, or the module does not serve that device")
            }
            Self::NotPrepared => f.write_str("that combination of values was not prepared"),
            Self::PrepareAfterLoad => f.write_str(
                "this host creates no pipeline after its loading (neither a host of development nor a policy that creates, background or wait_offline): shader.prepare.run is refused",
            ),
            Self::UnknownEntry { stage } => write!(
                f,
                "the package holds no such entry point at the stage {stage}"
            ),
            Self::PipelinesFull => f.write_str(
                "the table of the pipelines of the layer is full and nothing of its chain of fallback is made: asked again once a pipeline is given back",
            ),
        }
    }
}

impl std::error::Error for ShaderError {}
