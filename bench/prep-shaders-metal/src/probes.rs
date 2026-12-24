//! The probes: the Slang sources of `shaders/`, their entry points, and what the bench reads in
//! the library each chain makes of them.

use crate::air::FLOAT_BYTES;

/// The stage of an entry point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// A compute kernel.
    Compute,
    /// A vertex function.
    Vertex,
    /// A fragment function.
    Fragment,
}

impl Stage {
    /// The stage as SPIRV-Cross names it (`--stage`).
    pub fn spirv_cross_name(self) -> &'static str {
        match self {
            Stage::Compute => "comp",
            Stage::Vertex => "vert",
            Stage::Fragment => "frag",
        }
    }
}

/// One entry point of a probe.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// Its name in the source, kept by every chain.
    pub name: &'static str,
    /// Its stage.
    pub stage: Stage,
}

/// What the bench reads in the library of a probe, past its instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Whether the specialization constant became a function constant of Metal.
    FunctionConstants,
    /// The bytes of the structure of three-component vectors, in a buffer read by index and in
    /// the block of push data.
    Layout,
    /// Whether the fragment reads its target from the memory of the tile (`[[color(0)]]`).
    TileRead,
    /// Whether the chain writes a function of tile: an entry point with an imageblock argument.
    TileFunction,
}

/// One probe.
#[derive(Debug, Clone, Copy)]
pub struct Probe {
    /// Its name, that of its source without `.slang`.
    pub name: &'static str,
    /// Its entry points.
    pub entries: &'static [Entry],
    /// What is read past the instructions.
    pub readings: &'static [Reading],
    /// Whether its source binds its resources by the binding convention of the engine
    /// (resources 0, samplers 1, push data 2, each written `[[vk::binding(n, 0)]]`): SPIRV-Cross
    /// then keeps each binding as its index under Metal. The other probes let Slang number their
    /// resources and keep their push data in a block of push constants, which has no binding.
    pub binding_convention: bool,
}

impl Probe {
    /// The file of its source, under `shaders/` of the bench.
    pub fn source_file(&self) -> String {
        format!("{}.slang", self.name)
    }
}

/// Fixed (structure): the bytes of the structure `Shared` of `shaders/layout.slang` (two
/// vectors of three `float` and one `float`) under the scalar layout: seven `float`, no padding.
pub const SCALAR_SHARED_BYTES: u64 = 7 * FLOAT_BYTES;

/// Fixed (structure): the probes, one per source of `shaders/`, in the order the result writes
/// them.
pub const PROBES: [Probe; 6] = [
    Probe {
        name: "alu",
        entries: &[Entry {
            name: "alu_main",
            stage: Stage::Compute,
        }],
        readings: &[Reading::FunctionConstants],
        binding_convention: false,
    },
    Probe {
        name: "layout",
        entries: &[Entry {
            name: "layout_main",
            stage: Stage::Compute,
        }],
        readings: &[Reading::Layout],
        binding_convention: false,
    },
    Probe {
        name: "fetch",
        entries: &[Entry {
            name: "fetch_main",
            stage: Stage::Fragment,
        }],
        readings: &[Reading::TileRead],
        binding_convention: false,
    },
    Probe {
        name: "tile",
        entries: &[Entry {
            name: "tile_main",
            stage: Stage::Compute,
        }],
        readings: &[Reading::TileFunction],
        binding_convention: false,
    },
    Probe {
        name: "bindless",
        entries: &[Entry {
            name: "bindless_main",
            stage: Stage::Compute,
        }],
        readings: &[],
        binding_convention: true,
    },
    Probe {
        name: "material",
        entries: &[
            Entry {
                name: "material_vertex",
                stage: Stage::Vertex,
            },
            Entry {
                name: "material_fragment",
                stage: Stage::Fragment,
            },
        ],
        readings: &[],
        binding_convention: false,
    },
];

/// The probe named `name`.
pub fn probe(name: &str) -> Option<&'static Probe> {
    PROBES.iter().find(|p| p.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every reading past the instructions has its probe: none is promised and never read.
    #[test]
    fn every_reading_has_its_probe() {
        for reading in [
            Reading::FunctionConstants,
            Reading::Layout,
            Reading::TileRead,
            Reading::TileFunction,
        ] {
            assert!(
                PROBES.iter().any(|p| p.readings.contains(&reading)),
                "{reading:?}"
            );
        }
    }

    /// Every probe has its source under `shaders/`, and each entry point is in it.
    #[test]
    fn every_probe_has_its_source_and_its_entries() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(crate::SHADERS_FOLDER);
        for probe in &PROBES {
            let text = std::fs::read_to_string(folder.join(probe.source_file()));
            assert!(text.is_ok(), "{}: no source", probe.name);
            let text = text.unwrap_or_default();
            for entry in probe.entries {
                assert!(
                    text.contains(&format!("{}(", entry.name)),
                    "{}: no entry {}",
                    probe.name,
                    entry.name
                );
            }
        }
    }
}
