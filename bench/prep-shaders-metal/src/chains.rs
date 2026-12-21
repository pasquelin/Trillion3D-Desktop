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
}

/// Fixed (structure): the chains whose tools are admitted, numbered and ordered as the spec
/// numbers them (§3.3 of the spec of the shaders).
pub const CHAINS: [Chain; 3] = [
    Chain {
        name: "slangc-metallib",
        number: 1,
        route: Route::Library,
        said: "Slang to a library of Metal by slangc alone (-target metallib)",
    },
    Chain {
        name: "slangc-msl-metal",
        number: 2,
        route: Route::Msl,
        said: "Slang to MSL by slangc (-target metal), then the compiler of Metal and metallib",
    },
    Chain {
        name: "slangc-spirv-cross-metal",
        number: 3,
        route: Route::SpirvCross,
        said: "Slang to SPIR-V by slangc (scalar layout), MSL by SPIRV-Cross for each entry \
               point, then the compiler of Metal and metallib",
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

/// The steps that compile `source` (the probe `probe`) by `chain` for `version`, writing in
/// `work`; the library is `work/LIBRARY_FILE`.
pub fn steps(
    tools: &Tools,
    chain: &Chain,
    version: &Version,
    probe: &Probe,
    source: &Path,
    work: &Path,
) -> Vec<Step> {
    let library = work.join(LIBRARY_FILE);
    let metal_compile = |msl: PathBuf, air: PathBuf| Step {
        tool: Tool::Metal,
        program: tools.metal.clone(),
        args: vec![
            format!("-std={}", version.metal_std).into(),
            format!("-mmacosx-version-min={}", version.macos_min).into(),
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
        Route::Library => vec![Step {
            tool: Tool::Slangc,
            program: tools.slangc.clone(),
            args: vec![
                source.into(),
                "-target".into(),
                "metallib".into(),
                "-capability".into(),
                version.slang_capability.into(),
                "-o".into(),
                library.clone().into(),
            ],
        }],
        Route::Msl => {
            let msl = work.join("probe.metal");
            let air = work.join("probe.air");
            vec![
                Step {
                    tool: Tool::Slangc,
                    program: tools.slangc.clone(),
                    args: vec![
                        source.into(),
                        "-target".into(),
                        "metal".into(),
                        "-capability".into(),
                        version.slang_capability.into(),
                        "-o".into(),
                        msl.clone().into(),
                    ],
                },
                metal_compile(msl, air.clone()),
                link(vec![air]),
            ]
        }
        Route::SpirvCross => {
            let spirv = work.join("probe.spv");
            let mut steps = vec![Step {
                tool: Tool::Slangc,
                program: tools.slangc.clone(),
                args: vec![
                    source.into(),
                    "-target".into(),
                    "spirv".into(),
                    "-fvk-use-scalar-layout".into(),
                    "-fvk-use-entrypoint-name".into(),
                    "-o".into(),
                    spirv.clone().into(),
                ],
            }];
            let mut airs = Vec::new();
            for entry in probe.entries {
                let msl = work.join(format!("{}.metal", entry.name));
                let air = work.join(format!("{}.air", entry.name));
                steps.push(Step {
                    tool: Tool::SpirvCross,
                    program: tools.spirv_cross.clone(),
                    args: vec![
                        spirv.clone().into(),
                        "--msl".into(),
                        "--msl-version".into(),
                        version.msl_version.into(),
                        // The read of the tile, as `slangc` gives it to Metal: an input of the
                        // subpass becomes `[[color(n)]]`, not a texture.
                        "--msl-framebuffer-fetch".into(),
                        "--entry".into(),
                        entry.name.into(),
                        "--stage".into(),
                        entry.stage.spirv_cross_name().into(),
                        "--output".into(),
                        msl.clone().into(),
                    ],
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

    /// The chains are numbered as the spec numbers them, each once.
    #[test]
    fn the_chains_are_those_of_the_spec() {
        let numbers: Vec<u32> = CHAINS.iter().map(|c| c.number).collect();
        assert_eq!(numbers, [1, 2, 3]);
    }
}
