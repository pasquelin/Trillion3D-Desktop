//! The remarks of a reading that succeeds: each with its code, where it lies, and the text
//! it names (a key, a kind of curve, a type, a field), kept in one buffer.

use t3dd_base::ErrorCode;

use crate::format::error::SourceSpot;

/// One remark: what, where, and about what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remark {
    /// The code of the remark (`scene.reserved_key_kept`…).
    pub code: ErrorCode,
    /// Where it lies.
    pub spot: SourceSpot,
    /// The start and the end of the text it names, in the buffer of its list.
    subject: (u32, u32),
}

/// The remarks of one reading, in the order they were made.
#[derive(Clone, Debug, Default)]
pub struct Remarks {
    list: Vec<Remark>,
    texts: String,
}

impl Remarks {
    /// No remark.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets every remark, keeping the capacity.
    pub fn clear(&mut self) {
        self.list.clear();
        self.texts.clear();
    }

    /// Adds a remark about `subject`.
    pub fn add(&mut self, code: ErrorCode, spot: SourceSpot, subject: &str) {
        let start = text_offset(&self.texts);
        self.texts.push_str(subject);
        let end = text_offset(&self.texts);
        self.list.push(Remark {
            code,
            spot,
            subject: (start, end),
        });
    }

    /// The remarks, in order.
    pub fn list(&self) -> &[Remark] {
        &self.list
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The text `remark` names; empty for a remark of another list.
    pub fn subject(&self, remark: &Remark) -> &str {
        let (start, end) = remark.subject;
        self.texts
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    /// The remarks of `code`.
    pub fn of(&self, code: ErrorCode) -> impl Iterator<Item = &Remark> {
        self.list.iter().filter(move |remark| remark.code == code)
    }
}

/// The length of `text` as an offset of 32 bits; the buffer of remarks never reaches 4 GiB,
/// and a longer one saturates (the subjects past it read empty).
fn text_offset(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}
