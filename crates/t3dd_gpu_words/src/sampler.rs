//! The words of a sampler that the layer describes and a boundary makes: how it filters, and what
//! it does past the edge of its texture
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7).

/// How a sampler filters.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SamplerFilter {
    /// The nearest texel.
    #[default]
    Nearest,
    /// Linear between texels.
    Linear,
}

/// What a sampler does past the edge of its texture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SamplerAddress {
    /// The edge repeated.
    #[default]
    Clamp,
    /// The texture repeated.
    Repeat,
    /// The texture repeated, mirrored.
    Mirror,
}

/// The description of a sampler.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SamplerDesc {
    /// The filter when the texture is magnified.
    pub magnify: SamplerFilter,
    /// The filter when the texture is minified.
    pub minify: SamplerFilter,
    /// The filter between levels of detail.
    pub between_levels: SamplerFilter,
    /// Past the edge, across.
    pub address_u: SamplerAddress,
    /// Past the edge, down.
    pub address_v: SamplerAddress,
    /// Past the edge, in depth.
    pub address_w: SamplerAddress,
}
