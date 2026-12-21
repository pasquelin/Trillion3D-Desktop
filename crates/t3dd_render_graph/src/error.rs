//! The refusals of the render graph and their codes (`render_graph.*`).

use core::fmt;

use t3dd_base::{ErrorCode, HasErrorCode, NameKey};

use crate::codes;

/// A refusal of the render graph, with the pass and the resource in cause when there is one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RenderGraphError {
    /// A name given twice in one output.
    NameTaken {
        /// The name.
        name: NameKey,
    },
    /// More passes, uses or blocks than a token or a rank holds.
    TooMany {
        /// The pass or the block where the bound was met.
        name: NameKey,
    },
    /// A pass declared without its code.
    PassWithoutRecord {
        /// The pass.
        pass: NameKey,
    },
    /// A use of a buffer given a texture, or the reverse.
    WrongResourceKind {
        /// The pass.
        pass: NameKey,
    },
    /// A token of another pass given to a pass.
    ForeignToken {
        /// The pass that was given it.
        pass: NameKey,
    },
    /// A resource the contribution does not hold.
    UnknownResource,
    /// An import, a history, or a resource already exported, exported.
    NotExportable {
        /// The resource.
        name: NameKey,
    },
    /// A history of fewer than two layers.
    HistoryLayers {
        /// The history.
        name: NameKey,
    },
    /// A resource read before any pass wrote it.
    ReadBeforeWrite {
        /// The pass that reads it.
        pass: NameKey,
        /// The resource.
        resource: NameKey,
    },
    /// A pass that uses one range of a texture in two layouts at once.
    ConflictingUses {
        /// The pass.
        pass: NameKey,
        /// The texture.
        resource: NameKey,
    },
    /// The passes and their anchors form a cycle.
    Cycle {
        /// A pass of the cycle.
        pass: NameKey,
    },
    /// An anchor, or a declaration of concurrent writes, names no pass of the output.
    UnknownAnchor {
        /// The pass that carries it.
        pass: NameKey,
        /// The name it gives.
        anchor: NameKey,
    },
    /// An import entering without content (`Undefined`) whose first pass reads it.
    ImportMismatch {
        /// The first pass.
        pass: NameKey,
        /// The import.
        resource: NameKey,
    },
    /// An export no pass writes.
    ExportNeverWritten {
        /// The export.
        resource: NameKey,
    },
    /// An optional pass whose group reaches an output with no fallback.
    OptionalReachesOutput {
        /// The optional pass.
        pass: NameKey,
        /// The output it reaches.
        resource: NameKey,
    },
    /// The first use of a resource that may share its memory reads its content.
    AliasedReadUninitialized {
        /// The first pass.
        pass: NameKey,
        /// The resource.
        resource: NameKey,
    },
    /// The transient memory of the form passes the budget of the device.
    MemoryOverBudget {
        /// The bytes asked.
        bytes: u64,
    },
    /// More passes or resources than `render_graph.limits.*` admit.
    OverLimits,
    /// A first occupant of a range without its cut of alias: a fault of the compilation itself.
    AliasWithoutCut {
        /// The resource.
        resource: NameKey,
    },
    /// No output of that identifier.
    UnknownOutput,
    /// The queue of the contributions is full: the contribution comes back.
    ContributionQueueFull,
    /// A pipeline set by a pass that did not declare it.
    UndeclaredPipeline {
        /// The pass.
        pass: NameKey,
    },
    /// A pass switched on or off that is not optional.
    NotOptional {
        /// The pass.
        pass: NameKey,
    },
    /// A range named on an import, whose levels the graph does not hold.
    RangeOnImport {
        /// The pass.
        pass: NameKey,
    },
    /// A current import used by a shader, or as a depth target: its cell holds no view.
    CurrentImportUse {
        /// The pass.
        pass: NameKey,
        /// The import.
        resource: NameKey,
    },
    /// A new form lost its images while it was tried: the one proved before it draws again, when
    /// there is one.
    FormRejected {
        /// The images it lost in a row.
        lost: u32,
    },
    /// The device of the output ends: its gate is closed.
    DeviceEnded,
    /// A pass that declares more buffers and textures than the whole place of a list.
    PassOverDeclared {
        /// The pass.
        pass: NameKey,
        /// The buffers and textures it declares.
        accesses: u32,
        /// The place of a list of the device.
        place: u32,
    },
    /// The graphics card refused the description of a resource asked for its footprint: a size of
    /// zero, or too large, a format it does not take.
    FootprintRefused {
        /// The resource.
        resource: NameKey,
        /// The code of the card.
        code: ErrorCode,
    },
    /// What another layer refused (the card, the scheduler), by its own code.
    Refused {
        /// The code of the refusal.
        code: ErrorCode,
    },
}

impl RenderGraphError {
    /// The pass the refusal names, when it names one.
    pub fn pass(&self) -> Option<NameKey> {
        match *self {
            Self::PassWithoutRecord { pass }
            | Self::WrongResourceKind { pass }
            | Self::ForeignToken { pass }
            | Self::ReadBeforeWrite { pass, .. }
            | Self::ConflictingUses { pass, .. }
            | Self::Cycle { pass }
            | Self::UnknownAnchor { pass, .. }
            | Self::ImportMismatch { pass, .. }
            | Self::OptionalReachesOutput { pass, .. }
            | Self::AliasedReadUninitialized { pass, .. }
            | Self::UndeclaredPipeline { pass }
            | Self::NotOptional { pass }
            | Self::RangeOnImport { pass }
            | Self::CurrentImportUse { pass, .. }
            | Self::PassOverDeclared { pass, .. } => Some(pass),
            _ => None,
        }
    }

    /// The name the refusal names that is neither a pass nor a resource of the form: a name given
    /// twice, the pass or the block where a bound was met.
    pub fn name(&self) -> Option<NameKey> {
        match *self {
            Self::NameTaken { name } | Self::TooMany { name } => Some(name),
            _ => None,
        }
    }

    /// The resource the refusal names, when it names one.
    pub fn resource(&self) -> Option<NameKey> {
        match *self {
            Self::NotExportable { name } | Self::HistoryLayers { name } => Some(name),
            Self::ReadBeforeWrite { resource, .. }
            | Self::ConflictingUses { resource, .. }
            | Self::ImportMismatch { resource, .. }
            | Self::CurrentImportUse { resource, .. }
            | Self::ExportNeverWritten { resource }
            | Self::OptionalReachesOutput { resource, .. }
            | Self::AliasedReadUninitialized { resource, .. }
            | Self::AliasWithoutCut { resource }
            | Self::FootprintRefused { resource, .. } => Some(resource),
            _ => None,
        }
    }
}

/// What another layer refused, by its own code: the one conversion of a refusal of the card, of
/// the scheduler or of the interner.
pub(crate) fn refused(error: impl HasErrorCode) -> RenderGraphError {
    RenderGraphError::Refused { code: error.code() }
}

impl HasErrorCode for RenderGraphError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::NameTaken { .. } => codes::NAME_TAKEN,
            Self::TooMany { .. } => codes::TOO_MANY,
            Self::PassWithoutRecord { .. } => codes::PASS_WITHOUT_RECORD,
            Self::WrongResourceKind { .. } => codes::WRONG_RESOURCE_KIND,
            Self::ForeignToken { .. } => codes::FOREIGN_TOKEN,
            Self::UnknownResource => codes::UNKNOWN_RESOURCE,
            Self::NotExportable { .. } => codes::NOT_EXPORTABLE,
            Self::HistoryLayers { .. } => codes::HISTORY_LAYERS,
            Self::ReadBeforeWrite { .. } => codes::READ_BEFORE_WRITE,
            Self::ConflictingUses { .. } => codes::CONFLICTING_USES,
            Self::Cycle { .. } => codes::CYCLE,
            Self::UnknownAnchor { .. } => codes::UNKNOWN_ANCHOR,
            Self::ImportMismatch { .. } => codes::IMPORT_MISMATCH,
            Self::ExportNeverWritten { .. } => codes::EXPORT_NEVER_WRITTEN,
            Self::OptionalReachesOutput { .. } => codes::OPTIONAL_REACHES_OUTPUT,
            Self::AliasedReadUninitialized { .. } => codes::ALIASED_READ_UNINITIALIZED,
            Self::MemoryOverBudget { .. } => codes::MEMORY_OVER_BUDGET,
            Self::OverLimits => codes::OVER_LIMITS,
            Self::AliasWithoutCut { .. } => codes::ALIAS_WITHOUT_CUT,
            Self::UnknownOutput => codes::UNKNOWN_OUTPUT,
            Self::ContributionQueueFull => codes::CONTRIBUTION_QUEUE_FULL,
            Self::UndeclaredPipeline { .. } => codes::UNDECLARED_PIPELINE,
            Self::NotOptional { .. } => codes::NOT_OPTIONAL,
            Self::RangeOnImport { .. } => codes::RANGE_ON_IMPORT,
            Self::CurrentImportUse { .. } => codes::CURRENT_IMPORT_USE,
            Self::FormRejected { .. } => codes::FORM_REJECTED,
            Self::DeviceEnded => codes::DEVICE_ENDED,
            Self::PassOverDeclared { .. } => codes::PASS_OVER_DECLARED,
            Self::FootprintRefused { .. } => codes::FOOTPRINT_REFUSED,
            Self::Refused { code } => *code,
        }
    }
}

impl fmt::Display for RenderGraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::NameTaken { name }
            | Self::TooMany { name }
            | Self::NotExportable { name }
            | Self::HistoryLayers { name } => {
                t3dd_base::write_code_head(f, code)?;
                f.write_str(name.as_str())
            }
            Self::PassWithoutRecord { pass }
            | Self::WrongResourceKind { pass }
            | Self::ForeignToken { pass }
            | Self::Cycle { pass }
            | Self::UndeclaredPipeline { pass }
            | Self::NotOptional { pass }
            | Self::RangeOnImport { pass } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "pass {}", pass.as_str())
            }
            Self::PassOverDeclared {
                pass,
                accesses,
                place,
            } => {
                t3dd_base::write_code_head(f, code)?;
                write!(
                    f,
                    "pass {}, {accesses} declared, {place} held by a list, set by {}",
                    pass.as_str(),
                    t3dd_gpu::GpuValidateSettings::DECLARED_PER_PASS_NAME
                )
            }
            Self::ReadBeforeWrite { pass, resource }
            | Self::ConflictingUses { pass, resource }
            | Self::ImportMismatch { pass, resource }
            | Self::CurrentImportUse { pass, resource }
            | Self::OptionalReachesOutput { pass, resource }
            | Self::AliasedReadUninitialized { pass, resource } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "pass {}, resource {}", pass.as_str(), resource.as_str())
            }
            Self::UnknownAnchor { pass, anchor } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "pass {}, anchor {}", pass.as_str(), anchor.as_str())
            }
            Self::ExportNeverWritten { resource } | Self::AliasWithoutCut { resource } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "resource {}", resource.as_str())
            }
            Self::FootprintRefused {
                resource,
                code: refusal,
            } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "resource {}, {}", resource.as_str(), refusal.as_str())
            }
            Self::FormRejected { lost } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "{lost} images lost in a row")
            }
            Self::MemoryOverBudget { bytes } => {
                t3dd_base::write_code_head(f, code)?;
                write!(f, "{bytes} bytes")
            }
            Self::UnknownResource
            | Self::OverLimits
            | Self::UnknownOutput
            | Self::ContributionQueueFull
            | Self::DeviceEnded
            | Self::Refused { .. } => f.write_str(code.as_str()),
        }
    }
}

impl std::error::Error for RenderGraphError {}
