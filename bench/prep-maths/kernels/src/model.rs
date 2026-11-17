//! What the bench knows of a loop and of a case, in types: a loop or a candidate added cannot
//! be forgotten in silence (the coverage table refuses a cell that has neither a case nor a
//! reason for its absence).

use crate::kernel::Kernel;

/// The precision a case computes in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precision {
    F32,
    F64,
    /// Double-precision inputs, single-precision outputs (M9).
    F64ToF32,
}

impl Precision {
    pub fn name(self) -> &'static str {
        match self {
            Precision::F32 => "f32",
            Precision::F64 => "f64",
            Precision::F64ToF32 => "f64-to-f32",
        }
    }

    /// Whether outputs of this precision are compared in single precision.
    pub fn single_output(self) -> bool {
        self != Precision::F64
    }
}

/// A candidate library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Candidate {
    Glam,
    Trillion3d,
    Wide,
    Ultraviolet,
}

impl Candidate {
    pub const ALL: [Candidate; 4] = [
        Candidate::Glam,
        Candidate::Trillion3d,
        Candidate::Wide,
        Candidate::Ultraviolet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Candidate::Glam => "glam",
            Candidate::Trillion3d => "trillion3d-math",
            Candidate::Wide => "wide",
            Candidate::Ultraviolet => "ultraviolet",
        }
    }
}

/// How the elements of a case are laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// One element after another, in the candidate's types.
    OneByOne,
    /// Groups of 2, 4 or 8 elements by structure of arrays.
    Soa,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::OneByOne => "one element after another",
            Layout::Soa => "structure of arrays",
        }
    }
}

/// How the candidate gives the loop's operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provided {
    /// One call of the library per element.
    Offered,
    /// One call of the library per pass, over whole buffers.
    OfferedBatch,
    /// A loop written by the bench with the library's operations: the lines of its body per
    /// element, helper functions and the closures it is given included, as rustfmt writes
    /// them.
    Reference(u32),
}

/// Which cases a build times; the others are computed once, for their exactness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timed {
    All,
    Glam,
    F32,
}

impl Timed {
    pub fn parse(text: &str) -> Option<Timed> {
        match text {
            "all" => Some(Timed::All),
            "glam" => Some(Timed::Glam),
            "f32" => Some(Timed::F32),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Timed::All => "all",
            Timed::Glam => "glam",
            Timed::F32 => "f32",
        }
    }

    pub fn times(self, case: &Case) -> bool {
        !case.reference_only
            && match self {
                Timed::All => true,
                Timed::Glam => case.candidate == Candidate::Glam,
                Timed::F32 => case.precision == Precision::F32,
            }
    }
}

/// A loop builder: the cases of one loop for `n` elements, inputs drawn from `seed`.
pub type Builder = fn(usize, u64) -> Vec<Case>;

/// One loop of the demand, and every fact the bench uses about it.
pub struct Loop {
    pub name: &'static str,
    /// Numbers of one element's output, in the canonical order.
    pub item_len: usize,
    /// Whether its outputs are decisions (1 or 0), not numbers.
    pub decides: bool,
    /// The precisions it is measured in.
    pub precisions: &'static [Precision],
    pub build: Builder,
    /// The cells of the coverage table with no case, and why.
    pub absent: &'static [(Precision, Candidate, &'static str)],
}

impl Loop {
    pub fn absent_reason(
        &self,
        precision: Precision,
        candidate: Candidate,
    ) -> Option<&'static str> {
        self.absent
            .iter()
            .find(|(p, c, _)| *p == precision && *c == candidate)
            .map(|(_, _, reason)| *reason)
    }
}

/// One loop of one candidate.
pub struct Case {
    pub op: &'static str,
    pub precision: Precision,
    pub candidate: Candidate,
    pub layout: Layout,
    pub form: &'static str,
    pub provided: Provided,
    /// Computed once, untimed, to serve as the reference of an exactness measure.
    pub reference_only: bool,
    pub kernel: Box<dyn Kernel>,
}

impl Case {
    pub fn id(&self) -> String {
        format!(
            "{}/{}/{}/{}",
            self.op,
            self.precision.name(),
            self.candidate.name(),
            self.form
        )
    }
}
