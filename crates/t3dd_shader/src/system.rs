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

use std::ops::Range;
use std::path::{Path, PathBuf};

use t3dd_alloc::MemoryAccount;
use t3dd_base::{ErrorCode, HasErrorCode, MonotonicClock, NS_PER_US};
use t3dd_collections::{ContentHash, FastMap, FastSet, NameId};
use t3dd_gpu::{
    ConstantValue, DeviceId, FixedState, GpuDevice, GpuError, OwnerKey, PieceUse, PipelineDesc,
    PipelineFallbacks, PipelineId, PipelineKey, PipelineKind, PipelineReads, PipelineSort,
    PipelineState, SealedArtifact, StageEntry, TargetShape, VerifiedPackage,
};
use t3dd_shader_package::format::{
    ArchivedPipelineSortRecord, ArchivedReach, GROUP_AXES, PackageApi, STAGES_PER_PIPELINE, Stage,
};
use t3dd_shader_package::{PackageBytes, read_package};

use crate::durations::Durations;
use crate::error::{LOADED_PART, SEAL_PART, ShaderError};
use crate::fill;
use crate::gate::LoadGate;
use crate::known::{Drained, KnownCases};
use crate::order::{PrepareItem, PrepareOrder, PrepareQueue};
use crate::recipe::{
    AxisKind, AxisValues, Need, PackageId, PipelineQuality, RecipeId, Resolved, axis_kind,
};
use crate::refusals::place_of;
use crate::variants::{Candidate, UnforeseenFallback, UnforeseenQueue, VariantTableBuilder};

/// What a creation asked after the loading does (`shader.after_load.policy`, §3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum AfterLoadPolicy {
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
pub(crate) struct ShaderConfig {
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
    pub(crate) fn keeps_bytes(&self) -> bool {
        self.keep_bytes
            .unwrap_or(self.development || self.reload || self.policy != AfterLoadPolicy::Never)
    }

    /// Whether this host creates after the loading: a host of development, or a policy that
    /// creates (`background`, `wait_offline`). The one rule a request and `shader.prepare.run`
    /// read after the loading.
    pub(crate) fn creates_after_load(&self) -> bool {
        self.development
            || matches!(
                self.policy,
                AfterLoadPolicy::Background | AfterLoadPolicy::WaitOffline
            )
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
    Compute([u32; GROUP_AXES]),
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
pub(crate) struct AxisDecl {
    /// Its name.
    pub name: String,
    /// Its count of values.
    pub values: u32,
    /// Its kind, as declared.
    pub kind: AxisKind,
    /// Its first bit and its bits in the word of the values.
    pub bits: (u8, u8),
}

/// A recipe as the code declares it, generated from the manifest of the crate that owns its
/// sources (§3.5): the one declaration of its pipelines, bound to the recipe a loaded package
/// declares under the same name by [`ShaderSystem::declare`].
#[derive(Clone, Copy, Debug)]
pub struct RecipeDecl {
    /// Its name, one word.
    pub name: &'static str,
    /// Its entry points, each with its stage.
    pub entries: &'static [(Stage, &'static str)],
    /// The names of its axes, in the order of their bits.
    pub axes: &'static [&'static str],
    /// The state it fixes.
    pub fixed: FixedState,
    /// The targets it writes.
    pub targets: TargetShape,
    /// The shared structures it reads: their names and the hashes of their layouts.
    pub structures: &'static [(&'static str, ContentHash)],
}

/// A slot of drawing: the family of geometry and the pass, by their interned names.
type Slot = (NameId, NameId);

/// A recipe declared by a loaded package.
#[derive(Clone, Debug)]
struct DeclaredRecipe {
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
    /// The shared structures of its interface: their names and the hashes of their layouts, at
    /// their ranks in that interface.
    structures: Vec<(NameId, ContentHash)>,
    /// The rank of its interface among those of its package; 0 when it has none, and then no
    /// structure either.
    interface: u32,
    branching: usize,
    /// Its slot: the family and the pass it draws for, by their interned names.
    slot: Option<Slot>,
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
    /// The signature of its table, as the layer verified it.
    signature: [u8; t3dd_gpu::SIGNATURE_BYTES],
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
pub(crate) enum MadeState {
    /// Its creation runs.
    Pending,
    /// It may be drawn with.
    Ready,
    /// Its creation failed.
    Failed,
}

impl MadeState {
    /// What the layer says of a pipeline, as the system keeps it.
    pub(crate) const fn of(state: &PipelineState) -> Self {
        match state {
            PipelineState::Pending => Self::Pending,
            PipelineState::Ready => Self::Ready,
            PipelineState::Failed { .. } => Self::Failed,
        }
    }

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
    /// Its number of creation: only grows, never reused, so that a page of
    /// `shader.pipeline.list` resumes where it stopped whatever was unloaded meanwhile.
    serial: u64,
    pipeline: PipelineId,
    /// Its key on the device, folded by the states the device sets at each draw: two variants of
    /// one key share this pipeline.
    key: PipelineKey,
    recipe: RecipeId,
    variant: usize,
    /// The other variants of the same key, which this pipeline answers too.
    aliases: Vec<(RecipeId, usize)>,
    quality: PipelineQuality,
    need: Need,
    owners: u32,
    in_gate: bool,
    state: MadeState,
    /// When it was asked of the layer, on the clock of the engine.
    asked_ns: u64,
    /// How long its creation took, in microseconds, once it ended (as the point of service that
    /// read its end saw it).
    took_us: Option<u64>,
}

/// One line of `shader.pipeline.list`: what only the module knows of a pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PipelineLine {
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
}

/// The description the module filled for a pipeline (`shader.pipeline.get`).
#[derive(Clone, Debug)]
pub(crate) struct FilledLine {
    /// `render`, `mesh`, `compute` or `tile`.
    pub(crate) sort: &'static str,
    /// The size of a group of a computation; zeros otherwise.
    pub(crate) group: [u32; GROUP_AXES],
    /// Its stages: each stage's word and the name of its entry point.
    pub(crate) stages: Vec<(&'static str, NameId)>,
    /// The constants its shaders are specialized with.
    pub(crate) constants: usize,
    /// The bytes of its block of pushed data.
    pub(crate) push_bytes: u32,
    /// The state it fixes.
    pub(crate) fixed: FixedState,
    /// The targets its recipe declares: how many of `fixed.blend` it writes.
    pub(crate) targets: TargetShape,
    /// How long its creation took here, in microseconds, once ended.
    pub(crate) took_us: Option<u64>,
}

/// One variant of a recipe, as `shader.recipe.get` says it (§3.6).
#[derive(Clone, Debug)]
pub(crate) struct VariantLine {
    /// The values of its axes.
    pub(crate) values: AxisValues,
    /// Whether it is the variant with branches.
    pub(crate) branching: bool,
    /// Its entry of the inventory: reachable by the shipped game or in development only; `None`
    /// when the inventory holds none.
    pub(crate) shipped: Option<bool>,
    /// The duration of its creation the preparation measured, in microseconds; 0 unmeasured.
    pub(crate) measured_micros: u64,
    /// The first image it was drawn at, as measured; 0 unmeasured.
    pub(crate) first_image: u64,
    /// Its pipeline, when made.
    pub(crate) pipeline: Option<PipelineId>,
    /// What its pipeline is now, as last read.
    pub(crate) state: Option<MadeState>,
    /// The owners of its pipeline.
    pub(crate) owners: u32,
    /// How long its creation took here, in microseconds, once ended.
    pub(crate) took_us: Option<u64>,
}

/// The inventory of one API, as `shader.inventory.get` says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InventoryApi {
    /// The API.
    pub(crate) api: PackageApi,
    /// The entries the shipped game may draw.
    pub(crate) shipped: u32,
    /// The entries of development only.
    pub(crate) development: u32,
    /// The entries whose creation the preparation measured.
    pub(crate) measured: u32,
    /// The sum of their measured creations, in microseconds.
    pub(crate) measured_micros: u64,
    /// The longest of them, in microseconds.
    pub(crate) longest_micros: u64,
}

/// One line of `shader.package.list`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackageLine {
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
    /// The signature of its table, verified by the layer at its loading.
    pub signature: [u8; t3dd_gpu::SIGNATURE_BYTES],
}

/// One line of `shader.recipe.list`.
#[derive(Clone, Debug)]
pub(crate) struct RecipeLine {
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
pub(crate) struct ShaderCounts {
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
    /// Variants that took a pipeline made for another variant of the same folded key.
    pub deduplicated: u64,
    /// Creations `shader.prepare.run` queued after the loading and let go uncreated: their bytes
    /// refused at the reading again, or their creation refused before the layer.
    pub later_dropped: u64,
    /// Entries of the gate failed because the table of the pipelines of the layer was full and
    /// nothing could free a place (`shader.pipelines_full`): the loading ended on their fallbacks.
    pub failed_for_room: u64,
    /// Shapes `admit_shape` refused (`shader.unknown_pipeline`, `shader.no_device`): nothing of
    /// them admitted, nothing of the window held.
    pub shapes_refused: u64,
    /// The code of the last refusal of a shape; none before the first.
    pub last_shape_refusal: Option<ErrorCode>,
    /// Per need, in the order of `Need::ALL`: the pipelines asked, ready, failed.
    pub per_need: [NeedCounts; Need::ALL.len()],
}

/// The counters of one need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NeedCounts {
    /// The pipelines asked of the layer for it; one pending dropped by an unloading is taken
    /// back, so that it is always those ready plus those failed plus those pending.
    pub requested: u64,
    /// Those made ready.
    pub ready: u64,
    /// Those whose creation failed.
    pub failed: u64,
}

/// The system of the module.
pub struct ShaderSystem {
    config: ShaderConfig,
    /// The shared structures compiled in the game, as the recipes declared so far read them.
    layouts: Vec<(&'static str, ContentHash)>,
    account: MemoryAccount,
    packages: Vec<Option<LoadedPackage>>,
    package_generations: Vec<u32>,
    recipes: Vec<Option<DeclaredRecipe>>,
    recipe_generations: Vec<u32>,
    /// The pipelines made, in the order of their numbers of creation (`Made::serial`).
    made: Vec<Made>,
    /// The number of creation of the next pipeline made; the first is 1, 0 being the end of a
    /// list.
    next_serial: u64,
    by_key: FastMap<(RecipeId, usize), usize>,
    by_pipeline: FastMap<PipelineId, usize>,
    /// The pipelines made by their key folded on the device (`GpuDevice::pipeline_key`): a
    /// variant whose key is made already takes that pipeline, created once.
    by_folded: FastMap<PipelineKey, usize>,
    owners: FastMap<OwnerKey, Vec<PipelineId>>,
    queue: PrepareQueue,
    /// The creations `shader.prepare.run` queued after the loading: outside the gate, held by the
    /// pause, created as places free once the queue of the gate is empty.
    later: PrepareQueue,
    /// The keys of `later`, each once.
    later_keys: FastSet<u64>,
    queued: FastSet<u64>,
    in_flight: Vec<usize>,
    /// The device served, by its number in the module `gpu`: its state is the one this system
    /// holds (tables, gate, cases known, owners).
    served: Option<DeviceId>,
    /// The pipelines the module forgot (their package unloaded, or trimmed) that the layer has not
    /// taken back yet, each with the number of the first building of the table that no longer
    /// names it: given back only once a table of that number or later is published, so that no
    /// table a pass reads names a pipeline given back; one still pending, or one a held pipeline
    /// falls back on (`gpu.pipeline_in_use`), at a later point of service.
    forgotten: Vec<(PipelineId, u64, bool)>,
    /// The number of the last building of the table published (`table_published`).
    published: u64,
    /// A giving back is owed at the next point of service: a table published that no longer
    /// names pipelines forgotten, or some left by the last giving back (a fallback held, or the
    /// queue of the retirements of the layer full; one still pending asks at its end).
    give_back_due: bool,
    /// Some pipelines forgotten are still a fallback of a pipeline held: tried again at every
    /// point of service, which the layer asks when a pipeline is given back (its fallbacks then
    /// lose a user), never by a period.
    give_back_held: bool,
    /// The layer gave pipelines back since the last point of service (`note_given_back`): the
    /// fallbacks forgotten and held are tried again, and the creations waiting for a place.
    layer_gave_back: bool,
    /// The table of the pipelines of the layer refused a creation for lack of a place since it
    /// last gave one back: nothing more is asked of it until then.
    awaits_room: bool,
    /// The neutral matters of each slot (family, pass), in the order of their loadings, kept with
    /// the declarations and the unloadings: a creation finds the last one loaded without walking
    /// the recipes, and one unloaded leaves its place to the one before.
    neutrals: FastMap<Slot, Vec<RecipeId>>,
    /// The loadings made: the number of the next one.
    loads: u32,
    gate: LoadGate,
    /// The gate given for a device the module does not serve: nothing ever enters it, so one is
    /// made once and shared.
    idle_gate: LoadGate,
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
    parked_needs: FastMap<Parked, Need>,
    /// What asks a point of service of the module: a creation or a reading again asked by a
    /// request.
    wake: Option<Box<dyn Fn() + Send + Sync>>,
    paused: bool,
    unforeseen: std::sync::Arc<UnforeseenQueue>,
    known: KnownCases,
    changed: bool,
    counts: ShaderCounts,
    /// The clock of the engine: when a creation is asked, and when its end is read.
    clock: MonotonicClock,
    /// The durations of the creations ended.
    durations: Durations,
    /// What a test runs between the asking of a creation and the first reading of its state.
    #[cfg(test)]
    after_asked: Option<AfterAsked>,
}

/// What a test runs once a creation is asked of the layer, before its state is first read: it
/// decides whether the creation ended by then.
#[cfg(test)]
pub(crate) type AfterAsked = Box<dyn FnMut(&GpuDevice) + Send + Sync>;

/// A creation that waits for bytes given back, read again (§3.10); its need kept beside it
/// (`parked_needs`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Parked {
    recipe: RecipeId,
    variant: usize,
}

/// What a creation finds of the bytes it is made from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BytesFor {
    /// Held: it is created now.
    Held,
    /// Given back: these packages are read again, and it waits.
    ReadAgain([Option<PackageId>; READ_AGAIN_AT_MOST]),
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
fn recipe_in(recipes: &[Option<DeclaredRecipe>], recipe: RecipeId) -> Option<&DeclaredRecipe> {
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

/// Fixed (structure): the packages a creation may wait to be read again: its own, and the one of
/// the neutral matter of its slot.
const READ_AGAIN_AT_MOST: usize = 2;

/// Fixed (structure): the place of the first stage of a sort (tasks or vertices, a kernel, a tile)
/// among `STAGES_PER_PIPELINE`.
const FIRST_STAGE: usize = 0;

/// Fixed (structure): the place of the stage of meshes.
const MESH_STAGE: usize = 1;

/// Fixed (structure): the place of the stage of fragments, the last.
const FRAGMENT_STAGE: usize = 2;

/// Fixed (math): the median, as a fraction of the creations ended.
const MEDIAN: (u64, u64) = (1, 2);

/// Fixed (math): the 99th centile, as a fraction of the creations ended.
const CENTILE_99: (u64, u64) = (99, 100);

/// The key of a creation waiting in the queue of the gate.
fn queue_key(recipe: RecipeId, variant: usize) -> u64 {
    t3dd_base::word_of_halves(
        recipe.raw().index(),
        u32::try_from(variant).unwrap_or(u32::MAX),
    )
}

impl ShaderSystem {
    /// A system configured by `config`; `account`, what the memory of its pipelines counts
    /// against; `unforeseen`, the queue its tables deposit their cases in.
    pub(crate) fn new(
        config: ShaderConfig,
        account: MemoryAccount,
        unforeseen: std::sync::Arc<UnforeseenQueue>,
        clock: MonotonicClock,
    ) -> Self {
        let room = usize::try_from(config.distinct_slots).unwrap_or(usize::MAX);
        let mut system = Self {
            config: ShaderConfig {
                policy: AfterLoadPolicy::Never,
                ..config
            },
            layouts: Vec::new(),
            account,
            packages: Vec::new(),
            package_generations: Vec::new(),
            recipes: Vec::new(),
            recipe_generations: Vec::new(),
            made: Vec::new(),
            next_serial: 1,
            by_key: FastMap::default(),
            by_pipeline: FastMap::default(),
            by_folded: FastMap::default(),
            owners: FastMap::default(),
            queue: PrepareQueue::default(),
            later: PrepareQueue::default(),
            later_keys: FastSet::default(),
            queued: FastSet::default(),
            in_flight: Vec::new(),
            served: None,
            forgotten: Vec::new(),
            published: 0,
            give_back_due: false,
            give_back_held: false,
            layer_gave_back: false,
            awaits_room: false,
            neutrals: FastMap::default(),
            loads: 0,
            gate: LoadGate::new(),
            idle_gate: LoadGate::new(),
            loading_done: false,
            release_due: false,
            reread: Vec::new(),
            rereading: Vec::new(),
            reread_refused: Vec::new(),
            parked: Vec::new(),
            parked_needs: FastMap::default(),
            wake: None,
            paused: false,
            unforeseen,
            known: KnownCases::new(room, config.capture),
            changed: true,
            counts: ShaderCounts::default(),
            clock,
            durations: Durations::default(),
            #[cfg(test)]
            after_asked: None,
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
    pub(crate) fn configure(
        &mut self,
        config: ShaderConfig,
        real_time: bool,
    ) -> Result<(), ShaderError> {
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

    /// The shared structures compiled in the game, each package is compared with at its loading:
    /// those of the recipes declared before it.
    pub(crate) fn layouts(&self) -> &[(&'static str, ContentHash)] {
        &self.layouts
    }

    /// Notes shared structures compiled in the game, their names and the hashes of their layouts.
    pub(crate) fn note_layouts(&mut self, structures: &[(&'static str, ContentHash)]) {
        for structure in structures {
            if !self.layouts.contains(structure) {
                self.layouts.push(*structure);
            }
        }
    }

    /// The configuration in force.
    pub(crate) fn config(&self) -> ShaderConfig {
        self.config
    }

    /// The gate of loading of `device`, for the façade: for a device the module does not serve, a
    /// gate that waits for nothing, as nothing of that device is prepared.
    pub fn load_gate(&self, device: DeviceId) -> LoadGate {
        if self.serves(device) {
            self.gate.clone()
        } else {
            self.idle_gate.clone()
        }
    }

    /// The gate of loading of the device served.
    pub(crate) fn gate(&self) -> LoadGate {
        self.gate.clone()
    }

    /// Whether `device` is the device the module serves, by its number (row 4 of
    /// `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`):
    /// set by the first point of service or the first request that reaches one; one
    /// device at a time until several GPUs are served (lot `gpu-L9`).
    pub(crate) fn serves(&self, device: DeviceId) -> bool {
        self.served == Some(device)
    }

    /// Notes the device the point of service reached.
    pub(crate) fn serve_device(&mut self, device: DeviceId) {
        self.served = Some(device);
    }

    /// Whether `device` is the device served, the first device named being taken as it.
    ///
    /// # Errors
    ///
    /// `shader.no_device` for another device.
    fn on_device(&mut self, device: DeviceId) -> Result<(), ShaderError> {
        if *self.served.get_or_insert(device) == device {
            Ok(())
        } else {
            Err(ShaderError::NoDevice)
        }
    }

    /// Whether the loading was said done.
    pub(crate) fn loading_done(&self) -> bool {
        self.loading_done
    }

    /// The counters.
    pub(crate) fn counts(&self) -> ShaderCounts {
        self.counts
    }

    /// The unforeseen cases captured.
    pub(crate) fn known_cases(&self) -> &KnownCases {
        &self.known
    }

    /// Forgets the capture of the session (`shader.inventory.clear`), the cases deposited and not
    /// yet taken included.
    pub(crate) fn clear_capture(&mut self) {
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
    pub(crate) fn load_package(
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
    pub(crate) fn count_refused(&mut self) {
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
        let names: FastSet<NameId> = prepared.decls.iter().map(|decl| decl.name_id).collect();
        if names.len() != prepared.decls.len() {
            return Err(refused("recipe name twice"));
        }
        if self
            .recipes
            .iter()
            .flatten()
            .any(|decl| names.contains(&decl.name_id))
        {
            return Err(refused(LOADED_PART));
        }
        let table = prepared
            .bytes
            .as_slice()
            .get(prepared.table.clone())
            .ok_or(refused(SEAL_PART))?;
        let verified = device
            .verify_package(table, &prepared.signature)
            .map_err(|_| refused(SEAL_PART))?;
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
            signature,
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
                self.neutrals.entry(*slot).or_default().push(decl.id);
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
            signature,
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
    /// the gate leave it, as ended without failure. Its pipelines are forgotten by the module and
    /// given back to the layer at the next point of service (`GpuDevice::release_pipeline`), one
    /// still pending once it ends; the layer gives their native objects back after the last
    /// submission that may bind them.
    ///
    /// # Errors
    ///
    /// `shader.unknown_package`, `shader.package_in_use`.
    pub fn unload_package(&mut self, package: PackageId) -> Result<(), ShaderError> {
        let index = self.package_slot(package)?;
        let gone = self.recipes_of(index);
        let (owners, drawn_with) = self.holders(&gone);
        let holders = owners.len().saturating_add(drawn_with.len());
        if holders > 0 {
            return Err(ShaderError::PackageInUse {
                holders: t3dd_base::saturated_u32(holders),
            });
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
        let needs = &mut self.parked_needs;
        self.parked.retain(|parked| {
            // Taken meanwhile: let go here as well.
            if !needs.contains_key(parked) {
                return false;
            }
            if !gone.contains(&parked.recipe) {
                return true;
            }
            needs.remove(parked);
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
        let later_keys = &mut self.later_keys;
        self.later.retain(|item| {
            let keep = !gone.contains(&item.recipe);
            if !keep {
                later_keys.remove(&item.key);
            }
            keep
        });
        self.forget_made(|recipe| gone.contains(&recipe));
        self.changed = true;
        Ok(())
    }

    /// The recipes of the package in slot `index`.
    fn recipes_of(&self, index: usize) -> FastSet<RecipeId> {
        self.packages
            .get(index)
            .and_then(Option::as_ref)
            .map(|loaded| loaded.recipes.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Who holds the recipes `gone`: the owners of their pipelines (a pipeline another live
    /// recipe shares is not theirs alone), and the recipes of other packages that draw with a
    /// neutral matter only `gone` holds, by name: their fallback would go with it.
    fn holders(&self, gone: &FastSet<RecipeId>) -> (Vec<OwnerKey>, Vec<NameId>) {
        let theirs: FastSet<PipelineId> = self
            .made
            .iter()
            .filter(|made| {
                gone.contains(&made.recipe)
                    && made.aliases.iter().all(|(recipe, _)| gone.contains(recipe))
            })
            .map(|made| made.pipeline)
            .collect();
        let mut owners: Vec<OwnerKey> = self
            .owners
            .iter()
            .filter(|(_, held)| held.iter().any(|pipeline| theirs.contains(pipeline)))
            .map(|(owner, _)| *owner)
            .collect();
        owners.sort_unstable();
        // The slots whose every neutral matter goes: no other takes over.
        let held_neutrals: FastSet<Slot> = self
            .neutrals
            .iter()
            .filter(|(_, recipes)| recipes.iter().all(|recipe| gone.contains(recipe)))
            .map(|(slot, _)| *slot)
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
            .map(|decl| decl.name_id)
            .collect();
        (owners, drawn_with)
    }

    /// Who holds `package` (`shader.package_in_use`): the owners of its pipelines, and the
    /// recipes that draw with a neutral matter only it holds.
    ///
    /// # Errors
    ///
    /// `shader.unknown_package`.
    pub(crate) fn package_holders(
        &self,
        package: PackageId,
    ) -> Result<(Vec<OwnerKey>, Vec<NameId>), ShaderError> {
        let gone = self.recipes_of(self.package_slot(package)?);
        Ok(self.holders(&gone))
    }

    /// Forgets the pipelines of the recipes `gone` selects, and every index to them; one still
    /// pending leaves the gate as ended without failure, and is no longer counted as asked. A
    /// pipeline another live recipe shares (by its folded key) stays, now that recipe's.
    fn forget_made(&mut self, gone: impl Fn(RecipeId) -> bool) {
        let excluded_from = self.next_build();
        let gate = &self.gate;
        let per_need = &mut self.counts.per_need;
        let forgotten = &mut self.forgotten;
        self.made.retain_mut(|made| {
            made.aliases.retain(|(recipe, _)| !gone(*recipe));
            if !gone(made.recipe) {
                return true;
            }
            if let Some((recipe, variant)) = made.aliases.pop() {
                made.recipe = recipe;
                made.variant = variant;
                return true;
            }
            if made.state == MadeState::Pending {
                // Its end will never be read: no longer asked, so that asked stays ready plus
                // failed under its need.
                let asked = &mut per_need[made.need.rank()].requested;
                *asked = asked.saturating_sub(1);
                if made.in_gate {
                    gate.leave(false);
                }
            }
            forgotten.push((made.pipeline, excluded_from, false));
            false
        });
        self.changed = true;
        self.reindex();
    }

    /// The number of the next building of the table (`table_builder`): the first that no longer
    /// names a pipeline forgotten now.
    const fn next_build(&self) -> u64 {
        self.counts.tables_built + 1
    }

    /// Whether the pipeline forgotten under `excluded_from` may be given back: a table that no
    /// longer names it is published.
    const fn unnamed(excluded_from: u64, published: u64) -> bool {
        excluded_from <= published
    }

    /// The table of the building `build` (`table_builder`) is published, the one the passes read
    /// now: the pipelines forgotten before it are owed to the layer. The list is in the order of
    /// the forgettings, their numbers never decreasing: its first says whether any is owed.
    pub(crate) fn table_published(&mut self, build: u64) {
        self.published = self.published.max(build);
        let published = self.published;
        self.give_back_due |= self
            .forgotten
            .first()
            .is_some_and(|(_, excluded_from, _)| Self::unnamed(*excluded_from, published));
    }

    /// Whether a giving back is owed: what the module retries after `shader.prepare.retry_ms`
    /// when nothing else asks its service.
    pub(crate) fn give_back_due(&self) -> bool {
        self.give_back_due
    }

    /// The table of the layer full while nothing may give it a place back (no creation of the
    /// module in flight, no pipeline forgotten but a fallback held, none waiting for the card): the
    /// layer is asked once more, and when it still refuses, the entries left in the queue of the
    /// gate fail with `shader.pipelines_full`, so that the loading ends on their fallbacks rather
    /// than never.
    fn fail_if_no_room(&mut self, device: &GpuDevice, limit: usize, ask_again: bool) {
        // A fallback forgotten and held frees no place until what holds it is given back.
        if !self.awaits_room
            || self.queue.is_empty()
            || !self.in_flight.is_empty()
            || self.forgotten.iter().any(|(_, _, held)| !held)
            || device.pipeline_counts().retiring > 0
        {
            return;
        }
        // The layer asked once more when this point of service asked it nothing yet, its answer
        // read now rather than the wait noted before: a place freed meanwhile takes the head of
        // the queue. Asked already, its refusal stands: a creation is never asked twice.
        if ask_again {
            self.awaits_room = false;
            self.hand_gate_queue(device, limit);
            if !self.awaits_room || !self.in_flight.is_empty() {
                return;
            }
        }
        while let Some(item) = self.queue.take_next() {
            self.queued.remove(&item.key);
            // A request of the same creation parked for a place fails with it: it would hold the
            // bytes back and enter the gate again.
            let variant = usize::try_from(t3dd_base::high_half(item.key)).unwrap_or(usize::MAX);
            let _ = self.parked_needs.remove(&Parked {
                recipe: item.recipe,
                variant,
            });
            self.gate.leave(true);
            self.counts.failed_for_room += 1;
        }
        self.changed = true;
    }

    /// For the tests: the creations parked and still waiting.
    #[cfg(test)]
    pub(crate) fn parked_count(&self) -> usize {
        self.parked_needs.len()
    }

    /// The layer gave pipelines back (`PipelineEnds::take_given_back`): at the next point of
    /// service, the fallbacks forgotten and held are tried again, and the creations waiting for a
    /// place.
    pub(crate) fn note_given_back(&mut self) {
        self.layer_gave_back = true;
    }

    /// Whether creations wait for a place in the table of the pipelines of the layer.
    pub(crate) fn awaits_room(&self) -> bool {
        self.awaits_room
    }

    /// For the tests: whether pipelines forgotten wait, still a fallback of a pipeline held.
    #[cfg(test)]
    pub(crate) fn give_back_held(&self) -> bool {
        self.give_back_held
    }

    /// Gives back to the layer the pipelines forgotten that no published table names, in passes
    /// until one gives nothing back, so that a pipeline that falls back on another goes first;
    /// one still pending, one a held pipeline falls back on, or one the queue of the retirements
    /// of the layer has no place for, stays. The giving back stays owed for the last two only:
    /// the end of a creation pending asks the service itself (`serve`). Off the image.
    fn give_back_forgotten(&mut self, device: &GpuDevice, gave_back: bool) {
        let published = self.published;
        let mut full = false;
        let mut held;
        // A pipeline given back by this giving back: its fallbacks lost a user.
        let mut released = false;
        // One given back whose creation had failed: no native object, its place free at once.
        let mut freed = false;
        loop {
            let before = self.forgotten.len();
            held = false;
            self.forgotten
                .retain_mut(|(pipeline, excluded_from, waits_held)| {
                    // A fallback held is tried again only once the layer gave a pipeline back, or
                    // this giving back did.
                    if full
                        || !Self::unnamed(*excluded_from, published)
                        || (*waits_held && !(gave_back || released))
                    {
                        held |= *waits_held;
                        return true;
                    }
                    let failed = matches!(
                        device.pipeline_state(*pipeline),
                        PipelineState::Failed { .. }
                    );
                    match device.release_pipeline(*pipeline) {
                        Ok(()) => {
                            released = true;
                            freed |= failed;
                            false
                        }
                        Err(GpuError::PipelineInUse { pending }) => {
                            *waits_held = !pending;
                            held |= !pending;
                            true
                        }
                        Err(GpuError::RetireFull { .. }) => {
                            full = true;
                            true
                        }
                        // Given back, gone already, or refused for good by the realization.
                        _ => false,
                    }
                });
            if self.forgotten.is_empty() || self.forgotten.len() == before || full {
                break;
            }
        }
        // The queue of the retirements full: tried again after `shader.prepare.retry_ms`. Held as
        // a fallback: at the point of service the layer asks once it gives a pipeline back.
        self.give_back_due = full;
        self.give_back_held = held;
        // A place freed at once (a pipeline whose creation failed); one made frees its place
        // after the card, said by the layer (`note_given_back`).
        if freed {
            self.awaits_room = false;
        }
    }

    /// Forgets the pipelines no content asks any more (`shader.trim`), to give them back to the
    /// layer once a table that no longer names them is published: each made specialized one
    /// without an owner, its creation ended, that no entry of the inventory of a loaded package
    /// names (a pipeline prepared for a loaded recipe is asked by its content, owned or not). The
    /// fallbacks of a recipe (its variant with branches, its neutral matter) stay while it is
    /// loaded; a fallback is never a specialized pipeline, so none is held by another. How many
    /// were forgotten. Off the image.
    pub(crate) fn trim(&mut self) -> u32 {
        let prepared: FastSet<(RecipeId, usize)> = self
            .packages
            .iter()
            .flatten()
            .flat_map(|loaded| loaded.inventory.iter())
            .map(|line| (line.recipe, line.variant))
            .collect();
        let excluded_from = self.next_build();
        let forgotten = &mut self.forgotten;
        let before = self.made.len();
        self.made.retain(|made| {
            let asked = core::iter::once(&(made.recipe, made.variant))
                .chain(made.aliases.iter())
                .any(|key| prepared.contains(key));
            let unowned = made.owners == 0
                && made.state != MadeState::Pending
                && made.quality == PipelineQuality::Specialized
                && !asked;
            if unowned {
                forgotten.push((made.pipeline, excluded_from, false));
            }
            !unowned
        });
        let given = before - self.made.len();
        if given > 0 {
            self.reindex();
            self.changed = true;
        }
        t3dd_base::saturated_u32(given)
    }

    /// The maps from a key and from a pipeline to the rank of its record, made again.
    fn reindex(&mut self) {
        self.by_key.clear();
        self.by_pipeline.clear();
        self.by_folded.clear();
        for (rank, made) in self.made.iter().enumerate() {
            self.by_key.insert((made.recipe, made.variant), rank);
            for alias in &made.aliases {
                self.by_key.insert(*alias, rank);
            }
            self.by_pipeline.insert(made.pipeline, rank);
            self.by_folded.insert(made.key, rank);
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
    fn recipe(&self, recipe: RecipeId) -> Option<&DeclaredRecipe> {
        recipe_in(&self.recipes, recipe)
    }

    /// The recipe of `name`, if a loaded package declares it.
    pub(crate) fn recipe_named(&self, name: &str) -> Option<RecipeId> {
        self.recipes
            .iter()
            .flatten()
            .find(|decl| decl.name == name)
            .map(|decl| decl.id)
    }

    /// Binds the recipe `recipe` the code declares (generated from its manifest) to the recipe
    /// of the same name a loaded package declares, checked once: each entry point it names exists
    /// in a variant of the package at its stage, each shared structure it reads has the layout of
    /// the package, and its axes, its fixed state and its targets are the package's. A package
    /// read later is compared with these structures at its loading, whatever this answers.
    ///
    /// # Errors
    ///
    /// `shader.unknown_recipe` when no loaded package declares its name; `shader.unknown_entry`
    /// for an entry point the package does not hold at that stage; `shader.layout_mismatch` for a
    /// structure of another layout, named by the rank of the interface of the recipe in the
    /// package and its rank there; `shader.package_refused` for a structure the package does not
    /// read, or axes, a fixed state or targets that differ.
    pub fn declare(&mut self, recipe: &RecipeDecl) -> Result<RecipeId, ShaderError> {
        let refused = |part: &'static str| ShaderError::PackageRefused { part };
        self.note_layouts(recipe.structures);
        let found = self
            .recipe_named(recipe.name)
            .and_then(|id| self.recipe(id))
            .ok_or(ShaderError::UnknownRecipe)?;
        for (stage, entry) in recipe.entries {
            let held = t3dd_collections::find_name(entry).is_some_and(|entry| {
                found.variants.iter().any(|variant| {
                    variant
                        .stages
                        .iter()
                        .any(|held| held.stage == *stage && held.entry == entry)
                })
            });
            if !held {
                return Err(ShaderError::UnknownEntry {
                    stage: stage_word(*stage),
                });
            }
        }
        for (name, hash) in recipe.structures {
            // Named by its ranks in the package: its interface, and its place there.
            let held = t3dd_collections::find_name(name).and_then(|name| {
                found
                    .structures
                    .iter()
                    .enumerate()
                    .find(|(_, (held, _))| *held == name)
            });
            let Some((rank, (_, layout))) = held else {
                return Err(refused("shared structure the package does not read"));
            };
            if layout != hash {
                return Err(ShaderError::LayoutMismatch {
                    interface: found.interface,
                    structure: t3dd_base::saturated_u32(rank),
                });
            }
        }
        if recipe.axes.len() != found.axes.len()
            || recipe
                .axes
                .iter()
                .zip(&found.axes)
                .any(|(name, axis)| *name != axis.name)
        {
            return Err(refused("axes of a recipe"));
        }
        if recipe.fixed != found.fixed {
            return Err(refused("fixed state of a recipe"));
        }
        if recipe.targets != found.targets {
            return Err(refused("targets of a recipe"));
        }
        Ok(found.id)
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

    /// The file of the loaded `package`.
    pub(crate) fn package_path(&self, package: PackageId) -> Option<&Path> {
        package_in(&self.packages, package).map(|loaded| &*loaded.path)
    }

    /// Whether `prepared` is a loaded package read again from its own file, byte for byte: the hash
    /// of its whole form, since the signature covers its programs alone.
    pub(crate) fn holds(&self, prepared: &PreparedPackage) -> bool {
        self.packages.iter().flatten().any(|loaded| {
            loaded.hash == prepared.hash && place_of(&loaded.path) == place_of(&prepared.path)
        })
    }

    /// The loaded packages.
    pub(crate) fn packages(&self) -> Vec<PackageLine> {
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
                signature: loaded.signature,
            })
            .collect()
    }

    /// The declared recipes.
    pub(crate) fn recipes(&self) -> Vec<RecipeLine> {
        self.recipes.iter().flatten().map(line_of).collect()
    }

    /// The pipelines made, with what only the module knows of each, one line at a time.
    pub(crate) fn pipelines(&self) -> impl Iterator<Item = PipelineLine> + '_ {
        self.made.iter().map(|made| self.line_of_made(made))
    }

    /// The pipelines made whose number of creation is `from` or more, in that order, each with its
    /// number: found by a binary search, the ones before not read (a page of
    /// `shader.pipeline.list`, its cursor the number of the first entry not given).
    pub(crate) fn pipelines_from(
        &self,
        from: u64,
    ) -> impl Iterator<Item = (u64, PipelineLine)> + '_ {
        // Kept in the order of their numbers: an unloading removes, it never reorders.
        let first = self.made.partition_point(|made| made.serial < from);
        self.made[first..]
            .iter()
            .map(move |made| (made.serial, self.line_of_made(made)))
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
        }
    }

    /// The description the module filled for `pipeline`, as it gave it to the layer (its
    /// fallbacks aside, which the layer keeps): `None` for a pipeline it did not make.
    pub(crate) fn pipeline_description(&self, pipeline: PipelineId) -> Option<FilledLine> {
        let made = self.made.get(*self.by_pipeline.get(&pipeline)?)?;
        let decl = self.recipe(made.recipe)?;
        let variant = decl.variants.get(made.variant)?;
        Some(FilledLine {
            sort: match decl.sort {
                Sort::Render => PipelineSort::Render,
                Sort::Mesh => PipelineSort::Mesh,
                Sort::Compute(_) => PipelineSort::Compute,
                Sort::Tile => PipelineSort::Tile,
            }
            .as_str(),
            group: match decl.sort {
                Sort::Compute(group) => group,
                _ => [0; GROUP_AXES],
            },
            stages: variant
                .stages
                .iter()
                .map(|stage| (stage_word(stage.stage), stage.entry))
                .collect(),
            constants: variant.constants.len(),
            push_bytes: decl.push_bytes,
            fixed: decl.fixed,
            targets: decl.targets,
            took_us: made.took_us,
        })
    }

    /// The variants of `recipe`, each with what is known of it (§3.6): its entry of the
    /// inventory and what was measured there, and its pipeline made, with how long its creation
    /// took here. Empty for a recipe gone.
    pub(crate) fn variant_lines(&self, recipe: RecipeId) -> Vec<VariantLine> {
        let Some(decl) = self.recipe(recipe) else {
            return Vec::new();
        };
        // The entries of the inventory of this recipe, by variant: one pass over the inventory.
        let mut entries: Vec<Option<&InventoryLine>> = vec![None; decl.variants.len()];
        if let Some(loaded) = package_in(&self.packages, decl.package) {
            for line in loaded.inventory.iter().filter(|line| line.recipe == recipe) {
                if let Some(place) = entries.get_mut(line.variant)
                    && place.is_none()
                {
                    *place = Some(line);
                }
            }
        }
        decl.variants
            .iter()
            .enumerate()
            .map(|(rank, variant)| {
                let entry = entries.get(rank).copied().flatten();
                let made = self
                    .by_key
                    .get(&(recipe, rank))
                    .and_then(|made| self.made.get(*made));
                VariantLine {
                    values: variant.values,
                    branching: rank == decl.branching,
                    shipped: entry.map(|line| line.shipped),
                    measured_micros: entry.map_or(0, |line| line.creation_micros),
                    first_image: entry.map_or(0, |line| line.first_image),
                    pipeline: made.map(|made| made.pipeline),
                    state: made.map(|made| made.state),
                    owners: made.map_or(0, |made| made.owners),
                    took_us: made.and_then(|made| made.took_us),
                }
            })
            .collect()
    }

    /// The entries of the inventory, per API, with what was measured of them.
    pub(crate) fn inventory(&self) -> Vec<InventoryApi> {
        let mut per_api: Vec<InventoryApi> = Vec::new();
        for loaded in self.packages.iter().flatten() {
            let at = match per_api.iter().position(|line| line.api == loaded.api) {
                Some(at) => at,
                None => {
                    per_api.push(InventoryApi {
                        api: loaded.api,
                        shipped: 0,
                        development: 0,
                        measured: 0,
                        measured_micros: 0,
                        longest_micros: 0,
                    });
                    per_api.len() - 1
                }
            };
            let line = &mut per_api[at];
            for entry in &loaded.inventory {
                if entry.shipped {
                    line.shipped = line.shipped.saturating_add(1);
                } else {
                    line.development = line.development.saturating_add(1);
                }
                if entry.creation_micros > 0 {
                    line.measured = line.measured.saturating_add(1);
                    line.measured_micros =
                        line.measured_micros.saturating_add(entry.creation_micros);
                    line.longest_micros = line.longest_micros.max(entry.creation_micros);
                }
            }
        }
        per_api
    }

    /// The live recipes by their interned names, built in one walk: what a list of the cases
    /// captured looks each name up in, rather than walking the recipes once per case.
    pub(crate) fn recipes_by_name(&self) -> FastMap<NameId, RecipeId> {
        self.recipes
            .iter()
            .flatten()
            .map(|decl| (decl.name_id, decl.id))
            .collect()
    }

    /// Queues the whole reachable part of the inventory of every loaded package (§3.6, §3.8):
    /// every entry the shipped game may draw, and in a development host the entries of development
    /// too, in the order of `shader.prepare.order`. During the loading, into the gate, each
    /// counted there until its creation ends; after it, into the queue outside the gate
    /// (`later`), asked ahead and held by the pause. What is made already, or queued, is not
    /// queued again.
    pub(crate) fn prepare_inventory(&mut self) -> u32 {
        self.queue_inventory(None)
    }

    /// Whether `shader.prepare.run` is refused now, read only (its plan reads it too): after the
    /// loading, in a host that creates nothing after it (`ShaderConfig::creates_after_load`).
    ///
    /// # Errors
    ///
    /// `shader.prepare_after_load` then.
    pub(crate) fn prepare_run_allowed(&self) -> Result<(), ShaderError> {
        if self.loading_done && !self.config.creates_after_load() {
            return Err(ShaderError::PrepareAfterLoad);
        }
        Ok(())
    }

    /// `shader.prepare.run` of the scope `build`: [`Self::prepare_inventory`], when
    /// [`Self::prepare_run_allowed`] allows it. Queued after the loading, its creations are
    /// outside the gate: the gate does not close again, and the pause holds them.
    ///
    /// # Errors
    ///
    /// `shader.prepare_after_load` after the loading, in a host that creates nothing after it.
    pub(crate) fn prepare_run(&mut self) -> Result<u32, ShaderError> {
        self.prepare_run_allowed()?;
        Ok(self.prepare_inventory())
    }

    /// `prepare_inventory` for the inventory of `package` alone, at its loading, the others
    /// queued already: only while the loading lasts. A package loaded after it declares its
    /// recipes and creates nothing (C-3); `shader.prepare.run`, or a policy that creates after the
    /// loading, creates its pipelines.
    pub(crate) fn prepare_package_inventory(&mut self, package: PackageId) -> u32 {
        if self.loading_done {
            return 0;
        }
        self.queue_inventory(Some(package))
    }

    /// Queues the inventory of every loaded package, or of `only`.
    fn queue_inventory(&mut self, only: Option<PackageId>) -> u32 {
        let mut items = Vec::new();
        // During the loading every package holds its bytes; after it, a package whose bytes were
        // given back is queued too, and read again when its turn comes (`serve_later`).
        for loaded in self
            .packages
            .iter()
            .flatten()
            .filter(|loaded| only.is_none_or(|package| package == loaded.id))
        {
            for (rank, line) in loaded.inventory.iter().enumerate() {
                let key = queue_key(line.recipe, line.variant);
                if (!line.shipped && !self.config.development)
                    || self.by_key.contains_key(&(line.recipe, line.variant))
                    || self.queued.contains(&key)
                    || self.later_keys.contains(&key)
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
        if self.loading_done {
            // After the loading: outside the gate, which never closes again for them.
            self.later_keys.extend(items.iter().map(|item| item.key));
            self.later.extend(items, self.config.order);
            return added;
        }
        for item in &items {
            self.queued.insert(item.key);
            self.gate.enter();
        }
        self.queue.extend(items, self.config.order);
        added
    }

    /// For the tests: the pipeline of `variant` of `recipe` asked of the layer apart from the
    /// system, with `fallbacks`, known to nothing of the module: what fills the table of the
    /// layer, or holds a fallback.
    #[cfg(test)]
    pub(crate) fn create_apart(
        &self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        fallbacks: PipelineFallbacks,
    ) -> Result<PipelineId, ShaderError> {
        self.describe(recipe, variant, fallbacks, |desc| {
            device.create_pipeline(desc)
        })
    }

    /// Takes the end of the loading of the layer (row 3 of
    /// `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), said by the module `gpu`
    /// at the first closing of the window of loading (`GpuDevice::mark_loading_done`): the module
    /// holds none of its own, so that the two never differ. At the point of service.
    pub(crate) fn follow_loading(&mut self, device: &GpuDevice) {
        if device.loading_done() && !self.loading_done {
            self.mark_loading_done();
        }
    }

    /// Says the loading done: from now on a request creates nothing but what its policy allows.
    pub(crate) fn mark_loading_done(&mut self) {
        self.loading_done = true;
        self.release_due = !self.config.keeps_bytes();
        self.release_if_due();
    }

    /// Gives the bytes of the artifacts back when they are due and nothing waits to be created
    /// from them: at the end of the loading, or at the point of service that empties the queue.
    fn release_if_due(&mut self) {
        if self.release_due
            && self.queue.is_empty()
            && self.later.is_empty()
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
    fn bytes_given_back(&self, recipe: RecipeId) -> [Option<PackageId>; READ_AGAIN_AT_MOST] {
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
    fn park(
        &mut self,
        parked: Parked,
        need: Need,
        packages: [Option<PackageId>; READ_AGAIN_AT_MOST],
    ) {
        self.ask_rereads(packages);
        // One lookup: a creation parked already keeps its need.
        if self.parked_needs.try_insert(parked, need).is_ok() {
            self.parked.push(parked);
        }
    }

    /// Takes `parked` out of the creations that wait, if it waits: its place in `parked` let go at
    /// the next point of service.
    fn unpark(&mut self, parked: Parked) {
        let _ = self.parked_needs.remove(&parked);
    }

    /// The creations in flight `shader.prepare.in_flight` allows.
    fn in_flight_limit(&self) -> usize {
        usize::try_from(self.config.in_flight).unwrap_or(usize::MAX)
    }

    /// The creations parked, at the point of service, in one pass: those whose bytes are back
    /// created as `shader.prepare.in_flight` allows (the others wait for the next point), those
    /// whose bytes will not come back let go, the others waiting. In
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
        let counted = self
            .queued
            .contains(&queue_key(parked.recipe, parked.variant));
        if self.held_by_pause(counted, need) {
            return true;
        }
        let live = self.recipe(parked.recipe).is_some();
        // Made meanwhile: it joins that pipeline (unparking leaves the index as it is).
        let made = live
            .then(|| self.by_key.get(&(parked.recipe, parked.variant)).copied())
            .flatten();
        // `None`: nothing to create, its recipe gone or its pipeline made meanwhile.
        let bytes = (live && made.is_none()).then(|| self.bytes_for(parked.recipe));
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
        if let Some(rank) = made {
            // Made meanwhile: it counts in the gate as a creation would, by the one rule; its
            // place in the gate, when it waits in the queue of the gate, taken with it.
            let gate = self.gate_entry(parked.recipe, parked.variant, need);
            self.join_gate(rank, gate);
        } else if bytes == Some(BytesFor::Held) {
            let in_gate = self.enters_gate(need);
            let created = self.create_counted(device, parked.recipe, parked.variant, need, in_gate);
            // The table of the layer full: it stays parked until the layer gives one back.
            if created == Ok(None) {
                let _ = self.parked_needs.try_insert(parked, need);
                return true;
            }
        }
        // Otherwise gone, or its bytes will never come back: it is not created.
        false
    }

    /// Whether a creation asked for `need` enters the gate: asked for the loading, while it lasts.
    /// Nothing enters it after the loading: `shader.prepare.run` then queues outside it
    /// ([`Self::prepare_run`], the queue `later`).
    fn enters_gate(&self, need: Need) -> bool {
        need == Need::ForLoad && !self.loading_done
    }

    /// How a creation of `variant` of `recipe` asked for `need` counts in the gate: the place of a
    /// twin waiting in the queue taken ([`Self::take_queued`]), or entering by
    /// [`Self::enters_gate`].
    fn gate_entry(&mut self, recipe: RecipeId, variant: usize, need: Need) -> GateEntry {
        let queued = self.take_queued(recipe, variant);
        GateEntry::of(queued, self.enters_gate(need))
    }

    /// Asks each of `packages` read again, once ([`Self::ask_reread`]).
    fn ask_rereads(&mut self, packages: [Option<PackageId>; READ_AGAIN_AT_MOST]) {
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

    /// Suspends, or resumes, the creations outside the gate of loading (`shader.prepare.pause`,
    /// `shader.prepare.resume`): asked after the loading, ahead, or for a reconfiguration, they wait
    /// parked until the resumption. The creations of the gate are never suspended: the loading
    /// goes on.
    pub(crate) fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Whether the creations outside the gate are suspended.
    pub(crate) fn paused(&self) -> bool {
        self.paused
    }

    /// Whether a creation of `need` waits for the resumption: paused, and outside the gate (not
    /// `counted` in it from its queue, nor entering it: asked for the loading while it lasts; a
    /// request for the loading after it is outside the gate, and waits).
    fn held_by_pause(&self, counted: bool, need: Need) -> bool {
        self.paused && !counted && !self.enters_gate(need)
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
    /// fallback is made; `shader.pipelines_full` when the table of the pipelines of the layer is
    /// full and no fallback is made: the creation is parked, asked again once the layer gives a
    /// pipeline back.
    pub fn request(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        values: AxisValues,
        need: Need,
        owner: OwnerKey,
    ) -> Result<Resolved, ShaderError> {
        self.on_device(device.id())?;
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
            // Asked for the loading, it counts in the gate as a creation would.
            let gate = self.gate_entry(recipe, variant, need);
            self.join_gate(rank, gate);
            return Ok(self.own(rank, owner, quality));
        }
        let creates = !self.loading_done || self.config.creates_after_load();
        let mut awaits_room = false;
        if !creates {
            // The policy first: nothing is read again for a creation it refuses.
            self.counts.refused_after_load += 1;
        } else {
            let counted = self.queued.contains(&queue_key(recipe, variant));
            match self.bytes_for(recipe) {
                // Paused: a creation outside the gate waits, parked, until the resumption.
                BytesFor::Held if self.held_by_pause(counted, need) => {
                    let parked = Parked { recipe, variant };
                    self.park(parked, need, [None, None]);
                }
                BytesFor::Held => {
                    let in_gate = self.enters_gate(need);
                    match self.create_counted(device, recipe, variant, need, in_gate)? {
                        Some(rank) => {
                            self.wake();
                            return Ok(self.own(rank, owner, quality));
                        }
                        // The table of the layer full: parked until it gives a pipeline back,
                        // drawn meanwhile by its chain of fallback.
                        None => {
                            awaits_room = true;
                            self.park(Parked { recipe, variant }, need, [None, None]);
                        }
                    }
                }
                // Bytes it needs were given back after the gate: read again in the background,
                // and the creation made at the point of service that finds them.
                BytesFor::ReadAgain(packages) => {
                    let parked = Parked { recipe, variant };
                    self.park(parked, need, packages);
                }
                BytesFor::Refused => {}
            }
        }
        // Not created: the chain of fallback, the variant with branches, then the neutral matter
        // of its slot that is made.
        if let Some(rank) = self.by_key.get(&(recipe, branching)).copied() {
            return Ok(self.own(rank, owner, PipelineQuality::Branching));
        }
        let neutral = self
            .recipe(recipe)
            .filter(|decl| !decl.neutral)
            .and_then(|decl| self.made_neutral(decl.slot.as_ref()?));
        match neutral {
            Some(rank) => Ok(self.own(rank, owner, PipelineQuality::Neutral)),
            None if awaits_room => Err(ShaderError::PipelinesFull),
            None => Err(ShaderError::NotPrepared),
        }
    }

    /// Takes the creation of `variant` of `recipe` out of the queue of the gate, if it waits there:
    /// escalated, it is created now, its place in the gate kept. Whether it waited.
    fn take_queued(&mut self, recipe: RecipeId, variant: usize) -> bool {
        // Most often nothing waits (a request, a shape or a package loaded after the loading
        // queues nothing; only `shader.prepare.run` does): no hash taken then on the path of a
        // request.
        if self.queued.is_empty() {
            return false;
        }
        let key = queue_key(recipe, variant);
        let queued = self.queued.remove(&key);
        if queued && self.queue.escalate(key) {
            let _ = self.queue.take_next();
        }
        queued
    }

    /// The neutral matter of `slot` (its family and pass), if a loaded package declares one: read
    /// in the index of the neutral matters.
    fn neutral_in(&self, slot: &Slot) -> Option<&DeclaredRecipe> {
        self.recipe(*self.neutrals.get(slot)?.last()?)
    }

    /// The rank of the neutral matter of `slot` that is made: the last loaded that is ready, else the
    /// last loaded that is pending, never a failed one. A neutral matter loaded later and never
    /// made, or failed, does not hide an earlier one made; a creation takes [`Self::neutral_in`].
    fn made_neutral(&self, slot: &Slot) -> Option<usize> {
        let mut pending = None;
        for recipe in self.neutrals.get(slot)?.iter().rev() {
            let Some(rank) = self
                .recipe(*recipe)
                .and_then(|decl| self.by_key.get(&(decl.id, decl.branching)).copied())
            else {
                continue;
            };
            match self.made[rank].state {
                // The last ready one is drawn with.
                MadeState::Ready => return Some(rank),
                // A pending one only when none is ready: it will be.
                MadeState::Pending => pending = pending.or(Some(rank)),
                // A failed one never.
                MadeState::Failed => {}
            }
        }
        pending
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

    /// The creation of `variant` of `recipe` for `need`, entering the gate `in_gate`: its entry
    /// of the queue of the gate, if any, leaves the queue only once the creation is asked of the
    /// layer; `None` when the table of the layer is full, the entry then left in its queue and
    /// counted in the gate as before, nothing failed.
    ///
    /// # Errors
    ///
    /// What `create_with_fallbacks` refused, but `shader.pipelines_full`.
    fn create_counted(
        &mut self,
        device: &GpuDevice,
        recipe: RecipeId,
        variant: usize,
        need: Need,
        in_gate: bool,
    ) -> Result<Option<usize>, ShaderError> {
        let queued = !self.queued.is_empty() && self.queued.contains(&queue_key(recipe, variant));
        let entry = GateEntry::of(queued, in_gate);
        let created = self.create_with_fallbacks(device, recipe, variant, need, entry);
        if created == Err(ShaderError::PipelinesFull) {
            return Ok(None);
        }
        if queued {
            let _ = self.take_queued(recipe, variant);
        }
        if created.is_err() && entry == GateEntry::Counted {
            self.gate.leave(true);
        }
        created.map(Some)
    }

    /// Creates the pipeline of `variant` of `recipe`, its fallbacks first; `gate` says how it
    /// counts in the gate of loading, which it enters (`Enter`) once the creation is asked. It
    /// leaves no place in the gate itself: a caller whose creation cannot be asked gives its place
    /// back as failed (the arm `Err(_) => self.gate.leave(true)` of `hand_gate_queue`,
    /// `create_counted`); a table of the layer full (`shader.pipelines_full`) is a wait, its place
    /// kept.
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
        // Its key, folded by the device (it reads no fallback): a variant whose native object is
        // made already takes it, created once (§3.4), after its own fallbacks. One description
        // filled, for the key and the creation.
        // The table of the layer full since it last gave a pipeline back: nothing asked of it, so
        // that a wait for a place costs nothing and counts nothing there.
        let awaits_room = self.awaits_room;
        let created = self.describe(recipe, variant, fallbacks, |desc| {
            let key = device.pipeline_key(desc);
            match self.by_folded.get(&key) {
                Some(&rank) => Err(rank),
                None => Ok((key, (!awaits_room).then(|| device.create_pipeline(desc)))),
            }
        })?;
        let (key, pipeline) = match created {
            Ok(made) => made,
            Err(rank) => return Ok(self.share(rank, recipe, variant, gate)),
        };
        // The table of the layer full, for now: nothing kept nor indexed (its handle is shared by
        // every such refusal), the caller asks again once the layer gives a pipeline back.
        let full = pipeline.is_none_or(|pipeline| {
            matches!(
                device.pipeline_state(pipeline),
                PipelineState::Failed {
                    error: GpuError::TableFull { .. }
                }
            )
        });
        let Some(pipeline) = pipeline.filter(|_| !full) else {
            self.awaits_room = true;
            return Err(ShaderError::PipelinesFull);
        };
        if gate == GateEntry::Enter {
            self.gate.enter();
        }
        let rank = self.made.len();
        let serial = self.next_serial;
        self.next_serial += 1;
        let now = self.clock.now().0;
        let mut made = Made {
            serial,
            pipeline,
            key,
            recipe,
            variant,
            aliases: Vec::new(),
            quality: if variant == branching_variant {
                PipelineQuality::Branching
            } else {
                PipelineQuality::Specialized
            },
            need,
            owners: 0,
            in_gate,
            state: MadeState::Pending,
            asked_ns: now,
            took_us: None,
        };
        #[cfg(test)]
        if let Some(after_asked) = &mut self.after_asked {
            after_asked(device);
        }
        // A creation the layer refused at once (a description refused before any call) ends here:
        // counted, out of the gate, never waited for.
        let ended = Ends {
            device,
            counts: &mut self.counts,
            durations: &mut self.durations,
            gate: &self.gate,
            changed: &mut self.changed,
            now,
        }
        .read(&mut made);
        self.made.push(made);
        self.by_key.insert((recipe, variant), rank);
        self.by_pipeline.insert(pipeline, rank);
        self.by_folded.insert(key, rank);
        if !ended {
            self.in_flight.push(rank);
        }
        self.counts.created += 1;
        // Per need, the pipelines asked of the layer: those it ends count ready or failed under
        // the same need, so that the three agree once nothing is pending.
        self.counts.per_need[need.rank()].requested += 1;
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
            let queued = self.take_queued(recipe, variant);
            // Made already: it counts in the gate as its owner does, its failure seen.
            self.join_gate(rank, GateEntry::of(queued, in_gate));
            return Ok(self.made[rank].pipeline);
        }
        let rank = self
            .create_counted(device, recipe, variant, need, in_gate)?
            .ok_or(ShaderError::PipelinesFull)?;
        Ok(self.made[rank].pipeline)
    }

    /// `variant` of `recipe` takes the pipeline of `rank`, made already for another variant of
    /// the same folded key: counted, and its place in the gate kept on that pipeline while it is
    /// pending (`gate`), given back otherwise.
    fn share(&mut self, rank: usize, recipe: RecipeId, variant: usize, gate: GateEntry) -> usize {
        self.counts.deduplicated += 1;
        self.made[rank].aliases.push((recipe, variant));
        self.by_key.insert((recipe, variant), rank);
        self.join_gate(rank, gate);
        self.changed = true;
        rank
    }

    /// A creation that counts in the gate (`gate`) finds the pipeline of `rank` made already: the
    /// gate waits for it once while it is pending; ended, it says its end as that creation would
    /// have, a failure counted, so that the gate never opens on a failure it did not see.
    fn join_gate(&mut self, rank: usize, gate: GateEntry) {
        let made = &mut self.made[rank];
        match (made.state, gate) {
            // Pending and not in the gate yet: the gate now waits for it, once.
            (MadeState::Pending, GateEntry::Enter | GateEntry::Counted) if !made.in_gate => {
                made.in_gate = true;
                if gate == GateEntry::Enter {
                    self.gate.enter();
                }
            }
            // Counted already: given back, as its pipeline ended or is waited for once; its
            // failure counted only if the gate never saw it, so that one pipeline counts one
            // failure whatever the order of its sharers.
            (state, GateEntry::Counted) => {
                let seen = made.in_gate;
                made.in_gate = true;
                self.gate.leave(state == MadeState::Failed && !seen);
            }
            // Failed outside the gate: it enters and leaves at once, its failure seen once.
            (MadeState::Failed, GateEntry::Enter) if !made.in_gate => {
                made.in_gate = true;
                self.gate.enter();
                self.gate.leave(true);
            }
            // Outside the gate; ready; or in the gate already, waited for or its end seen.
            _ => {}
        }
    }

    /// Fills the description of the layer for `variant` of `recipe`, with `fallbacks`, and gives
    /// it to `use_desc`: its key, or its creation.
    fn describe<R>(
        &self,
        recipe: RecipeId,
        variant: usize,
        fallbacks: PipelineFallbacks,
        use_desc: impl FnOnce(&PipelineDesc<'_>) -> R,
    ) -> Result<R, ShaderError> {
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
                vertex: entry(stages[FIRST_STAGE]).ok_or(refused("stage of vertices"))?,
                fragment: entry(stages[FRAGMENT_STAGE]),
            },
            Sort::Mesh => PipelineKind::Mesh {
                task: entry(stages[FIRST_STAGE]),
                mesh: entry(stages[MESH_STAGE]).ok_or(refused("stage of meshes"))?,
                fragment: entry(stages[FRAGMENT_STAGE]),
            },
            Sort::Compute(group) => PipelineKind::Compute {
                kernel: entry(stages[FIRST_STAGE]).ok_or(refused("kernel"))?,
                group,
            },
            Sort::Tile => PipelineKind::Tile {
                tile: entry(stages[FIRST_STAGE]).ok_or(refused("stage of a tile"))?,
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
        Ok(use_desc(&desc))
    }

    /// Admits the list of pipelines a compiled shape holds (S1): each must come from the module
    /// (`shader.unknown_pipeline`, naming the owner of the shape); the shape becomes an owner of
    /// each; a pipeline not ready during the loading enters the gate.
    ///
    /// A refusal is counted (`shapes_refused`, `last_shape_refusal`), which `shader.status` says:
    /// a plain addition and a copy of a static code, no allocation.
    ///
    /// # Errors
    ///
    /// `shader.unknown_pipeline`, `shader.no_device`: nothing is admitted.
    pub fn admit_shape(
        &mut self,
        device: DeviceId,
        pipelines: &[PipelineId],
        owner: OwnerKey,
    ) -> Result<(), ShaderError> {
        let admitted = self.admit_shape_pipelines(device, pipelines, owner);
        if let Err(error) = &admitted {
            self.counts.shapes_refused += 1;
            self.counts.last_shape_refusal = Some(error.code());
        }
        admitted
    }

    /// The admission of `admit_shape`, its refusal not counted yet.
    fn admit_shape_pipelines(
        &mut self,
        device: DeviceId,
        pipelines: &[PipelineId],
        owner: OwnerKey,
    ) -> Result<(), ShaderError> {
        self.on_device(device)?;
        let ranks = pipelines
            .iter()
            .map(|pipeline| self.by_pipeline.get(pipeline).copied())
            .collect::<Option<Vec<usize>>>()
            .ok_or(ShaderError::UnknownPipeline {
                owner: owner.word(),
            })?;
        for rank in ranks {
            // During the loading, by the one rule: waited for while pending, its failure counted.
            if self.enters_gate(Need::ForLoad) {
                self.join_gate(rank, GateEntry::Enter);
            }
            let quality = self.made[rank].quality;
            let _ = self.own(rank, owner, quality);
        }
        Ok(())
    }

    /// Releases every pipeline `owner` holds on `device`: none on a device the module does not
    /// serve. They stay resident (Q-10): giving one back would create it again after the loading;
    /// `shader.trim` gives back those no content asks.
    pub fn release(&mut self, device: DeviceId, owner: OwnerKey) -> u32 {
        if !self.serves(device) {
            return 0;
        }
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

    /// The pipelines no owner holds (`shader.trim`): what may be given back.
    pub(crate) fn unowned(&self) -> u32 {
        t3dd_base::saturated_u32(self.made.iter().filter(|made| made.owners == 0).count())
    }

    /// One point of service: reads the ends of the creations that `ended` names (the layer gives
    /// them at each end, row 1 of
    /// `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), or of every creation in flight
    /// when
    /// `reread` (ends lost to a full ring, or the first watch of the device); gives back to the
    /// layer the pipelines forgotten that wait to be; hands the gate as many creations from its
    /// queue as `shader.prepare.in_flight` allows, and empties the deposits of unforeseen cases
    /// into the capture. Whether the table of the variants must be built again.
    pub(crate) fn serve(
        &mut self,
        device: &GpuDevice,
        ended: &[PipelineId],
        reread: bool,
    ) -> (bool, Drained) {
        let _zone = t3dd_profiling::cpu_zone!("shader.serve");
        let mut ends = Ends {
            device,
            counts: &mut self.counts,
            durations: &mut self.durations,
            gate: &self.gate,
            changed: &mut self.changed,
            now: self.clock.now().0,
        };
        // In place: no buffer per point of service.
        let made = &mut self.made;
        if reread {
            self.in_flight
                .retain(|rank| made.get_mut(*rank).is_some_and(|made| !ends.read(made)));
        } else if !ended.is_empty() {
            for pipeline in ended {
                if let Some(made) = self
                    .by_pipeline
                    .get(pipeline)
                    .and_then(|rank| made.get_mut(*rank))
                    .filter(|made| made.state == MadeState::Pending)
                {
                    ends.read(made);
                }
            }
            self.in_flight.retain(|rank| {
                made.get(*rank)
                    .is_some_and(|made| made.state == MadeState::Pending)
            });
        }
        // A pipeline given back by the layer frees a fallback held, and a place.
        let gave_back = core::mem::take(&mut self.layer_gave_back) || reread;
        if gave_back {
            self.awaits_room = false;
        }
        // An end may free a pipeline to give back: one pending.
        if self.give_back_due || (self.give_back_held && gave_back) || !ended.is_empty() || reread {
            self.give_back_forgotten(device, gave_back);
        }
        // The pause suspends the creations outside the gate only: those of the gate go on.
        self.serve_parked(device);
        let limit = self.in_flight_limit();
        // Waiting for a place already: `hand_gate_queue` asks nothing of the layer.
        let asked_nothing = self.awaits_room;
        self.hand_gate_queue(device, limit);
        self.serve_later(device, limit);
        self.fail_if_no_room(device, limit, asked_nothing);
        self.release_if_due();
        let recipes = &self.recipes;
        let drained = self.known.drain(&self.unforeseen, |recipe| {
            recipe_in(recipes, recipe).map(|decl| decl.name_id)
        });
        (core::mem::take(&mut self.changed), drained)
    }

    /// Hands the gate as many creations from its queue as `limit` allows in flight.
    fn hand_gate_queue(&mut self, device: &GpuDevice, limit: usize) {
        while self.in_flight.len() < limit {
            let Some(item) = self.queue.take_next() else {
                break;
            };
            self.queued.remove(&item.key);
            let variant = usize::try_from(t3dd_base::high_half(item.key)).unwrap_or(usize::MAX);
            // Its recipe gone (a slot used again by another recipe is not it), or its pipeline made
            // meanwhile by a request: its place in the gate is given back; a creation that cannot
            // be asked gives it back as failed (the arm `Err(_)` below).
            if self.recipe(item.recipe).is_none() {
                self.gate.leave(false);
                continue;
            }
            if let Some(rank) = self.by_key.get(&(item.recipe, variant)).copied() {
                self.join_gate(rank, GateEntry::Counted);
                continue;
            }
            // Its fallbacks still to create come with it: it waits for the places of all.
            if !self.fits(item.recipe, variant, limit) {
                self.queued.insert(item.key);
                self.queue.put_back(item);
                break;
            }
            // The queue of the gate has entries only during the loading, and bytes are given back
            // only after it: its bytes are held. A creation that cannot be asked gives its place
            // back as failed; a table of the layer full keeps it in the queue, and this point of
            // service hands no more: asked again once the layer gives a pipeline back.
            match self.create_with_fallbacks(
                device,
                item.recipe,
                variant,
                Need::ForLoad,
                GateEntry::Counted,
            ) {
                Err(ShaderError::PipelinesFull) => {
                    self.queued.insert(item.key);
                    self.queue.put_back(item);
                    break;
                }
                Err(_) => self.gate.leave(true),
                Ok(_) => {}
            }
        }
    }

    /// Hands the creations `shader.prepare.run` queued after the loading to the layer, outside the
    /// gate, as `limit` allows once the queue of the gate is empty; none while paused.
    fn serve_later(&mut self, device: &GpuDevice, limit: usize) {
        if self.paused || !self.queue.is_empty() {
            return;
        }
        while self.in_flight.len() < limit {
            let Some(item) = self.later.take_next() else {
                break;
            };
            let variant = usize::try_from(t3dd_base::high_half(item.key)).unwrap_or(usize::MAX);
            // Its recipe gone, or its pipeline made meanwhile: nothing to create.
            if self.recipe(item.recipe).is_none()
                || self.by_key.contains_key(&(item.recipe, variant))
            {
                self.later_keys.remove(&item.key);
                continue;
            }
            // Its fallbacks still to create come with it: it waits for the places of all.
            if !self.fits(item.recipe, variant, limit) {
                self.later.put_back(item);
                break;
            }
            self.later_keys.remove(&item.key);
            match self.bytes_for(item.recipe) {
                BytesFor::Held => {
                    // Asked ahead of its use, outside the gate.
                    let created = self.create_with_fallbacks(
                        device,
                        item.recipe,
                        variant,
                        Need::Ahead,
                        GateEntry::Outside,
                    );
                    match created {
                        // The table of the layer full: kept, asked again once it gives one back.
                        Err(ShaderError::PipelinesFull) => {
                            self.later_keys.insert(item.key);
                            self.later.put_back(item);
                            break;
                        }
                        Err(_) => self.counts.later_dropped += 1,
                        Ok(_) => {}
                    }
                }
                // Its bytes read again first: it goes back to the queue, which waits for them, so
                // that no more leave it than the places in flight allow.
                BytesFor::ReadAgain(packages) => {
                    self.ask_rereads(packages);
                    self.later_keys.insert(item.key);
                    self.later.put_back(item);
                    break;
                }
                // Its bytes will never come back: let go, counted.
                BytesFor::Refused => self.counts.later_dropped += 1,
            }
        }
    }

    /// The creations `variant` of `recipe` asks of the layer: itself, and its fallbacks not made
    /// yet (its variant with branches, the neutral matter of its slot), as `create_with_fallbacks`
    /// makes them.
    fn creations_needed(&self, recipe: RecipeId, variant: usize) -> usize {
        let Some(decl) = self.recipe(recipe) else {
            return 0;
        };
        let branching = usize::from(
            variant != decl.branching && !self.by_key.contains_key(&(recipe, decl.branching)),
        );
        let neutral = decl
            .slot
            .as_ref()
            .filter(|_| !decl.neutral)
            .and_then(|slot| self.neutral_in(slot))
            .is_some_and(|other| !self.by_key.contains_key(&(other.id, other.branching)));
        1 + branching + usize::from(neutral)
    }

    /// Whether `variant` of `recipe`, with its fallbacks still to create, fits in the places in
    /// flight `limit` leaves; with nothing in flight it always does, so that a limit below what one
    /// creation needs never stops the queue.
    fn fits(&self, recipe: RecipeId, variant: usize, limit: usize) -> bool {
        self.in_flight.is_empty()
            || self.in_flight.len() + self.creations_needed(recipe, variant) <= limit
    }

    /// What the table of the variants is built from now: each recipe with its fallbacks, each
    /// variant made with whether it is ready, and the number of this building (`table_published`).
    /// Built by a work of the background, published at the end of that work.
    pub(crate) fn table_builder(&mut self) -> (VariantTableBuilder, UnforeseenFallback, bool, u64) {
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
            let neutral = decl
                .slot
                .as_ref()
                .and_then(|slot| self.made_neutral(slot))
                .map(|rank| candidate(&self.made[rank]));
            builder.recipe(decl.id, branching, neutral);
        }
        // Every variant made answers its own values, the variant with branches and the variants
        // that share a pipeline by its folded key included: what was prepared is what is drawn.
        for (&(recipe, variant), &rank) in &self.by_key {
            if let Some(values) = self
                .recipe(recipe)
                .and_then(|decl| decl.variants.get(variant))
                .map(|variant| variant.values)
            {
                builder.variant(recipe, values, candidate(&self.made[rank]));
            }
        }
        (
            builder,
            self.config.fallback,
            self.config.capture,
            self.counts.tables_built,
        )
    }

    /// The durations of the creations ended, in microseconds: the median, the 99th centile and
    /// the longest.
    pub(crate) fn creation_micros(&self) -> (u64, u64, u64) {
        (
            self.durations.quantile(MEDIAN.0, MEDIAN.1),
            self.durations.quantile(CENTILE_99.0, CENTILE_99.1),
            self.durations.longest(),
        )
    }

    /// The queue the tables deposit their unforeseen cases in.
    pub(crate) fn unforeseen_queue(&self) -> &std::sync::Arc<UnforeseenQueue> {
        &self.unforeseen
    }

    /// Runs `after_asked` at each creation asked from now on, before its state is first read.
    #[cfg(test)]
    pub(crate) fn run_after_asked(&mut self, after_asked: AfterAsked) {
        self.after_asked = Some(after_asked);
    }

    /// The recipes of the creations waiting in the queue of the gate, in their order: what the
    /// tests read.
    #[cfg(test)]
    pub(crate) fn queued_recipes(&self) -> Vec<RecipeId> {
        self.queue.items().map(|item| item.recipe).collect()
    }

    /// The creations still waiting in the queue of the gate and in the one after the loading,
    /// and those in flight.
    pub(crate) fn waiting(&self) -> (u32, u32) {
        (
            t3dd_base::saturated_u32(self.queue.len().saturating_add(self.later.len())),
            t3dd_base::saturated_u32(self.in_flight.len()),
        )
    }
}

/// What reads the end of a creation at a point of service: the device, and what an end changes.
struct Ends<'a> {
    device: &'a GpuDevice,
    counts: &'a mut ShaderCounts,
    durations: &'a mut Durations,
    gate: &'a LoadGate,
    changed: &'a mut bool,
    now: u64,
}

impl Ends<'_> {
    /// Reads the state of the creation of `made` on the device: whether it ended, its end then
    /// counted, timed and taken out of the gate.
    fn read(&mut self, made: &mut Made) -> bool {
        let need = &mut self.counts.per_need[made.need.rank()];
        let state = match self.device.pipeline_state(made.pipeline) {
            PipelineState::Pending => return false,
            PipelineState::Ready => {
                self.counts.ready += 1;
                need.ready += 1;
                MadeState::Ready
            }
            PipelineState::Failed { .. } => {
                self.counts.failed += 1;
                need.failed += 1;
                MadeState::Failed
            }
        };
        let took = self.now.saturating_sub(made.asked_ns) / NS_PER_US;
        made.took_us = Some(took);
        self.durations.record(took);
        made.state = state;
        if made.in_gate {
            self.gate.leave(state == MadeState::Failed);
        }
        *self.changed = true;
        true
    }
}

/// The word of a stage, as the commands say it.
const fn stage_word(stage: Stage) -> &'static str {
    match stage {
        Stage::Vertex => "vertex",
        Stage::Task => "task",
        Stage::Mesh => "mesh",
        Stage::Fragment => "fragment",
        Stage::Compute => "compute",
        Stage::Tile => "tile",
    }
}

/// The line of `decl`, as `shader.recipe.list` says it.
fn line_of(decl: &DeclaredRecipe) -> RecipeLine {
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
pub(crate) struct PreparedPackage {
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
    decls: Vec<DeclaredRecipe>,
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
pub(crate) fn prepare_package(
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
        let interface_rank = record
            .variants
            .first()
            .and_then(|variant| variant.stages.first())
            .and_then(|stage| {
                view.artifacts()
                    .get(usize::try_from(stage.artifact.to_native()).ok()?)
            })
            .map(|artifact| artifact.interface.to_native());
        let interface =
            interface_rank.and_then(|rank| view.interfaces().get(usize::try_from(rank).ok()?));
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
        decls.push(DeclaredRecipe {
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
            structures: interface
                .map(|interface| {
                    interface
                        .structures
                        .iter()
                        .map(|structure| {
                            t3dd_collections::intern(structure.name.as_str())
                                .map(|name| (name, structure.layout_hash()))
                                .map_err(|_| refused("name of a structure"))
                        })
                        .collect::<Result<Vec<_>, ShaderError>>()
                })
                .transpose()?
                .unwrap_or_default(),
            interface: interface.and(interface_rank).unwrap_or(0),
            variants,
            branching: usize::try_from(record.branching.to_native()).unwrap_or(usize::MAX),
            slot: record
                .slot
                .as_ref()
                .map(|slot| {
                    Ok::<Slot, ShaderError>((
                        t3dd_collections::intern(slot.family.as_str())
                            .map_err(|_| refused("family of a slot"))?,
                        t3dd_collections::intern(slot.pass.as_str())
                            .map_err(|_| refused("pass of a slot"))?,
                    ))
                })
                .transpose()?,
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
fn stages_of(sort: Sort, stages: &[StageRef]) -> Option<[Option<StageRef>; STAGES_PER_PIPELINE]> {
    let mut placed = [None; STAGES_PER_PIPELINE];
    for stage in stages {
        let place = match (sort, stage.stage) {
            (Sort::Render, Stage::Vertex)
            | (Sort::Mesh, Stage::Task)
            | (Sort::Compute(_), Stage::Compute)
            | (Sort::Tile, Stage::Tile) => FIRST_STAGE,
            (Sort::Mesh, Stage::Mesh) => MESH_STAGE,
            (Sort::Render | Sort::Mesh, Stage::Fragment) => FRAGMENT_STAGE,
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
