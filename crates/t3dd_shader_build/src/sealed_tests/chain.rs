//! What the compilers give, read again: the structures, the bindings, the blocks of pushed data, the
//! capabilities, and the seal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use t3dd_base::test_support::{TestFolder, files_under, write_file};
use t3dd_collections::intern;
use t3dd_gpu::conformance::open_reference;
use t3dd_gpu::{GpuError, SealedArtifact};
use t3dd_shader_package::format::{PackageApi, Stage};
use t3dd_shader_package::{PackageBytes, read_package};

use crate::closure::Closure;
use crate::codes::{BINDING_OUTSIDE_CONVENTION, PUSH_BLOCK_SHAPE};
use crate::commands::findings;
use crate::request::{BuildGoal, BuildProfile, BuildRequest, ManifestFile};
use crate::spirv::Module;
use crate::tests::Outcome;
use crate::tests::jobs::{built, request_of};
use crate::tools::Tool;

/// Fixed (test): what a test says without the compiler.
const NO_SLANGC: &str = "skipped: no slangc";

/// Fixed (test): the seed of a key nobody trusts.
const FOREIGN_SEED: [u8; crate::signing::SEED_BYTES] = [7; crate::signing::SEED_BYTES];

/// The folder of the shaders of these tests.
fn trial_shaders() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sealed_tests/shaders")
}

/// The build of the shaders of `folder` for Metal by the compilers of the machine, sealed by its key;
/// `None`, said "skipped", without `slangc`.
pub(super) fn chain(folder: &Path, kept: &Path) -> Option<BuildRequest> {
    let mut request = request_of(folder, kept, &[PackageApi::Metal]);
    let options = &mut request.options;
    options.tools.slangc_variable = std::env::var_os(crate::signing::SLANGC_VARIABLE);
    options.tools.search = std::env::var_os("PATH");
    options.root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    options.user_data = t3dd_user_folders::read_user_folders().data;
    if Tool::Slangc.find(&options.root, &options.tools).is_err() {
        eprintln!("{NO_SLANGC}");
        return None;
    }
    Some(request)
}

/// The build of the shaders of these tests.
pub(super) fn trial(kept: &Path) -> Option<BuildRequest> {
    chain(&trial_shaders(), kept)
}

/// The bytes of the one package of `request`.
pub(super) fn package(request: &BuildRequest) -> Outcome<PackageBytes> {
    let report = built(request)?;
    let failures: Vec<_> = report.failures.iter().map(|held| &held.error).collect();
    let [package] = report.packages.as_slice() else {
        return Err(format!("one package: {failures:?}").into());
    };
    let file = request.options.cache_dir.join("package.t3dshaders");
    std::fs::write(&file, &package.bytes)?;
    Ok(PackageBytes::read_file(&file, u64::MAX)?)
}

/// Copies the shaders of these tests in `folder`, as a crate has them: the folder of the shaders.
fn copied(folder: &Path) -> Outcome<PathBuf> {
    let shaders = folder.join("crate/shaders");
    std::fs::create_dir_all(&shaders)?;
    for name in ["manifest.toml", "paint.slang", "cover.slang"] {
        std::fs::copy(trial_shaders().join(name), shaders.join(name))?;
    }
    Ok(shaders)
}

/// Runs `slangc` on the source `source` with `args`: what it wrote as its reflection.
fn reflection(request: &BuildRequest, source: &Path, args: &[&str]) -> Outcome<Value> {
    let folder = source.parent().ok_or("a folder")?;
    let options = &request.options;
    let compiler = Tool::Slangc.find(&options.root, &options.tools)?;
    let out = options.cache_dir.join("reflection.json");
    std::fs::create_dir_all(&options.cache_dir)?;
    let ran = Command::new(compiler)
        .current_dir(folder)
        .arg(source)
        .args(args)
        .args(["-matrix-layout-column-major", "-DT3DD_AXIS_CURVE=0", "-I"])
        .arg(options.root.join(crate::closure::BINDING_FOLDER))
        .arg("-reflection-json")
        .arg(&out)
        .arg("-o")
        .arg(options.cache_dir.join("compiled"))
        .output()?;
    if !ran.status.success() {
        return Err(String::from_utf8_lossy(&ran.stderr).into_owned().into());
    }
    Ok(serde_json::from_slice(&std::fs::read(out)?)?)
}

/// The files under `folder`, by their path in it.
fn files_of(folder: &Path) -> Outcome<BTreeMap<PathBuf, Vec<u8>>> {
    files_under(folder)?
        .into_iter()
        .map(|path| {
            Ok((
                path.strip_prefix(folder)?.to_path_buf(),
                std::fs::read(&path)?,
            ))
        })
        .collect()
}

/// The compilers of the machine give the same package from the same sources, in two folders, with
/// and without what a debugger reads (EX-4). Faults: the library given by `slangc` alone, which keeps
/// for the debugger the drawn names of its temporary files (request 324); the folder of work or the one
/// of the module of the engine left as it is; the module of SPIR-V, which the cache keeps, left with
/// the paths `slangc` writes for the debugger.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn same_sources_same_bytes_by_the_compilers_of_the_machine() -> Outcome {
    let folder = TestFolder::new("sealed-same-bytes");
    let (mut packages, mut kept) = (Vec::new(), Vec::new());
    for place in ["one", "elsewhere/two"] {
        let place = folder.path().join(place);
        let shaders = copied(&place)?;
        for debug_info in [false, true] {
            let Some(mut request) = chain(&shaders, &place.join("kept")) else {
                return Ok(());
            };
            request.options.debug_info = Some(debug_info);
            let report = built(&request)?;
            let failures: Vec<_> = report.failures.iter().map(|held| &held.error).collect();
            assert!(failures.is_empty(), "{failures:?}");
            packages.push(report.packages);
        }
        kept.push(files_of(&place.join("kept"))?);
    }
    let (one, two) = packages.split_at(2);
    assert_eq!(one[0].len(), 1);
    assert!(one[0] == two[0], "the bytes without what a debugger reads");
    assert!(one[1] == two[1], "the bytes with what a debugger reads");
    assert!(one[0] != one[1], "what a debugger reads is in the package");
    assert!(!kept[0].is_empty());
    for (name, bytes) in &kept[0] {
        assert!(
            kept[1].get(name) == Some(bytes),
            "{} differs",
            name.display()
        );
    }
    Ok(())
}

/// A package sealed by another key is refused by the device: nothing of it is given to the API.
/// Faults: the signature not verified; the key of the package itself believed.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn foreign_key_package_refused() -> Outcome {
    let folder = TestFolder::new("sealed-foreign");
    let Some(request) = trial(folder.path()) else {
        return Ok(());
    };
    let bytes = package(&request)?;
    let read = read_package(&bytes)?;
    let device = open_reference()?;
    assert!(
        device
            .verify_package(read.signed_table(), read.signature())
            .is_ok(),
        "the key of the machine is that of the build"
    );
    let foreign = crate::signing::KeyPair::from_seed(ed25519_compact::Seed::new(FOREIGN_SEED));
    let signed = crate::signing::sign(&foreign, read.signed_table());
    assert!(matches!(
        device.verify_package(read.signed_table(), &signed),
        Err(GpuError::ArtifactUnsealed { .. })
    ));
    Ok(())
}

/// A capability a source names reaches the signed table, and a device without it refuses the
/// artifact by that name, before any native call. Faults: the needs of the source dropped; the
/// refusal without a name.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn missing_capability_is_named() -> Outcome {
    /// Fixed (test): a capability the reference device does not carry.
    const NEEDED: &str = "work_graphs";
    let folder = TestFolder::new("sealed-needs");
    let shaders = copied(folder.path())?;
    let paint = shaders.join("paint.slang");
    let text = std::fs::read_to_string(&paint)?;
    write_file(&paint, &format!("// t3dd-needs: {NEEDED}\n{text}"));
    let Some(request) = chain(&shaders, folder.path()) else {
        return Ok(());
    };
    let bytes = package(&request)?;
    let read = read_package(&bytes)?;
    let device = open_reference()?;
    let verified = device.verify_package(read.signed_table(), read.signature())?;
    let recipe = read
        .recipes()
        .iter()
        .find(|recipe| recipe.name.as_str() == "trial.paint")
        .ok_or("the recipe")?;
    let index = recipe.variants[0].stages[0].artifact.to_native();
    let artifact = SealedArtifact {
        bytes: &read.artifacts()[usize::try_from(index)?].bytes,
        package: &verified,
        index,
    };
    let account = t3dd_alloc::declare_account("test.shader_build.needs")
        .map_err(|error| format!("{error:?}"))?;
    let entry = intern("paint").map_err(|error| format!("{error:?}"))?;
    let made = device.create_pipeline_now(&super::image::computation(artifact, entry, account));
    let t3dd_gpu::PipelineState::Failed { error: refused } = device.pipeline_state(made) else {
        panic!("the pipeline is made without {NEEDED}");
    };
    assert!(refused.to_string().contains(NEEDED), "{refused}");
    Ok(())
}

/// The generated texts of the repository are those the reflection of the compiler gives today, field
/// for field, offset for offset. Fault: two fields of the same size exchanged in the Rust text, its
/// hash written again.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shared_structs_match_their_slang_source() -> Outcome {
    let folder = TestFolder::new("sealed-structures");
    let Some(mut request) = trial(folder.path()) else {
        return Ok(());
    };
    request.goal = BuildGoal::Bindings;
    request.manifests.clear();
    for entry in std::fs::read_dir(request.options.root.join("crates"))? {
        let path = entry?.path().join("shaders/manifest.toml");
        if path.is_file() {
            let shown = path.display().to_string();
            request.manifests.push(ManifestFile { path, shown });
        }
    }
    let report = built(&request)?;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(!report.generated.is_empty());
    for generated in &report.generated {
        assert!(generated.current, "{} is out of date", generated.shown);
    }
    Ok(())
}

/// The check fails, naming the file, when a structure changed and its Rust text did not; it passes
/// once the text is generated again. Fault: the comparison left out.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn bindings_out_of_date_fail_the_check() -> Outcome {
    let folder = TestFolder::new("sealed-bindings");
    let shaders = copied(folder.path())?;
    let Some(mut request) = chain(&shaders, folder.path()) else {
        return Ok(());
    };
    request.manifests[0].shown = "crate/shaders/manifest.toml".to_owned();
    request.profile = BuildProfile::Release;
    let generate = |request: &BuildRequest| -> Outcome {
        let mut request = request.clone();
        request.goal = BuildGoal::Bindings;
        let report = built(&request)?;
        write_file(&report.generated[0].path, &report.generated[0].text);
        Ok(())
    };
    generate(&request)?;
    request.goal = BuildGoal::Check;
    assert_eq!(findings(&built(&request)?), Vec::<String>::new());
    let paint = shaders.join("paint.slang");
    let text = std::fs::read_to_string(&paint)?;
    write_file(
        &paint,
        &text.replace(
            "    float strength;\n",
            "    float strength;\n    float4 more;\n",
        ),
    );
    let found = findings(&built(&request)?);
    let [out_of_date] = found.as_slice() else {
        panic!("one finding: {found:?}");
    };
    assert!(
        out_of_date.starts_with("crate/src/shaders/generated.rs: "),
        "{out_of_date}"
    );
    generate(&request)?;
    assert_eq!(findings(&built(&request)?), Vec::<String>::new());
    Ok(())
}

/// The offsets and the sizes of the fields of the block of pushed data are the same on the three
/// APIs. Fault: a vector of three followed by a word, that Metal puts at 16 and the others at 12.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn push_layout_identical_on_all_targets() -> Outcome {
    let folder = TestFolder::new("sealed-push");
    let Some(request) = trial(folder.path()) else {
        return Ok(());
    };
    let layout = |target: &[&str]| -> Outcome<Vec<(String, u64, u64)>> {
        let source = trial_shaders().join("paint.slang");
        let args = [&["-entry", "paint", "-stage", "compute", "-target"], target].concat();
        let read = reflection(&request, &source, &args)?;
        let parameters = read["parameters"].as_array().ok_or("the parameters")?;
        let push = parameters
            .iter()
            .find(|held| held["name"] == "push")
            .ok_or("the pushed data")?;
        push["type"]["elementType"]["fields"]
            .as_array()
            .ok_or("the fields")?
            .iter()
            .map(|field| {
                let number = |key: &str| field["binding"][key].as_u64().ok_or("a number");
                let name = field["name"].as_str().ok_or("a name")?.to_owned();
                Ok((name, number("offset")?, number("size")?))
            })
            .collect()
    };
    let vulkan = layout(&["spirv", "-fvk-use-scalar-layout"])?;
    assert_eq!(vulkan.len(), 6);
    assert_eq!(layout(&["metal", "-DT3DD_TARGET_METAL"])?, vulkan);
    assert_eq!(layout(&["hlsl", "-profile", "sm_6_6"])?, vulkan);
    Ok(())
}

/// Builds a copy of the shaders of these tests where `from` of `paint.slang` is `to`: the codes and
/// the texts of its failures.
fn failures_with(label: &str, from: &str, to: &str) -> Outcome<Option<Vec<(String, String)>>> {
    let folder = TestFolder::new(label);
    let shaders = copied(folder.path())?;
    let paint = shaders.join("paint.slang");
    let text = std::fs::read_to_string(&paint)?;
    assert!(text.contains(from), "{from}");
    write_file(&paint, &text.replace(from, to));
    let Some(request) = chain(&shaders, folder.path()) else {
        return Ok(None);
    };
    let report = built(&request)?;
    assert!(report.packages.is_empty());
    let said = report.failures.iter();
    let said = said.map(|held| (held.error.code().to_string(), held.error.to_string()));
    Ok(Some(said.collect()))
}

/// A block of pushed data outside its closed shape is refused at the preparation, by its field.
/// Fault: the shape checked at the loading only.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn push_block_outside_its_shape_is_refused() -> Outcome {
    let failures = failures_with("sealed-shape", "uint2 filling;", "float3 filling;")?;
    for (code, said) in failures.iter().flatten() {
        assert_eq!(code, &PUSH_BLOCK_SHAPE.to_string());
        assert!(said.contains("`filling`"), "{said}");
    }
    assert!(failures.is_none_or(|failures| !failures.is_empty()));
    Ok(())
}

/// Every entry point is bound to the resources, the samplers and the pushed data, and nothing else;
/// a source that binds another thing is refused by its name. Fault: the bindings of the source not
/// read.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn bindings_follow_the_convention() -> Outcome {
    let failures = failures_with(
        "sealed-convention",
        "float3 bent(",
        "[[vk::binding(5, 0)]] StructuredBuffer<uint> mine : register(t5);\nfloat3 bent(",
    )?;
    let Some(failures) = failures else {
        return Ok(());
    };
    assert!(!failures.is_empty());
    for (code, said) in failures {
        assert_eq!(code, BINDING_OUTSIDE_CONVENTION.to_string());
        assert!(said.contains("`mine`"), "{said}");
    }
    Ok(())
}

/// The needs of an artifact are read from its bytes: a source that reckons with integers of 64 bits
/// and says nothing needs them. Fault: the needs taken from the source alone.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn capabilities_read_from_the_compiled_bytes() -> Outcome {
    let folder = TestFolder::new("sealed-capabilities");
    let Some(request) = trial(folder.path()) else {
        return Ok(());
    };
    let source = folder.path().join("wide.slang");
    write_file(
        &source,
        "[[vk::binding(0, 0)]] RWStructuredBuffer<uint64_t> words : register(u0);\n\
         [shader(\"compute\")] [numthreads(1, 1, 1)]\n\
         void widen() { words[0] = words[1] * words[2]; }\n",
    );
    let args = [
        "-entry",
        "widen",
        "-stage",
        "compute",
        "-target",
        "spirv",
        "-capability",
        "spirv_1_6",
    ];
    reflection(&request, &source, &args)?;
    let bytes = std::fs::read(request.options.cache_dir.join("compiled"))?;
    let module = Module::read(&bytes, "wide")?;
    let closure = Closure::read(folder.path(), "shaders", ["wide.slang"])?;
    let needs = |api| crate::capabilities::needs("wide", api, Stage::Compute, &module, &closure);
    assert_eq!(needs(PackageApi::Vulkan)?, ["shader_int64"]);
    assert!(needs(PackageApi::Metal)?.is_empty());
    Ok(())
}

/// The module of the bindings reads a texel of integers and one of depth and writes a texel, for
/// Metal and for Vulkan, and asks nothing past the floor of the engine. Faults:
/// a function left out of the branch of Vulkan; a texture written that is declared read too, whose
/// capability no device of the floor promises.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn texels_of_each_sort_are_read_and_written() -> Outcome {
    let folder = TestFolder::new("sealed-texels");
    let Some(request) = trial(folder.path()) else {
        return Ok(());
    };
    let source = folder.path().join("texels.slang");
    write_file(
        &source,
        "struct TexelPush { uint visibility; uint depth; uint color; uint padding; };\n\
         #define T3DD_PUSH_BLOCK TexelPush\n#include \"t3dd_binding.slang\"\n\
         [shader(\"compute\")] [numthreads(8, 8, 1)]\n\
         void copy_texels(uint3 at : SV_DispatchThreadID) {\n\
         float seen = float(read_uint_texel(push.visibility, at.xy));\n\
         float depth = read_depth_texel(push.depth, at.xy);\n\
         write_texel(push.color, at.xy, float4(seen, depth, 0, 1)); }\n",
    );
    let entry = ["-entry", "copy_texels", "-stage", "compute"];
    let metal = [
        &entry[..],
        &["-target", "metallib", "-DT3DD_TARGET_METAL=1"],
    ]
    .concat();
    if cfg!(target_vendor = "apple") {
        reflection(&request, &source, &metal)?;
    }
    let vulkan = [
        &entry[..],
        &["-target", "spirv", "-capability", "spirv_1_6"],
    ]
    .concat();
    reflection(&request, &source, &vulkan)?;
    let bytes = std::fs::read(request.options.cache_dir.join("compiled"))?;
    let module = Module::read(&bytes, "texels")?;
    let closure = Closure::read(folder.path(), "shaders", ["texels.slang"])?;
    let (api, stage) = (PackageApi::Vulkan, Stage::Compute);
    let needs = crate::capabilities::needs("texels", api, stage, &module, &closure)?;
    assert!(needs.is_empty(), "{needs:?}");
    Ok(())
}
