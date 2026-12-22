//! The capabilities an artifact needs, for the signed table
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.4): the union of what its bytes say, what its stage says, and what its source declares; each
//! name once, in order, and each a path the engine knows.

use t3dd_gpu_words::{PathId, SEALED_NEEDS};
use t3dd_shader_package::format::{PackageApi, Stage};

use crate::BuildError;
use crate::closure::Closure;
use crate::codes::UNKNOWN_CAPABILITY;
use crate::spirv::Module;

/// The needs the artifact `shown` of `api` declares: `module` is its bytes under Vulkan. Under
/// Metal the bytes say nothing, and the version of the language the chain asks is that of the
/// floor, which needs no name.
///
/// # Errors
///
/// `shader_build.unknown_capability`, naming the artifact and what no path names.
pub(crate) fn needs(
    shown: &str,
    api: PackageApi,
    stage: Stage,
    module: &Module,
    closure: &Closure,
) -> Result<Vec<String>, BuildError> {
    let mut names: Vec<&'static str> = Vec::new();
    if api == PackageApi::Vulkan {
        module.needs(shown, &mut names)?;
    }
    if matches!(stage, Stage::Task | Stage::Mesh) {
        names.push(PathId::MESH_SHADER.name());
    }
    let mut needs: Vec<String> = names.into_iter().map(str::to_owned).collect();
    for text in closure.texts() {
        let declared = crate::signing::needs_of(shown, text)
            .map_err(|error| BuildError::new(UNKNOWN_CAPABILITY, error.to_string()))?;
        needs.extend(declared);
    }
    needs.sort_unstable();
    needs.dedup();
    match needs
        .iter()
        .find(|name| PathId::sealed_need(name.as_bytes()).is_none())
    {
        Some(name) => Err(BuildError::new(
            UNKNOWN_CAPABILITY,
            format!(
                "`{shown}` needs `{name}`, which is not a capability of the engine: {}",
                SEALED_NEEDS.map(PathId::name).join(", ")
            ),
        )),
        None => Ok(needs),
    }
}
