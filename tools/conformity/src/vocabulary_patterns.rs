//! The patterns that name the engine studied, Unreal Engine: the only code of the repository
//! that names it (DEC-119), and the only file the vocabulary check leaves out, by its exact
//! path (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, §15.7). Its messages and the comments that explain a
//! pattern stay here.
//!
//! Every pattern is exported ([`pattern`]): the tests make their cases from it at run time,
//! in a temporary folder, so that no case writes a refused name in a file of the repository.

/// The path of this file, relative to the root of the repository: the one file the
/// vocabulary check does not read.
pub const PATTERNS_FILE: &str = "tools/conformity/src/vocabulary_patterns.rs";

/// The one line of the repository, out of this file, that may hold a refused name: the name shown
/// for one profile of the navigation of the editor, granted by the maintainer on 2026-12-23
/// (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`,
/// « Choix du mainteneur »): the path of its file, and the whole line. It passes once in that
/// file; the same line elsewhere, or any other line there, is refused.
pub const SHOWN_NAME_LINE: (&str, &str) = (
    "crates/t3dd_editor/src/navigation_profile.rs",
    "pub(crate) const SHOWN_NAME_OF_WALK_AND_FLY: &str = \"Unreal\";",
);

/// The roots refused wherever they stand in a word: Unreal's own name, its object model
/// (`UObject`, `UClass`, `UStruct`, `UProperty`, `UFunction`), its visual scripting
/// (Blueprint, Kismet), its systems (Nanite, Niagara, MegaLights, the task graph, the I/O
/// store, the asset files), its publisher, and the name of its sky component, found in an
/// example of `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Written in lower case, compared without case. A root is refused where
/// it starts inside a word, the words glued to that one by a capital joined to it: a word that
/// holds one (`xblueprints`), or words cut by a change of case (`GUObjectArray`, `MegaLights`);
/// never across `_` or `-` (`menu_class` passes). A root that starts a word is refused with the
/// words after it joined across anything (`task_graph`, `u_object`). A root that starts only
/// past a word is found from the word it starts in.
pub const CONTAINED_ROOTS: &[&str] = &[
    "unreal",
    "uobject",
    "uclass",
    "ustruct",
    "uproperty",
    "ufunction",
    "blueprint",
    "kismet",
    "nanite",
    "niagara",
    "megalight",
    "taskgraph",
    "iostore",
    "uasset",
    "epicgame",
    "skyatmosphere",
];

/// The roots refused only where a word starts: the major versions of Unreal (`UE4`, `UE5`:
/// `blue4` is no version), and `RHI`, its word for the layer over the graphics APIs, which
/// names nothing here (DEC-027; the layer is `gpu`). An identifier whose words, joined from
/// one of them, start with one is refused: `UE5`, `ue_5`, `RHIDevice`, `rhi_buffer`.
pub const LEADING_ROOTS: &[&str] = &["ue4", "ue5", "rhi"];

/// The name of Unreal's global illumination, Lumen, also a unit of light: refused as the name
/// of a system, never as the unit. In a text: a word that starts with it and goes on
/// (`lumensurface`), the word followed by one of [`SHARED_UNIT_SYSTEM_WORDS`] (`lumen_gi`,
/// `lumens_gi`, `LumenScene`), and `Lumen` followed by a word joined by its capital
/// (`LumenCard`). In a file or folder name, in any case: every `lumen`, but the plural unit
/// that ends a word (`lumens.rs`, `lumens_per_watt.rs`), unless one of
/// [`SHARED_UNIT_SYSTEM_WORDS`] follows it (`lumens_gi`).
pub const SHARED_UNIT: &str = "lumen";

/// The plural of [`SHARED_UNIT`], the unit of luminous flux.
pub const SHARED_UNIT_PLURAL: &str = "lumens";

/// The words that, after [`SHARED_UNIT`], name a part of Unreal's global illumination: its scene,
/// its abbreviation, its surface cards, its probes, its traces and its reflections.
pub const SHARED_UNIT_SYSTEM_WORDS: &[&str] =
    &["scene", "gi", "card", "probe", "trace", "reflection"];

/// The extensions of the files of Unreal, refused anywhere in the repository, in any case:
/// its shaders (`usf`, `ush`), its plugin and project descriptions, its assets and its maps.
pub const ENGINE_FILE_EXTENSIONS: &[&str] =
    &["usf", "ush", "uplugin", "uproject", "uasset", "umap"];

/// The endings of the build descriptions of Unreal's modules and targets, written in C#,
/// refused in any case.
pub const ENGINE_BUILD_FILE_ENDINGS: &[&str] = &[".Build.cs", ".Target.cs"];

/// The languages of a code block of the documentation that are Unreal's shaders; the C, C++
/// and shading languages are named by the documentation check.
pub const ENGINE_SHADER_LANGUAGES: &[&str] = &["usf", "ush"];

/// The markers of Unreal's C++ in a text: its reflection macros and its text macro.
pub const ENGINE_CODE_MARKERS: &[&str] = &[
    "UCLASS(",
    "USTRUCT(",
    "UPROPERTY(",
    "UFUNCTION(",
    "GENERATED_BODY",
    "TEXT(\"",
];

/// The folders of Unreal's source tree, as a text names them.
pub const ENGINE_SOURCE_FOLDERS: &[&str] = &[
    "Engine/Source",
    "Source/Runtime/",
    "Source/Editor/",
    "Source/Developer/",
    "Source/Programs/",
];

/// The extensions of the source files of Unreal's tree, as a text names them, after a letter,
/// a digit or `_`: its C++ files and its shaders. A header, `.h`, counts only after as many such
/// characters as the setting `dev.conformity.header_stem_chars` asks (`File.h`, not `x.h`, by
/// default).
pub const ENGINE_SOURCE_EXTENSIONS: &[&str] = &["cpp", "hpp", "inl", "usf", "ush"];

/// The letters that start Unreal's identifiers: a one-letter prefix, then a name with a capital
/// initial (`FVector`, `UWorld`, `AActor`, `EBlendMode`, `TArray`, `SWidget`, `IModule`).
pub const ENGINE_IDENTIFIER_PREFIXES: &str = "FUAETSI";

/// The identifiers of that form a spec or a design may write: the object of Unreal's object
/// model, which the specs study under its own name.
pub const ENGINE_IDENTIFIERS_ALLOWED: &[&str] = &["UObject", "UObjects"];

/// What a refusal of the vocabulary says. The messages name no engine: the engine studied is
/// named only by the patterns above.
pub const REFUSED_NAME: &str =
    "a name of the studied engine (DEC-018): the engine has names of its own";

/// What a refusal of a file of Unreal says.
pub const ENGINE_FILE: &str = "a file of the studied engine: no line of it enters the repository";

/// What a marker of Unreal's code in the documentation says.
pub const ENGINE_CODE: &str = "a marker of the studied engine's code in docs/";

/// What a path of Unreal's source in the documentation says.
pub const ENGINE_SOURCE_PATH: &str =
    "a path or a file name of the studied engine's source in docs/: its paths live in .ue-ref/";

/// What the warning on an identifier of Unreal's form says.
pub const ENGINE_LIKE_IDENTIFIER: &str =
    "an identifier in the form of the studied engine's in a spec or a design: check by hand";

/// The pattern of `kind` at `index`, for the tests that make their cases at run time: `root`
/// (the contained roots, then the leading ones), `unit` (0: the name shared with a unit, 1: its plural),
/// `unit-word`, `extension`, `build-ending`, `marker`, `folder`, `source-extension`,
/// `identifier-allowed`. `None` past the end, or for another kind.
pub fn pattern(kind: &str, index: usize) -> Option<&'static str> {
    let list: &[&'static str] = match kind {
        "root" => {
            return CONTAINED_ROOTS
                .iter()
                .chain(LEADING_ROOTS.iter())
                .nth(index)
                .copied();
        }
        "unit" => &[SHARED_UNIT, SHARED_UNIT_PLURAL],
        "unit-word" => SHARED_UNIT_SYSTEM_WORDS,
        "extension" => ENGINE_FILE_EXTENSIONS,
        "build-ending" => ENGINE_BUILD_FILE_ENDINGS,
        "marker" => ENGINE_CODE_MARKERS,
        "folder" => ENGINE_SOURCE_FOLDERS,
        "source-extension" => ENGINE_SOURCE_EXTENSIONS,
        "identifier-allowed" => ENGINE_IDENTIFIERS_ALLOWED,
        _ => return None,
    };
    list.get(index).copied()
}
