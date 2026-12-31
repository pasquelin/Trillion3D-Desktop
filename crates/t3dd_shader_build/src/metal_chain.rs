//! The way from Slang to a library of Metal: the one place that knows it
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.3).
//!
//! Three ways are written, because the speed of what each gives on the GPU chooses between them,
//! and only this chain gives programs the engine can draw with. The choice made, the two others
//! leave this file with their arguments, their tools and [`MetalRoute`] itself: nothing else of the
//! crate names a way. The seal of the test shaders (`dev.test_shaders.generate`) launches the way by
//! default too: a test draws what the engine draws.

use std::ffi::OsString;
use std::path::Path;

use crate::math::MathMode;
use crate::programs::Tool;

/// Fixed (standard): the version of the language of Metal every way asks, that of the floor.
const METAL_CAPABILITY: &str = "metallib_3_1";

/// Fixed (standard): the same version, as the compiler of Metal names it.
const METAL_STANDARD: &str = "-std=metal3.1";

/// Fixed (standard): the same version, as `spirv-cross` names it.
const METAL_NUMBER: &str = "30100";

/// Fixed (standard): the first system of the floor that takes that version.
const METAL_SYSTEM: &str = "-mmacosx-version-min=14.0";

/// The level of optimization of the programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Optimization {
    /// None: the compilation that ends first.
    None,
    /// The smallest program.
    Size,
    /// The fastest program.
    Speed,
}

/// A way from Slang to a library of Metal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MetalRoute {
    /// `slangc` gives the library. Its bytes change from one compilation to the next: `slangc` draws
    /// the names of its temporary files, and the library keeps them for a debugger, at Metal 4.0, or
    /// for a constant of specialization (request 324). No option of `slangc` names them: a package is
    /// never made this way unless a measure asks it.
    Direct,
    /// `slangc` gives a text of Metal, which the compiler of Metal compiles: the way that gives the
    /// same bytes from the same sources (EX-4), its files named by this chain.
    #[default]
    MetalText,
    /// `slangc` gives SPIR-V, which `spirv-cross` turns into a text of Metal. A shader that reads
    /// a texture has no such way: a case of the table of Metal that is a texture has no form in
    /// SPIR-V, and its job fails, `slangc` naming the entry point.
    ThroughSpirv,
}

impl MetalRoute {
    /// Fixed (structure): every way, for the measure that chooses.
    pub const ALL: [Self; 3] = [Self::Direct, Self::MetalText, Self::ThroughSpirv];

    /// Its word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::MetalText => "metal_text",
            Self::ThroughSpirv => "through_spirv",
        }
    }

    /// The programs it launches.
    pub const fn tools(self) -> &'static [Tool] {
        match self {
            Self::Direct | Self::MetalText => &[Tool::Slangc, Tool::Metal],
            Self::ThroughSpirv => &[Tool::Slangc, Tool::SpirvCross, Tool::Metal],
        }
    }
}

/// Fixed (structure): the files of a job, in its folder of work.
pub const LIBRARY_FILE: &str = "program.metallib";
const TEXT_FILE: &str = "program.metal";
const OBJECT_FILE: &str = "program.air";
const MODULE_FILE: &str = "module.spv";

/// One launch of a way: the program, and its arguments. A path of the folder of work is an
/// [`Argument::Work`], so that the key of a job names none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// The program.
    pub tool: Tool,
    /// Its arguments.
    pub args: Vec<Argument>,
}

/// One argument of a launch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    /// A text, the same on every machine.
    Text(OsString),
    /// The path of this file in the folder of work of the job.
    Work(&'static str),
    /// The folder of the module of the engine.
    EngineFolder,
    /// The option of the compiler of Metal that writes this folder by its name here wherever it
    /// stands in what a debugger reads: the library names no place of the machine.
    Unplaced(Place),
}

/// A folder whose place changes from one build to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The folder of work of the job.
    Work,
    /// The folder of the module of the engine.
    Engine,
    /// The folder of the shaders, where a compiler runs.
    Shaders,
    /// The folder of `slangc`, where it looks for its own modules.
    Tools,
}

impl Place {
    /// Its name in what a build gives.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Engine => "engine",
            Self::Shaders => "shaders",
            Self::Tools => "tools",
        }
    }

    /// The option of [`Argument::Unplaced`] for this place, at `folder` on this machine.
    pub fn unplaced(self, folder: &Path) -> OsString {
        let mut option = OsString::from("-fdebug-prefix-map=");
        option.push(folder);
        option.push("=");
        option.push(self.name());
        option
    }
}

impl Argument {
    /// It as a program receives it, each folder where `folder_of` says it is on this machine.
    pub fn placed<'a>(&self, folder_of: &dyn Fn(Place) -> &'a Path) -> OsString {
        match self {
            Self::Text(text) => text.clone(),
            Self::Work(file) => folder_of(Place::Work).join(file).into_os_string(),
            Self::EngineFolder => folder_of(Place::Engine).into(),
            Self::Unplaced(place) => place.unplaced(folder_of(*place)),
        }
    }
}

impl From<&str> for Argument {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

/// Arguments made of texts.
pub(crate) fn texts<const N: usize>(texts: [&str; N]) -> impl Iterator<Item = Argument> {
    texts.map(Argument::from).into_iter()
}

/// The option of `slangc` for a level.
pub const fn slangc_level(level: Optimization) -> &'static str {
    match level {
        Optimization::None => "-O0",
        Optimization::Size => "-O1",
        Optimization::Speed => "-O2",
    }
}

/// The option of the compiler of Metal for a level.
const fn metal_level(level: Optimization) -> &'static str {
    match level {
        Optimization::None => "-O0",
        Optimization::Size => "-Os",
        Optimization::Speed => "-O2",
    }
}

/// The options of the compiler of Metal for a mode, whose text says none.
const fn metal_math(math: MathMode) -> &'static [&'static str] {
    match math {
        MathMode::Fast => &[],
        MathMode::Precise => &["-fno-fast-math"],
    }
}

/// The program a way compiles.
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    /// The arguments that name the source, the entry, the stage, the axes and the level, for
    /// `slangc`.
    pub slangc: &'a [Argument],
    /// The entry point.
    pub entry: &'a str,
    /// The stage, as `spirv-cross` names it.
    pub spirv_cross_stage: &'static str,
    /// The level.
    pub level: Optimization,
    /// Whether it carries what a debugger reads.
    pub debug_info: bool,
    /// How its real numbers are reckoned.
    pub math: MathMode,
}

/// The launches of the way `route` for `program`, one after the other; the last writes
/// [`LIBRARY_FILE`].
pub fn commands(route: MetalRoute, program: Program<'_>) -> Vec<Command> {
    let slangc = |target: &[&str], out: &'static str| Command {
        tool: Tool::Slangc,
        args: program
            .slangc
            .iter()
            .cloned()
            .chain(texts(["-DT3DD_TARGET_METAL", "-target"]))
            .chain(target.iter().copied().map(Argument::from))
            .chain(texts(["-o"]))
            .chain([Argument::Work(out)])
            .collect(),
    };
    match route {
        MetalRoute::Direct => vec![slangc(
            &["metallib", "-capability", METAL_CAPABILITY],
            LIBRARY_FILE,
        )],
        MetalRoute::MetalText => {
            let mut launches = vec![slangc(
                &["metal", "-capability", METAL_CAPABILITY],
                TEXT_FILE,
            )];
            launches.extend(compiled_text(program));
            launches
        }
        MetalRoute::ThroughSpirv => {
            let cross = Command {
                tool: Tool::SpirvCross,
                args: [Argument::Work(MODULE_FILE)]
                    .into_iter()
                    .chain(texts([
                        "--msl",
                        "--msl-version",
                        METAL_NUMBER,
                        "--msl-framebuffer-fetch",
                        "--msl-decoration-binding",
                        "--entry",
                        program.entry,
                        "--stage",
                        program.spirv_cross_stage,
                        "--output",
                    ]))
                    .chain([Argument::Work(TEXT_FILE)])
                    .collect(),
            };
            let module = slangc(
                &[
                    "spirv",
                    "-fvk-use-scalar-layout",
                    "-fvk-use-entrypoint-name",
                ],
                MODULE_FILE,
            );
            let mut launches = vec![module, cross];
            launches.extend(compiled_text(program));
            launches
        }
    }
}

/// Fixed (structure): the launches that make a library of a text, the compiler then the linker.
const TEXT_LAUNCHES: usize = 2;

/// The launches that make a library of the text of Metal.
fn compiled_text(program: Program<'_>) -> [Command; TEXT_LAUNCHES] {
    let object = Command {
        tool: Tool::Metal,
        args: texts([
            "metal",
            METAL_STANDARD,
            METAL_SYSTEM,
            metal_level(program.level),
            "-fno-strict-aliasing",
        ])
        .chain(
            program
                .debug_info
                .then(|| {
                    [
                        "-gline-tables-only".into(),
                        // The folder it runs in: that of the shaders.
                        "-fdebug-compilation-dir=.".into(),
                        Argument::Unplaced(Place::Work),
                        Argument::Unplaced(Place::Engine),
                    ]
                })
                .into_iter()
                .flatten(),
        )
        .chain(metal_math(program.math).iter().copied().map(Argument::from))
        .chain(texts(["-c"]))
        .chain([Argument::Work(TEXT_FILE)])
        .chain(texts(["-o"]))
        .chain([Argument::Work(OBJECT_FILE)])
        .collect(),
    };
    let library = Command {
        tool: Tool::Metal,
        args: texts(["metallib"])
            .chain([Argument::Work(OBJECT_FILE)])
            .chain(texts(["-o"]))
            .chain([Argument::Work(LIBRARY_FILE)])
            .collect(),
    };
    [object, library]
}
