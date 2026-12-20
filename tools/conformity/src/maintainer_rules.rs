//! Lists that state a rule of the maintainer. Only the maintainer extends or shrinks these
//! lists: a change to this file cites the decision of the maintainer that asks for it, and
//! the conformity review of a lot refuses a change that cites none.
//!
//! They are not settings: a setting can be changed by a commit of a project file, and these
//! lists would then let a lot weaken the rule they state (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, §15.12).
//! `xtask` reads the lists of the crate graph from here.

/// Crates no member may depend on, whatever the kind of the dependency: the maths library
/// of the web engine is read by a preparatory bench and never enters the engine (DEC-122).
pub const REFUSED_DEPENDENCIES: &[&str] = &["trillion3d-math"];

/// Maths crates only the maths crate of the engine may depend on (DEC-072): every other
/// crate reaches them through it, so that what lies underneath changes in one place.
pub const RESERVED_DEPENDENCIES: &[&str] = &["glam", "wide", "ultraviolet"];

/// The only crate that may depend on the crates of [`RESERVED_DEPENDENCIES`].
pub const RESERVED_DEPENDENCIES_OWNER: &str = "t3dd_math";

/// The crates of the game mechanics the engine provides (DEC-205): each is a module, and
/// carries the module table of its manifest.
pub const MECHANIC_CRATES: &[&str] = &[
    "t3dd_camera",
    "t3dd_save",
    "t3dd_inventory",
    "t3dd_dialogue",
    "t3dd_quest",
    "t3dd_ability",
];

/// The crates of the visual effects (DEC-202): never in a program built for the dedicated
/// server.
pub const EFFECT_CRATES: &[&str] = &["t3dd_effects", "t3dd_effects_render", "t3dd_effects_tools"];

/// The files that pin a compiler, relative to the root of the repository: the one of the
/// root only (DEC-118). The web export tool, which may pin a nightly compiler of its own
/// (DEC-212), adds its file here when its work package (P8) places it.
pub const TOOLCHAIN_FILES: &[&str] = &["rust-toolchain.toml"];

/// The dependencies the check of the licences of the projects of `bench/` leaves out: the maths
/// library of the web engine, read by a preparatory bench under its own licence and never part
/// of the engine (`bench/prep-maths/README.md`, DEC-061).
pub const BENCH_LICENCE_EXCLUSIONS: &[&str] = &["trillion3d-math"];

/// The crates exempt from the validation gate: those of work package P0, which has no design
/// to validate (DEC-013). Moving a crate to `P0` in its manifest or in `tools/crates.tsv` does
/// not add it here.
pub const GATE_EXEMPT: &[&str] = &["t3dd_profiling"];

/// The scripts allowed outside Rust, relative to the root of the repository: the list of the
/// steps of the checks, which holds no logic of its own (DEC-100, DEC-224 answer A1).
pub const ADMITTED_SCRIPTS: &[&str] = &["tools/check.sh"];

/// The extensions of the C and C++ files, refused anywhere in the repository, in any case
/// (docs/regles/04-stack-imposee.md, "Langage"): sources, headers and the bodies a header takes
/// in, the units of a module of C++, and the dialects of C++ for the cards (DEC-368).
// One group a line, each after its comment, as below.
#[rustfmt::skip]
pub const C_EXTENSIONS: &[&str] = &[
    // Sources.
    "c", "cc", "cp", "cpp", "cxx", "c++",
    // Headers, and the bodies of templates and of inline functions a header takes in.
    "h", "hh", "hp", "hpp", "hxx", "h++", "inl", "ipp", "ixx", "tcc", "tpp", "txx",
    // The units of a module (`ixx`, above, is one too).
    "ccm", "cppm", "cxxm", "c++m", "mpp",
    // The dialects for the cards.
    "cu", "cuh", "cl", "clcpp", "hip",
];

/// The extensions of the source files in a language other than Rust or Slang, refused in any
/// case (docs/regles/04-stack-imposee.md, "Langage"): Objective-C, Swift, Metal, WGSL, HLSL,
/// GLSL and the stages of a shader written in it, ray tracing stages included, effect files;
/// then the common scripting languages: Python, JavaScript and TypeScript, Ruby, Perl, Lua,
/// PHP, PowerShell, the command files of Windows and the shells. The mesh and task stages of a
/// shader are refused by their first line, not by their extension (`SHADER_STAGE_EXTENSIONS`).
// One group of languages a line, each after its comment: the formatter would glue the comments
// to the ends of the lines before them.
#[rustfmt::skip]
pub const OTHER_LANGUAGE_EXTENSIONS: &[&str] = &[
    // Objective-C, Swift, Metal, WGSL, HLSL, effects.
    "m", "mm", "swift", "metal", "wgsl", "hlsl", "hlsli", "fx",
    // GLSL and its stages, ray tracing included.
    "glsl", "vert", "frag", "comp", "geom", "tesc", "tese", "rgen", "rint", "rahit", "rchit",
    "rmiss", "rcall",
    // Python.
    "py", "pyw", "pyi",
    // JavaScript and TypeScript.
    "js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx",
    // Ruby, Perl, Lua, PHP.
    "rb", "pl", "pm", "lua", "php",
    // PowerShell and the command files of Windows.
    "ps1", "psm1", "psd1", "bat", "cmd",
    // The shells.
    "sh", "bash", "zsh", "ksh",
];

/// The extensions of the mesh and task stages of a shader: also the extensions of data files,
/// so such a file is refused only when its first useful line is a version directive of a
/// shading language.
pub const SHADER_STAGE_EXTENSIONS: &[&str] = &["mesh", "task"];

/// Words the vocabulary check lets through although they hold a refused root, written in lower
/// case, the words of an identifier joined (`ab_cd` is `abcd`): a word equal to one, or words
/// that, joined from where the root is found, start with one. Empty: the maintainer extends it
/// when a word is refused wrongly (DEC-018).
pub const ADMITTED_WORDS: &[&str] = &[];
