# Animation — 4. API publique
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures Rust, pas du code. **Aucune générique dans une API publique entre crates** (D14) :
les seuls paramètres de type sont ceux des conteneurs du socle (`FrameBuffer<T>`) et des canaux de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`ChannelValue`), comme le permet `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Les identifiants sont en anglais
(`07-conventions-rust.md`), à nous. Les erreurs portent un
code stable du domaine `anim` (`t3dd_base::ErrorCode`).

### 4.1 Identités et petits types (`t3dd_animation::id`)

```rust
/// Index of a bone in its skeleton: parents come first, level l is the prefix [0, lod_bone_count[l]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Pod, Zeroable)]
#[repr(transparent)] pub struct BoneIndex(pub u16);
impl BoneIndex { pub const NONE: BoneIndex = BoneIndex(u16::MAX); }

/// Low 32 bits of `t3dd_collections::name_head` of a name; unique per project, checked at cook.
#[repr(transparent)] pub struct AnimCurveId(pub u32);
#[repr(transparent)] pub struct ClipEventId(pub u32);
#[repr(transparent)] pub struct BoneKey(pub u32);
impl AnimCurveId { pub fn of(name: &str) -> AnimCurveId; }      // never called in a step (module install, tools)
impl ClipEventId { pub fn of(name: &str) -> ClipEventId; }
impl BoneKey { pub fn of(name: &str) -> BoneKey; }

/// Dense slot of a curve in one skeleton, given at cook.
#[repr(transparent)] pub struct CurveLane(pub u16);
#[repr(transparent)] pub struct GoalId(pub u16);
#[repr(transparent)] pub struct ProgramIndex(pub u32);   // index in the track's table of animation assets
#[repr(transparent)] pub struct ClipSlot(pub u16);      // index in a program's clip table

pub enum AnimLevelKind { Hero = 0, Near = 1, Crowd = 2, Hidden = 3 }
pub enum AnimClass { Authority, Cosmetic }
```

### 4.2 Composants (`t3dd_animation::component`)

```rust
/// Class A: predicted, replicated, in the snapshot. 128 bytes, fixed width (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.20).
#[derive(Component, Reflect, Clone, Copy)]
#[component(predicted, replicated)]
pub struct AnimAuthority {
    pub program: ProgramIndex,
    pub machines: [MachineState; 2],          // state u16, target u16, transition start tick u32
    pub players: [PlayerState; 4],            // clip ClipSlot, start tick i64, speed i16 (1/256), target weight u16
    pub action: ActionState,                  // clip, section u8, start tick i64
    pub seed: u32,
    pub flags: AuthorityFlags,                // root travel mode, mirrored players, paused
}

#[derive(Component, Reflect, Clone, Copy)]
#[component(predicted, replicated)]
pub struct AnimParams { pub values: [f32; PARAM_VALUES], pub flags: u64 }   // PARAM_VALUES = 16: structure invariant

#[derive(Component, Reflect, Clone, Copy)] #[component(predicted)]
pub struct RootTravel { pub translation: Vec3, pub rotation: Quat, pub mode: RootTravelMode }
pub enum RootTravelMode { ToMovement, Direct, Ignored }

// CombatBones is defined in t3dd_physics (027, DEC-360); this crate only writes it (system anim_combat_bones).
#[derive(Component, Reflect, Clone, Copy)] #[component(predicted)]
pub struct WarpTarget { pub position: WorldPosition, pub rotation: Quat, pub arrive_tick: i64 }

/// Class B (cosmetic): never read by a predicted system (refused at graph compile, 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md).
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct AnimRow { pub store: u32, pub batch: u32, pub lane: u8 }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct AnimLevel { pub current: AnimLevelKind, pub wanted: AnimLevelKind, pub cadence_steps: u8 }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct AnimRole { pub role: RoleKind, pub always_animated: bool }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct GoalSet { pub count: u8, pub goals: [Goal; MAX_GOALS] }   // MAX_GOALS read from anim.goals.max_per_character at register
pub struct Goal { pub goal: GoalId, pub position: Vec3, pub rotation: Quat, pub space: GoalSpace, pub alpha: AlphaSource }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct GroundColumns { pub feet: [GroundFoot; MAX_FEET] }      // 16 bytes per foot
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct BoneAttach { pub bone: BoneIndex, pub offset: Placement }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct PoseLeader { pub leader: EntityHandle, pub delay_steps: u8 }
#[derive(Component, Reflect, Clone, Copy)] #[component(cosmetic)]
pub struct AnimCurveOut { pub count: u8, pub values: [(AnimCurveId, f32); MAX_GAME_CURVES] }

/// The views that decide levels and solver tolerances; written by the game's camera system.
#[derive(Resource, Clone, Copy)]
pub struct AnimViewers { pub count: u8, pub views: [ViewerFacts; MAX_VIEWERS] }
pub struct ViewerFacts { pub position: WorldPosition, pub frustum: Frustum, pub vertical_fov_rad: f32, pub height_px: u16 }
```

Les tailles maximales (`MAX_GOALS`, `MAX_FEET`, `MAX_VIEWERS`, `MAX_GAME_CURVES`, `MAX_COMBAT_BONES`)
sont des **invariants de structure** (largeur d'une colonne fixe, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : colonnes `Copy` de largeur
fixe) : constantes nommées et commentées ; la valeur **utilisée** est un réglage borné par elles
(`anim.goals.max_per_character` ≤ `MAX_GOALS`). Constantes en §9.

### 4.3 Requêtes et événements (`t3dd_animation::request`, `::event`)

```rust
/// Dated request; written by a system through the deferred writer of 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md, or by a command.
pub enum AnimRequest {
    Play { entity: EntityHandle, player: u8, clip: ClipSlot, start: TickRequest, speed_256: i16, blend_ms: u16 },
    Stop { entity: EntityHandle, player: u8, blend_ms: u16 },
    Action { entity: EntityHandle, clip: ClipSlot, section: u8, layer: u8 },
    ActionJump { entity: EntityHandle, section: u8 },
    Transition { entity: EntityHandle, machine: u8, request: RequestId },
    SetLevel { entity: EntityHandle, level: Option<AnimLevelKind> },   // None: automatic
}

/// A presentation event of 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.22.5: its PresentationKey { source: StableIdentity, kind: EventKey,
/// tick: TickIndex, rank: u32 } is emitted again with the same key by a resimulation. 48 bytes.
#[derive(Clone, Copy, Event)] #[event(presentation)] #[repr(C)]
pub struct AnimEventRecord {
    pub key: PresentationKey,            // reused from t3dd_ecs, never redefined here
    pub event: ClipEventId, pub tick_in_clip: u32,
    pub player: u8, pub kind: u8, pub weight: u16, pub payload: [u8; 4],
}
#[derive(Clone, Copy, Event)] #[event(presentation)] #[repr(C)]
pub struct AnimContactRecord { pub key: PresentationKey, pub foot: u8, pub flags: u8, pub material: u16, pub point_root: Vec3 }
pub struct DecalRequest { pub entity: EntityHandle, pub bone: BoneIndex, pub position_bone: Vec3, pub direction_bone: Vec3,
                          pub size: Vec3, pub decal: AssetHandle }
pub fn windows_at(clips: &ClipTable, clip: ClipSlot, tick: i64) -> WindowSet;   // pure, class A
```

### 4.4 Assets d'exécution (`t3dd_animation::asset`)

```rust
pub struct SkeletonAsset { /* §3.8; Pod arrays */ }
impl SkeletonAsset {
    pub fn bone_count(&self) -> u16;
    pub fn lod_bone_count(&self, level: u8) -> u16;
    pub fn parents(&self) -> &[u16];
    pub fn rest_local(&self) -> PoseView<'_>;
    pub fn find_bone(&self, key: BoneKey) -> Option<BoneIndex>;   // tools and load only
    pub fn shape_hash(&self) -> ContentHash;
}
pub struct ClipAsset { /* §3.10 */ }
impl ClipAsset {
    pub fn rate(&self) -> Rate;
    pub fn sample_count(&self) -> u32;
    pub fn decode_into(&self, tick: ClipTick, bones: u16, out: &mut PoseLaneMut<'_>);   // one lane of a batch
    pub fn decode_root(&self, from: ClipTick, to: ClipTick) -> (Vec3, Quat);              // class A, deterministic option
    pub fn events_between(&self, from: ClipTick, to: ClipTick, dir: PlayDirection, out: &mut dyn FnMut(&CookedEvent));
    pub fn bounds(&self) -> Aabb;
}
pub struct SkinAsset { /* §3.30 */ }
pub struct AnimProgram { /* §3.15: ops, registers, levels, clip table, state tables */ }

pub fn register_runtime_kinds(registry: &mut RuntimeKindRegistry);   // the 017 contract, one per type
```

### 4.5 Le lot de pose (`t3dd_animation::pose`), partagé avec les crates d'animation

```rust
/// A batch of L characters of one skeleton at one level: SoA per bone, per component, per lane (§3.9).
pub struct PoseBatch { /* bone_count, lanes, 10 f32 slices of bone_count × lanes */ }
pub struct PoseBatchMut<'a> { /* borrowed from the store or a register */ }
impl PoseBatchMut<'_> {
    pub fn lanes(&self) -> u8;
    pub fn bone_count(&self) -> u16;
    pub fn rotations(&mut self) -> QuatLanesMut<'_>;     // t3dd_math lane views
    pub fn translations(&mut self) -> Vec3LanesMut<'_>;
    pub fn scales(&mut self) -> Vec3LanesMut<'_>;
    pub fn lane(&mut self, lane: u8) -> PoseLaneMut<'_>;
}
pub struct LaneMask(pub u16);

/// What an operation provided by another anim crate receives (solve, face, match, learned).
pub struct OpContext<'a> {
    pub batch: PoseBatchMut<'a>, pub active: LaneMask, pub entities: &'a [EntityHandle],
    pub skeleton: &'a SkeletonAsset, pub level: AnimLevelKind, pub step: u64,
    pub viewers: &'a AnimViewers, pub scratch: &'a mut WorkerArena,
    pub op_state: OpStateMut<'a>,      // the op's cooked place in the store
    pub cost: &'a mut OpCost,
}
pub type OpFn = fn(&mut OpContext<'_>, &OpArgs);
/// Filled by the sub-modules at install; a program referencing an absent op is refused (anim.module_missing).
pub struct OpTable { /* AnimOpKind -> OpFn */ }
impl OpTable { pub fn provide(&mut self, kind: AnimOpKind, f: OpFn) -> Result<(), AnimError>; }
pub enum AnimOpKind { Solve(SolverKind), Rig(RigOpKind), Face, Match, Learned, RetargetRuntime, Custom(RustOpId) }
```

`OpTable` est la seule couture entre `t3dd_animation` et les crates des sous-modules : un pointeur de
fonction par genre, rempli à l'installation du sous-module, lu sans verrou pendant le pas (table figée au
service). Aucune dépendance de `t3dd_animation` vers elles (pas de cycle).

### 4.6 Programmes (`t3dd_animation::program`)

```rust
pub struct ProgramBuilder { /* allocates freely: off the step */ }
impl ProgramBuilder {
    pub fn new(name: &str, skeleton: AssetRef) -> ProgramBuilder;
    pub fn param(&mut self, name: &str, default: f32) -> ParamRef;
    pub fn flag(&mut self, name: &str, default: bool) -> FlagRef;
    pub fn clip(&mut self, asset: AssetRef) -> ClipSlot;
    pub fn field(&mut self, name: &str, axes: &[ParamRef], samples: &[FieldSample]) -> FieldRef;
    pub fn state(&mut self, name: &str, pose: &[OpDesc]) -> StateRef;
    pub fn transition(&mut self, from: StateRef, to: StateRef, when: Condition, kind: TransitionKind, duration_ms: u16) -> TransitionRef;
    pub fn rule(&mut self, name: &str, rule: fn(&ParamsView) -> bool) -> Condition;   // Rust rule, compiled
    pub fn layer(&mut self, name: &str, mask: MaskDesc, kind: LayerKind) -> LayerRef;
    pub fn solve(&mut self, solver: SolverKind, goals: &[GoalId], max_level: u8) -> OpRef;
    pub fn compile(self) -> Result<ProgramSource, ProgramError>;     // same bytes as the TOML path once cooked
}
pub enum TransitionKind { Inertial, DeadBlend, Crossfade, Custom(TransitionRuleId) }
pub enum Condition { Always, All(Vec<Compare>), Rule(TransitionRuleId) }
pub struct Compare { pub param: ParamRef, pub op: ParamCompare, pub value: f32 }
pub enum ParamCompare { Less, LessOrEqual, Greater, GreaterOrEqual, Equal, NotEqual }
```

### 4.7 Module, familles, systèmes (`t3dd_animation::module`)

```rust
pub struct AnimModule;              // declared in the crate manifest block [package.metadata.t3dd.module]
impl ModuleDecl for AnimModule {
    // families (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.16 point 9): anim_authority (EveryStep), anim_levels (OneIn(4)),
    // anim_pose (per level), anim_solve, anim_match (declared by anim_match), anim_crowd (GPU time)
    // systems: anim_requests, anim_authority, anim_combat_bones, anim_levels, anim_ground (anim_solve),
    // anim_pose, anim_physics_targets, anim_after_physics, anim_publish
    // channel: PoseSampleChannel; consumer: the scene intake (014)
    // passes: anim_pose_upload, anim_crowd_sample, anim_pose_resolve, anim_morph, anim_deform
}

pub struct PoseSampleChannel;
impl ChannelValue for PoseSampleChannel {
    type Value = PoseSampleWord;    // Copy: 16-byte words; a sample is a header word run then pose words
    const NAME: NameKey = /* "anim.pose_sample" */;
    const ACCOUNT: &'static str = "anim.publish";
}
```

### 4.8 Interfaces des sous-modules

```rust
// t3dd_animation_solve
pub fn install(ops: &mut OpTable, settings: &SolveSettings);
pub fn solve_two_bone(cx: &mut OpContext<'_>, args: &TwoBoneArgs);
pub fn solve_leg_hinge(cx: &mut OpContext<'_>, args: &LegArgs);
pub fn solve_ccd_limited(cx: &mut OpContext<'_>, args: &ChainArgs);
pub fn solve_fabrik(cx: &mut OpContext<'_>, args: &ChainArgs);
pub fn solve_spline(cx: &mut OpContext<'_>, args: &SplineArgs);
pub fn solve_look_at(cx: &mut OpContext<'_>, args: &LookArgs);
pub fn solve_full_body(cx: &mut OpContext<'_>, args: &FullBodyArgs);
pub fn tolerance_m(viewers: &AnimViewers, at: WorldPosition, k_px: f32, floor_m: f32) -> f32;   // §3.20
pub struct RetargetMap { /* §3.24 */ }
pub struct RagdollChoices { /* §3.25: act requested, part profile per state; no reflex state (the library's, DEC-362) */ }

// t3dd_animation_face
pub struct FaceAsset { /* §3.29.2 */ }
pub fn evaluate_faces(cx: &mut OpContext<'_>, face: &FaceAsset, out_shape_weights: &mut SparseWeightsOut<'_>);

// t3dd_animation_match
pub struct MatchDatabase { /* §3.29.2 */ }
pub struct MatchQueryBatch<'a> { pub queries: &'a [f32], pub current: &'a [u32], pub count: u16 }
pub fn search_batch(db: &MatchDatabase, q: &MatchQueryBatch<'_>, settings: &MatchSettings, out: &mut [MatchResult]);
pub struct MatchResult { pub sample: u32, pub cost: f32, pub jumped: bool }

// t3dd_animation_learned
pub struct BatchedNetwork { /* §3.29.2 */ }
pub enum InferencePath { CpuLanes, GpuVector, GpuMatrix }
pub fn infer_batch_cpu(net: &BatchedNetwork, inputs: &[f32], batch: u16, outputs: &mut [f32], scratch: &mut WorkerArena);
pub trait LearnedController: Send + Sync {          // object-safe; implemented by the game or by P8 models
    fn inputs(&self, cx: &OpContext<'_>, out: &mut [f32]);
    fn apply(&self, cx: &mut OpContext<'_>, outputs: &[f32]);
    fn network(&self) -> &BatchedNetwork;
}
```

### 4.9 Cuisson (`t3dd_animation_cook`, jamais liée au jeu)

```rust
pub struct CodecSettings { pub shell_distance_m: f32, pub critical_shell_m: f32, pub max_error_m: f32,
                           pub segment_samples: u16, pub archive: ArchiveMode }
pub enum ArchiveMode { Auto, Always, Never }
pub fn cook_skeleton(input: &NeutralSkeleton, s: &SkeletonCookSettings) -> Result<Cooked, CookError>;
pub fn cook_clip(input: &NeutralClip, skeleton: &SkeletonAsset, s: &CodecSettings) -> Result<CookedClip, CookError>;
pub struct CookedClip { pub runtime: Vec<u8>, pub archive: Option<Vec<u8>>, pub bounds: Aabb, pub report: CodecReport }
pub struct CodecReport { pub bytes: u32, pub ratio: f32, pub max_error_m: f32, pub p99_error_m: f32, pub worst_bones: Vec<(BoneKey, f32)> }
pub fn cook_skin(mesh: &NeutralMesh, skeleton: &SkeletonAsset, s: &SkinCookSettings) -> Result<CookedSkin, CookError>;
pub fn cook_face(def: &NeutralFace, s: &FaceCookSettings) -> Result<CookedFace, CookError>;
pub fn cook_match_database(clips: &[&ClipAsset], schema: &MatchSchema) -> Result<CookedMatch, CookError>;
pub fn cook_retargeted_clips(map: &RetargetMap, clips: &[&ClipAsset], s: &RetargetCookSettings, progress: &JobProgress)
    -> Result<Vec<CookedClip>, CookError>;
pub fn reduce_clip_keys(raw: &RawClip, skeleton: &SkeletonAsset, tolerance_m: f32) -> RawClip;   // §3.37: calls t3dd_scene's reduce_keys with the shell metric
#[cfg(feature = "import_openriglogic")]
pub fn import_openriglogic(bytes: &[u8]) -> Result<NeutralFace, CookError>;                 // DEC-339, off by default
```

Toutes ces fonctions sont **pures** (aucune horloge, aucun hasard non semé, ordre fixe) : la cuisson est
octet pour octet (DEC-328).

### 4.10 Ce que ce design demande aux interfaces d'autres crates (esquisses à confirmer par leurs designs)

```rust
// Already written by neighbouring drafts, used as they are (no new interface asked):
//   t3dd_physics (027, part 017): QueryGate::lease_published, QueryGate::run(QueryBatch), QueryKind::Ray { thickness },
//     RagdollTargets (joint local rotation, body weight), RagdollMode { Animated, Driven, Limp, Asleep }, RagdollState, CharacterState
//   t3dd_terrain (030, §3.36): GroundQuery, GroundSample, in batches, one step late (its line R-TV-12)
//   CombatBones (defined there, DEC-360), RagdollBlendedPose (written by physics.collect, read only here),
//   RagdollTargets.part_profile. All asks of 019 to 027 are granted (027, part 018, "Demandes de l'animation").

// scene (t3dd_scene): the one evaluator of keyed curves (DEC-349), written by lot animation-evaluateur-de-courbes;
// asked by 367 (its part 012): a whole tick and a part in [0, 1); one shared key reduction for bones and properties
pub fn evaluate_curve(curve: &CurveView<'_>, at_ticks: i64, part: f32) -> CurveValue;   // part in [0, 1)
pub fn reduce_keys(track: &KeyTrackView<'_>, metric: &dyn ReductionMetric, tolerance: f32, out: &mut KeyTrackOut<'_>);
// the animation passes a shell-distance metric (§3.37); the sequencer passes a value metric
```

### 4.11 Codes d'erreur du domaine `anim`

| Code | Quand | Ce qu'il dit de corriger |
|------|-------|--------------------------|
| `anim.module_missing` | un programme appelle une opération d'un sous-module non pris | le module à prendre, ou l'opération à retirer |
| `anim.format_version_unknown` | un asset d'une version inconnue | recuire l'asset |
| `anim.swap_shape_changed` | rechargement d'un squelette dont la forme change en jeu | recharger les personnages, ou ne pas changer la forme |
| `anim.request_expired` | une requête non servie avant son expiration | la transition attendue, l'état courant |
| `anim.leader_chain` | un meneur qui suit lui-même un meneur | le meneur au sommet |
| `anim.clip_not_resident` | un lecteur demande un clip pas encore chargé | précharger le clip dans le programme |
| `anim.gpu_fallback` | un squelette au-delà des limites lues de l'appareil | la limite lue, le squelette |
| `anim.cook.curve_id_collision` | deux noms de courbes ou d'événements au même identifiant | les deux noms ; en renommer un |
| `anim.cook.virtual_bones_stale` | un clip cuit pour un autre jeu d'os virtuels | recuire le clip |
| `anim.cook.bounds_violated` | un sommet hors de la borne cuite | le clip, l'os, l'échantillon ; monter la marge |
| `anim.cook.skin_truncated` | une peau réduite à 8 influences dépasse l'écart admis | les sommets ; revoir les poids |
| `anim.warp_refused` | une cible de déformation de racine trop loin | le rapport de vitesse demandé et la borne |
