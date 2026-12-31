//! The ordinary tests of the build: the manifests, the counts and the keys without a compiler; the
//! jobs with a compiler of the tests (`jobs::COMPILER`), which writes what it finds. What only the
//! compilers of the machine can say is in `sealed_tests`.

#[cfg(all(unix, feature = "signing"))]
pub(crate) mod jobs;
mod settings;

use std::error::Error;
use std::path::{Path, PathBuf};

use t3dd_base::test_support::{TestFolder, write_file};

use crate::closure::Closure;
use crate::codes::{
    BINDING_OUTSIDE_CONVENTION, BUDGET_EXCEEDED, MANIFEST_INVALID, PUSH_BLOCK_SHAPE,
    SOURCE_MISSING, UNKNOWN_CAPABILITY,
};
use crate::manifest::{MANIFEST_FILE, Manifest, MathMode, SHADERS_FOLDER};
use crate::metal_chain::{self, Argument, MetalRoute, Optimization};
use crate::reflection::Reflection;
use crate::spirv::Module;
use crate::variants::{
    AxisUse, Budgets, axis_costs, check_budgets, is_shipped, pipeline_count, plan,
};

/// The outcome of a test: an error fails it.
pub(crate) type Outcome<T = ()> = Result<T, Box<dyn Error>>;

/// The manifest written in `text`, which no file holds.
fn manifest(text: &str) -> Result<Manifest, crate::BuildError> {
    Manifest::parse(text, PathBuf::new(), "shaders/manifest.toml")
}

/// A computation `one.fill` of the axes `axes`.
fn computation(axes: &str) -> String {
    format!(
        "[[recipe]]\nname = \"one.fill\"\nsort = \"compute\"\ngroup = [8, 8, 1]\n\
         entries = [{{ stage = \"compute\", source = \"fill.slang\", name = \"fill\" }}]\n\
         axes = [{axes}]\n"
    )
}

/// The root of the repository.
fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The budgets refuse the build before a compiler runs, and name the axis of the largest factor.
/// Faults: the check left out; the first axis named instead of the largest.
#[test]
fn budget_exceeded_fails_the_build() -> Outcome {
    let axes = "{ name = \"small\", values = 2, changes_interface = true }, \
                { name = \"large\", values = 9, changes_interface = true }";
    let read = manifest(&computation(axes))?;
    let refused = |programs_per_source, pipelines_per_recipe| {
        check_budgets(
            &read,
            Budgets {
                programs_per_source,
                pipelines_per_recipe,
            },
        )
    };
    assert_eq!(refused(18, 18), Ok(()));
    for (budgets, setting) in [
        ((18, 17), "shader_build.budget.pipelines_per_recipe"),
        ((17, 18), "shader_build.budget.programs_per_source"),
    ] {
        let Err(error) = refused(budgets.0, budgets.1) else {
            panic!("{budgets:?} is passed");
        };
        assert_eq!(error.code(), BUDGET_EXCEEDED);
        let said = error.to_string();
        assert!(said.contains("`large` of `one.fill`, x 9"), "{said}");
        assert!(said.contains(setting), "{said}");
    }
    Ok(())
}

/// An axis the last package had not is said added, with the programs and the pipelines before and
/// after it. Faults: the cost against the whole recipe instead of the recipe without the axis; an
/// axis already known said added.
#[test]
fn new_axis_reports_its_cost() -> Outcome {
    let axes = "{ name = \"old\", values = 4, changes_interface = true }, \
                { name = \"new\", values = 2, changes_interface = true }";
    let read = manifest(&computation(axes))?;
    let costs = axis_costs(&read.recipes[0], Some(&["old".to_owned()]));
    let [old, new] = costs.as_slice() else {
        panic!("one cost per axis: {costs:?}");
    };
    assert!(!old.added);
    assert!(new.added);
    assert_eq!((new.programs_before, new.programs), (4, 8));
    assert_eq!((new.pipelines_before, new.pipelines), (4, 8));
    assert_eq!(
        new.said(),
        "axis new: programs x 2 (4 to 8), bounded pipelines x 2 (4 to 8)"
    );
    Ok(())
}

/// The variant the others fall back on is one a shipped game draws, when there is one: its gate
/// creates it with them. Fault: the first of all taken, the gate creates one kept for development.
#[test]
fn the_fallback_of_a_recipe_is_shipped() -> Outcome {
    let left = "values = 3, changes_interface = true, development_only = [0]";
    for axes in [
        format!("{{ name = \"a\", {left} }}"),
        format!("{{ name = \"a\", {left} }}, {{ name = \"b\", values = 2 }}"),
    ] {
        let read = manifest(&computation(&axes))?;
        let recipe = &read.recipes[0];
        let made = plan(recipe, "shaders/manifest.toml")?;
        let fallback = &made.variants[made.branching];
        assert!(is_shipped(recipe, fallback), "{axes}: {fallback:?}");
        assert_eq!(fallback.axes[0], AxisUse::Value(1), "{axes}");
        let with_branches = made.variants.iter().any(|variant| variant.branching);
        assert_eq!(fallback.branching, with_branches, "{axes}");
    }
    Ok(())
}

/// The variants are as many as the count the budget bounds, their words in ascending order and each
/// once; a recipe whose axis leaves the interface alone has one more, with branches. Faults: the
/// variant with branches left out of the count; two axes on the same bits.
#[test]
fn variants_are_those_counted() -> Outcome {
    for (axes, pipelines, branching) in [
        ("", 1, 0),
        ("{ name = \"a\", values = 3 }", 4, 1),
        (
            "{ name = \"a\", values = 3 }, { name = \"b\", values = 2, changes_interface = true }",
            8,
            2,
        ),
        ("{ name = \"a\", values = 3, kind = \"branch\" }", 1, 0),
    ] {
        let read = manifest(&computation(axes))?;
        let recipe = &read.recipes[0];
        let made = plan(recipe, "shaders/manifest.toml")?;
        assert_eq!(pipeline_count(&recipe.axes), pipelines, "{axes}");
        assert_eq!(u64::try_from(made.variants.len())?, pipelines, "{axes}");
        let ascending = made
            .variants
            .is_sorted_by(|before, after| before.values < after.values);
        assert!(ascending, "{axes}");
        let with_branches = made.variants.iter().filter(|variant| variant.branching);
        assert_eq!(with_branches.count(), branching, "{axes}");
    }
    Ok(())
}

/// A manifest says the line of what it refuses. Faults: an unknown key passed in silence; a line
/// counted from zero.
#[test]
fn a_manifest_refuses_what_it_does_not_know() {
    /// Fixed (test): the line of the axes of [`computation`].
    const AXES_LINE: u32 = 6;
    for (text, line, word) in [
        ("[[recipe]]\nnane = \"a\"\n", 1, "nane"),
        (
            "\n[[structure]]\nname = \"A\"\nsource = \"../a.slang\"\n",
            2,
            "../a.slang",
        ),
        (
            "\n[[structure]]\nname = \"A\"\nsource = \"-o.slang\"\n",
            2,
            "-o.slang",
        ),
        ("[[recipe]\n", 1, ""),
        (
            &computation("{ name = \"a\", values = 2, development_only = [2] }"),
            AXES_LINE,
            "development_only",
        ),
        (
            &computation("{ name = \"a\", values = 2, development_only = [0, 1] }"),
            AXES_LINE,
            "every value",
        ),
        (
            &computation("{ name = \"a\", values = 2, kind = \"branch\", development_only = [0] }"),
            AXES_LINE,
            "no pipeline of its own",
        ),
        (
            &(computation("")
                + "slot = { family = \"f\", pass = \"p\" }\nneutral = true\ndevelopment_only = true\n"),
            1,
            "falls back on",
        ),
    ] {
        let Err(error) = manifest(text) else {
            panic!("{text} is taken");
        };
        assert_eq!(error.code(), MANIFEST_INVALID, "{text}");
        let said = error.to_string();
        assert!(
            said.starts_with(&format!("shaders/manifest.toml:{line}: ")),
            "{said}"
        );
        assert!(said.contains(word), "{said}");
    }
}

/// An entry point asks the precise mode in its manifest, fast otherwise; the mode reaches the
/// compiler that decides: `slangc`, which hands it on, and `metal` on the ways that launch it.
/// Faults: the key read and dropped; the option given to `slangc` alone on the way by a text.
#[test]
fn the_precise_mode_reaches_the_compiler_of_metal() -> Outcome {
    let fast = manifest(&computation(""))?;
    assert_eq!(fast.recipes[0].entries[0].math, MathMode::Fast);
    let said =
        computation("").replace("name = \"fill\" }", "name = \"fill\", math = \"precise\" }");
    let precise = manifest(&said)?;
    assert_eq!(precise.recipes[0].entries[0].math, MathMode::Precise);
    assert_eq!(MathMode::Precise.slangc_args(), ["-fp-mode", "precise"]);
    assert!(MathMode::Fast.slangc_args().is_empty());
    for route in MetalRoute::ALL {
        for math in [MathMode::Fast, MathMode::Precise] {
            let slangc: Vec<Argument> = metal_chain::texts(["fill.slang"])
                .chain(math.slangc_args().iter().copied().map(Argument::from))
                .collect();
            let commands = metal_chain::commands(
                route,
                metal_chain::Program {
                    slangc: &slangc,
                    entry: "fill",
                    spirv_cross_stage: "comp",
                    level: Optimization::Speed,
                    debug_info: false,
                    math,
                },
            );
            let gives = |option: &str| {
                let option = Argument::from(option);
                commands
                    .iter()
                    .any(|command| command.args.contains(&option))
            };
            let asked = math == MathMode::Precise;
            assert_eq!(gives("-fp-mode"), asked, "{route:?} {math:?}");
            let by_metal = asked && route != MetalRoute::Direct;
            assert_eq!(gives("-fno-fast-math"), by_metal, "{route:?} {math:?}");
        }
    }
    Ok(())
}

/// A source compiled outside its recipes takes the mode its manifest asks, however the entry points
/// are written. Fault: the lists of tables in line read alone, a `[[recipe.entries]]` compiled fast.
#[cfg(feature = "signing")]
#[test]
fn a_source_alone_takes_the_mode_of_its_manifest() -> Outcome {
    let folder = TestFolder::new("asked-beside");
    let source = folder.path().join("fill.slang");
    assert_eq!(MathMode::asked_beside(&source)?, MathMode::Fast);
    for (entries, asked) in [
        (
            "entries = [{ source = \"fill.slang\", math = \"precise\" }]",
            MathMode::Precise,
        ),
        (
            "[[recipe.entries]]\nsource = \"fill.slang\"\nmath = \"precise\"",
            MathMode::Precise,
        ),
        (
            "entries = [{ source = \"other.slang\", math = \"precise\" }]",
            MathMode::Fast,
        ),
    ] {
        let text = format!("[[recipe]]\nname = \"one.fill\"\n{entries}\n");
        write_file(&folder.path().join(MANIFEST_FILE), &text);
        assert_eq!(MathMode::asked_beside(&source)?, asked, "{entries}");
    }
    Ok(())
}

/// The shape of a block of pushed data is refused by its field, before any driver sees it. Faults:
/// the vector of three passed; the size not checked.
#[test]
fn a_push_block_of_another_shape_is_refused() -> Outcome {
    let word = |name: &str, offset: u32| {
        format!(
            r#"{{"name":"{name}","type":{{"kind":"scalar","scalarType":"uint32"}},"binding":{{"offset":{offset},"size":4}}}}"#
        )
    };
    let three = r#"{"name":"three","type":{"kind":"vector","elementCount":3,"elementType":{"kind":"scalar","scalarType":"float32"}},"binding":{"offset":0,"size":12}}"#;
    let whole = [0, 4, 8, 12]
        .map(|at| word(&format!("w{at}"), at))
        .join(",");
    for (fields, refused) in [
        (whole, None),
        (format!("{three},{}", word("last", 12)), Some("three")),
        (word("alone", 0), Some("alone")),
    ] {
        let json = format!(
            r#"{{"parameters":[{{"name":"push","binding":{{"kind":"pushConstantBuffer","index":0}},"type":{{"elementType":{{"name":"Block","fields":[{fields}]}}}}}}]}}"#
        );
        let block = Reflection::read(json.as_bytes(), "a")?
            .push_block()?
            .ok_or("a block")?;
        match (block.check_push_shape(), refused) {
            (Ok(()), None) => {}
            (Err(error), Some(field)) => {
                assert_eq!(error.code(), PUSH_BLOCK_SHAPE);
                assert!(error.to_string().contains(field), "{error}");
            }
            (result, _) => panic!("{refused:?}: {result:?}"),
        }
    }
    Ok(())
}

/// A resource bound anywhere but where the convention says is refused by its name. Fault: the space
/// of the binding not read.
#[test]
fn a_binding_outside_the_convention_is_refused() -> Outcome {
    let bound = |index: u32, space: u32| {
        format!(
            r#"{{"parameters":[{{"name":"mine","binding":{{"kind":"descriptorTableSlot","index":{index},"space":{space}}}}}]}}"#
        )
    };
    assert_eq!(
        Reflection::read(bound(1, 0).as_bytes(), "a")?.check_bindings(),
        Ok(())
    );
    for (index, space) in [(3, 0), (0, 1)] {
        let Err(error) = Reflection::read(bound(index, space).as_bytes(), "a")?.check_bindings()
        else {
            panic!("{index} {space} is taken");
        };
        assert_eq!(error.code(), BINDING_OUTSIDE_CONVENTION);
        assert!(error.to_string().contains("`mine`"), "{error}");
    }
    Ok(())
}

/// What an entry point takes for itself is refused, but for what the card gives it. Fault: the
/// parameters of the whole source read alone.
#[test]
fn a_parameter_of_an_entry_point_is_refused_unless_the_card_gives_it() -> Outcome {
    let taking = |binding: &str| {
        format!(
            r#"{{"entryPoints":[{{"name":"go","parameters":[{{"name":"at","semanticName":"SV_X"}},{{"name":"mine"{binding}}}]}}]}}"#
        )
    };
    let check = |text: &str| Reflection::read(text.as_bytes(), "a")?.check_bindings();
    assert_eq!(check(&taking("")), Ok(()));
    let varying = r#","binding":{"kind":"varyingInput","index":0}"#;
    assert_eq!(check(&taking(varying)), Ok(()));
    let uniform = r#","binding":{"kind":"uniform","offset":0,"size":4}"#;
    let Err(error) = check(&taking(uniform)) else {
        panic!("a pushed word of the entry point is taken");
    };
    assert_eq!(error.code(), BINDING_OUTSIDE_CONVENTION);
    assert!(error.to_string().contains("`mine`"), "{error}");
    Ok(())
}

/// The hash of a structure says the fields of those it holds, and its longest array counts theirs.
/// Fault: a structure held known by its name alone, two of its fields exchanged and the package
/// taken.
#[test]
fn the_layout_of_a_structure_says_those_it_holds() -> Outcome {
    let outer = |first: &str, second: &str| -> Outcome<crate::reflection::Layout> {
        let array = r#"{"kind":"array","elementCount":40,"elementType":{"kind":"scalar","scalarType":"float32"}}"#;
        let json = format!(
            r#"{{"parameters":[{{"name":"held","type":{{"resultType":{{"kind":"struct","name":"Outer","fields":[{{"name":"inner","binding":{{"offset":0,"size":320}},"type":{{"kind":"struct","name":"Inner","fields":[{{"name":"{first}","binding":{{"offset":0,"size":160}},"type":{array}}},{{"name":"{second}","binding":{{"offset":160,"size":160}},"type":{array}}}]}}}}]}}}}}}]}}"#
        );
        Ok(Reflection::read(json.as_bytes(), "a")?.element_of("held")?)
    };
    let layout = outer("a", "b")?;
    assert_ne!(layout.hash(), outer("b", "a")?.hash());
    assert_eq!(layout.fields[0].kind.longest(), 40);
    Ok(())
}

/// The bytes of a module of SPIR-V that declares `capabilities`, its head numbered `bound`.
pub(crate) fn module_of(bound: u32, capabilities: &[u32]) -> Vec<u8> {
    /// Fixed (standard): the first word of a module, and the version 1.6.
    const HEAD: [u32; 2] = [0x0723_0203, 0x0001_0600];
    /// Fixed (standard): `OpCapability`, two words long.
    const CAPABILITY: u32 = 2 << 16 | 17;
    HEAD.into_iter()
        .chain([0, bound, 0])
        .chain(capabilities.iter().flat_map(|held| [CAPABILITY, *held]))
        .flat_map(u32::to_le_bytes)
        .collect()
}

/// The capabilities of a module are read from its bytes: the floor of the engine asks nothing, the
/// read of the size of a texture included; one no table knows is refused by its number. Fault: an
/// unknown capability passed in silence.
#[test]
fn capabilities_of_a_module_are_those_of_the_tables() -> Outcome {
    /// Fixed (standard): `Shader`, `ImageQuery`, and a number the standard gives to nothing.
    const KNOWN: [u32; 2] = [1, 50];
    const UNKNOWN: u32 = 65_000;
    let mut needs = Vec::new();
    Module::read(&module_of(1, &KNOWN), "a")?.needs("a", &mut needs)?;
    assert!(needs.is_empty(), "{needs:?}");
    let Err(error) = Module::read(&module_of(1, &[UNKNOWN]), "a")?.needs("a", &mut needs) else {
        panic!("an unknown capability is taken");
    };
    assert_eq!(error.code(), UNKNOWN_CAPABILITY);
    assert!(error.to_string().contains("65000"), "{error}");
    Ok(())
}

/// What a debugger reads in a module names no folder of the machine: each is written by its name, the
/// longest first, and a folder whose name only begins alike stays. Faults: the texts left as `slangc`
/// writes them, which keep the account of who builds (request 324); the length of the instruction not
/// written again.
#[test]
fn a_module_names_no_folder_of_the_machine() -> Outcome {
    /// Fixed (standard): `OpString`.
    const STRING: u32 = 7;
    let module = |text: &str| {
        let mut held = text.as_bytes().to_vec();
        held.push(0);
        held.resize(held.len().next_multiple_of(4), 0);
        let count = u32::try_from(held.len() / 4 + 2).unwrap_or_default();
        let mut bytes = module_of(9, &[1]);
        bytes.extend([count << 16 | STRING, 5].map(u32::to_le_bytes).concat());
        bytes.extend(held);
        bytes.extend(&module_of(9, &[50])[20..]);
        bytes
    };
    let places = [
        ("/ann".to_owned(), "shaders"),
        ("/ann/tools/bin".to_owned(), "tools"),
        (String::new(), "work"),
    ];
    for (given, wanted) in [
        ("/ann/a.slang", "shaders/a.slang"),
        (
            "-I \"/ann/tools/bin\" -I \"/ann\" -g",
            "-I \"tools\" -I \"shaders\" -g",
        ),
        ("/annex/a.slang", "/annex/a.slang"),
        ("a.slang", "a.slang"),
    ] {
        let written = Module::read(&module(given), "a")?.without_places(&places)?;
        assert!(written == module(wanted), "{given}");
    }
    Ok(())
}

/// Every generated text of the repository holds the hash of its sources and its own, read again
/// without a compiler: a source changed without `shader_build.bindings.generate`, or a text changed
/// by hand, fails on every machine. Fault: a field added to `meshlet.slang` alone.
#[test]
fn generated_files_follow_the_hash_of_their_sources() -> Outcome {
    let mut read = 0;
    for entry in std::fs::read_dir(repository().join("crates"))? {
        let path = entry?.path().join(SHADERS_FOLDER).join(MANIFEST_FILE);
        if !path.is_file() {
            continue;
        }
        let shown = path.display().to_string();
        let held = Manifest::read(&path, &shown)?;
        let Some(generated) = held.generated_file() else {
            continue;
        };
        let text = std::fs::read_to_string(&generated)?;
        assert_eq!(
            crate::bindings::check_hashes(&held, &text)?,
            None,
            "{shown}"
        );
        read += 1;
    }
    assert!(read > 0, "the repository has generated texts");
    Ok(())
}

/// A shipped game creates one pipeline of the final pass per format an output of the standard range
/// takes, none of the half float target no window has, and none that lays a painted interface over a
/// view. Fault to be seen: the recipe of that target without `development_only`, six pipelines.
#[test]
fn a_shipped_game_creates_two_pipelines_of_the_final_pass() -> Outcome {
    let folder = repository().join("crates/t3dd_screen_pass/shaders");
    let read = Manifest::read(&folder.join(MANIFEST_FILE), MANIFEST_FILE)?;
    let mut shipped = Vec::new();
    let mut made = 0;
    for recipe in &read.recipes {
        let variants = plan(recipe, MANIFEST_FILE)?.variants;
        made += variants.len();
        let reached = variants
            .iter()
            .filter(|variant| is_shipped(recipe, variant));
        shipped.extend(reached.map(|_| recipe.name.as_str()));
    }
    assert_eq!(
        shipped,
        ["screen_pass.final_bgra8", "screen_pass.final_rgba8"]
    );
    assert_eq!(made, 8, "the six others stay in the package");
    Ok(())
}

/// The files a source takes in are found however its lines are written, and a form this reading does
/// not follow is refused with its line, as is a file out of the folder of the shaders. Faults: a line
/// read alone, an `import` cut in two left out of the hash; a macro passed in silence, its file
/// changed and nothing compiled again; the `..` followed out of the folder.
#[test]
fn every_file_a_source_takes_in_is_in_its_closure() -> Outcome {
    let folder = TestFolder::new("closure");
    let shaders = folder.path().join("shaders");
    write_file(&folder.path().join("out.slang"), "// Out of the folder.\n");
    write_file(&shaders.join("sub/part-one.slang"), "// A part.\n");
    write_file(&shaders.join("part.slang"), "// Another.\n");
    let closure = |text: &str| {
        write_file(&shaders.join("a.slang"), text);
        Closure::read(&shaders, "shaders", ["a.slang"])
    };
    for text in [
        "#include \"sub/part-one.slang\"\n",
        "#/**/ include \\\n  \"sub/part-one.slang\"\n",
        "__exported import sub.part_one;\n",
        "import\n    sub.part_one\n;\n",
        "__import part; import sub.part_one;\n",
        "static const int QUOTE = '\"'; import sub.part_one;\n",
        "#define SAID \"a \\\" // b\"\nimport sub.part_one;\n",
        "\u{feff}#include \"sub/part-one.slang\"\n",
        "namespace N { import \"sub/part-one.slang\"; }\n",
        "#define TAKE import sub.part_one;\nTAKE\n",
    ] {
        assert!(
            closure(text)?.texts().any(|held| held == "// A part.\n"),
            "{text}"
        );
    }
    for text in [
        "// import sub.part_two;\n/* #include \"none.slang\" */\n",
        "static const uint important = 1; // \"import\"\n",
        "#ifdef NEVER\n#error the import is off\n#endif\n",
    ] {
        assert_eq!(closure(text)?.texts().count(), 1, "{text}");
    }
    for text in [
        "\n#define FILE \"sub/part-one.slang\"\n#include FILE\n",
        "\n\n#include <sub/part-one.slang>\n",
        "\n\n#include \"../out.slang\"\n",
        "\n\nimport absent;\n",
    ] {
        let Err(error) = closure(text) else {
            panic!("{text} is taken");
        };
        assert_eq!(error.code(), SOURCE_MISSING, "{text}");
        let said = error.to_string();
        assert!(said.starts_with("shaders/a.slang:3: "), "{said}");
    }
    Ok(())
}

/// `slangc` is the one of the setting, then of the variable, then of the path of the system; one
/// named that is not there is refused, never replaced. Faults: the path before the variable; a
/// missing one named that falls back on the next.
#[test]
fn slangc_found_in_the_shared_order() -> Outcome {
    let folder = TestFolder::new("slangc-order");
    let program = format!("slangc{}", std::env::consts::EXE_SUFFIX);
    for place in ["setting", "variable", "path"] {
        let file = folder.path().join(place).join(&program);
        write_file(&file, "");
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    }
    let at = |place: &str| folder.path().join(place).join(&program);
    let find = |setting: &str, variable: Option<&str>| {
        crate::tools::Tool::Slangc.find(
            folder.path(),
            &crate::request::ToolPaths {
                slangc: setting.to_owned(),
                slangc_variable: variable.map(Into::into),
                search: Some(folder.path().join("path").into_os_string()),
                ..Default::default()
            },
        )
    };
    let setting = format!("setting/{program}");
    let variable = format!("variable/{program}");
    assert_eq!(find(&setting, Some(&variable))?, at("setting"));
    assert_eq!(find("", Some(&variable))?, at("variable"));
    assert_eq!(find("", None)?, at("path"));
    for (setting, variable) in [("absent", None), ("", Some("absent"))] {
        let Err(error) = find(setting, variable) else {
            panic!("an absent one is replaced");
        };
        assert_eq!(error.code(), crate::codes::TOOL_MISSING);
    }
    Ok(())
}

/// The names of the commands, in clear beside their declaration. Fault: a command renamed.
#[test]
fn declared_names() {
    t3dd_command::test_support::assert_names_pinned(
        &crate::commands::shader_build::SET,
        &[
            "shader_build.artifact.export",
            "shader_build.bindings.generate",
            "shader_build.cancel",
            "shader_build.check",
            "shader_build.job_cache.clear",
            "shader_build.job_cache.status",
            "shader_build.job_cache.trim",
            "shader_build.run",
            "shader_build.source.list",
            "shader_build.status",
            "shader_build.variants.list",
        ],
    );
}
