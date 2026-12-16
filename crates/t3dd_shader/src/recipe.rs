//! The words of a recipe (§3.5, §4): its handle, its axes and their kinds, the values of a variant
//! packed in one word, who holds a pipeline, why it is asked, and how good what is drawn is.

use t3dd_gpu::PipelineId;
use t3dd_shader_package::format::{ArchivedAxis, ArchivedAxisKindRecord};

t3dd_base::define_handle! {
    /// A recipe declared by a package: the one declaration of its pipelines.
    pub struct RecipeId;
}

t3dd_base::define_handle! {
    /// A package of shaders loaded by the module.
    pub struct PackageId;
}

/// Who holds pipelines: a compiled shape of the graph of rendering, an asset, an output.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct OwnerKey(pub u64);

/// The values of the axes of a recipe, packed by their declared bit ranges in one word of 64
/// bits (a recipe whose axes need more is refused when its package is read).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, Default)]
pub struct AxisValues(pub u64);

impl AxisValues {
    /// The value of the axis of `first_bit` and `bits` in this word.
    pub const fn value_of(self, first_bit: u32, bits: u32) -> u64 {
        if bits == 0 || first_bit >= u64::BITS {
            return 0;
        }
        let shifted = self.0 >> first_bit;
        if bits >= u64::BITS {
            shifted
        } else {
            shifted & ((1_u64 << bits) - 1)
        }
    }
}

/// The kind of an axis of variation (§3.5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AxisKind {
    /// One program per value.
    Program,
    /// One program; the value fixed at the creation of the pipeline.
    Constant,
    /// A value read when the shader runs.
    Branch,
}

impl AxisKind {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Program => "program",
            Self::Constant => "constant",
            Self::Branch => "branch",
        }
    }

    /// The kind the module prepares an axis under: a `constant` axis is prepared as a `program`
    /// one, one variant per value, until its constants by API are written (§14, lot
    /// `shader-constantes`); the package keeps the kind it declared.
    pub const fn prepared(self) -> Self {
        match self {
            Self::Constant => Self::Program,
            other => other,
        }
    }
}

/// The kind an axis of a package declares.
pub fn axis_kind(axis: &ArchivedAxis) -> AxisKind {
    match axis.kind {
        ArchivedAxisKindRecord::Program => AxisKind::Program,
        ArchivedAxisKindRecord::Constant => AxisKind::Constant,
        ArchivedAxisKindRecord::Branch => AxisKind::Branch,
    }
}

/// Why a pipeline is asked (§3.8).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Need {
    /// During a loading: it enters the gate.
    ForLoad,
    /// For an asset of a progressive loading, during the game.
    Ahead,
    /// For another set of variants a changed setting asks.
    Reconfigure,
    /// Found by a draw after the loading.
    OnDemand,
}

impl Need {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ForLoad => "for_load",
            Self::Ahead => "ahead",
            Self::Reconfigure => "reconfigure",
            Self::OnDemand => "on_demand",
        }
    }
}

/// How good the pipeline drawn is (§3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PipelineQuality {
    /// The variant of the values asked.
    Specialized,
    /// The variant with branches of its recipe: the same image, slower.
    Branching,
    /// The neutral matter of its family and pass.
    Neutral,
}

impl PipelineQuality {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Specialized => "specialized",
            Self::Branching => "branching",
            Self::Neutral => "neutral",
        }
    }
}

/// The pipeline to draw with, and how good it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Resolved {
    /// The pipeline.
    pub pipeline: PipelineId,
    /// How good it is.
    pub quality: PipelineQuality,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_by_their_bit_ranges() {
        let values = AxisValues(0b1011_0110);
        assert_eq!(values.value_of(0, 1), 0);
        assert_eq!(values.value_of(1, 2), 0b11);
        assert_eq!(values.value_of(4, 4), 0b1011);
        assert_eq!(values.value_of(0, 64), 0b1011_0110);
        assert_eq!(values.value_of(64, 1), 0);
        assert_eq!(values.value_of(3, 0), 0);
    }

    #[test]
    fn a_constant_axis_is_prepared_as_a_program_one() {
        assert_eq!(AxisKind::Constant.prepared(), AxisKind::Program);
        assert_eq!(AxisKind::Branch.prepared(), AxisKind::Branch);
        assert_eq!(AxisKind::Program.prepared(), AxisKind::Program);
    }
}
