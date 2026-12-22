//! The package of one API, from what its programs gave
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/003-porte-de-chargement-repli-et-paquets.md`
//! §3.10): its artifacts in the order of their content, whatever the order their compilers ended
//! in, its signed table, its interfaces, its recipes and its inventory. The same programs and key
//! give the same bytes.

use std::collections::BTreeMap;

use t3dd_collections::ContentHash;
use t3dd_gpu_words::{SealWritten, write_seal_table};
use t3dd_shader_package::format::{
    Artifact, Header, IndexField, Interface, Inventory, InventoryEntry, Package, PackageApi, Reach,
    Recipe, SIGNATURE_BYTES, Seal, SharedStructure, Stage, StageRecord, Variant, VariantStats,
};
use t3dd_shader_package::write_package;

use crate::BuildError;
use crate::codes::COMPILE_FAILED;
use crate::job::{Compiled, Use};
use crate::manifest::{Manifest, RecipeSource};
use crate::reflection::Layout;
use crate::request::BuiltPackage;
use crate::variants::is_shipped;

/// What signs a table.
pub(crate) type Sign<'a> = &'a dyn Fn(&[u8]) -> [u8; SIGNATURE_BYTES];

/// A manifest and the layouts of its structures.
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    pub(crate) manifest: &'a Manifest,
    pub(crate) layouts: &'a BTreeMap<String, Layout>,
}

/// The package of `api`: the recipes `uses` of `sources`, whose programs gave `programs`, its table
/// signed by `sign`.
///
/// # Errors
///
/// `shader_build.compile_failed` when a program or a layout is missing, or the package does not
/// write.
pub(crate) fn package(
    api: PackageApi,
    compiler: &str,
    sources: &[Source<'_>],
    uses: &[Use],
    programs: &[Option<&Compiled>],
    sign: Sign<'_>,
) -> Result<BuiltPackage, BuildError> {
    let missing = |what: &str| BuildError::new(COMPILE_FAILED, format!("{what} is missing"));
    // Reckoned once: a program is taken by many variants.
    let hashes: Vec<Option<ContentHash>> = programs
        .iter()
        .map(|program| program.map(|program| ContentHash::of(program.artifact(api).0)))
        .collect();
    let program = |rank: usize| {
        let given = programs.get(rank).copied().flatten();
        given
            .zip(hashes.get(rank).copied().flatten())
            .ok_or_else(|| missing("a program"))
    };
    let mut interfaces: Vec<Interface> = Vec::new();
    /// Each artifact by its content and its interface, with what it needs: two programs of the
    /// same bytes are one artifact, which needs what either says.
    type Held<'a> = BTreeMap<(ContentHash, u32), (&'a [u8], Vec<&'a str>)>;
    let mut held = Held::new();
    let mut interface_ranks = Vec::with_capacity(uses.len());
    for used in uses {
        let source = sources
            .get(used.manifest)
            .ok_or_else(|| missing("a manifest"))?;
        let recipe = recipe_of(source.manifest, used)?;
        let interface = interface_of(recipe, *source, used, programs)?;
        let rank = interfaces
            .iter()
            .position(|known| *known == interface)
            .unwrap_or_else(|| {
                interfaces.push(interface);
                interfaces.len() - 1
            });
        let rank = t3dd_base::saturated_u32(rank);
        interface_ranks.push(rank);
        for stage in used.variants.iter().flatten() {
            let (given, hash) = program(*stage)?;
            let (bytes, needs) = given.artifact(api);
            let (_, known) = held
                .entry((hash, rank))
                .or_insert_with(|| (bytes, Vec::new()));
            known.extend(needs.iter().map(String::as_str));
        }
    }
    for (_, needs) in held.values_mut() {
        needs.sort_unstable();
        needs.dedup();
    }
    let ranks: BTreeMap<(ContentHash, u32), u32> = (0..)
        .zip(held.keys())
        .map(|(rank, key)| (*key, rank))
        .collect();
    let seals: Vec<SealWritten<'_>> = held
        .iter()
        .map(|((hash, _), (_, needs))| SealWritten { hash: *hash, needs })
        .collect();
    let mut table = Vec::new();
    write_seal_table(&seals, &mut |run| table.extend_from_slice(run)).map_err(|length| {
        BuildError::new(
            COMPILE_FAILED,
            format!("the signed table does not hold {length} entries"),
        )
    })?;
    let signature = sign(&table);
    let mut recipes = Vec::with_capacity(uses.len());
    let mut inventory = Inventory::default();
    for ((rank, used), interface) in (0_u32..).zip(uses).zip(&interface_ranks) {
        let source = sources
            .get(used.manifest)
            .ok_or_else(|| missing("a manifest"))?;
        let recipe = recipe_of(source.manifest, used)?;
        let mut variants = Vec::with_capacity(used.variants.len());
        for (variant, stages) in used.plan.variants.iter().zip(&used.variants) {
            let mut records = Vec::with_capacity(stages.len());
            for (entry, stage) in recipe.entries.iter().zip(stages) {
                let (_, hash) = program(*stage)?;
                let artifact = ranks
                    .get(&(hash, *interface))
                    .ok_or_else(|| missing("an artifact"))?;
                records.push(StageRecord {
                    artifact: *artifact,
                    stage: entry.stage,
                    entry: entry.name.clone(),
                });
            }
            variants.push(Variant {
                values: variant.values,
                stages: records,
                constants: Vec::new(),
            });
            inventory.entries.push(InventoryEntry {
                recipe: rank,
                values: variant.values,
                reach: if is_shipped(recipe, variant) {
                    Reach::Shipped
                } else {
                    Reach::DevelopmentOnly
                },
                stats: VariantStats::default(),
            });
        }
        recipes.push(Recipe {
            name: recipe.name.clone(),
            sort: recipe.sort,
            group: recipe.group,
            axes: used.plan.axes.clone(),
            fixed: recipe.fixed.clone(),
            targets: recipe.targets.clone(),
            variants,
            branching: t3dd_base::saturated_u32(used.plan.branching),
            slot: recipe.slot.clone(),
            neutral: recipe.neutral,
            engine: recipe.engine,
        });
    }
    let package = Package {
        header: Header {
            api,
            compiler: format!("slangc {compiler}"),
        },
        seal: Seal { table, signature },
        artifacts: held
            .iter()
            .map(|((_, interface), (bytes, _))| Artifact {
                bytes: bytes.to_vec(),
                interface: *interface,
            })
            .collect(),
        interfaces,
        recipes,
        inventory,
        archives: Vec::new(),
    };
    let bytes = write_package(&package)
        .map_err(|error| BuildError::new(COMPILE_FAILED, error.to_string()))?;
    Ok(BuiltPackage {
        api,
        bytes: bytes.as_slice().to_vec(),
    })
}

fn recipe_of<'m>(manifest: &'m Manifest, used: &Use) -> Result<&'m RecipeSource, BuildError> {
    manifest
        .recipes
        .get(used.recipe)
        .ok_or_else(|| BuildError::new(COMPILE_FAILED, "a recipe is missing"))
}

/// The bit of a stage in `IndexField::stages`.
const fn stage_bit(stage: Stage) -> u8 {
    match stage {
        Stage::Vertex => 1,
        Stage::Fragment => 1 << 1,
        Stage::Task => 1 << 2,
        Stage::Mesh => 1 << 3,
        Stage::Compute => 1 << 4,
        Stage::Tile => 1 << 5,
    }
}

/// What the programs of `recipe` read, all its variants together: its block of pushed data first,
/// then the structures it reads by index. A field of the pushed data is read by the stages whose
/// module takes it; one of a structure read by index is said read by every stage of the recipe,
/// because the module names a structure by its bytes alone: a resource kept for nothing, never one
/// forgotten.
fn interface_of(
    recipe: &RecipeSource,
    source: Source<'_>,
    used: &Use,
    programs: &[Option<&Compiled>],
) -> Result<Interface, BuildError> {
    let missing = |name: &str| BuildError::new(COMPILE_FAILED, format!("`{name}` was not read"));
    let all_stages = recipe
        .entries
        .iter()
        .fold(0, |bits, entry| bits | stage_bit(entry.stage));
    let mut structures = Vec::new();
    let mut fields = Vec::new();
    let mut push_bytes = 0;
    let named = recipe
        .push
        .iter()
        .map(|name| (name, true))
        .chain(recipe.reads.iter().map(|name| (name, false)));
    for (rank, (name, pushed)) in (0_u16..).zip(named) {
        let layout = source.layouts.get(name).ok_or_else(|| missing(name))?;
        let declared = source
            .manifest
            .structure(name)
            .ok_or_else(|| missing(name))?;
        if pushed {
            push_bytes = layout.size;
        }
        structures.push(SharedStructure {
            name: name.clone(),
            layout_hash: layout.hash().0,
        });
        for (field_rank, field) in (0_u16..).zip(&layout.fields) {
            if !declared.indices.contains(&field.name) {
                continue;
            }
            let stages = if pushed {
                used.variants
                    .iter()
                    .flat_map(|stages| recipe.entries.iter().zip(stages))
                    .filter(|(_, program)| {
                        programs
                            .get(**program)
                            .copied()
                            .flatten()
                            .is_some_and(|program| program.reads.reads(u32::from(field_rank)))
                    })
                    .fold(0, |bits, (entry, _)| bits | stage_bit(entry.stage))
            } else {
                all_stages
            };
            fields.push(IndexField {
                in_push_block: pushed,
                structure: rank,
                field: field_rank,
                read: stages != 0,
                stages,
            });
        }
    }
    Ok(Interface {
        structures,
        push_bytes,
        fields,
    })
}
