//! The subjects of the remarks of a reading, as the tests compare them. Each test file that
//! reads remarks takes this file as a module of its own, by its path.

use t3dd_base::ErrorCode;
use t3dd_scene::format::Remarks;

/// The subjects of the remarks of `code`, in their order.
pub fn said(remarks: &Remarks, code: ErrorCode) -> Vec<&str> {
    remarks
        .of(code)
        .map(|remark| remarks.subject(remark))
        .collect()
}

/// The subjects of the remarks of `code`, each with its line, in their order.
pub fn said_at(remarks: &Remarks, code: ErrorCode) -> Vec<(&str, u32)> {
    remarks
        .of(code)
        .map(|remark| (remarks.subject(remark), remark.spot.line))
        .collect()
}
