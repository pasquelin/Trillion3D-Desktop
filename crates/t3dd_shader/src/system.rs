//! The system of the module (§3.8, §3.9, §4): the packages loaded and their recipes, the pipelines
//! asked and who holds them, the gate of loading, the queue of the creations of the gate, and what
//! the table of the variants is built from. Everything here runs at a point of service or in a
//! command, off the image; the image reads only the table of the variants and the gate.
//!
//! **Every pipeline passes through it**: an owner of passes asks a recipe and the values of its
//! axes (`request`); the system fills the description of the layer once, creates the pipeline, or
//! gives the one it made. **Nothing is created after the loading by default**
//! (`shader.after_load.policy = never`): a combination absent from the package is an unforeseen
//! case, drawn by the variant with branches, captured, prepared at the next loading.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use t3dd_alloc::MemoryAccount;
use t3dd_collections::{ContentHash, NameId};
use t3dd_gpu::{
    ConstantValue, FixedState, GpuDevice, PieceUse, PipelineDesc, PipelineFallbacks, PipelineId,
    PipelineKind, PipelineReads, PipelineState, SealedArtifact, StageEntry, TargetShape,
    VerifiedPackage,
};
use t3dd_shader_package::format::{ArchivedPipelineSortRecord, ArchivedReach, PackageApi, Stage};
use t3dd_shader_package::{PackageBytes, read_package};

use crate::error::ShaderError;
use crate::fill;
use crate::gate::LoadGate;
use crate::known::{Drained, KnownCases};
use crate::order::{PrepareItem, PrepareOrder, PrepareQueue};
use crate::recipe::{
    AxisKind, AxisValues, Need, OwnerKey, PackageId, PipelineQuality, RecipeId, Resolved, axis_kind,
};
use crate::variants::{Candidate, UnforeseenFallback, UnforeseenQueue, VariantTableBuilder};

/// What a creation asked after the loading does (`shader.after_load.policy`, §3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum AfterLoadPolicy {
    /// Nothing is created after the loading: the unforeseen case falls back.
    #[default]
    Never,
    /// Link from pieces compiled at the loading; until the pieces by API exist (lot
    /// `shader-morceaux`), nothing is created, as `never`.
    FastLink,
    /// The specialized variant created in the background; moves the counter of C-3.
    Background,
    /// The creation waited for, for an output whose clock is not real time only.
    WaitOffline,
}

impl AfterLoadPolicy {
    /// Its word, as the settings and the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::FastLink => "fast_link",
            Self::Background => "background",
            Self::WaitOffline => "wait_offline",
        }
    }
}

/// What the system is configured with, read from the settings `shader.*`.
#[derive(Clone, Copy, Debug)]
pub struct ShaderConfig {
    /// `shader.unforeseen.fallback`.
    pub fallback: UnforeseenFallback,
    /// `shader.prepare.order`.
    pub order: PrepareOrder,
    /// `shader.prepare.in_flight`, its rule resolved on the machine.
    pub in_flight: u32,
    /// `shader.after_load.policy`.
    pub policy: AfterLoadPolicy,
    /// `shader.inventory.capture`.
    pub capture: bool,
    /// Whether the host is a development one: the entries of the inventory reachable in
    /// development only enter the gate there.
    pub development: bool,
    /// `shader.package.keep_bytes`: whether the bytes of the artifacts stay after the gate;
    /// `None` for its rule (`keeps_bytes`).
    pub keep_bytes: Option<bool>,
    /// `shader.reload.enabled`: the packages may be loaded again.
    pub reload: bool,
    /// `shader.unforeseen.distinct_slots`.
    pub distinct_slots: u32,
}

impl ShaderConfig {
    /// Whether the bytes of the artifacts stay after the gate: the choice of
    /// `shader.package.keep_bytes`, or its rule (§3.10, §9): given back only when nothing can
    /// create after the gate, kept under a policy that creates, a reloading, or a host of
    /// development. The policy read is the one in force: a `wait_offline` refused is not.
    pub fn keeps_bytes(&self) -> bool {
        self.keep_bytes
            .unwrap_or(self.development || self.reload || self.policy != AfterLoadPolicy::Never)
    }
}

/// One stage of a variant: its artifact, its stage and its entry point.
#[derive(Clone, Copy, Debug)]
struct StageRef {
    artifact: u32,
    stage: Stage,
    entry: NameId,
}

/// The sort of the pipelines of a recipe.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Render,
    Mesh,
    Compute([u32; 3]),
    Tile,
}

/// One variant of a declared recipe.
#[derive(Clone, Debug)]
struct VariantDecl {
    values: AxisValues,
    stages: Vec<StageRef>,
    constants: Vec<ConstantValue>,
}

/// An axis of a declared recipe, as the commands say it.
#[derive(Clone, Debug)]
pub struct AxisDecl {
    /// Its name.
    pub name: String,
    /// Its count of values.
    pub values: u32,
    /// Its kind, as declared.
    pub kind: AxisKind,
    /// Its first bit and its bits in the word of the values.
    pub bits: (u8, u8),
}

/// A recipe declared by a loaded package.
#[derive(Clone, Debug)]
struct RecipeDecl {
    id: RecipeId,
    package: PackageId,
    name: String,
    name_id: NameId,
    sort: Sort,
    axes: Vec<AxisDecl>,
    fixed: FixedState,
    targets: TargetShape,
    push_bytes: u32,
    reads: PipelineReads,
    variants: Vec<VariantDecl>,
    branching: usize,
    slot: Option<(String, String)>,
    neutral: bool,
    engine: bool,
}

/// A package loaded.
struct LoadedPackage {
    id: PackageId,
    /// The number of its loading, in the order of the loadings: the head of the rank of its
    /// entries in the queue of the gate.
    load: u32,
    path: PathBuf,
    api: PackageApi,
    compiler: String,
    /// Its bytes; `None` once given back after the gate (`release_after_load`).
    bytes: Option<PackageBytes>,
    /// The hash of its archived form, kept to know it when its bytes are read again.
    hash: ContentHash,
    held_bytes: u64,
    verified: VerifiedPackage,
    /// The span of each artifact in its bytes.
    artifacts: Vec<Range<usize>>,
    recipes: Vec<RecipeId>,
    inventory: Vec<InventoryLine>,
}

/// One entry of the inventory of a package, copied out.
#[derive(Clone, Copy, Debug)]
struct InventoryLine {
    recipe: RecipeId,
    variant: usize,
    shipped: bool,
    creation_micros: u64,
    first_image: u64,
}

/// What a pipeline made is now, as the system last read it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MadeState {
    /// Its creation runs.
    Pending,
    /// It may be drawn with.
    Ready,
    /// Its creation failed.
    Failed,
}

impl MadeState {
    /// Its word, as the commands say it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

/// A pipeline the system made.
#[derive(Clone, Debug)]
struct Made {
    pipeline: PipelineId,
    recipe: RecipeId,
    variant: usize,
    quality: PipelineQuality,
    need: Need,
    owners: u32,
    in_gate: bool,
    state: MadeState,
}

/// One line of `shader.pipeline.list`: what only the module knows of a pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PipelineLine {
    /// The pipeline.
    pub pipeline: PipelineId,
    /// Its recipe.
    pub recipe: RecipeId,
    /// The values of its axes.
    pub values: AxisValues,
    /// How good it is.
    pub quality: PipelineQuality,
    /// Why it was asked first.
    pub need: Need,
    /// Its owners.
    pub owners: u32,
    /// What it is now, as last read.
    pub state: MadeState,
}

/// One line of `shader.package.list`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageLine {
    /// Its identifier.
    pub id: PackageId,
    /// Where it was read from.
    pub path: String,
    /// Its API.
    pub api: PackageApi,
    /// The identity of its compiler.
    pub compiler: String,
    /// Its recipes.
    pub recipes: u32,
    /// Its entries of the inventory.
    pub inventory: u32,
    /// The bytes of its artifacts held now.
    pub held_bytes: u64,
}

/// One line of `shader.recipe.list`.
#[derive(Clone, Debug)]
pub struct RecipeLine {
    /// Its handle.
    pub id: RecipeId,
    /// Its name.
    pub name: String,
    /// Its package.
    pub package: PackageId,
    /// Its axes.
    pub axes: Vec<AxisDecl>,
    /// Its variants.
    pub variants: u32,
    /// The values of its variant with branches.
    pub branching: AxisValues,
    /// Whether it is a neutral matter.
    pub neutral: bool,
    /// Whether it is a program of the engine.
    pub engine: bool,
}

/// The counters of the module (§3.13, `shader.stats.read`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShaderCounts {
    /// Packages loaded since the opening.
    pub packages_loaded: u64,
    /// Packages refused since the opening.
    pub packages_refused: u64,
    /// Pipelines asked of the layer.
    pub created: u64,
    /// Of them, ready.
    pub ready: u64,
    /// Of them, failed.
    pub failed: u64,
    /// Requests answered by a pipeline already made.
    pub reused: u64,
    /// Requests of a combination its recipe does not declare.
    pub unforeseen_requests: u64,
    /// Creations refused after the loading by the policy.
    pub refused_after_load: u64,
    /// Tables of the variants built.
    pub tables_built: u64,
}

/// The system of the module.
pub struct ShaderSystem {
    config: ShaderConfig,
    layouts: &'static [(&'static str, ContentHash)],
    account: MemoryAccount,
    packages: Vec<Option<LoadedPackage>>,
    package_generations: Vec<u32>,
    recipes: Vec<Option<RecipeDecl>>,
    recipe_generations: Vec<u32>,
    made: Vec<Made>,
    by_key: HashMap<(RecipeId, usize), usize>,
    by_pipeline: HashMap<PipelineId, usize>,
    owners: HashMap<OwnerKey, Vec<PipelineId>>,
    queue: PrepareQueue,
    queued: HashSet<u64>,
    in_flight: Vec<usize>,
    /// The neutral matters of each slot (family, pass), in the order of their loadings, kept with
    /// the declarations and the unloadings: a creation finds the last one loaded without walking
    /// the recipes, and one unloaded leaves its place to the one before.
    neutrals: HashMap<(String, String), Vec<RecipeId>>,
    /// The loadings made: the number of the next one.
    loads: u32,
    gate: LoadGate,
    loading_done: bool,
    /// The bytes of the artifacts are due back once the queue and the creations in flight are
    /// empty (`release_after_load`).
    release_due: bool,
    /// The packages whose bytes were given back and that a creation needs again: read again by a
    /// work of the background (§3.10). Asked here until `take_reread`, then in
    /// `rereading` until their reading ends: one reading again at a time per package.
    reread: Vec<PackageId>,
    /// The packages taken by `take_reread` whose reading has not ended.
    rereading: Vec<PackageId>,
    /// The packages whose reading again was refused (a file removed, unreadable, or changed since
    /// its loading): not asked again until they are unloaded, loaded again, or a setting changes.
    reread_refused: Vec<PackageId>,
    /// The creations that wait for bytes given back, read again, in their order: created at the
    /// point of service that finds them, before the bytes go back again. One no longer in
    /// `parked_needs` (taken by a request meanwhile) is let go at the next point of service.
    parked: Vec<Parked>,
    /// The creations parked and still waiting, each once, with its need: found without walking
    /// `parked`.
    parked_needs: HashMap<Parked, Need>,
    /// The creations parked from the queue of the gate and still waiting: they keep their place
    /// in the gate (`waiting`) and among the creations `shader.prepare.in_flight` allows.
    parked_counted: usize,
    /// What asks a point of service of the module: a creation or a reading again asked by a
    /// request.
    wake: Option<Box<dyn Fn() + Send + Sync>>,
    paused: bool,
    unforeseen: std::sync::Arc<UnforeseenQueue>,
    known: KnownCases,
    changed: bool,
    counts: ShaderCounts,
}

/// A creation that waits for bytes given back, read again (§3.10); its need kept beside it
/// (`parked_needs`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Parked {
    recipe: RecipeId,
    variant: usize,
    /// It came from the queue of the gate, its place in the gate kept.
    counted: bool,
}

/// What a creation finds of the bytes it is made from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BytesFor {
    /// Held: it is created now.
    Held,
    /// Given back: these packages are read again, and it waits.
    ReadAgain([Option<PackageId>; 2]),
    /// Given back, and their reading again was refused: it is not created.
    Refused,
}

/// How a creation stands with the gate of loading.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum GateEntry {
    /// It does not count in the gate.
    Outside,
    /// It counts, and was counted already (an entry of the queue).
    Counted,
    /// It counts, and enters now.
    Enter,
}

impl GateEntry {
    /// For a creation taken out of the queue (`queued`), or asked `ForLoad` (`for_load`).
    fn of(queued: bool, for_load: bool) -> Self {
        if queued {
            Self::Counted
        } else if for_load {
            Self::Enter
        } else {
            Self::Outside
        }
    }
}

/// The handle of slot `index` of `generation`.
fn handle(index: usize, generation: u32) -> Option<t3dd_base::RawHandle> {
    Some(t3dd_base::RawHandle::new(
        u32::try_from(index).ok()?,
        core::num::NonZeroU32::new(generation)?,
    ))
}

/// The first free slot of `slots`, a new one pushed (with its generation 0) when none is free.
fn free_slot<T>(slots: &mut Vec<Option<T>>, generations: &mut Vec<u32>) -> usize {
    slots.iter().position(Option::is_none).unwrap_or_else(|| {
        slots.push(None);
        generations.push(0);
        slots.len() - 1
    })
}

/// The declaration of the live `recipe` in `recipes`.
fn recipe_in(recipes: &[Option<RecipeDecl>], recipe: RecipeId) -> Option<&RecipeDecl> {
    let index = usize::try_from(recipe.raw().index()).ok()?;
    recipes
        .get(index)?
        .as_ref()
        .filter(|decl| decl.id == recipe)
}

/// The live `package` in `packages`.
fn package_in(packages: &[Option<LoadedPackage>], package: PackageId) -> Option<&LoadedPackage> {
    let index = usize::try_from(package.raw().index()).ok()?;
    packages
        .get(index)?
        .as_ref()
        .filter(|loaded| loaded.id == package)
}

/// The key of a creation waiting in the queue of the gate.
fn queue_key(recipe: RecipeId, variant: usize) -> u64 {
    t3dd_base::word_of_halves(
        recipe.raw().index(),
        u32::try_from(variant).unwrap_or(u32::MAX),
    )
}

impl ShaderSystem {
    /// A system configured by `config`; `layouts`, the shared structures compiled in the game
    /// (their names and the hashes of their layouts), against which each package is compared at
    /// its loading; `account`, what the memory of its pipelines counts against; `unforeseen`, the
    /// queue its tables deposit their cases in.
    pub fn new(
        config: ShaderConfig,
        layouts: &'static [(&'static str, ContentHash)],
        account: MemoryAccount,
        unforeseen: std::sync::Arc<UnforeseenQueue>,
    ) -> Self {
        let room = usize::try_from(config.distinct_slots).unwrap_or(usize::MAX);
        let mut system = Self {
            config: ShaderConfig {
                policy: AfterLoadPolicy::Never,
                ..config
            },
            layouts,
            account,
            packages: Vec::new(),
            package_generations: Vec::new(),
            recipes: Vec::new(),
            recipe_generations: Vec::new(),
            made: Vec::new(),
            by_key: HashMap::new(),
            by_pipeline: HashMap::new(),
            owners: HashMap::new(),
            queue: PrepareQueue::default(),
            queued: HashSet::new(),
            in_flight: Vec::new(),
            neutrals: HashMap::new(),
            loads: 0,
            gate: LoadGate::new(),
            loading_done: false,
            release_due: false,
            reread: Vec::new(),
            rereading: Vec::new(),
            reread_refused: Vec::new(),
            parked: Vec::new(),
            parked_needs: HashMap::new(),
            parked_counted: 0,
            wake: None,
            paused: false,
            unforeseen,
            known: KnownCases::new(room, config.capture),
            changed: true,
            counts: ShaderCounts::default(),
        };
        // Every output is real time until an output off line exists: `wait_offline` is refused
        // from the start, by `configure`, and `never` kept.
        let _ = system.configure(config, true);
        system
    }

    /// Takes a changed configuration, at the point of service.
    ///
    /// # Errors
    ///
    /// `shader.wait_offline_refused` for `wait_offline` under a clock of real time: the policy
    /// before is kept.
    pub fn configure(&mut self, config: ShaderConfig, real_time: bool) -> Result<(), ShaderError> {
        let refused = config.policy == AfterLoadPolicy::WaitOffline && real_time;
        let policy = if refused {
            self.config.policy
        } else {
            config.policy
        };
        if config.fallback != self.config.fallback || config.capture != self.config.capture {
            self.changed = true;
        }
        if config.capture {
            self.known.reserve();
        }
        self.config = ShaderConfig { policy, ..config };
        // A setting changed: a reading again refused may be asked again.
        self.reread_refused.clear();
        // Due when the bytes go back under the configuration in force, and no longer due when
        // they stay.
        self.release_due = self.loading_done && !self.config.keeps_bytes();
        if refused {
            Err(ShaderError::WaitOfflineRefused)
        } else {
            Ok(())
        }
    }

    /// The shared structures compiled in the game, each package is compared with.
    pub fn layouts(&self) -> &'static [(&'static str, ContentHash)] {
        self.layouts
    }

    /// The configuration in force.
    pub fn config(&self) -> ShaderConfig {
        self.config
    }

    /// The gate of loading, for the façade.
    pub fn load_gate(&self) -> LoadGate {
        self.gate.clone()
    }

    /// Whether the loading was said done.
    pub fn loading_done(&self) -> bool {
        self.loading_done
    }

    /// The counters.
    pub fn counts(&self) -> ShaderCounts {
        self.counts
    }

    /// The unforeseen cases captured.
    pub fn known_cases(&self) -> &KnownCases {
        &self.known
    }

    /// Forgets the capture of the session (`shader.inventory.clear`), the cases deposited and not
    /// yet taken included.
    pub fn clear_capture(&mut self) {
        while self.unforeseen.take().is_some() {}
        self.known.clear();
    }

    /// Loads a prepared package: its seal verified by the layer (one signature, once per
    /// package), its recipes declared under their handles. Creates no pipeline: the gate does
    /// (`prepare_inventory`). At the point of service.
    ///
    /// # Errors
    ///
    /// `shader.package_refused` for a seal the layer refused.
    pub fn load_package(
        &mut self,
        device: &GpuDevice,
        prepared: PreparedPackage,
    ) -> Result<PackageId, ShaderError> {
        let declared = self.declare_package(device, prepared);
        match &declared {
            Ok(_) => self.counts.packages_loaded += 1,
            Err(_) => self.counts.packages_refused += 1,
        }
        declared
    }

    /// Counts a package refused before its loading (by its reading or its preparation).
    pub fn count_refused(&mut self) {
        self.counts.packages_refused += 1;
    }

    fn declare_package(
        &mut self,
        device: &GpuDevice,
        prepared: PreparedPackage,
    ) -> Result<PackageId, ShaderError> {
        let refused = |part: &'static str| ShaderError::PackageRefused { part };
        // A recipe is known by its name (its captured cases, its commands): a name loaded already
        // from another package is refused, before anything is taken.
        // Two of its recipes of one name (refused by its reading already) or of one id of a name
        // are refused too: two recipes would answer to one name.
        let names: HashSet<NameId> = prepared.decls.iter().map(|decl| decl.name_id).collect();
        if names.len() != prepared.decls.len() {
            return Err(refused("recipe name twice"));
        }
        if self
            .recipes
            .iter()
            .flatten()
            .any(|decl| names.contains(&decl.name_id))
        {
            return Err(refused("recipe name loaded already"));
        }
        let table = prepared
            .bytes
            .as_slice()
            .get(prepared.table.clone())
            .ok_or(refused("seal"))?;
        let verified = device
            .verify_package(table, &prepared.signature)
            .map_err(|_| refused("seal"))?;
        let package_index = free_slot(&mut self.packages, &mut self.package_generations);
        let generation = self.package_generations[package_index] + 1;
        let package = PackageId::from_raw(
            handle(package_index, generation).ok_or(refused("count of packages"))?,
        );
        let load = self.loads;
        self.loads = self
            .loads
            .checked_add(1)
            .ok_or(refused("count of loadings"))?;
        let PreparedPackage {
            path,
            bytes,
            hash,
            api,
            compiler,
            held_bytes,
            artifacts,
            decls,
            inventory: inventory_records,
            ..
        } = prepared;
        // Every check passed: the recipes take their handles, the package its slot.
        let mut ids = Vec::with_capacity(decls.len());
        for mut decl in decls {
            decl.package = package;
            let index = free_slot(&mut self.recipes, &mut self.recipe_generations);
            self.recipe_generations[index] += 1;
            decl.id = RecipeId::from_raw(
                handle(index, self.recipe_generations[index]).ok_or(refused("count of recipes"))?,
            );
            ids.push(decl.id);
            if decl.neutral
                && let Some(slot) = &decl.slot
            {
                self.neutrals.entry(slot.clone()).or_default().push(decl.id);
            }
            self.recipes[index] = Some(decl);
        }
        let inventory = inventory_records
            .into_iter()
            .filter_map(|(recipe, values, shipped, creation_micros, first_image)| {
                let id = *ids.get(recipe)?;
                // The variants are in ascending order of their values (checked by the format).
                let variant = self
                    .recipe(id)?
                    .variants
                    .binary_search_by_key(&values, |variant| variant.values.0)
                    .ok()?;
                Some(InventoryLine {
                    recipe: id,
                    variant,
                    shipped,
                    creation_micros,
                    first_image,
                })
            })
            .collect();
        self.package_generations[package_index] = generation;
        self.packages[package_index] = Some(LoadedPackage {
            id: package,
            load,
            path,
            api,
            compiler,
            bytes: Some(bytes),
            hash,
            held_bytes,
            verified,
            artifacts,
            recipes: ids,
            inventory,
        });
        // A package loaded after the loading gives its bytes back too, once nothing waits.
        if self.loading_done && !self.config.keeps_bytes() {
            self.release_due = true;
        }
        self.changed = true;
        Ok(package)
    }

    /// Unloads `package`: refused while one of its pipelines has an owner, or while a recipe of
    /// another package draws with a neutral matter it holds that no other loaded package can take
    /// over (each such recipe counted as an owner, `shader.package_in_use`): its fallback would go
    /// with it. Its creations waiting in the queue of
    /// the gate leave it, as ended without failure. Its pipelines are forgotten by the module; the
    /// layer keeps them until its device closes, as it destroys no pipeline yet.
    ///
    /// # Errors
    ///
    /// `shader.unknown_package`, `shader.package_in_use`.
    pub fn unload_package(&mut self, package: PackageId) -> Result<(), ShaderError> {
        let index = self.package_slot(package)?;
        let gone: HashSet<RecipeId> = self.packages[index]
            .as_ref()
            .map(|loaded| loaded.recipes.iter().copied().collect())
            .unwrap_or_default();
        // The slots whose every neutral matter goes with the package: no other takes over.
        let held_neutrals: HashSet<&(String, String)> = self
            .neutrals
            .iter()
            .filter(|(_, recipes)| recipes.iter().all(|recipe| gone.contains(recipe)))
            .map(|(slot, _)| slot)
            .collect();
        let drawn_with = self
            .recipes
            .iter()
            .flatten()
            .filter(|decl| {
                !gone.contains(&decl.id)
                    && !decl.neutral
                    && decl
                        .slot
                        .as_ref()
                        .is_some_and(|slot| held_neutrals.contains(slot))
            })
            .count();
        let owners = self
            .made
            .iter()
            .filter(|made| gone.contains(&made.recipe))
            .fold(0_u32, |owners, made| owners.saturating_add(made.owners))
            .saturating_add(t3dd_base::saturated_u32(drawn_with));
        if owners > 0 {
            return Err(ShaderError::PackageInUse { owners });
        }
        self.packages[index] = None;
        for recipe in &gone {
            if let Some(slot) = usize::try_from(recipe.raw().index())
                .ok()
                .and_then(|slot| self.recipes.get_mut(slot))
            {
                *slot = None;
            }
        }
        self.neutrals.retain(|_, recipes| {
            recipes.retain(|recipe| !gone.contains(recipe));
            !recipes.is_empty()
        });
        self.reread.retain(|reread| *reread != package);
        self.rereading.retain(|reread| *reread != package);
        self.reread_refused.retain(|refused| *refused != package);
        let queued = &mut self.queued;
        let gate = &self.gate;
        let needs = &mut self.parked_needs;
        let counted = &mut self.parked_counted;
        self.parked.retain(|parked| {
            // Taken meanwhile: let go here as well.
            if !needs.contains_key(parked) {
                return false;
            }
            if !gone.contains(&parked.recipe) {
                return true;
            }
            needs.remove(parked);
            if parked.counted {
                *counted -= 1;
                queued.remove(&queue_key(parked.recipe, parked.variant));
                gate.leave(false);
            }
            false
        });
        let queued = &mut self.queued;
        let gate = &self.gate;
        self.queue.retain(|item| {
            let keep = !gone.contains(&item.recipe);
            if !keep {
                queued.remove(&item.key);
                gate.leave(false);
            }
            keep
        });
        self.forget_made(|made| gone.contains(&made.recipe));
        self.changed = true;
        Ok(())
    }

    /// Forgets the pipelines `gone` selects, and every index to them; one still pending leaves the
    /// gate as ended without failure.
    fn forget_made(&mut self, gone: impl Fn(&Made) -> bool) {
        let gate = &self.gate;
        self.made.retain(|made| {
            let forgotten = gone(made);
            if forgotten && made.in_gate && made.state == MadeState::Pending {
                gate.leave(false);
            }
            !forgotten
        });
        self.reindex();
    }

    /// The maps from a key and from a pipeline to the rank of its record, made again.
    fn reindex(&mut self) {
        self.by_key.clear();
        self.by_pipeline.clear();
        for (rank, made) in self.made.iter().enumerate() {
            self.by_key.insert((made.recipe, made.variant), rank);
            self.by_pipeline.insert(made.pipeline, rank);
        }
        let live = &self.by_pipeline;
        self.in_flight.clear();
        for (rank, made) in self.made.iter().enumerate() {
            if made.state == MadeState::Pending && live.contains_key(&made.pipeline) {
                self.in_flight.push(rank);
            }
        }
        for held in self.owners.values_mut() {
            held.retain(|pipeline| live.contains_key(pipeline));
        }
        self.owners.retain(|_, held| !held.is_empty());
    }

    /// The slot of a live package.
    fn package_slot(&self, package: PackageId) -> Result<usize, ShaderError> {
        package_in(&self.packages, package)
            .and_then(|_| usize::try_from(package.raw().index()).ok())
            .ok_or(ShaderError::UnknownPackage)
    }

    /// The declaration of a live recipe.
    fn recipe(&self, recipe: RecipeId) -> Option<&RecipeDecl> {
        recipe_in(&self.recipes, recipe)
    }

    /// The recipe of `name`, if a loaded package declares it.
    pub fn recipe_named(&self, name: &str) -> Option<RecipeId> {
        self.recipes
            .iter()
            .flatten()
            .find(|decl| decl.name == name)
            .map(|decl| decl.id)
    }

    /// The name of a live recipe.
    pub(crate) fn recipe_name(&self, recipe: RecipeId) -> Option<&str> {
        self.recipe(recipe).map(|decl| decl.name.as_str())
    }

    /// The interned name of a live recipe: what its captured cases are known by.
    pub(crate) fn recipe_name_id(&self, recipe: RecipeId) -> Option<NameId> {
        self.recipe(recipe).map(|decl| decl.name_id)
    }

    /// The loaded packages, counted without a line.
    pub(crate) fn package_count(&self) -> usize {
        self.packages.iter().flatten().count()
    }

    /// Whether `package` is loaded.
    pub(crate) fn has_package(&self, package: PackageId) -> bool {
        self.package_slot(package).is_ok()
    }

    /// The declared recipes, counted without a line.
    pub(crate) fn recipe_count(&self) -> usize {
        self.recipes.iter().flatten().count()
    }

    /// The line of the live `recipe`, read in its slot.
    pub(crate) fn recipe_line(&self, recipe: RecipeId) -> Option<RecipeLine> {
        self.recipe(recipe).map(line_of)
    }

    /// The loaded packages.
    pub fn packages(&self) -> Vec<PackageLine> {
        self.packages
            .iter()
            .flatten()
            .map(|loaded| PackageLine {
                id: loaded.id,
                path: loaded.path.to_string_lossy().into_owned(),
                api: loaded.api,
                compiler: loaded.compiler.clone(),
                recipes: t3dd_base::saturated_u32(loaded.recipes.len()),
                inventory: t3dd_base::saturated_u32(loaded.inventory.len()),
                held_bytes: if loaded.bytes.is_some() {
                    loaded.held_bytes
                } else {
                    0
                },
            })
            .collect()
    }

    /// The declared recipes.
    pub fn recipes(&self) -> Vec<RecipeLine> {
        self.recipes.iter().flatten().map(line_of).collect()
    }

    /// The pipelines made, with what only the module knows of each, one line at a time.
    pub fn pipelines(&self) -> impl Iterator<Item = PipelineLine> + '_ {
        self.made.iter().map(|made| self.line_of_made(made))
    }

    /// The line of `pipeline`, read by its index.
    pub(crate) fn pipeline_line(&self, pipeline: PipelineId) -> Option<PipelineLine> {
        let rank = *self.by_pipeline.get(&pipeline)?;
        Some(self.line_of_made(self.made.get(rank)?))
    }

    /// The line of a pipeline made.
    fn line_of_made(&self, made: &Made) -> PipelineLine {
        PipelineLine {
            pipeline: made.pipeline,
            recipe: made.recipe,
            values: self
                .recipe(made.recipe)
                .and_then(|decl| decl.variants.get(made.variant))
                .map_or(AxisValues(0), |variant| variant.values),
            quality: made.quality,
            need: made.need,
            owners: made.owners,
            state: made.state,
        }
    }

    /// The entries of the inventory, per API: (API, entries reachable by the shipped game,
    /// entries of development only).
    pub fn inventory(&self) -> Vec<(PackageApi, u32, u32)> {
        let mut per_api: Vec<(PackageApi, u32, u32)> = Vec::new();
        for loaded in self.packages.iter().flatten() {
            let shipped = loaded.inventory.iter().filter(|line| line.shipped).count();
            let development = loaded.inventory.len() - shipped;
            let line = match per_api.iter_mut().find(|line| line.0 == loaded.api) {
                Some(line) => line,
                None => {
                    per_api.push((loaded.api, 0, 0));
                    let last = per_api.len() - 1;
                    &mut per_api[last]
                }
            };
            line.1 = line.1.saturating_add(t3dd_base::saturated_u32(shipped));
            line.2 = line.2.saturating_add(t3dd_base::saturated_u32(development));
        }
        per_api
    }

    /// Puts the whole reachable part of the inventory of every loaded package into the gate
    /// (§3.6, §3.8): every entry the shipped game may draw, and in a development host the
    /// entries of development too, queued in the order of `shader.prepare.order`; each counts in
    /// the gate until its creation ends. What is made already, or queued, is not queued again.
    pub fn prepare_inventory(&mut self) -> u32 {
        self.queue_inventory(None)
    }

    /// `prepare_inventory` for the inventory of `package` alone: at its loading, the others
    /// queued already.
    pub(crate) fn prepare_package_inventory(&mut self, package: PackageId) -> u32 {
        self.queue_inventory(Some(package))
    }

    /// Queues the inventory of every loaded package, or of `only`.
    fn queue_inventory(&mut self, only: Option<PackageId>) -> u32 {
        let mut items = Vec::new();
        // A package whose bytes were given back has nothing to create from: not queued.
        for loaded in self.packages.iter().flatten().filter(|loaded| {
            loaded.bytes.is_some() && only.is_none_or(|package| package == loaded.id)
        }) {
            for (rank, line) in loaded.inventory.iter().enumerate() {
                let key = queue_key(line.recipe, line.variant);
                if (!line.shipped && !self.config.development)
                    || self.by_key.contains_key(&(line.recipe, line.variant))
                    || self.queued.contains(&key)
                {
                    continue;
                }
                let Some(decl) = self.recipe(line.recipe) else {
                    continue;
                };
                let artifact_bytes = decl.variants.get(line.variant).map_or(0, |variant| {
                    variant
                        .stages
                        .iter()
                        .filter_map(|stage| {
                            loaded.artifacts.get(usize::try_from(stage.artifact).ok()?)
                        })
                        .map(|span| u64::try_from(span.len()).unwrap_or(u64::MAX))
                        .sum()
                });
                items.push(PrepareItem {
                    key,
                    recipe: line.recipe,
                    engine: decl.engine,
                    measured_micros: line.creation_micros,
                    artifact_bytes,
                    first_image: line.first_image,
                    declared: t3dd_base::word_of_halves(
                        t3dd_base::saturated_u32(rank),
                        loaded.load,
                    ),
                });
            }
        }
        let added = t3dd_base::saturated_u32(items.len());
        for item in &items {
            self.queued.insert(item.key);
            self.gate.enter();
        }
        self.queue.extend(items, self.config.order);
        added
    }

    /// Says the loading done: from now on a request creates nothing but what its policy allows.
    pub fn mark_loading_done(&mut self) {
        self.loading_done = true;
        self.release_due = !self.config.keeps_bytes();
        self.release_if_due();
    }

    /// Gives the bytes of the artifacts back when they are due and nothing waits to be created
    /// from them: at the end of the loading, or at the point of service that empties the queue.
    fn release_if_due(&mut self) {
        if self.release_due
            && self.queue.is_empty()
            && self.parked_needs.is_empty()
            && self.in_flight.is_empty()
        {
            self.release_due = false;
            for loaded in self.packages.iter_mut().flatten() {
                loaded.bytes = None;
            }
        }
    }

    /// The package of `recipe`, when its bytes were given back.
    fn given_back(&self, recipe: RecipeId) -> Option<PackageId> {
        let loaded = package_in(&self.packages, self.recipe(recipe)?.package)?;
        loaded.bytes.is_none().then_some(loaded.id)
    }

    /// The packages whose bytes were given back that the creation of `recipe` needs: its own (its
    /// variant with branches is in it too), and the one of the neutral matter of its slot when that
    /// fallback is not made yet.
    fn bytes_given_back(&self, recipe: RecipeId) -> [Option<PackageId>; 2] {
        let neutral = self
            .recipe(recipe)
            .filter(|decl| !decl.neutral)
            .and_then(|decl| self.neutral_in(decl.slot.as_ref()?))
            .filter(|neutral| !self.by_key.contains_key(&(neutral.id, neutral.branching)))
            .and_then(|neutral| self.given_back(neutral.id));
        [self.given_back(recipe), neutral]
    }

    /// What the creation of `recipe` finds of the bytes it is made from.
    fn bytes_for(&self, recipe: RecipeId) -> BytesFor {
        let given_back = self.bytes_given_back(recipe);
        if given_back.iter().all(Option::is_none) {
            BytesFor::Held
        } else if given_back
            .iter()
            .flatten()
            .any(|package| self.reread_refused.contains(package))
        {
            BytesFor::Refused
        } else {
            BytesFor::ReadAgain(given_back)
        }
    }

    /// Parks `parked`, of `need`, until the bytes of `packages` are read again, each asked once;
    /// parked once.
    fn park(&mut self, parked: Parked, need: Need, packages: [Option<PackageId>; 2]) {
        self.ask_rereads(packages);
        if let std::collections::hash_map::Entry::Vacant(entry) = self.parked_needs.entry(parked) {
            entry.insert(need);
            self.parked.push(parked);
            self.parked_counted += usize::from(parked.counted);
        }
    }

    /// Takes `parked` out of the creations that wait, if it waits: its place in `parked` let go at
    /// the next point of service.
    fn unpark(&mut self, parked: Parked) {
        if self.parked_needs.remove(&parked).is_some() && parked.counted {
            self.parked_counted -= 1;
            self.queued
                .remove(&queue_key(parked.recipe, parked.variant));
        }
    }

    /// The creations in flight `shader.prepare.in_flight` allows.
    fn in_flight_limit(&self) -> usize {
        usize::try_from(self.config.in_flight).unwrap_or(usize::MAX)
    }

    /// The creations parked, at the point of service, in one pass: those whose bytes are back
    /// created as `shader.prepare.in_flight` allows (the others wait for the next point), those
    /// whose bytes will not come back let go (as failed in the gate), the others waiting. In
    /// place: the list is lent back.
    fn serve_parked(&mut self, device: &GpuDevice) {
        let limit = self.in_flight_limit();
        let mut parked = core::mem::take(&mut self.parked);
        parked.retain(|parked| self.serve_one_parked(device, *parked, limit));
        // None is parked while they are served; kept after them should one be.
        parked.append(&mut self.parked);
        self.parked = parked;
    }

    /// Serves one creation parked (`serve_parked`): whether it still waits.
    fn serve_one_parked(&mut self, device: &GpuDevice, parked: Parked, limit: usize) -> bool {
        // Taken meanwhile (escalated by a request, or a second place of the same creation).
        let Some(&need) = self.parked_needs.get(&parked) else {
            return false;
        };
        // `None`: its recipe is gone, or its pipeline was made meanwhile; nothing to create.
        let bytes = (self.recipe(parked.recipe).is_some()
            && !self.by_key.contains_key(&(parked.recipe, parked.variant)))
        .then(|| self.bytes_for(parked.recipe));
        match bytes {
            // It still waits; a reading again lost is asked again.
            Some(BytesFor::ReadAgain(packages)) => {
                self.ask_rereads(packages);
                return true;
            }
            // Its bytes are back, but the creations in flight are at their limit: it waits for
            // a place, at a next point of service.
            Some(BytesFor::Held) if self.in_flight.len() >= limit => return true,
            _ => {}
        }
        self.unpark(parked);
        match bytes {
            Some(BytesFor::Held) => {
                let gate = GateEntry::of(parked.counted, need == Need::ForLoad);
                let _ = self.create(device, parked.recipe, parked.variant, need, gate);
            }
            // Gone, or its bytes will never come back: it is not created.
            _ if parked.counted => self.gate.leave(bytes == Some(BytesFor::Refused)),
            _ => {}
        }
        false
    }

    /// Asks each of `packages` read again, once ([`Self::ask_reread`]).
    fn ask_rereads(&mut self, packages: [Option<PackageId>; 2]) {
        for package in packages.into_iter().flatten() {
            self.ask_reread(package);
        }
    }

    /// Asks `package` read again, once: not while it is asked or read again already, nor after
    /// its reading again was refused.
    fn ask_reread(&mut self, package: PackageId) {
        if !self.reread.contains(&package)
            && !self.rereading.contains(&package)
            && !self.reread_refused.contains(&package)
        {
            self.reread.push(package);
            self.wake();
        }
    }

    /// Asks a point of service of the module, when it gave a way to.
    fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    /// Gives the system the way to ask a point of service of its module: a request that creates
    /// or asks a reading again calls it.
    pub(crate) fn wake_with(&mut self, wake: Box<dyn Fn() + Send + Sync>) {
        self.wake = Some(wake);
    }

    /// The packages to read again for a creation, with their paths, taken once: each read again
    /// until `restore_bytes` or `reread_lost`.
    pub(crate) fn take_reread(&mut self) -> Vec<(PackageId, PathBuf)> {
        let packages = &self.packages;
        let taken: Vec<(PackageId, PathBuf)> = self
            .reread
            .drain(..)
            .filter_map(|package| Some((package, package_in(packages, package)?.path.clone())))
            .collect();
        self.rereading
            .extend(taken.iter().map(|(package, _)| *package));
        taken
    }

    /// The reading again of `package` was lost: a next request asks it again.
    pub(crate) fn reread_lost(&mut self, package: PackageId) {
        self.rereading.retain(|reread| *reread != package);
    }

    /// Gives `package` its bytes again, read again from its file: the same package, byte for byte
    /// (the hash of its archived form unchanged: its signed table, its signature and every artifact
    /// at the same place). The creations parked for them are made at the next point of service;
    /// then the bytes go back again when they are due. Its reading again ended, whatever `reread`
    /// holds; refused, it is not asked again until the package is unloaded, loaded again, or a
    /// setting changes.
    ///
    /// # Errors
    ///
    /// The refusal of the reading; `shader.unknown_package` for a package unloaded meanwhile;
    /// `shader.package_refused` for a file that changed since its loading.
    pub(crate) fn restore_bytes(
        &mut self,
        package: PackageId,
        reread: Result<RereadPackage, ShaderError>,
    ) -> Result<(), ShaderError> {
        self.reread_lost(package);
        let index = self.package_slot(package)?;
        let loaded = self.packages[index]
            .as_mut()
            .ok_or(ShaderError::UnknownPackage)?;
        let same = reread.and_then(|reread| {
            if reread.hash == loaded.hash {
                Ok(reread)
            } else {
                Err(ShaderError::PackageRefused {
                    part: "package changed since its loading",
                })
            }
        });
        match same {
            Ok(reread) => {
                loaded.bytes = Some(reread.bytes);
                // Given back again once the creations that waited for them are out.
                self.release_due = self.loading_done && !self.config.keeps_bytes();
                Ok(())
            }
            Err(error) => {
                self.reread_refused.push(package);
                Err(error)
            }
        }
    }

    /// Suspends the creations handed from the queue (`shader.prepare.pause`).
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Whether the creations of the queue are suspended.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Asks the pipeline of `values` of `recipe` for `owner`, why it is asked `need`: the one made
    /// already, or one created now (before the loading ends, or after it under a policy that
    /// creates). A combination its recipe does not declare is an unforeseen case: deposited, and
    /// answered by the variant with branches.
    ///
    /// A creation, or a reading again of bytes given back, asks a point of service.
    ///
    /// # Errors
    ///
    /// `shader.unknown_recipe`; `shader.not_prepared` when nothing may be created and no
    /// fallback is made.
    pub fn request(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        values: AxisValues,
        need: Need,
        owner: OwnerKey,
    ) -> Result<Resolved, ShaderError> {
        let decl = self.recipe(recipe).ok_or(ShaderError::UnknownRecipe)?;
        let branching = decl.branching;
        let (variant, quality) = match decl
            .variants
            .iter()
            .position(|variant| variant.values == values)
        {
            Some(variant) => (variant, PipelineQuality::Specialized),
            None => {
                self.counts.unforeseen_requests += 1;
                if self.config.capture {
                    self.unforeseen
                        .deposit(crate::variants::Unforeseen { recipe, values });
                }
                (branching, PipelineQuality::Branching)
            }
        };
        if let Some(rank) = self.by_key.get(&(recipe, variant)).copied() {
            self.counts.reused += 1;
            return Ok(self.own(rank, owner, quality));
        }
        let creates = !self.loading_done
            || matches!(
                self.config.policy,
                AfterLoadPolicy::Background | AfterLoadPolicy::WaitOffline
            );
        if !creates {
            // The policy first: nothing is read again for a creation it refuses.
            self.counts.refused_after_load += 1;
        } else {
            match self.bytes_for(recipe) {
                BytesFor::Held => {
                    let queued = self.take_queued(recipe, variant);
                    let gate = GateEntry::of(queued, need == Need::ForLoad);
                    let rank = self.create(device, recipe, variant, need, gate)?;
                    self.wake();
                    return Ok(self.own(rank, owner, quality));
                }
                // Bytes it needs were given back after the gate: read again in the background,
                // and the creation made at the point of service that finds them.
                BytesFor::ReadAgain(packages) => {
                    let parked = Parked {
                        recipe,
                        variant,
                        counted: false,
                    };
                    self.park(parked, need, packages);
                }
                BytesFor::Refused => {}
            }
        }
        match self.by_key.get(&(recipe, branching)).copied() {
            Some(rank) => Ok(self.own(rank, owner, PipelineQuality::Branching)),
            None => Err(ShaderError::NotPrepared),
        }
    }

    /// Takes the creation of `variant` of `recipe` out of the queue of the gate, if it waits there:
    /// escalated, it is created now, its place in the gate kept. Whether it waited.
    fn take_queued(&mut self, recipe: RecipeId, variant: usize) -> bool {
        let key = queue_key(recipe, variant);
        let queued = self.queued.remove(&key);
        if queued && self.queue.escalate(key) {
            let _ = self.queue.take_next();
        } else if queued {
            // Parked from the queue for its bytes, now held: taken out of the parked.
            self.unpark(Parked {
                recipe,
                variant,
                counted: true,
            });
        }
        queued
    }

    /// The neutral matter of `slot` (its family and pass), if a loaded package declares one: read
    /// in the index of the neutral matters.
    fn neutral_in(&self, slot: &(String, String)) -> Option<&RecipeDecl> {
        self.recipe(*self.neutrals.get(slot)?.last()?)
    }

    /// Adds `owner` to the pipeline of `rank`.
    fn own(&mut self, rank: usize, owner: OwnerKey, quality: PipelineQuality) -> Resolved {
        let made = &mut self.made[rank];
        let held = self.owners.entry(owner).or_default();
        if !held.contains(&made.pipeline) {
            held.push(made.pipeline);
            made.owners += 1;
        }
        Resolved {
            pipeline: made.pipeline,
            quality,
        }
    }

    /// Creates the pipeline of `variant` of `recipe`, its fallbacks first; `gate` says how it
    /// counts in the gate of loading. A creation taken out of the queue that cannot be asked gives
    /// its place in the gate back as failed: no one else would end it.
    fn create(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        need: Need,
        gate: GateEntry,
    ) -> Result<usize, ShaderError> {
        let created = self.create_with_fallbacks(device, recipe, variant, need, gate);
        if created.is_err() && gate == GateEntry::Counted {
            self.gate.leave(true);
        }
        created
    }

    /// `create`, its place in the gate aside.
    fn create_with_fallbacks(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        need: Need,
        gate: GateEntry,
    ) -> Result<usize, ShaderError> {
        let in_gate = gate != GateEntry::Outside;
        let decl = self.recipe(recipe).ok_or(ShaderError::UnknownRecipe)?;
        let branching_variant = decl.branching;
        let neutral_recipe = decl
            .slot
            .as_ref()
            .filter(|_| !decl.neutral)
            .and_then(|slot| self.neutral_in(slot))
            .map(|other| (other.id, other.branching));
        let branching = if variant == branching_variant {
            None
        } else {
            Some(self.made_or_created(device, recipe, branching_variant, need, in_gate)?)
        };
        let neutral = match neutral_recipe {
            Some((neutral, neutral_variant)) => {
                Some(self.made_or_created(device, neutral, neutral_variant, need, in_gate)?)
            }
            None => None,
        };
        let fallbacks = PipelineFallbacks { branching, neutral };
        let pipeline = self.create_one(device, recipe, variant, fallbacks)?;
        if gate == GateEntry::Enter {
            self.gate.enter();
        }
        let rank = self.made.len();
        self.made.push(Made {
            pipeline,
            recipe,
            variant,
            quality: if variant == branching_variant {
                PipelineQuality::Branching
            } else {
                PipelineQuality::Specialized
            },
            need,
            owners: 0,
            in_gate,
            state: MadeState::Pending,
        });
        self.by_key.insert((recipe, variant), rank);
        self.by_pipeline.insert(pipeline, rank);
        self.in_flight.push(rank);
        self.counts.created += 1;
        self.changed = true;
        Ok(rank)
    }

    /// The pipeline of a fallback: the one made, or created now, entering the gate when its
    /// owner does.
    fn made_or_created(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        need: Need,
        in_gate: bool,
    ) -> Result<PipelineId, ShaderError> {
        if let Some(rank) = self.by_key.get(&(recipe, variant)).copied() {
            return Ok(self.made[rank].pipeline);
        }
        let queued = self.take_queued(recipe, variant);
        let rank = self.create(
            device,
            recipe,
            variant,
            need,
            GateEntry::of(queued, in_gate),
        )?;
        Ok(self.made[rank].pipeline)
    }

    /// Fills the description of the layer for `variant` of `recipe` and asks the pipeline.
    fn create_one(
        &self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        fallbacks: PipelineFallbacks,
    ) -> Result<PipelineId, ShaderError> {
        let refused = |part: &'static str| ShaderError::PackageRefused { part };
        let decl = self.recipe(recipe).ok_or(ShaderError::UnknownRecipe)?;
        let index =
            usize::try_from(decl.package.raw().index()).map_err(|_| ShaderError::UnknownPackage)?;
        let loaded = self
            .packages
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(ShaderError::UnknownPackage)?;
        let bytes = loaded.bytes.as_ref().ok_or(refused("bytes given back"))?;
        let chosen = decl
            .variants
            .get(variant)
            .ok_or(refused("variant of a recipe"))?;
        let stage = |stage: StageRef| -> Option<StageEntry<'_>> {
            let span = loaded
                .artifacts
                .get(usize::try_from(stage.artifact).ok()?)?;
            Some(StageEntry {
                artifact: SealedArtifact {
                    bytes: bytes.as_slice().get(span.clone())?,
                    package: &loaded.verified,
                    index: stage.artifact,
                },
                entry: stage.entry,
            })
        };
        let stages = stages_of(decl.sort, &chosen.stages).ok_or(refused("stages of a variant"))?;
        let entry = |slot: Option<StageRef>| slot.and_then(stage);
        let kind = match decl.sort {
            Sort::Render => PipelineKind::Render {
                vertex: entry(stages[0]).ok_or(refused("stage of vertices"))?,
                fragment: entry(stages[2]),
            },
            Sort::Mesh => PipelineKind::Mesh {
                task: entry(stages[0]),
                mesh: entry(stages[1]).ok_or(refused("stage of meshes"))?,
                fragment: entry(stages[2]),
            },
            Sort::Compute(group) => PipelineKind::Compute {
                kernel: entry(stages[0]).ok_or(refused("kernel"))?,
                group,
            },
            Sort::Tile => PipelineKind::Tile {
                tile: entry(stages[0]).ok_or(refused("stage of a tile"))?,
            },
        };
        let desc = PipelineDesc {
            name: decl.name_id,
            kind,
            constants: &chosen.constants,
            fixed: decl.fixed,
            targets: decl.targets,
            push_bytes: decl.push_bytes,
            reads: decl.reads.clone(),
            pieces: PieceUse::Whole,
            fallbacks,
            account: self.account,
        };
        Ok(device.create_pipeline(&desc))
    }

    /// Admits the list of pipelines a compiled shape holds (S1): each must come from the module
    /// (`shader.unknown_pipeline`, naming the owner of the shape); the shape becomes an owner of
    /// each; a pipeline not ready during the loading enters the gate.
    ///
    /// # Errors
    ///
    /// `shader.unknown_pipeline`: nothing is admitted.
    pub fn admit_shape(
        &mut self,
        pipelines: &[PipelineId],
        owner: OwnerKey,
    ) -> Result<(), ShaderError> {
        let ranks = pipelines
            .iter()
            .map(|pipeline| self.by_pipeline.get(pipeline).copied())
            .collect::<Option<Vec<usize>>>()
            .ok_or(ShaderError::UnknownPipeline { owner: owner.0 })?;
        for rank in ranks {
            let made = &mut self.made[rank];
            if !self.loading_done && made.state == MadeState::Pending && !made.in_gate {
                made.in_gate = true;
                self.gate.enter();
            }
            let quality = self.made[rank].quality;
            let _ = self.own(rank, owner, quality);
        }
        Ok(())
    }

    /// Releases every pipeline `owner` holds. They stay resident (Q-10): giving one back would
    /// create it again after the loading.
    pub fn release(&mut self, owner: OwnerKey) -> u32 {
        let Some(held) = self.owners.remove(&owner) else {
            return 0;
        };
        for pipeline in &held {
            if let Some(rank) = self.by_pipeline.get(pipeline).copied() {
                self.made[rank].owners = self.made[rank].owners.saturating_sub(1);
            }
        }
        t3dd_base::saturated_u32(held.len())
    }

    /// The pipelines no owner holds (`shader.trim`): what would be given back.
    pub fn unowned(&self) -> u32 {
        t3dd_base::saturated_u32(self.made.iter().filter(|made| made.owners == 0).count())
    }

    /// One point of service: reads the ends of the creations in flight, hands the gate as many
    /// creations from its queue as `shader.prepare.in_flight` allows, and empties the deposits
    /// of unforeseen cases into the capture. Whether the table of the variants must be built
    /// again.
    pub fn serve(&mut self, device: &GpuDevice) -> (bool, Drained) {
        let _zone = t3dd_profiling::cpu_zone!("shader.serve");
        // In place: no buffer per point of service.
        let made = &mut self.made;
        let counts = &mut self.counts;
        let gate = &self.gate;
        let changed = &mut self.changed;
        self.in_flight.retain(|rank| {
            let Some(made) = made.get_mut(*rank) else {
                return false;
            };
            let state = match device.pipeline_state(made.pipeline) {
                PipelineState::Pending => return true,
                PipelineState::Ready => {
                    counts.ready += 1;
                    MadeState::Ready
                }
                PipelineState::Failed { .. } => {
                    counts.failed += 1;
                    MadeState::Failed
                }
            };
            made.state = state;
            if made.in_gate {
                gate.leave(state == MadeState::Failed);
            }
            *changed = true;
            false
        });
        if !self.paused {
            self.serve_parked(device);
        }
        // The creations parked from the queue keep their place among those in flight: no more
        // leave the queue than the limit while they wait.
        let limit = self.in_flight_limit();
        while !self.paused && self.in_flight.len() + self.parked_counted < limit {
            let Some(item) = self.queue.take_next() else {
                break;
            };
            self.queued.remove(&item.key);
            let variant = usize::try_from(t3dd_base::high_half(item.key)).unwrap_or(usize::MAX);
            // Its recipe gone (a slot used again by another recipe is not it), or its pipeline made
            // meanwhile by a request: its place in the gate is given back; a creation that cannot
            // be asked gives it back as failed (`create`).
            if self.recipe(item.recipe).is_none()
                || self.by_key.contains_key(&(item.recipe, variant))
            {
                self.gate.leave(false);
                continue;
            }
            match self.bytes_for(item.recipe) {
                BytesFor::Held => {
                    let _ = self.create(
                        device,
                        item.recipe,
                        variant,
                        Need::ForLoad,
                        GateEntry::Counted,
                    );
                }
                // Its bytes, or those of its neutral matter, were given back: read again, it
                // waits for them with its place in the gate.
                BytesFor::ReadAgain(packages) => {
                    self.queued.insert(item.key);
                    let parked = Parked {
                        recipe: item.recipe,
                        variant,
                        counted: true,
                    };
                    self.park(parked, Need::ForLoad, packages);
                }
                BytesFor::Refused => self.gate.leave(true),
            }
        }
        self.release_if_due();
        let recipes = &self.recipes;
        let drained = self.known.drain(&self.unforeseen, |recipe| {
            recipe_in(recipes, recipe).map(|decl| decl.name_id)
        });
        (core::mem::take(&mut self.changed), drained)
    }

    /// What the table of the variants is built from now: each recipe with its fallbacks, each
    /// variant made with whether it is ready. Built by a work of the background, published at the
    /// next point of service.
    pub fn table_builder(&mut self) -> (VariantTableBuilder, UnforeseenFallback, bool) {
        self.counts.tables_built += 1;
        let candidate = |made: &Made| Candidate {
            pipeline: made.pipeline,
            ready: made.state == MadeState::Ready,
        };
        let mut builder = VariantTableBuilder::new();
        for decl in self.recipes.iter().flatten() {
            let branching = self
                .by_key
                .get(&(decl.id, decl.branching))
                .map(|rank| candidate(&self.made[*rank]));
            let neutral = decl.slot.as_ref().and_then(|slot| {
                let other = self.neutral_in(slot)?;
                self.by_key
                    .get(&(other.id, other.branching))
                    .map(|rank| candidate(&self.made[*rank]))
            });
            builder.recipe(decl.id, branching, neutral);
        }
        for made in &self.made {
            if made.quality == PipelineQuality::Specialized
                && let Some(variant) = self
                    .recipe(made.recipe)
                    .and_then(|decl| decl.variants.get(made.variant))
            {
                builder.variant(made.recipe, variant.values, candidate(made));
            }
        }
        (builder, self.config.fallback, self.config.capture)
    }

    /// The queue the tables deposit their unforeseen cases in.
    pub fn unforeseen_queue(&self) -> &std::sync::Arc<UnforeseenQueue> {
        &self.unforeseen
    }

    /// The recipes of the creations waiting in the queue of the gate, in their order: what the
    /// tests read.
    #[cfg(test)]
    pub(crate) fn queued_recipes(&self) -> Vec<RecipeId> {
        self.queue.items().map(|item| item.recipe).collect()
    }

    /// The creations still waiting in the queue of the gate, and those in flight.
    pub fn waiting(&self) -> (u32, u32) {
        (
            t3dd_base::saturated_u32(self.queue.len().saturating_add(self.parked_counted)),
            t3dd_base::saturated_u32(self.in_flight.len()),
        )
    }
}

/// The line of `decl`, as `shader.recipe.list` says it.
fn line_of(decl: &RecipeDecl) -> RecipeLine {
    RecipeLine {
        id: decl.id,
        name: decl.name.clone(),
        package: decl.package,
        axes: decl.axes.clone(),
        variants: t3dd_base::saturated_u32(decl.variants.len()),
        branching: decl
            .variants
            .get(decl.branching)
            .map_or(AxisValues(0), |variant| variant.values),
        neutral: decl.neutral,
        engine: decl.engine,
    }
}

/// A package read whole and checked once by a work of the background, its declarations made
/// ready to be taken at a point of service: its artifacts placed, each shared structure compared
/// with the one compiled in the game, its fixed states and targets filled once. Its seal is
/// verified when it is loaded, by the layer.
pub struct PreparedPackage {
    path: PathBuf,
    bytes: PackageBytes,
    hash: ContentHash,
    table: Range<usize>,
    signature: [u8; t3dd_gpu::SIGNATURE_BYTES],
    api: PackageApi,
    compiler: String,
    held_bytes: u64,
    /// The span of each artifact in its bytes.
    artifacts: Vec<Range<usize>>,
    decls: Vec<RecipeDecl>,
    inventory: Vec<(usize, u64, bool, u64, u64)>,
}

impl core::fmt::Debug for PreparedPackage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreparedPackage")
            .field("path", &self.path)
            .field("recipes", &self.decls.len())
            .finish_non_exhaustive()
    }
}

/// The bytes of a loaded package read again, checked once, and the hash that says which package
/// they are: nothing else is prepared again.
#[derive(Debug)]
pub(crate) struct RereadPackage {
    bytes: PackageBytes,
    hash: ContentHash,
}

/// Checks `bytes` read again for a loaded package (`restore_bytes`): its one byte check, off the
/// image, in a work of the background.
///
/// # Errors
///
/// The refusal of the format.
pub(crate) fn reread_package(bytes: PackageBytes) -> Result<RereadPackage, ShaderError> {
    let hash = read_package(&bytes)?.content_hash();
    Ok(RereadPackage { bytes, hash })
}

/// Prepares the package of `bytes`, read from `path`, against `layouts`, the shared structures
/// compiled in the game: its one byte check, then everything that needs no device. Off the
/// image, in a work of the background.
///
/// # Errors
///
/// The refusal of the format; `shader.layout_mismatch`; `shader.package_refused` for a stage, a
/// format or a name the engine does not read.
pub fn prepare_package(
    path: &Path,
    bytes: PackageBytes,
    layouts: &[(&'static str, ContentHash)],
) -> Result<PreparedPackage, ShaderError> {
    let view = read_package(&bytes)?;
    let refused = |part: &'static str| ShaderError::PackageRefused { part };
    for (interface_rank, interface) in view.interfaces().iter().enumerate() {
        for (structure_rank, structure) in interface.structures.iter().enumerate() {
            let compiled = layouts
                .iter()
                .find(|(name, _)| *name == structure.name.as_str());
            if let Some((_, hash)) = compiled
                && *hash != structure.layout_hash()
            {
                return Err(ShaderError::LayoutMismatch {
                    interface: t3dd_base::saturated_u32(interface_rank),
                    structure: t3dd_base::saturated_u32(structure_rank),
                });
            }
        }
    }
    let base = bytes.as_slice().as_ptr().addr();
    let span_of = |inside: &[u8]| {
        let start = inside.as_ptr().addr() - base;
        start..start + inside.len()
    };
    let artifacts: Vec<Range<usize>> = view
        .artifacts()
        .iter()
        .map(|artifact| span_of(artifact.bytes.as_slice()))
        .collect();
    let mut decls = Vec::with_capacity(view.recipes().len());
    for record in view.recipes() {
        let interface = record
            .variants
            .first()
            .and_then(|variant| variant.stages.first())
            .and_then(|stage| {
                view.artifacts()
                    .get(usize::try_from(stage.artifact.to_native()).ok()?)
            })
            .and_then(|artifact| {
                view.interfaces()
                    .get(usize::try_from(artifact.interface.to_native()).ok()?)
            });
        let sort = match record.sort {
            ArchivedPipelineSortRecord::Render => Sort::Render,
            ArchivedPipelineSortRecord::Mesh => Sort::Mesh,
            ArchivedPipelineSortRecord::Compute => {
                Sort::Compute(record.group.map(|axis| axis.to_native()))
            }
            ArchivedPipelineSortRecord::Tile => Sort::Tile,
        };
        let mut variants: Vec<VariantDecl> = Vec::with_capacity(record.variants.len());
        for variant in record.variants.iter() {
            let mut stages = Vec::with_capacity(variant.stages.len());
            for stage in variant.stages.iter() {
                stages.push(StageRef {
                    artifact: stage.artifact.to_native(),
                    stage: stage.stage.to_native(),
                    entry: t3dd_collections::intern(stage.entry.as_str())
                        .map_err(|_| refused("name of an entry"))?,
                });
            }
            variants.push(VariantDecl {
                values: AxisValues(variant.values.to_native()),
                stages,
                constants: variant
                    .constants
                    .iter()
                    .map(|constant| ConstantValue {
                        id: constant.id.to_native(),
                        value: constant.value.to_native(),
                    })
                    .collect(),
            });
        }
        for variant in &variants {
            stages_of(sort, &variant.stages).ok_or(refused("stages of a variant"))?;
        }
        decls.push(RecipeDecl {
            id: RecipeId::from_raw(t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN)),
            package: PackageId::from_raw(t3dd_base::RawHandle::new(0, core::num::NonZeroU32::MIN)),
            name: record.name.as_str().to_owned(),
            name_id: Some(record.name.as_str())
                // A name is one word: the lines of a capture separate their fields by blanks.
                .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
                .and_then(|name| t3dd_collections::intern(name).ok())
                .ok_or(refused("name of a recipe"))?,
            sort,
            axes: record
                .axes
                .iter()
                .map(|axis| AxisDecl {
                    name: axis.name.as_str().to_owned(),
                    values: axis.values.to_native(),
                    kind: axis_kind(axis),
                    bits: (axis.first_bit, axis.bits),
                })
                .collect(),
            fixed: fill::fixed_state(&record.fixed)?,
            targets: fill::target_shape(&record.targets)?,
            push_bytes: interface.map_or(0, |interface| interface.push_bytes.to_native()),
            reads: interface.map(fill::reads).unwrap_or_default(),
            variants,
            branching: usize::try_from(record.branching.to_native()).unwrap_or(usize::MAX),
            slot: record.slot.as_ref().map(|slot| {
                (
                    slot.family.as_str().to_owned(),
                    slot.pass.as_str().to_owned(),
                )
            }),
            neutral: record.neutral,
            engine: record.engine,
        });
    }
    let inventory_records: Vec<(usize, u64, bool, u64, u64)> = view
        .archived()
        .inventory
        .entries
        .iter()
        .map(|entry| {
            (
                usize::try_from(entry.recipe.to_native()).unwrap_or(usize::MAX),
                entry.values.to_native(),
                entry.reach == ArchivedReach::Shipped,
                entry.stats.creation_micros.to_native(),
                entry.stats.first_image.to_native(),
            )
        })
        .collect();
    let hash = view.content_hash();
    let table = span_of(view.signed_table());
    let signature = *view.signature();
    let api = view.api();
    let compiler = view.compiler().to_owned();
    let held_bytes = view.artifact_bytes();
    Ok(PreparedPackage {
        path: path.to_path_buf(),
        hash,
        table,
        signature,
        api,
        compiler,
        held_bytes,
        artifacts,
        decls,
        inventory: inventory_records,
        bytes,
    })
}

/// The stages of a variant in the order of its sort (tasks or vertices, meshes, fragments);
/// `None` for a stage the sort does not take, or taken twice. Every artifact is inside its list:
/// the reading of the package checked it.
fn stages_of(sort: Sort, stages: &[StageRef]) -> Option<[Option<StageRef>; 3]> {
    let mut placed = [None; 3];
    for stage in stages {
        let place = match (sort, stage.stage) {
            (Sort::Render, Stage::Vertex)
            | (Sort::Mesh, Stage::Task)
            | (Sort::Compute(_), Stage::Compute)
            | (Sort::Tile, Stage::Tile) => 0,
            (Sort::Mesh, Stage::Mesh) => 1,
            (Sort::Render | Sort::Mesh, Stage::Fragment) => 2,
            _ => return None,
        };
        if placed[place].replace(*stage).is_some() {
            return None;
        }
    }
    Some(placed)
}

#[cfg(test)]
pub(crate) mod tests;
