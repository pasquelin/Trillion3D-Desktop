//! The words of the fixed state of a pipeline that the layer describes and a boundary makes: how
//! the vertices of a draw are put together, how a target blends (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14,
//! amendment 67 line 2), and how the tests of depth and of stencil compare and what a stencil
//! does to its value (amendment 72 line 4). Written once, for the description of the layer
//! (`t3dd_gpu`) and for the boundaries that turn each into its native value.

/// How the vertices of a draw are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrimitiveKind {
    /// Each vertex a point.
    Points,
    /// Each two vertices a line.
    Lines,
    /// Each vertex after the first ends a line.
    LineStrip,
    /// Each three vertices a triangle.
    Triangles,
    /// Each vertex after the second ends a triangle.
    TriangleStrip,
}

/// What a term of a blending is multiplied by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlendFactor {
    /// Zero.
    Zero,
    /// One.
    One,
    /// The color the shader gives.
    SourceColor,
    /// One less the color the shader gives.
    OneMinusSourceColor,
    /// The alpha the shader gives.
    SourceAlpha,
    /// One less the alpha the shader gives.
    OneMinusSourceAlpha,
    /// The color held by the target.
    DestinationColor,
    /// One less the color held.
    OneMinusDestinationColor,
    /// The alpha held by the target.
    DestinationAlpha,
    /// One less the alpha held.
    OneMinusDestinationAlpha,
}

/// How the two terms of a blending are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlendOp {
    /// Their sum.
    Add,
    /// The source less the destination.
    Subtract,
    /// The destination less the source.
    ReverseSubtract,
    /// The lower.
    Min,
    /// The higher.
    Max,
}

/// One blending: the factors of the source and of the destination, and how they are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlendTerm {
    /// The factor of the color the shader gives.
    pub source: BlendFactor,
    /// The factor of the color held.
    pub destination: BlendFactor,
    /// How the two are put together.
    pub op: BlendOp,
}

/// The blending of a target: of its color, and of its alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlendState {
    /// Of the color.
    pub color: BlendTerm,
    /// Of the alpha.
    pub alpha: BlendTerm,
}

/// How two values are compared: the new one on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CompareOp {
    /// Never passes.
    Never,
    /// Less.
    Less,
    /// Equal.
    Equal,
    /// Less or equal.
    LessEqual,
    /// Greater.
    Greater,
    /// Not equal.
    NotEqual,
    /// Greater or equal.
    GreaterEqual,
    /// Always passes.
    #[default]
    Always,
}

/// What a stencil does to its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StencilOp {
    /// Keeps it.
    #[default]
    Keep,
    /// Writes zero.
    Zero,
    /// Writes the reference.
    Replace,
    /// Adds one, up to its highest.
    IncrementClamp,
    /// Takes one, down to zero.
    DecrementClamp,
    /// Inverts its bits.
    Invert,
    /// Adds one, its highest wrapping to zero.
    IncrementWrap,
    /// Takes one, zero wrapping to its highest.
    DecrementWrap,
}

/// Fixed (format): the bits of the channels a target of color writes: red, green, blue, alpha.
pub const WRITE_RED: u8 = 1;
/// See [`WRITE_RED`].
pub const WRITE_GREEN: u8 = 1 << 1;
/// See [`WRITE_RED`].
pub const WRITE_BLUE: u8 = 1 << 2;
/// See [`WRITE_RED`].
pub const WRITE_ALPHA: u8 = 1 << 3;
/// Fixed (format): every bit that names a channel.
pub const WRITE_ALL: u8 = WRITE_RED | WRITE_GREEN | WRITE_BLUE | WRITE_ALPHA;
