//! The programs the chain launches, by their names: read by the build, which finds each and reads its
//! version, and by the seal of the test shaders, which launches the same way to Metal.

/// A program of the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tool {
    /// The compiler of Slang.
    Slangc,
    /// The validation of SPIR-V.
    SpirvVal,
    /// From SPIR-V to a text of Metal.
    SpirvCross,
    /// `xcrun`, which launches the compiler and the archiver of Metal.
    Metal,
}

impl Tool {
    /// Its program in the path of the system.
    pub const fn program(self) -> &'static str {
        match self {
            Self::Slangc => "slangc",
            Self::SpirvVal => "spirv-val",
            Self::SpirvCross => "spirv-cross",
            Self::Metal => "xcrun",
        }
    }
}
