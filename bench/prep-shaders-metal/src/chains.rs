//! The chains to Metal the bench compares, the versions of the Metal language it compiles for,
//! and the steps of one compilation: one program launched per step, timed alone.
//!
//! The chain (4), Slang to DXIL by DXC then the converter of Apple, waits for the question 7 of
//! the spec of the shaders (DXC, its licence) and the reading of the licence of the converter:
//! it is never run here, and the result says it is not measured.

use crate::probes::Probe;
use crate::tools::Tools;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The way a chain goes from Slang to a library of Metal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// (1) `slangc` writes the library itself (`-target metallib`).
    Library,
    /// (2) `slangc` writes MSL (`-target metal`), the compiler of Metal makes the library.
    Msl,
    /// (3) `slangc` writes SPIR-V, SPIRV-Cross writes MSL for each entry point, the compiler of
    /// Metal makes the library.
    SpirvCross,
}

/// One chain.
#[derive(Debug, Clone, Copy)]
pub struct Chain {
    /// Its name in the settings and the result.
    pub name: &'static str,
    /// Its number in the spec of the shaders (§3.3, B-GPU-8).
    pub number: u32,
    /// Its route.
    pub route: Route,
    /// What it is, in words.
    pub said: &'static str,
    /// Why it writes no function of tile, read by hand on the machine of measure on 2026-12-21;
    /// the result writes it when the AIR of the probe `tile` holds no imageblock argument.
    pub no_tile_function: &'static str,
}

/// Why `slangc` 2026.24 writes no function of tile, whatever its target: the language has no
/// stage of tile and no type of imageblock, and the read of the tile is refused outside a
/// fragment.
const SLANG_NO_TILE_FUNCTION: &str = "read by hand on 2026-12-21, not by this run: slangc \
     2026.24 knows no stage of tile (slangc -h stage) and no type of imageblock, and refuses \
     the read of the tile outside a fragment (error E36107): a Slang source cannot write a \
     function of tile, and the probe compiles as a compute kernel whose pixels stay in the \
     memory of its group";

/// Fixed (structure): the chains whose tools are admitted, numbered and ordered as the spec
/// numbers them (§3.3 of the spec of the shaders).
pub const CHAINS: [Chain; 3] = [
    Chain {
        name: "slangc-metallib",
        number: 1,
        route: Route::Library,
        said: "Slang to a library of Metal by slangc alone (-target metallib)",
        no_tile_function: SLANG_NO_TILE_FUNCTION,
    },
    Chain {
        name: "slangc-msl-metal",
        number: 2,
        route: Route::Msl,
        said: "Slang to MSL by slangc (-target metal), then the compiler of Metal and metallib",
        no_tile_function: SLANG_NO_TILE_FUNCTION,
    },
    Chain {
        name: "slangc-spirv-cross-metal",
        number: 3,
        route: Route::SpirvCross,
        said: "Slang to SPIR-V by slangc (scalar layout), MSL by SPIRV-Cross for each entry \
               point, then the compiler of Metal and metallib",
        no_tile_function: "read by hand on 2026-12-21, not by this run: spirv-cross 1.4.370.0 \
             writes no function of tile (spirv-cross --help-msl), and SPIR-V carries the work of \
             a tile only through the extension SPV_QCOM_tile_shading, which it does not \
             translate; slangc 2026.24 writes none either (no stage of tile, no type of \
             imageblock): the probe compiles as a compute kernel",
    },
];

/// The chain named `name`.
pub fn chain(name: &str) -> Option<&'static Chain> {
    CHAINS.iter().find(|c| c.name == name)
}

/// One version of the Metal language, the same for every chain: the capability given to
/// `slangc`, the language and the least system given to the compiler of Metal, the version of
/// MSL given to SPIRV-Cross.
#[derive(Debug, Clone, Copy)]
pub struct Version {
    /// Its name in the settings and the result.
    pub name: &'static str,
    /// The capability of `slangc` (`-capability`).
    pub slang_capability: &'static str,
    /// The language of the compiler of Metal (`-std=`).
    pub metal_std: &'static str,
    /// The least macOS the library runs on (`-mmacosx-version-min=`), the one `slangc` gives
    /// the library it writes itself for the same capability.
    pub macos_min: &'static str,
    /// The version of MSL of SPIRV-Cross (`--msl-version`, `MMmmpp`).
    pub msl_version: &'static str,
}

/// Fixed (standard): the versions of the Metal language the engine's boundary takes: Metal 3
/// (its path under Metal 3) and Metal 4 (its main path). The least systems are those `slangc`
/// 2026.24 writes in the library for each capability.
pub const VERSIONS: [Version; 2] = [
    Version {
        name: "metal3.1",
        slang_capability: "metallib_3_1",
        metal_std: "metal3.1",
        macos_min: "14.0",
        msl_version: "30100",
    },
    Version {
        name: "metal4.0",
        slang_capability: "metallib_4_0",
        metal_std: "metal4.0",
        macos_min: "26.0",
        msl_version: "40000",
    },
];

/// The version named `name`.
pub fn version(name: &str) -> Option<&'static Version> {
    VERSIONS.iter().find(|v| v.name == name)
}

/// One level of optimization, the same for every chain: the level given to `slangc`, and the
/// level the compiler of Metal gets from `slangc` itself in the chain (1), given by hand in the
/// chains (2) and (3).
#[derive(Debug, Clone, Copy)]
pub struct Optimization {
    /// Its name in the settings and the result: the choices of
    /// `shader_build.compile.optimization` in the spec of the shaders.
    pub name: &'static str,
    /// The level of `slangc` (`-O<n>`).
    pub slang_level: &'static str,
    /// The level the compiler of Metal gets for it.
    pub metal_level: &'static str,
}

/// Fixed (standard): the levels of `shader_build.compile.optimization` (`none` in development,
/// `speed` in a shipped build, `size` on demand). The level of the compiler of Metal is the one
/// `slangc` 2026.24 gives it for the same level: read on the machine of measure on 2026-12-21,
/// the AIR of `-target metallib` and that of `-target metal` then `metal` at this level are the
/// same, the name of the file aside (`-O1` gives `-Os`; `-O2` and `-O3` give `-O2`). At `none`
/// the two AIR differ a little; the result says it by `same_air_code`.
pub const OPTIMIZATIONS: [Optimization; 3] = [
    Optimization {
        name: "none",
        slang_level: "-O0",
        metal_level: "-O0",
    },
    Optimization {
        name: "size",
        slang_level: "-O1",
        metal_level: "-Os",
    },
    Optimization {
        name: "speed",
        slang_level: "-O2",
        metal_level: "-O2",
    },
];

/// The level named `name`.
pub fn optimization(name: &str) -> Option<&'static Optimization> {
    OPTIMIZATIONS.iter().find(|o| o.name == name)
}

/// Fixed (standard): the option `slangc` gives the compiler of Metal past the level (read as
/// above): without it the AIR of the chains (2) and (3) carries the marks of strict aliasing
/// and differs from that of the chain (1).
const METAL_NO_STRICT_ALIASING: &str = "-fno-strict-aliasing";

/// Fixed (standard): the option of SPIRV-Cross that keeps the binding of each resource as its
/// index under Metal: the binding convention of the engine (resources 0, samplers 1, push data
/// 2), which `slangc` keeps by itself (`register(bN)` becomes `[[buffer(N)]]`). Given for a
/// probe that binds by the convention only: a block of push constants has no binding, and
/// SPIRV-Cross then puts it at `[[buffer(0)]]` with the first resource, which the compiler of
/// Metal refuses (read on the machine of measure on 2026-12-21).
const MSL_DECORATION_BINDING: &str = "--msl-decoration-binding";

/// What a step runs, as the result names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tool {
    /// `slangc`.
    Slangc,
    /// `spirv-cross`.
    SpirvCross,
    /// The compiler of Metal (`metal`).
    Metal,
    /// The linker of libraries of Metal (`metallib`).
    Metallib,
}

impl Tool {
    /// Its name in the result.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Slangc => "slangc",
            Tool::SpirvCross => "spirv-cross",
            Tool::Metal => "metal",
            Tool::Metallib => "metallib",
        }
    }
}

/// One step of a compilation: one program launched, in the folder of the case.
#[derive(Debug, Clone)]
pub struct Step {
    /// What it runs.
    pub tool: Tool,
    /// The program.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<OsString>,
}

/// The file of the library a compilation writes, in the folder of its case.
pub const LIBRARY_FILE: &str = "probe.metallib";

/// The steps that compile `source` (the probe `probe`) by `chain` for `version` at the level
/// `optimization`, writing in `work`; the library is `work/LIBRARY_FILE`.
pub fn steps(
    tools: &Tools,
    chain: &Chain,
    version: &Version,
    optimization: &Optimization,
    probe: &Probe,
    source: &Path,
    work: &Path,
) -> Vec<Step> {
    let library = work.join(LIBRARY_FILE);
    let slang = |args: Vec<OsString>| Step {
        tool: Tool::Slangc,
        program: tools.slangc.clone(),
        args,
    };
    // `slangc` to a target of Metal (`metallib` or `metal`) for the capability of `version`.
    let slang_to_metal = |target: &str, output: PathBuf| {
        slang(vec![
            source.into(),
            "-target".into(),
            target.into(),
            "-capability".into(),
            version.slang_capability.into(),
            optimization.slang_level.into(),
            "-o".into(),
            output.into(),
        ])
    };
    let metal_compile = |msl: PathBuf, air: PathBuf| Step {
        tool: Tool::Metal,
        program: tools.metal.clone(),
        args: vec![
            format!("-std={}", version.metal_std).into(),
            format!("-mmacosx-version-min={}", version.macos_min).into(),
            optimization.metal_level.into(),
            METAL_NO_STRICT_ALIASING.into(),
            "-c".into(),
            msl.into(),
            "-o".into(),
            air.into(),
        ],
    };
    let link = |airs: Vec<PathBuf>| {
        let mut args: Vec<OsString> = airs.into_iter().map(Into::into).collect();
        args.push("-o".into());
        args.push(library.clone().into());
        Step {
            tool: Tool::Metallib,
            program: tools.metallib.clone(),
            args,
        }
    };
    match chain.route {
        Route::Library => vec![slang_to_metal("metallib", library.clone())],
        Route::Msl => {
            let msl = work.join("probe.metal");
            let air = work.join("probe.air");
            vec![
                slang_to_metal("metal", msl.clone()),
                metal_compile(msl, air.clone()),
                link(vec![air]),
            ]
        }
        Route::SpirvCross => {
            let spirv = work.join("probe.spv");
            let mut steps = vec![slang(vec![
                source.into(),
                "-target".into(),
                "spirv".into(),
                "-fvk-use-scalar-layout".into(),
                "-fvk-use-entrypoint-name".into(),
                optimization.slang_level.into(),
                "-o".into(),
                spirv.clone().into(),
            ])];
            let mut airs = Vec::new();
            for entry in probe.entries {
                let msl = work.join(format!("{}.metal", entry.name));
                let air = work.join(format!("{}.air", entry.name));
                let mut args: Vec<OsString> = vec![
                    spirv.clone().into(),
                    "--msl".into(),
                    "--msl-version".into(),
                    version.msl_version.into(),
                    // The read of the tile, as `slangc` gives it to Metal: an input of the
                    // subpass becomes `[[color(n)]]`, not a texture.
                    "--msl-framebuffer-fetch".into(),
                ];
                if probe.binding_convention {
                    // The binding convention of the engine, as `slangc` gives it to Metal: the
                    // binding of each resource is its index, not an index counted in the order
                    // of the resources.
                    args.push(MSL_DECORATION_BINDING.into());
                }
                args.extend([
                    "--entry".into(),
                    entry.name.into(),
                    "--stage".into(),
                    entry.stage.spirv_cross_name().into(),
                    "--output".into(),
                    msl.clone().into(),
                ]);
                steps.push(Step {
                    tool: Tool::SpirvCross,
                    program: tools.spirv_cross.clone(),
                    args,
                });
                steps.push(metal_compile(msl, air.clone()));
                airs.push(air);
            }
            steps.push(link(airs));
            steps
        }
    }
}

/// A step as one line of the shell, for the result: the program by its file name.
pub fn step_line(step: &Step, work: &Path) -> String {
    let program = step.program.file_name().map_or_else(
        || step.program.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let mut line = program;
    for arg in &step.args {
        let path = Path::new(arg);
        let shown = path.strip_prefix(work).map_or_else(
            |_| arg.to_string_lossy().into_owned(),
            |p| p.display().to_string(),
        );
        line.push(' ');
        line.push_str(&shown);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The probe `bindless` binds by the convention of the engine.
    #[test]
    fn the_bindless_probe_binds_by_the_convention() {
        let bindless = crate::probes::probe("bindless");
        assert!(bindless.is_some_and(|p| p.binding_convention));
    }

    /// Each reason for no function of tile says it was read by hand, not by the run.
    #[test]
    fn each_tile_reason_says_it_was_read_by_hand() {
        for chain in CHAINS {
            assert!(
                chain.no_tile_function.starts_with("read by hand on "),
                "{}",
                chain.name
            );
        }
    }

    /// The chains are numbered as the spec numbers them, each once.
    #[test]
    fn the_chains_are_those_of_the_spec() {
        let numbers: Vec<u32> = CHAINS.iter().map(|c| c.number).collect();
        assert_eq!(numbers, [1, 2, 3]);
    }

    /// The chain (3) keeps the binding convention of the engine where the probe binds by it:
    /// each step of SPIRV-Cross then keeps the binding of a resource as its index, and only then.
    #[test]
    fn spirv_cross_keeps_the_binding_convention() {
        let tools = Tools::default();
        for probe in &crate::probes::PROBES {
            let steps = steps(
                &tools,
                &CHAINS[2],
                &VERSIONS[0],
                &OPTIMIZATIONS[0],
                probe,
                Path::new("probe.slang"),
                Path::new("work"),
            );
            let crosses: Vec<&Step> = steps
                .iter()
                .filter(|s| s.tool == Tool::SpirvCross)
                .collect();
            assert_eq!(crosses.len(), probe.entries.len());
            for step in crosses {
                let kept = step.args.iter().any(|a| a == MSL_DECORATION_BINDING);
                assert_eq!(kept, probe.binding_convention, "{}", probe.name);
            }
        }
    }

    /// Every chain compiles at the same level: each step of `slangc` gets the level of Slang,
    /// and each step of the compiler of Metal the level `slangc` gives it in the chain (1), with
    /// the same aliasing rule.
    #[test]
    fn every_chain_compiles_at_the_same_level() {
        let tools = Tools::default();
        let work = Path::new("work");
        for optimization in &OPTIMIZATIONS {
            for chain in &CHAINS {
                for probe in &crate::probes::PROBES {
                    let steps = steps(
                        &tools,
                        chain,
                        &VERSIONS[0],
                        optimization,
                        probe,
                        Path::new("probe.slang"),
                        work,
                    );
                    for step in &steps {
                        let has = |flag: &str| step.args.iter().any(|a| a == flag);
                        match step.tool {
                            Tool::Slangc => assert!(has(optimization.slang_level)),
                            Tool::Metal => {
                                assert!(has(optimization.metal_level));
                                assert!(has(METAL_NO_STRICT_ALIASING));
                            }
                            Tool::SpirvCross | Tool::Metallib => {}
                        }
                    }
                }
            }
        }
    }
}
