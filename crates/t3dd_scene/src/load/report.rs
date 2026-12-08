//! What a loading reports (docs/design/scene.md §3.12, « Les erreurs »; §3.18): the objects
//! and the blocks read, the blocks kept, the blocks of the modules the host does not take
//! (`skipped_for_host`, without a warning), and the errors and warnings met — at most
//! `scene.load.max_reported_errors` in detail, then a count.

use t3dd_base::ErrorCode;

use crate::document::DocumentKey;
use crate::format::{ReadReport, SourceSpot, codes as format_codes};
use crate::load::hosts::ModulesNotHosted;

/// One remark of a loading, in detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadIssue {
    /// Its code.
    pub code: ErrorCode,
    /// Where it lies in the file.
    pub spot: SourceSpot,
    /// What it names: a type, a key, a field.
    pub subject: String,
    /// The document it lies in: `None` for the document loaded, the identity of a source of
    /// its compositions otherwise.
    pub document: Option<DocumentKey>,
}

/// What a loading reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadReport {
    /// The objects read.
    pub objects: u32,
    /// The components read.
    pub components: u32,
    /// The blocks kept as they are.
    pub kept: u32,
    /// The blocks of the modules the host does not take, counted without a warning.
    pub skipped_for_host: u32,
    /// The errors met: a block that could not be read (text, value, version, migration).
    pub errors: u32,
    /// The warnings met.
    pub warnings: u32,
    /// The first errors and warnings, in the order met, at most the bound of the loading.
    pub detailed: Vec<LoadIssue>,
}

/// Whether `code` says a block could not be read: an error in play, kept and said in edit.
fn is_error(code: ErrorCode) -> bool {
    [
        format_codes::PARSE_FAILED,
        format_codes::VALUE_INVALID,
        format_codes::TYPE_VERSION_TOO_NEW,
        format_codes::MIGRATION_MISSING,
        crate::migrate::codes::MIGRATION_FAILED,
    ]
    .contains(&code)
}

impl LoadReport {
    /// The report of a reading `read`: the blocks of a module of `not_hosted` counted, not
    /// said; at most `max_detailed` remarks in detail.
    pub fn of(read: &ReadReport, not_hosted: &ModulesNotHosted, max_detailed: u32) -> Self {
        let mut report = Self::default();
        report.add((None, read), not_hosted, max_detailed);
        report
    }

    /// Adds what the reading `read` of the document `document` (`None` for the one loaded, a
    /// source otherwise) met: each remark says the document it lies in.
    pub fn add(
        &mut self,
        (document, read): (Option<DocumentKey>, &ReadReport),
        not_hosted: &ModulesNotHosted,
        max_detailed: u32,
    ) {
        let report = self;
        report.objects = report.objects.saturating_add(read.objects);
        report.components = report.components.saturating_add(read.components);
        report.kept = report.kept.saturating_add(read.kept);
        let remarks = &read.remarks;
        for remark in remarks.list() {
            let subject = remarks.subject(remark);
            if remark.code == format_codes::MODULE_MISSING && not_hosted.holds_type(subject) {
                report.skipped_for_host = report.skipped_for_host.saturating_add(1);
                continue;
            }
            if is_error(remark.code) {
                report.errors = report.errors.saturating_add(1);
            } else {
                report.warnings = report.warnings.saturating_add(1);
            }
            if report.detailed.len() < max_detailed as usize {
                report.detailed.push(LoadIssue {
                    code: remark.code,
                    spot: remark.spot,
                    subject: subject.to_owned(),
                    document,
                });
            }
        }
    }
}
