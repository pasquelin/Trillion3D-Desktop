//! Lists that state a rule of the maintainer. Only the maintainer extends or shrinks these
//! lists: a change to this file cites the decision of the maintainer that asks for it, and
//! the conformity review of a lot refuses a change that cites none.
//!
//! They are not settings: a setting can be changed by a commit of a project file, and these
//! lists would then let a lot weaken the rule they state. They move to the conformity
//! package with the lot that creates it (`docs/design/workspace.md`, §15.12).

/// Crates no member may depend on, whatever the kind of the dependency: the maths library
/// of the web engine is read by a preparatory bench and never enters the engine (DEC-122).
pub const REFUSED_DEPENDENCIES: [&str; 1] = ["trillion3d-math"];

/// Maths crates only the maths crate of the engine may depend on (DEC-072): every other
/// crate reaches them through it, so that what lies underneath changes in one place.
pub const RESERVED_DEPENDENCIES: [&str; 3] = ["glam", "wide", "ultraviolet"];

/// The only crate that may depend on the crates of [`RESERVED_DEPENDENCIES`].
pub const RESERVED_DEPENDENCIES_OWNER: &str = "t3dd_math";

/// The crates of the game mechanics the engine provides (DEC-205): each is a module, and
/// carries the module table of its manifest.
pub const MECHANIC_CRATES: [&str; 6] = [
    "t3dd_camera",
    "t3dd_save",
    "t3dd_inventory",
    "t3dd_dialogue",
    "t3dd_quest",
    "t3dd_ability",
];

/// The crates of the visual effects (DEC-202): never in a program built for the dedicated
/// server.
pub const EFFECT_CRATES: [&str; 3] = ["t3dd_effects", "t3dd_effects_render", "t3dd_effects_tools"];

/// The files that pin a compiler, relative to the root of the repository: the one of the
/// root only (DEC-118). The web export tool, which may pin a nightly compiler of its own
/// (DEC-212), adds its file here when its work package (P8b) places it.
pub const TOOLCHAIN_FILES: [&str; 1] = ["rust-toolchain.toml"];

/// The dependencies the check of the licences of the projects of `bench/` leaves out: the maths
/// library of the web engine, read by a preparatory bench under its own licence and never part
/// of the engine (`bench/prep-maths/README.md`, DEC-061).
pub const BENCH_LICENCE_EXCLUSIONS: [&str; 1] = ["trillion3d-math"];
