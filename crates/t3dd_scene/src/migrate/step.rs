//! A migration step: it brings a type from version `n` to `n + 1`, declared by the module that
//! owns the type as static data, with its example before and after.

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::migrate::block::{BlockValue, ObjectValue};

/// One step of the migration of a type.
#[derive(Clone, Copy, Debug)]
pub struct MigrationStep {
    /// The stable name of the type, as the code names it now.
    pub type_name: &'static str,
    /// The version the step reads.
    pub from: u32,
    /// The version the step gives: `from + 1`.
    pub to: u32,
    /// What changes, in a sentence: `scene.migration.list` shows it.
    pub summary: &'static str,
    /// What the step does.
    pub action: StepAction,
    /// Its example: the fields of a block before, and after. For a step of an object, each
    /// block a table `["<type>@<version>"]`.
    pub fixture: (&'static str, &'static str),
}

/// What a step does.
#[derive(Clone, Copy)]
pub enum StepAction {
    /// Declared operations, as data.
    Ops(&'static [ValueOp]),
    /// A pure function of the value of the block: no world, no disk, no clock.
    Run(fn(&mut BlockValue<'_>) -> Result<(), MigrationError>),
    /// A pure function of the value of every block of the object: to split a component in
    /// two, or to merge two. Rare, declared as such.
    Object(fn(&mut ObjectValue<'_>) -> Result<(), MigrationError>),
}

impl StepAction {
    /// The name of the form of the step: `ops`, `run`, `object`.
    pub const fn form(&self) -> &'static str {
        match self {
            Self::Ops(_) => "ops",
            Self::Run(_) => "run",
            Self::Object(_) => "object",
        }
    }
}

impl fmt::Debug for StepAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ops(ops) => f.debug_tuple("Ops").field(ops).finish(),
            Self::Run(_) | Self::Object(_) => f.write_str(self.form()),
        }
    }
}

/// An operation a step declares as data.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ValueOp {
    /// Renames a field.
    RenameField {
        /// The old name.
        from: &'static str,
        /// The new name.
        to: &'static str,
    },
    /// Removes a field; with `keep`, its value is kept as a field the type does not know.
    RemoveField {
        /// The field.
        name: &'static str,
        /// Whether its value is kept.
        keep: bool,
    },
    /// Adds a field with the value written in the step, as TOML (`"2.0"`, `"\"text\""`);
    /// a field already there is left as it is.
    AddField {
        /// The field.
        name: &'static str,
        /// Its value, as TOML.
        value: &'static str,
    },
    /// Multiplies a number by a factor: a change of unit.
    ScaleNumber {
        /// The field.
        field: &'static str,
        /// The factor.
        factor: f64,
    },
    /// Renames a variant of the enumeration held by a field.
    RenameVariant {
        /// The field.
        field: &'static str,
        /// The old name of the variant.
        from: &'static str,
        /// The new name.
        to: &'static str,
    },
}

/// The codes of the migration, in the domain `scene`.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// A step met a value it cannot read as it expects.
        pub MIGRATION_FAILED = "scene.migration_failed"
    );
    t3dd_base::error_code!(
        /// Two steps declared for the same type and version, or a step that does not go up
        /// by one.
        pub MIGRATION_DECLARATION_INVALID = "scene.migration_declaration_invalid"
    );

    /// Every code of the migration.
    pub static ALL: &[&ErrorCode] = &[&MIGRATION_FAILED, &MIGRATION_DECLARATION_INVALID];
}

/// What a migration refuses. Small and `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MigrationError {
    /// A field to scale that holds no number.
    NotANumber,
    /// An integer field whose scaled value is no longer an integer.
    NotAnInteger,
    /// No chain of declared steps brings the block to the version of the code.
    ChainMissing,
    /// A step made, or renamed, a field to the name of a field set aside.
    NameSetAside,
    /// A value written in a step that is not TOML.
    ValueUnreadable,
    /// A block the step expected and did not find.
    BlockMissing,
    /// A refusal of a step written as a function: what it expected.
    Refused(&'static str),
    /// A step that does not go from a version to the next.
    NotNextVersion,
    /// Two steps for the same type and version.
    DeclaredTwice,
}

impl MigrationError {
    /// What went wrong, in a sentence.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotANumber => "the field to scale holds no number",
            Self::NotAnInteger => "the integer field scaled is no longer an integer",
            Self::ChainMissing => "no chain of declared steps brings the block to its version",
            Self::NameSetAside => "a step gives a field the name of a field set aside",
            Self::ValueUnreadable => "the value written in the step is not TOML",
            Self::BlockMissing => "the block the step expects is absent",
            Self::Refused(expected) => expected,
            Self::NotNextVersion => "a step goes from a version to the next one",
            Self::DeclaredTwice => "two steps are declared for the same type and version",
        }
    }
}

impl HasErrorCode for MigrationError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::NotNextVersion | Self::DeclaredTwice => codes::MIGRATION_DECLARATION_INVALID,
            Self::NotANumber
            | Self::NotAnInteger
            | Self::ChainMissing
            | Self::NameSetAside
            | Self::ValueUnreadable
            | Self::BlockMissing
            | Self::Refused(_) => codes::MIGRATION_FAILED,
        }
    }
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}{}",
            self.code(),
            t3dd_base::CODE_SEPARATOR,
            self.reason()
        )
    }
}

impl std::error::Error for MigrationError {}

/// `to`, once checked to follow `from`: in the initializer of a static, as the macro
/// `scene_migrations!` writes it, a step that skips a version is a compile error.
///
/// # Panics
///
/// When `to` is not `from + 1`.
pub const fn next_version(from: u32, to: u32) -> u32 {
    assert!(
        from < u32::MAX && from + 1 == to,
        "a migration step goes from a version to the next one"
    );
    to
}

/// Declares the migration steps of a module, as static data, each with its example:
///
/// ```
/// use t3dd_scene::migrate::{BlockValue, MigrationError, MigrationStep};
///
/// fn split_friction(block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
///     block.copy("friction", "static_friction");
///     block.rename("friction", "dynamic_friction");
///     Ok(())
/// }
///
/// pub static STEPS: &[MigrationStep] = t3dd_scene::scene_migrations! {
///     "physics.rigid_body": 2 => 3, "mass is now in kilograms, was in grams",
///         ops: [ScaleNumber { field: "mass", factor: 0.001 }],
///         fixture: ("mass = 2000.0", "mass = 2.0");
///     "physics.rigid_body": 3 => 4, "friction split into static and dynamic",
///         run: split_friction,
///         fixture: ("friction = 0.5", "static_friction = 0.5\ndynamic_friction = 0.5");
/// };
/// assert_eq!(STEPS.len(), 2);
/// ```
///
/// A step is `ops: [ … ]` (the operations of `ValueOp`, named without their path), `run: f`
/// (a function of the block) or `object: f` (a function of every block of the object). A step
/// whose `to` is not `from + 1` does not compile.
#[macro_export]
macro_rules! scene_migrations {
    ($(
        $type:literal : $from:literal => $to:literal, $summary:literal,
            $form:ident : $action:tt,
            fixture: ($before:expr, $after:expr $(,)?);
    )+) => {
        &[$(
            $crate::migrate::MigrationStep {
                type_name: $type,
                from: $from,
                to: $crate::migrate::next_version($from, $to),
                summary: $summary,
                action: $crate::scene_migrations!(@action $form $action),
                fixture: ($before, $after),
            }
        ),+]
    };
    (@action ops [$($op:expr),* $(,)?]) => {{
        use $crate::migrate::ValueOp::*;
        $crate::migrate::StepAction::Ops(&[$($op),*])
    }};
    (@action run $function:tt) => {
        $crate::migrate::StepAction::Run($function)
    };
    (@action object $function:tt) => {
        $crate::migrate::StepAction::Object($function)
    };
}
