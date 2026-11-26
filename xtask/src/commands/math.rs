//! `dev.math_api.check` and `dev.math_usage.measure` (`crate::math_api`, `crate::math_usage`).

use t3dd_command::{command_result, command_set};

use crate::math_api::MathApiReport;
use crate::math_usage::MathUsage;

/// A public signature of the maths crate that names a library it wraps.
#[command_result]
#[reflect(name = "dev.math_api_exposed", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExposedEntry {
    /// The file, relative to the source of the crate.
    #[reflect(untrusted)]
    pub file: String,
    /// The item: `fn name`, `struct Name`, `impl`, `use Name`…
    #[reflect(untrusted)]
    pub item: String,
    /// The line the item starts on, from 1.
    pub line: u32,
    /// The library it names: `glam`, `wide` or `ultraviolet`.
    #[reflect(trusted)]
    pub library: String,
}

/// What `dev.math_api.check` found.
#[command_result]
#[reflect(name = "dev.math_api_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MathApiResult {
    /// The files of the maths crate read.
    pub files: u32,
    /// The public signatures that name a library it wraps.
    pub exposed: Vec<ExposedEntry>,
}

impl MathApiResult {
    /// The result of `report`.
    fn of(report: MathApiReport) -> Self {
        Self {
            files: u32::try_from(report.files).unwrap_or(u32::MAX),
            exposed: report
                .exposed
                .into_iter()
                .map(|exposed| ExposedEntry {
                    file: exposed.file,
                    item: exposed.item,
                    line: exposed.line,
                    library: exposed.library,
                })
                .collect(),
        }
    }
}

/// What one crate of the engine names of the maths crate.
#[command_result]
#[reflect(name = "dev.math_usage_crate", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrateUsageEntry {
    /// The crate.
    #[reflect(untrusted)]
    pub name: String,
    /// The public elements of the maths crate it names.
    #[reflect(untrusted)]
    pub named: Vec<String>,
}

/// What `dev.math_usage.measure` read.
#[command_result]
#[reflect(name = "dev.math_usage_report", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MathUsageResult {
    /// The public elements of the maths crate.
    #[reflect(untrusted)]
    pub elements: Vec<String>,
    /// Per crate of the engine that depends on the maths crate, what it names.
    pub crates: Vec<CrateUsageEntry>,
    /// The public elements no crate names: candidates for removal.
    #[reflect(untrusted)]
    pub unnamed: Vec<String>,
}

impl MathUsageResult {
    /// The result of `usage`.
    fn of(usage: MathUsage) -> Self {
        Self {
            elements: usage.elements,
            crates: usage
                .crates
                .into_iter()
                .map(|crate_usage| CrateUsageEntry {
                    name: crate_usage.name,
                    named: crate_usage.named,
                })
                .collect(),
            unnamed: usage.unnamed,
        }
    }
}

/// The commands of the maths crate.
#[command_set]
pub mod commands {
    use t3dd_command::{CommandError, HandlerResult, NoArgs, ObserveCtx};

    use super::{MathApiResult, MathUsageResult};
    use crate::commands::{command_error, start_directory, start_root};
    use crate::math_api::{self, math_source};
    use crate::math_usage;

    t3dd_base::error_code!(
        /// A public signature of the maths crate names a library it wraps: the result lists
        /// each.
        pub LIBRARY_NAMED = "dev.math_api.library_named"
    );
    t3dd_base::error_code!(
        /// The source of the maths crate could not be read.
        pub READ_FAILED = "dev.math_api.read_failed"
    );
    t3dd_base::error_code!(
        /// The sources of the crates, or their metadata, could not be read.
        pub USAGE_READ_FAILED = "dev.math_usage.read_failed"
    );

    /// Check that no public signature of the maths crate names a library it wraps.
    ///
    /// Reads the source of `t3dd_math` and refuses every public function, field, type of a
    /// public item, variant, implementation header and re-export that names `glam`, `wide`
    /// or `ultraviolet` (DEC-072, DEC-102). A reading of the text: a name brought by `use` or
    /// a type alias of the same file is followed, not further. Fails with
    /// `dev.math_api.library_named`, each signature in the result.
    #[command(name = "dev.math_api.check", effect = observe, phase = immediate,
              scope = global, idempotent, errors(LIBRARY_NAMED, READ_FAILED),
              example(args = "{}"))]
    pub fn check(
        _args: &NoArgs,
        result: &mut MathApiResult,
        _ctx: &ObserveCtx<'_>,
    ) -> HandlerResult {
        let root = start_root()?;
        let report = math_api::check(&math_source(&root))
            .map_err(|error| command_error(&error, READ_FAILED))?;
        *result = MathApiResult::of(report);
        if result.exposed.is_empty() {
            Ok(t3dd_command::Applied::Done)
        } else {
            Err(CommandError::new(
                LIBRARY_NAMED,
                t3dd_base::message!("a public signature of the maths crate names a library it wraps"; hint = "the result lists each one"),
            ))
        }
    }

    /// Read which public elements of the maths crate each crate of the engine names.
    ///
    /// Per crate of the engine that depends on `t3dd_math`, the public elements it names
    /// (types, functions, methods as `Type::method`, constants), and the public elements no
    /// crate names, candidates for removal. A reading of the text, for the report of a work
    /// package: no threshold, no step.
    #[command(name = "dev.math_usage.measure", effect = observe, phase = immediate,
              scope = global, idempotent, errors(USAGE_READ_FAILED), example(args = "{}"))]
    pub fn measure(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<MathUsageResult, CommandError> {
        let start = start_directory()?;
        math_usage::measure(&start)
            .map(MathUsageResult::of)
            .map_err(|error| command_error(&error, USAGE_READ_FAILED))
    }
}
