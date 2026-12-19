# commandes — 4. API publique
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Les génériques n'apparaissent que dans de minces fonctions en
ligne qui effacent le type aussitôt et délèguent à un cœur non générique (D14).

```rust
// t3dd_command — declarations (static, produced by the macros)
pub struct CommandDecl { /* name, title, summary, details, effect, phase, module,
                            args: &'static TypeDesc, result: &'static TypeDesc, examples,
                            errors, undo, requires, when_module_off, idempotent, since,
                            deprecated, entry: Entry */ }
pub enum Effect { Observe, Control, Edit, Persist, Destroy, External }
pub enum Phase { Immediate, FrameBoundary, Background }
pub struct CommandSet { pub module: ModuleName, pub commands: &'static [&'static CommandDecl],
                        pub topics: &'static [&'static TopicDecl] }
// amendment 2: the error of a command is the engine's error, wrapped (§3.5.3)
pub struct CommandError(pub EngineError);                            // same size: <= 120 bytes
impl From<EngineError> for CommandError { /* wraps; allowed anywhere */ }

// registry
/// Plain values of the settings this crate reads (§9.4). Declared by the façade
/// (`CommandCoreSettings`); this crate never names `t3dd_settings`.
pub struct CommandSettingsValues { /* one field per setting of §9.4 owned by t3dd_command */ }
pub struct CommandSettingsChanged; // bit set over the fields of CommandSettingsValues

pub struct RegistryBuilder;
impl RegistryBuilder {
    pub fn new(directory: &'static [KnownModule], settings: &CommandSettingsValues) -> Self;   // t3dd_base types
    pub fn add_set(&mut self, set: &'static CommandSet) -> Result<(), RegistrationError>;
    pub fn freeze(self, host: HostProfile) -> Result<Registry, RegistrationError>;
    pub fn project(&mut self, name: &str); // the project the host runs, given by the façade; empty when never given (amendment 43 point 83)
}
pub struct Registry; // frozen; catalog bytes built once
impl Registry {
    pub fn call(&self, call: CallRequest, origin: Origin) -> CallTicket;          // never panics
    /// Called by the façade from its `settings_changed`, at the service point (node S3),
    /// for each new settings version. Numbers and
    /// choices go to atomic words read without locks; each of the two paths
    /// (`persist.backup_dir`, `session.calls_file`) goes into its own fixed cell (§9.4,
    /// constants; amendments 4 point 5 and 6 point 2): the latest value wins, its consumer reads
    /// it before its next use, off the frame. Never allocates on the frame.
    pub fn apply_settings(&self, values: &CommandSettingsValues, changed: &CommandSettingsChanged);
    pub fn catalog(&self) -> &CatalogBytes;                                       // cached
    pub fn describe(&self, name: &str) -> Result<&[u8], CommandError>;           // cached bytes
    pub fn fingerprint(&self) -> CatalogFingerprint;
    pub fn client(&self) -> CommandClient;                                        // for the UI and tools
    pub fn project(&self) -> &str;                                                 // session.info, the announcement of the link (amendment 43 point 83)
}

/// Systems send commands through ecs.md's `DeferredWriter` parameter: typed argument queues in
/// the world, one lane per participant, a slot per block, with the order key of deferred
/// changes (system rank, block rank, row, record rank). Only track-scoped commands are
/// sendable: the macro implements `SystemSendable` for `scope = track` commands only, so a
/// setting write (or any global command) sent by a system does not compile.
pub trait SystemSendable: TypedCommand {}
// in ecs.md: impl DeferredWriter<'_> { pub fn send<C: SystemSendable>(&mut self, args: C::Args); }
//            impl World { pub fn drain_sent_commands(&mut self, sink: &mut dyn SentCommandSink); }

/// What the drain function of a sent command receives next to `&mut World` (ecs.md §3.8):
/// the step, the track, the history, the call record. Defined here, called by ecs.md.
pub trait SentCommandSink { /* tick(), track(), steps(), record(command, outcome) */ }

/// The UI and tools (not systems) submit by name or by `CommandRef`, outside the frame.
pub struct CommandClient;
impl CommandClient { pub fn submit(&self, call: CallRequest) -> Ticket; }

/// Defined here, implemented by the ECS (ecs.md §3.16). A resource lives in a borrow-checked
/// cell that nodes also hold: access goes through a closure, never a bare reference.
pub trait WorldRead: Sync {
    fn with_resource(&self, id: std::any::TypeId, f: &mut dyn FnMut(&dyn std::any::Any)) -> bool;
    fn as_any(&self) -> &dyn std::any::Any;             // the concrete read view, for reads
}
pub trait WorldAccess: WorldRead + Send {
    fn with_resource_mut(&mut self, id: std::any::TypeId, f: &mut dyn FnMut(&mut dyn std::any::Any)) -> bool;
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any; // &mut World, for writes
}

/// The work of the two boundary nodes of a track's step graph (§5). The nodes themselves are
/// built by t3dd_frame (frame.md §3.7), which depends on t3dd_tasks, t3dd_ecs and this crate;
/// this crate names none of their types: no FrameTask, no StorageShare, no Arc.
/// `TickIndex`, `TrackId(u16)`, `Nanos`: socle types (t3dd_base, core.md).
pub struct BoundaryInput<'w> { pub world: &'w mut dyn WorldAccess, pub steps: &'w mut dyn StepSink,
                               pub tick: TickIndex, pub track: TrackId, pub budget: BoundaryBudget }
/// Node 1 ("boundary and clock", exclusive), after `World::drain_sent_commands`: envelopes left
/// waiting, internal continuations, surface writes under the budget, then this step's reads
/// ranged in the world's `BoundaryReads` resource.
pub fn apply_surface_writes(registry: &Registry, input: BoundaryInput<'_>) -> BoundaryReport;
/// Node 2 ("boundary reads", parallel): plan() = the reads ranged this step; run(range) plays them.
pub fn boundary_read_count(world: &dyn WorldRead) -> u32;
pub fn play_boundary_reads(registry: &Registry, world: &dyn WorldRead, range: std::ops::Range<u32>,
                           deadline: Nanos) -> ReadReport; // a read not started by the deadline waits for the next step

/// The only way a command writes files (§3.4.1): temporaries synced per `persist.sync`, previous
/// versions kept (hard link or copy), a resume record, folders synced before the first rename,
/// renames, record removed. Blocking task only.
impl PersistCtx<'_> {
    pub fn replace_files(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError>;
    pub fn replace_file(&mut self, path: &FilePath, bytes: &[u8]) -> Result<WrittenFiles, CommandError>; // one-file case
}
pub struct FileWrite<'a> { pub path: &'a FilePath, pub bytes: &'a [u8] }
/// Read side: never writes; tells a reader that an interrupted write concerns this file.
pub mod persist { pub fn pending_write(path: &FilePath) -> Option<PendingWrite>; }

/// Provided by the façade (core.md) on top of the scheduler (ordonnanceur.md).
pub trait BackgroundRunner: Send + Sync { fn spawn(&self, job: JobTask) -> Result<(), CommandError>; }

/// External surfaces reach a registry only through this port (in-process or via link).
pub trait CommandPort: Send + Sync {
    fn call(&self, request: WireCall, reply: Box<dyn FnOnce(WireOutcome) + Send>);
    fn catalog(&self) -> CatalogSnapshot;
    fn subscribe(&self, topics: &[TopicName], sink: Box<dyn EventSink>) -> Result<SubscriptionId, CommandError>;
}

/// The only thing the frame calls to tell the endpoint that envelopes wait (§5).
/// Implemented by t3dd_link with the form kept in §3.1.1; lock-free, never allocates.
pub trait OutboundWaker: Send + Sync { fn wake(&self); }

// t3dd_link — host side (a module: core.md's ModuleDefinition) and client side
pub static MODULE: LinkModule; // core.md: each crate of a module exposes MODULE (a ModuleDefinition), named &t3dd_link::MODULE by the generated list; its entry "link" there says switch_needs_admin; declare: link.*, its commands, topics and state resource; prepare: doorbell, endpoint, thread; settings_changed: the hot words (amendment 43 point 78); stop: the endpoint stops (amendment 43 point 84)
pub struct LinkClient; // blocking client for t3dd and tests; implements CommandPort
impl LinkClient { pub fn attach(announcement: &HostAnnouncement, token: &SessionToken) -> Result<Self, LinkError>; }

// t3dd_mcp, t3dd_utcp, t3dd_cli
pub fn mcp_server(port: std::sync::Arc<dyn CommandPort>, settings: &McpSettings) -> McpServer; // rmcp handler
pub fn utcp_manual(catalog: &CatalogSnapshot, endpoints: &UtcpEndpoints) -> UtcpManual;          // pure
pub fn cli_tree(catalog: &CatalogSnapshot) -> clap::Command;                                     // pure
```

`Arc` n'apparaît que dans l'outil `t3dd` et le point d'entrée, jamais dans `t3dd_command`
ni dans les données de jeu (D1). L'envoi par un système est générique sur la commande
envoyée : c'est l'ajout à une file typée de `DeferredWriter` (`ecs.md` §3.8), la
justification D14 des conteneurs de `core.md` ; `with_module_state` est une fonction en
ligne qui délègue à `with_resource_mut` ; tout le reste de l'API efface le type.

**Pas de boucle entre crates.** `t3dd_command` ne dépend que du socle (`t3dd_base`,
`t3dd_alloc`, `t3dd_collections`), de `t3dd_reflect`, de `serde` et de `serde_json`. L'annuaire
(`&'static [KnownModule]`), `ModuleName`, `HostSet` et `HostProfile` qu'il reçoit sont des formes de
donnée de `t3dd_base` (`core.md` §4, passe de cohérence du 2026-11-19) : il ne nomme ni
`t3dd_module`, qui dépend de lui (ses déclarations nomment `CommandSet`), ni la façade. Il ne
nomme aucun type de `t3dd_tasks`, de `t3dd_ecs` ni de `t3dd_frame`, qui dépendent tous de
lui pour déclarer leurs commandes : il offre des traits (`WorldRead`, `WorldAccess`,
`StepSink`, `SentCommandSink`) et des fonctions qui prennent le monde par eux ; les deux
nœuds de la frontière sont des types de `t3dd_frame` (§5). `dev.crate_graph.check` le
vérifie.

Ajouts de DEC-136 (§3.16), esquisses :

```rust
// t3dd_base (core.md): pub struct PlayerId(u32); PlayerId::WORLD (systems), PlayerId::FIRST_LOCAL (0)
pub enum PlayKind { None, Input }                      // the `play` field of CommandDecl
pub enum CallOrigin { Local, Link, Script, System, PairCopy, Network, Peer }   // Network, Peer: no producer in P1
// third pass (§3.18.6): the author of a call, set by the gate from the connection, never by the caller
pub struct Author { pub kind: AuthorKind, pub id: AuthorId }
pub struct AuthorId(pub u32);   // rank in the session's author table (stable name kept there); journal and record write the name
pub enum AuthorKind { Person, Agent, Extension }
// StepScope gains `author: Author`; CommandDecl gains `gesture: Option<&'static str>` (arg `phase`: begin | update | end)
// and `priority: JobPriority` for background commands
pub enum JobPriority { Interactive, Normal, Background }              // Background: the scheduler's background band
pub static CEDED_SUBDOMAINS: &[(&str, &str)];                         // ("world.cell", "world"), …
pub struct PlayStamp { pub player: PlayerId, pub source: SourceId, pub seq: u32,   // (source, seq) unique
                       pub target: StampTarget, pub origin: CallOrigin, pub sub_step: u16 } // sub_step: 0 in P1; 48 bytes
// SourceId: 8 bytes (run, number), so that SourceId::replay(run, recorded) stays ordered
/// The stored form of a DateTarget (§3.16): names resolved by the gate, a timecode turned into a
/// frame index with its source's format; 24 bytes, Copy, no name inside the stamp.
pub struct StampTarget { pub kind: DateKind, pub base: TimeBaseIndex, pub value: i64, pub rate: Rate }
pub enum DateKind { Tick, SequenceTime, AudioSample, Timecode }   // u8
pub struct TimeBaseIndex(pub u16);                                 // row of the registered time base; unused for Tick
/// What an `input` handler receives: the track world and the stamp; no wall clock, no id source.
pub struct PlayCtx<'a> { /* world: &mut dyn WorldAccess, stamp: &PlayStamp */ }
impl PlayCtx<'_> {
    pub fn world(&mut self) -> &mut dyn WorldAccess;
    pub fn stamp(&self) -> &PlayStamp;
}
/// Players of one world: fixed capacity (command.play.max_players), duplicate windows per
/// (player, source), per-step counters. Reserved at track creation; copied without allocation.
pub struct PlayerTable { /* rows reserved once; ids never reused in a world */ }
impl PlayerTable { pub fn copy_into(&self, dst: &mut PlayerTable); }   // same capacity: no allocation
/// One writer per source: the thread that owns the source (entry point, UI, script runner).
pub struct PlayBindings { /* (source, track) -> PlayerId */ }
// SourceId gains: SourceId::SYSTEM, SourceId::replay(run, recorded) — ordered (run, recorded)
/// Typed lanes of applied inputs, one per `input` command, plus a fixed-size order index:
/// what a resimulation or a rewind replays (feature "rollback" only); held by frame-L9 for every
/// track whose rollback window is not zero; capacity command.play.log_capacity.
#[cfg(feature = "rollback")] pub struct PlayLog { /* FrameBuffer<C::Args> per input command, index ring */ }
#[cfg(feature = "rollback")]
pub fn replay_logged_inputs(registry: &Registry, log: &PlayLog, tick: TickIndex,
                            world: &mut dyn WorldAccess) -> ReplayReport;   // no envelope, no topic
/// The in-process shortcut of paired tracks (feature "paired-tracks" only): one SpscRing lane per
/// input command (one producer: the mirror's node 1; one consumer: the authority's), and an
/// order ring; capacity command.play.pair_queue_capacity. The stamp is copied unchanged.
#[cfg(feature = "paired-tracks")] pub struct PairQueue { /* lanes built from the input declarations */ }
#[cfg(feature = "paired-tracks")]
impl PairQueue {
    pub fn reserve(&mut self, command: CommandId) -> Result<PairSlot, CommandError>;   // full: play.pair_queue_full; no lane: play.not_an_input
    pub fn commit<C: PlayInput>(&mut self, slot: PairSlot, stamp: &PlayStamp, args: &C::Args);
    pub fn cancel(&mut self, slot: PairSlot);                                // the mirror refused the action after reserving
}
/// Not sealable (the macro writes the impl in the game's crate): the lane table, built from the
/// `play = input` declarations, is the guard.
pub trait PlayInput: TypedCommand {}
/// The arguments of an applied input, as node 1 hands them to a hook: the lane of the command
/// recovers its own type by one type-id comparison (no allocation, no copy until the lane writes).
pub trait PlayArgs: Send { fn command(&self) -> CommandId; fn as_any(&self) -> &dyn core::any::Any; }
pub enum PlayerChange { Add, Remove(PlayerId) }        // what play.player.add / remove ask of a world
```

**Ajouts à l'API par les lots fusionnés** (le code fait foi pour le reste).
- `t3dd_command` réexporte les macros de `t3dd_command_macros` : une crate qui déclare des commandes ne dépend que de `t3dd_command`. `DocumentId`, `Revision` et `StepNumber` sont définis dans `t3dd_command` ; `t3dd_scene` les reprend. Le type qui nomme une commande est `<Fonction>Command`.
- `RegistryBuilder::new(directory, settings, host: HostFacts)` (sorte d'hôte, profil, sortie, capacités, `caller_may_wait`, graine, cadence), `freeze()` sans argument, `with_storage`, `after(&Registry)`, `add_time_base`, `publish`. La porte est `call(&self, source: &mut CallSource, request)` : l'état de chaque source (numéros, portées, liaisons, journal des arguments, clés de requête) appartient à son fil, sans verrou.
- `BoundaryInput` porte `play_limits`, `commands: &mut TrackCommands` (table d'attente, file des appels acceptés, table des actions datées, anneau du relevé, source d'identifiants, gestes) réservés par `Registry::open_track`, `hook`, `owner_state`.
- `DocumentAccess::as_any_mut`, `StepSink::store`, `rollback_scope(&mut OpenDocuments)`, `TimeBase::rate`, `TimeBase::sequence`. `reflected_struct!` accepte `as "nom"`. `GateCheckFn` et le déclarant `checked_by`. `applied_at_boundary(ApplyFn)`, `prepared_at_boundary(PrepareFn)`. `JobCtx::state`, `sleep`, `job`, `files`. `Registry::service_storage`. `StorageBackend` à ticket et réveil, `StorageBackend::write_locked`, `create_locked`, `StorageOp::ListFolders`, `RemoveFolder`. `StorageCalls::write_holding_lock`.
- `Registry::announce_replacement`, `hold_history_share`, `admit_scopes`, `PlayerTable::revision`, `CommandDecl::destructive` (seulement pour une commande `external`), `codes::GENERAL`, `CallsPage`, `SourceId::parse`, `Author::FIRST_PERSON`, `ExportResult.lost_calls`, `HistoryStore::group_numbered`, `WrittenFiles.copies_left`, `ResumeOutcome::batch_token`. Le champ `reason` de `command.list` dit pourquoi une commande est indisponible.
- `McpServer::new(Box<dyn McpHost>, McpSettings)`, puis `serve_rmcp`, `serve_lines` et `answer_http`. `McpHost` (version du catalogue, catalogue, appel) prend `&self` et est `Send + Sync`. `answer_http` se coupe en trois : préparer (sous `&mut`), appeler l'hôte (sans rien tenir), finir.
- `utcp_manual(catalogue: &[u8], endpoints: &UtcpEndpoints) -> Result<UtcpManual, CommandError>` lit les octets du catalogue complet ; `UtcpEndpoints` porte le choix des gabarits. `t3dd_utcp` expose `HttpEndpoint`, `TemplateSet`, `Template`, `ClientSystem` et ses constantes publiques ; `t3dd_command` expose `CORE_MODULE_LABEL` et `nested_schema`.

