//! What the bench knows of a loop and of a case, in types: a loop or a candidate added cannot
//! be forgotten in silence (the coverage table refuses a cell that has neither a case nor a
//! reason for its absence).

use crate::fields;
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
            Precision::F32 => fields::F32,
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
            Candidate::Glam => fields::GLAM,
            Candidate::Trillion3d => fields::TRILLION3D_MATH,
            Candidate::Wide => fields::WIDE,
            Candidate::Ultraviolet => fields::ULTRAVIOLET,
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
            fields::ALL => Some(Timed::All),
            fields::GLAM => Some(Timed::Glam),
            fields::F32 => Some(Timed::F32),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Timed::All => fields::ALL,
            Timed::Glam => fields::GLAM,
            Timed::F32 => fields::F32,
        }
    }

    /// Whether a build times the cases of this precision and candidate.
    fn times_cell(self, precision: Precision, candidate: Candidate) -> bool {
        match self {
            Timed::All => true,
            Timed::Glam => candidate == Candidate::Glam,
            Timed::F32 => precision == Precision::F32,
        }
    }

    pub fn times(self, case: &Case) -> bool {
        !case.reference_only && self.times_cell(case.precision, case.candidate)
    }
}

/// Which cases a launch builds: those it times, and every case where it measures the
/// exactness. The others are described (the coverage table needs them) but not built: their
/// inputs are not laid out and their outputs not computed.
#[derive(Clone, Copy)]
pub struct Want {
    pub timed: Timed,
    pub everything: bool,
}

impl Want {
    fn wants(&self, precision: Precision, candidate: Candidate, reference_only: bool) -> bool {
        self.everything || (!reference_only && self.timed.times_cell(precision, candidate))
    }

    /// A case, its kernel built only when wanted.
    pub fn case(
        &self,
        (op, precision): (&'static str, Precision),
        candidate: Candidate,
        layout: Layout,
        form: &'static str,
        provided: Provided,
        kernel: impl FnOnce() -> Box<dyn Kernel>,
    ) -> Case {
        Case {
            op,
            precision,
            candidate,
            layout,
            form,
            provided,
            reference_only: false,
            kernel: self.wants(precision, candidate, false).then(kernel),
        }
    }

    /// A case computed only to serve as the reference of an exactness measure.
    pub fn reference(
        &self,
        (op, precision): (&'static str, Precision),
        candidate: Candidate,
        form: &'static str,
        provided: Provided,
        kernel: impl FnOnce() -> Box<dyn Kernel>,
    ) -> Case {
        Case {
            op,
            precision,
            candidate,
            layout: Layout::OneByOne,
            form,
            provided,
            reference_only: true,
            kernel: self.wants(precision, candidate, true).then(kernel),
        }
    }
}

/// A loop builder: the cases of one loop for `n` elements, inputs drawn from `seed`.
pub type Builder = fn(usize, u64, &Want) -> Vec<Case>;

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
    /// The loop, built only when the launch wants the case ([`Want`]).
    pub kernel: Option<Box<dyn Kernel>>,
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
