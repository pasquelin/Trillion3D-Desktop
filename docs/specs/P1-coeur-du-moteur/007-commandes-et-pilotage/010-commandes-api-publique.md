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
// the error of a command is the engine's error, wrapped (§3.5.3)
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
    pub fn project(&mut self, name: &str); // the project the host runs, given by the façade; empty when never given (§9.1)
    pub fn with_clock(&mut self, clock: MonotonicClock) -> &mut Self; // the clock the registry reads its deadlines on; without it, freeze starts one of its own (a registry with no host: a test, a tool)
}
pub struct Registry; // frozen; catalog bytes built once
impl Registry {
    pub fn clock(&self) -> MonotonicClock;   // the clock the registry reads its deadlines on, a copy (same origin)
    pub fn call(&self, call: CallRequest, origin: Origin) -> CallTicket;          // never panics
    /// Called by the façade from its `settings_changed`, at the service point (node S3),
    /// for each new settings version. Numbers and
    /// choices go to atomic words read without locks; each of the two paths
    /// (`persist.backup_dir`, `session.calls_file`) goes into its own fixed cell (§9.4,
    /// constants): the latest value wins, its consumer reads
    /// it before its next use, off the frame. Never allocates on the frame.
    pub fn apply_settings(&self, values: &CommandSettingsValues, changed: &CommandSettingsChanged);
    pub fn catalog(&self) -> &CatalogBytes;                                       // cached
    pub fn describe(&self, name: &str) -> Result<&[u8], CommandError>;           // cached bytes
    pub fn fingerprint(&self) -> CatalogFingerprint;
    pub fn client(&self) -> CommandClient;                                        // for the UI and tools
    pub fn project(&self) -> &str;                                                 // session.info, the announcement of the link (§9.1)
}

/// Systems send commands through 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md's `DeferredWriter` parameter: typed argument queues in
/// the world, one lane per participant, a slot per block, with the order key of deferred
/// changes (system rank, block rank, row, record rank). Only track-scoped commands are
/// sendable: the macro implements `SystemSendable` for `scope = track` commands only, so a
/// setting write (or any global command) sent by a system does not compile.
pub trait SystemSendable: TypedCommand {}
// in 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md: impl DeferredWriter<'_> { pub fn send<C: SystemSendable>(&mut self, args: C::Args); }
//            impl World { pub fn drain_sent_commands(&mut self, sink: &mut dyn SentCommandSink); }

/// What the drain function of a sent command receives next to `&mut World` (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.8):
/// the step, the track, the history, the call record. Defined here, called by 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md.
/// `command_of(decl)` gives the command of a declaration, `None` when the registry does not hold it;
/// by default `registry().find_decl(decl)`; the sink of a track (`SentCalls`) keeps the last declaration
/// it found, by address, and its command, so that a run of commands of one kind sent by a system costs one lookup.
pub trait SentCommandSink { /* registry(), tick(), track(), steps(), ids(), next_rank(), record(command, status), command_of(decl) */ }

/// The UI and tools (not systems) submit by name or by `CommandRef`, outside the frame.
pub struct CommandClient;
impl CommandClient { pub fn submit(&self, call: CallRequest) -> Ticket; }

/// Defined here, implemented by the ECS (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.16). A resource lives in a borrow-checked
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
/// built by t3dd_frame (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.7), which depends on t3dd_tasks, t3dd_ecs and this crate;
/// this crate names none of their types: no FrameTask, no StorageShare, no Arc.
/// `TickIndex`, `TrackId(u16)`, `Nanos`: socle types (t3dd_base, 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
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

/// Provided by the façade (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) on top of the scheduler (005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md).
pub trait BackgroundRunner: Send + Sync {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>>;
    fn cancelled(&self, job: JobId) {}   // default: empty (§3.7.1)
    fn handler_panicked(&self) {}        // default: empty (§3.7.1)
}

/// External surfaces reach a registry only through this port (in-process or via link).
pub trait CommandPort: Send + Sync {
    fn call(&self, request: WireCall, reply: Box<dyn FnOnce(WireOutcome) + Send>);
    fn catalog(&self) -> CatalogSnapshot;
    fn subscribe(&self, topics: &[TopicName], sink: Box<dyn EventSink>) -> Result<SubscriptionId, CommandError>;
}

/// The only thing the frame calls to tell the endpoint that envelopes wait (§5).
/// Implemented by t3dd_link with the form kept in §3.1.1; lock-free, never allocates.
pub trait OutboundWaker: Send + Sync { fn wake(&self); }

// t3dd_link — host side (a module: 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md's ModuleDefinition) and client side
pub static MODULE: LinkModule; // 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md: each crate of a module exposes MODULE (a ModuleDefinition), named &t3dd_link::MODULE by the generated list; its entry "link" there says switch_needs_admin; declare: link.*, its commands, topics and state resource; prepare: doorbell, endpoint, thread; settings_changed: the hot words (§3.1.2); stop: the endpoint stops (§3.1.2)
pub struct LinkClient; // blocking client for t3dd and tests; implements CommandPort
impl LinkClient { pub fn attach(announcement: &HostAnnouncement, token: &SessionToken) -> Result<Self, LinkError>; }

// t3dd_mcp, t3dd_utcp, t3dd_cli
pub fn mcp_server(port: std::sync::Arc<dyn CommandPort>, settings: &McpSettings) -> McpServer; // rmcp handler
pub fn utcp_manual(catalog: &CatalogSnapshot, endpoints: &UtcpEndpoints) -> UtcpManual;          // pure
pub fn cli_tree(catalog: &CatalogSnapshot) -> clap::Command;                                     // pure
```

`Arc` n'apparaît que dans l'outil `t3dd` et le point d'entrée, jamais dans `t3dd_command`
ni dans les données de jeu (D1). L'envoi par un système est générique sur la commande
envoyée : c'est l'ajout à une file typée de `DeferredWriter` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8), la
justification D14 des conteneurs de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `with_module_state` est une fonction en
ligne qui délègue à `with_resource_mut` ; tout le reste de l'API efface le type.

**Pas de boucle entre crates.** `t3dd_command` ne dépend que du socle (`t3dd_base`,
`t3dd_alloc`, `t3dd_collections`), de `t3dd_reflect`, de `serde` et de `serde_json`. L'annuaire
(`&'static [KnownModule]`), `ModuleName`, `HostSet` et `HostProfile` qu'il reçoit sont des formes de
donnée de `t3dd_base` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4, passe de cohérence du 2026-11-19) : il ne nomme ni
`t3dd_module`, qui dépend de lui (ses déclarations nomment `CommandSet`), ni la façade. Il ne
nomme aucun type de `t3dd_tasks`, de `t3dd_ecs` ni de `t3dd_frame`, qui dépendent tous de
lui pour déclarer leurs commandes : il offre des traits (`WorldRead`, `WorldAccess`,
`StepSink`, `SentCommandSink`) et des fonctions qui prennent le monde par eux ; les deux
nœuds de la frontière sont des types de `t3dd_frame` (§5). `dev.crate_graph.check` le
vérifie.

Ajouts de DEC-136 (§3.16), esquisses :

```rust
// t3dd_base (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md): pub struct PlayerId(u32); PlayerId::WORLD (systems), PlayerId::FIRST_LOCAL (0)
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
    pub fn reserve(&mut self, command: CommandId) -> Result<PairSlot<'_>, CommandError>;   // full: play.pair_queue_full; no lane: play.not_an_input
}
/// One place reserved, one at a time; dropped without `commit`, it goes back (the mirror refused
/// the action after reserving).
#[cfg(feature = "paired-tracks")] pub struct PairSlot<'q> { /* &'q mut PairQueue, the lane, the place */ }
#[cfg(feature = "paired-tracks")]
impl PairSlot<'_> {
    pub fn commit<C: PlayInput>(self, stamp: &PlayStamp, args: &C::Args) -> Result<(), CommandError>;   // arguments of another command: refused, given back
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
- **Pour les surfaces seulement** : le lecteur d'une entrée du catalogue `CatalogCommand` (et `CatalogCommand::name_of`), `CatalogDeprecation`, `CatalogSchema` (la clé d'un schéma, écrite par `describe`, lue par les surfaces), `take_catalog_commands` et `take_catalog_hints` (les schémas et les indices sont déplacés, jamais copiés) ; les constantes `COMMANDS_ROUTE`, `DRY_RUN_PARAMETER`, `JSON_MEDIA_TYPE`, `UNTRUSTED_MARK` ; les constantes des noms de commandes que les surfaces lisent (dont `EVENT_LIST_TOPICS`), chacune tenue pour une commande du socle par un essai. `CommandDecl` garde quatre constructeurs publics que les specs nomment : `destructive`, `checked_by`, `applied_at_boundary`, `prepared_at_boundary` ; les déclarations viennent des macros. `t3dd_command` réexporte `t3dd_base::ShippedOutput` (`HostFacts::output` reste nommable par `t3dd_command::ShippedOutput`).
- **`JobCtx::resumed_state(&self) -> &[u8]`** rend les octets de l'état que le travail avait confiés à son point de reprise (vide pour un travail neuf), à côté de `resumed_stage`. Sans lui, un travail repris ne relirait pas « ce que le travail a fait » (§3.7.1).
- **Relais d'`Arc`** : `impl<T: StorageBackend + ?Sized> StorageBackend for Arc<T>` (`persist.rs`) et `impl<T: BackgroundRunner + ?Sized> BackgroundRunner for Arc<T>` (`jobs.rs`) transmettent **chaque** méthode de leur trait, celles à corps par défaut comprises (`pending_names`, `cancelled`, `handler_panicked`) ; la doc de chaque trait dit qu'une méthode neuve à corps par défaut entre au relais, faute de quoi il tait la réponse de `T`. `holds_root` n'a pas de corps par défaut : un stockage qui confie ses fichiers à un autre ne peut pas oublier de rendre sa réponse, la compilation le refuse. Le générique public est justifié (D14, `docs/regles/07-conventions-rust.md`) : deux relais minces, sans logique, monomorphisés chez l'appelant ; le registre prend toujours `Box<dyn StorageBackend>` et `Box<dyn BackgroundRunner>` ; l'`Arc` est une infrastructure d'hôte, pas une donnée de jeu (DEC-115). Ils remplacent des copies à la main dont une oubliait `pending_names`.
- **Une réponse MCP servie dans le processus ne passe pas par du texte.** `McpHost::call_value(&self, call: &HostCall<'_>) -> serde_json::Value` (corps par défaut : `serde_json::from_slice(&self.call(call)).unwrap_or(Value::Null)`) ; une réponse vide (appel annulé) ou illisible est `Value::Null`, que le serveur traite comme il traitait les octets. `GateHost` la remplace par un chemin privé unique, `answer`, qui rend l'enveloppe ; `call` l'écrit en texte (`written`), `call_value` la bâtit par `Envelope::json_value(&self, registry: &Registry) -> serde_json::Value` (`Null` quand elle ne s'écrit pas, un nombre non fini par exemple). Le serveur ne lit plus de réponse de l'hôte que par `call_value` ; `call` reste pour l'outil `t3dd` et les doublures d'essai ; `cancel_job` garde `call`. Un hôte qui en enveloppe un autre relaie aussi `call_value`. Une réponse illisible d'une lecture d'ouverture devient `null` dans le tableau des lectures ; `finish_opening` la prend pour un refus de ce seul sujet. **L'égalité avec le texte est exacte** : `json_value` passe par un sérialiseur à nous, `value_out::ValueOut` (privé), qui écrit le décimal d'un `f32` par l'écrivain de `serde_json` de `write_json` (dans un tableau sur la pile, sans allocation) puis le relit en `f64` ; le sérialiseur de valeurs de `serde_json` élargirait le `f32` (0,1 sortirait `0.10000000149011612`). Un `f32` non fini est `Null`. Restent en texte, parce que le protocole le demande : la requête, le texte des arguments rendu à la porte, le journal des arguments, le miroir texte (`mcp.text_mirror`) et la réponse JSON-RPC. Gain non mesuré ; banc prévu : `bench/commandes-latence` (`commandes-L9`).
- **L'écriture JSON d'une enveloppe n'alloue pas de texte par identifiant** : une enveloppe privée `DisplayJson<T: Display>` écrit le `Display` par `collect_str` pour `job`, `document`, `invocation` et `source` ; aucun octet de sortie ne change.
- **Les trois types `GrantedScope`, `ConfirmedClass` et `LinkClass` restent trois** : `Effect` vit dans `t3dd_command`, sous `t3dd_settings`, et ne peut pas recevoir le trait d'un choix de réglage ; une fusion demanderait une crate commune à `t3dd_mcp` et `t3dd_link` pour neuf lignes ; leurs noms de réflexion diffèrent par contrat (`mcp.confirmed_class`, `link.confirmed_class`).
- **Une seule liste des classes, `Effect::ALL`** (`crates/t3dd_command/src/decl.rs`), que les choix lisent par rang. `Effect::from_rank(rank: usize) -> Option<Effect>` rend la classe de ce rang (`None` au-delà de la dernière) ; `Effect::choices_are(variants: &[VariantDesc], then: &[&str]) -> bool` dit que les choix sont les classes, rang par rang, chacun nommé par la forme texte de sa classe, puis les choix nommés `then`, dans l'ordre, et aucun de plus (comparaison par `t3dd_base::same_text`). Le rang d'une classe est `Effect::rank()` ; la macro de table du socle écrit `ALL`, `rank` et `from_rank`. Les cinq types de choix restent cinq, leurs noms de réflexion et leur ordre aussi (`mcp.granted_scope`, `mcp.confirmed_class`, `link.granted_scope`, `link.terminal_scope`, `link.confirmed_class`) ; chacun vérifie à la compilation (`const _: () = assert!(…)` dans `t3dd_mcp/src/settings.rs` et `t3dd_link/src/settings.rs`) par un seul appel de `Effect::choices_are` : ses choix sont les classes, puis `admin` (et `approve` pour `link.terminal_scope`), et aucun de plus. `GrantedScope::effect` rend `Effect::from_rank(rang)` (`None` pour `admin`) ; `ConfirmedClass::effect` lit sa classe de même ; `from_rank` donne le choix d'une classe : `GrantedScope` et `ConfirmedClass` demandent leur table à la dérivation, dans leur crate (`#[setting_choice(table, read, crate)]`), et se lisent par `Effect::from_rank(self.rank())`. Dans `t3dd_link`, une seule fonction privée, `add_rank`, ajoute aux droits le choix d'un rang de `link.grants` ou `link.terminal_grants` : la classe de ce rang, puis `admin`, puis `approve`. `ScopeWord` lit chaque rang posé sans valeur intermédiaire. L'essai `the_scopes_and_classes_follow_the_classes_of_effect` garde l'aller-retour de chaque classe et de son nom.
- **Les tables de choix sont écrites par la macro du socle** (`t3dd_base::define_choice_table!`, avec `read` pour la lecture par rang) : elle donne `ALL`, `rank` et `from_rank`, et une variante qui manque à la table arrête la compilation. `PersistSync`, `Stemming` (`settings.rs`) et `LatePolicy` (`play.rs`) dérivent `Reflect` sous les noms réfléchis `persist.sync_choice`, `command.stemming_choice` et `command.late_policy_choice` ; `persist.sync`, `command.search.stemming` et `command.play.late_policy` tiennent ces types mêmes (défauts `full`, `plural`, `apply_now`). `CallOrigin` (`from_rank(usize)` ; l'origine s'écrit par `rank` dans l'emplacement d'une source locale et dans l'enregistrement), `CoreTopic` (table des sujets indexée par `rank`), `JobState` (`from_word` lit par `from_rank`) et `Probe` prennent la même macro. Les nombres écrits ne changent pas.
- **Les noms que d'autres crates lisent sont écrits une fois, dans `t3dd_command`.**
  - `settings::names` : une constante par réglage des commandes que cette crate ou une crate sous la façade nomme (`JOB_MAX_RUNNING` pour `"job.max_running"`, `COMMAND_PLAY_MAX_PER_TICK`, `SESSION_STARTS_CAPACITY`, `COMMAND_PROVIDER_READ_BYTES_MAX`…). Les refus de valeur hors bornes (`CommandSettingsValues::out_of_range`, `PlayLimits::out_of_range`) et `t3dd_tasks`, la couche GPU et `t3dd_frame` les citent par ces constantes. La façade vérifie à la compilation, par `t3dd_base::named_below!`, que chaque déclaration tient le même nom ; les deux de `command.provider.*` le sont sous l'option `federation`.
  - `codes::LINK_CODES_OWNER` (`ModuleName("link")`) : seul propriétaire des codes d'un lien rompu dans la table de la façade ; `t3dd_link::MODULE_NAME` le prend.
  - `grammar::NET_MODULE`, `INPUT_MODULE`, `EDITOR_MODULE` : les propriétaires des domaines réservés `net`, `input` et `editor` ; `RESERVED_DOMAINS`, `t3dd_input::MODULE_NAME`, `t3dd_editor::session::MODULE` (un `ModuleName`) et `run/role.rs` les prennent.
  - `#[command_set(module = …)]` prend un texte (`module = "frame"`) ou le chemin de la constante qui déclare le module (`module = crate::MODULE_NAME`, un `ModuleName`) ; la grammaire du nom se vérifie à la compilation dans les deux cas. Toute autre valeur est refusée par une phrase propre à la clé.
  - `<Fonction>Command::NAME` (écrit par `#[command_set]`) : le nom de la commande, `&'static str`, à côté de `REF`, qui le prend. Le marqueur garde la visibilité de sa fonction, sauf dans un ensemble marqué `markers` ; dans un ensemble sans `markers`, une commande dont le nom est cité hors de son module voit sa fonction montée à `pub(crate)` et son marqueur ré-exporté dans la crate. `NAME` sert aux conseils `hint_command`, aux modèles de refus (`MessageTemplate::checked`), aux appels internes (`CallRequest::json`), aux raccourcis et alias du terminal et aux essais. `ending(after_pending = <chemin>)` nomme aussi la commande par le chemin de son nom ; le texte reste admis, toute autre valeur est refusée par un message qui dit les deux formes.
  - `#[command_set(…, markers)]` : le marqueur de chaque commande de l'ensemble est public, quelle que soit la visibilité de sa fonction ; la macro écrit un module `markers` qui les ré-exporte, et la crate les sort une fois (`pub use …::markers::*;`). Les fonctions restent privées. Un ensemble qui porte la clé sans commande est refusé. La clé ne vaut que pour un ensemble dont les types sont publics (sinon E0446). Elle rend publics tous les marqueurs, y compris ceux qu'aucune autre crate ne cite : une seule règle par ensemble (choix du mainteneur), une visibilité par commande demanderait un attribut de plus. Portent la clé : la fondation (`t3dd_engine::*Command`), `module.*`, `task.*`, `frame.*`, `setting.*` et le monde (`t3dd_ecs`). Chaque ensemble converti épingle en clair, dans un essai `declared_names` à côté de sa déclaration, la liste des noms de ses commandes (avec la clé ; sans elle : `command.provider.*`, `gpu.*`, `present.*`, `input.*` et les commandes de l'outil) : c'est le seul endroit, hors de la déclaration, où ces noms restent en texte. La comparaison s'écrit une fois : `test_support::assert_names_pinned(set, names)`.
  - `grammar::cited_below` : les noms des commandes qu'une crate cite sous la crate qui les déclare, une constante chacun, dans la plus basse crate que voient citeurs et déclarants : `SETTING_GET`, `MODULE_LIST`, `FRAME_TRACK_LIST`, `MEMORY_STATUS`, `NAME_STATUS`, `ENGINE_LOADING_STATUS`, `JOURNAL_READ`, `HTTP_STATUS`, `HTTP_ENABLE`. Chaque crate déclarante vérifie à côté de sa déclaration, par `t3dd_base::named_below!`, que chacun est le nom qu'elle déclare : un renommage d'un côté seul ne compile pas. Restent écrits à part : les exemples d'arguments (`example(args = …)`), les textes d'essai qui sont une entrée quelconque, les domaines d'ensembles de réglages et les noms de réflexion de types.
  - `Catalog::COMMANDS_KEY` : la clé de la liste des commandes d'un catalogue `t3dd.catalog.v1`, lue par le terminal et le relais de `t3dd`. `Grants::ADMIN_SCOPE` (`admin`) vit à côté de l'échelle des droits ; la façade, `t3dd_cli` et `t3dd_mcp` le prennent. `codes::CHANNEL` (`command`) : le canal du journal des commandes, pris par `record.rs`, `t3dd_process_transport` et la façade (`FOUNDATION_CHANNELS`).
  - Les listes de systèmes du lien s'écrivent une fois : la macro locale `for_systems!` (`t3dd_link/src/systems.rs`) pose chaque groupe sous la condition de son groupe, bâtie de quatre listes (Linux et Android ; les systèmes d'Apple qui servent les clés du noyau ; les BSD ; les mobiles). Elle remplace l'alias `cfg_aliases`, qui ajoute une dépendance et un script de build par crate.
  - `Status::ALL` est écrit par `define_choice_table!` ; chaque texte l'est une fois, dans `as_str`, que `of_text` relit par `ALL`.
- **Les ensembles de drapeaux sont écrits par la macro du socle** (`t3dd_base::define_flags!`). `Capabilities` (`gpu`, `window`, `editor`, `document_open`, `audio_device`, dans cet ordre) porte `WORDS` (`[(Capabilities, &'static str); 5]`), `words()`, `with`, `without(available)`, `ALL`, `intersects`, `bits` et `of_bits` (publics) ; le catalogue, `session.info`, `engine.info`, le refus d'une commande sans ses capacités et le contrôle des capacités d'un module (`t3dd_module`) disent les mêmes mots ; `#[command(requires(…))]` écrit `Capabilities::NONE.with(…)`. `TemplateSet` (`t3dd_utcp` : `cli` 1, `http` 2, `sse` 4) a `NONE` (l'ensemble vide), `ALL`, `of`, `without`, `bits`, `of_bits` et `members`. `CommandSettingsChanged` (les bits sont le rang du champ de `SettingField`) a `NONE`, `of`, `with`, `without`, `contains`, `is_empty`, `bits`, `of_bits`, `members` ; `CommandSettingsChanged::ALL` n'a que les bits des champs déclarés, et `SettingField::ALL` les liste dans l'ordre de leur rang (essai `every_field_is_listed_in_its_rank`).

### Aides d'essai (`t3dd_command::test_support`)

Règle : `docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates ». Une aide d'essai partagée entre crates vit dans la crate qui possède le type qu'elle fabrique, sous l'option `test-support`.
- L'option se déclare `test-support = []` dans le `Cargo.toml` de la crate, avec son commentaire (« pour les essais des autres crates seulement ; un jeu livré ne l'a jamais »). Elle n'allume aucune dépendance ni option : elle n'ajoute aucune crate à aucun graphe. Seule une déclaration de `[dev-dependencies]` la demande, jamais `[dependencies]`, jamais une option d'une crate.
- Aides publiques de `t3dd_command::test_support` : `result_at_once::<T>(registry, name, args) -> T` (le résultat d'un appel répondu tout de suite ; un refus, une attente ou une autre forme fait échouer l'essai, nommé) ; `result_json(result)` et `answered_json(envelope)` (le JSON comme l'enveloppe l'écrit) ; `refusals_written_once(code)` (`code` : chaque fichier du `src` d'un hôte et son code sans commentaires, lus par `t3dd_base::test_support::code_files` ; `Err` nomme chaque fichier qui récrit un refus des clés de requête) ; `assert_names_pinned(set, names)` (`#[track_caller]` ; le message nomme l'ensemble). Dans les essais de la crate : `Spied<S>` relaie un `StorageBackend` au stockage en mémoire, avec un espion (`StorageSpy` : `begin`, `lock`) ; `CountingWaker` compte aussi les réveils du point de sortie (`OutboundWaker`). `WakeThroughRegistry` (public, option `federation`) est le réveil qu'un programme qui tient le registre donne à un fournisseur : référence faible au registre, `Registry::wake_service`, rien une fois le registre parti. L'outil `t3dd` le livre et l'essai de la fédération l'éprouve.
- Les aides vivent dans un seul module, `src/test_support.rs`, déclaré `#[cfg(any(test, all(feature = "test-support", debug_assertions)))] pub mod test_support;` (deux barrières : l'option, et les assertions de débogage, qu'aucun build livré n'a). Une aide qui lit l'intérieur d'un type vit à côté de lui, sous les mêmes deux barrières (les leviers de `MemoryStorage`). Un constructeur d'un type de la crate (`HostFacts::for_tests`) s'écrit dans un bloc `impl` de ce module.
- Les essais d'intégration de la crate propriétaire (`tests/`) prennent l'option par une dépendance d'essai de la crate sur elle-même (`t3dd_command = { path = ".", features = ["test-support"] }`, jamais renommée : Cargo l'ignorerait alors, rust-lang/cargo#9454). Cargo tolère ce contournement sans le documenter (rust-lang/cargo#2911, #9518) : une édition future pourrait le refuser ; ces essais reprendraient alors une aide locale, sans rien changer pour les autres crates. `cargo metadata --locked` et `cargo test -p t3dd_command` passent.
- **Cinq gardes** : (i) le résolveur 3 n'active pas les options des dépendances d'essai hors d'une cible qui les demande ; (ii) l'étape `release` de `tools/check.sh` bâtit chaque bibliothèque sans les cibles d'essai : un code livré qui appelle une aide ne compile pas ; (iii) le contrôle du graphe des crates refuse `test-support` allumée hors de `[dev-dependencies]`, par une option, ou qui allume quoi que ce soit (la dépendance d'essai sur soi-même n'est pas un cycle) ; (iv) la relecture de conformité vérifie, à chaque lot qui ajoute une aide, la condition du module, le manifeste et l'absence de toute dépendance de l'option ; (v) les assertions de débogage : un build `--release` ne bâtit rien du module. Le contrôle des valeurs en dur lit le code sous cette condition comme du code d'essai. L'étape `test-all-features` allume l'option : les aides sont bâties et lintées (`clippy-all-features`, `doc`), sans effet sur aucun essai. Une crate d'essai commune est refusée par le contrôle des couches (elle ferait un cycle d'essai avec chaque crate du socle) ; une aide en API publique sans option entrerait dans le jeu livré (DEC-101) ; un `#[path]` copierait les types. `t3dd_command` n'a aucune exception à la règle des deux barrières.
- **Les aides** (chaque valeur est une constante nommée du module) :
  - `HostFacts::for_tests()` : `HostKind::Game`, `HostProfile::Development`, `ShippedOutput::Development`, `Capabilities::NONE`, `caller_may_wait: true`, `session_seed: SessionSeed(0xa1)`, `steps_per_second = TEST_STEPS_PER_SECOND` (120, une cadence d'essai écrite une fois), `project_fingerprint` `0x7e57` ; une variante s'écrit `HostFacts { capabilities: Capabilities::GPU, ..HostFacts::for_tests() }`.
  - Deux mondes factices : `ResourceList { resources: Vec<Box<dyn Any + Send + Sync>> }` (la ressource cherchée par `TypeId`) et `OneResource<T>(pub T)` (une seule ressource, rendue typée sans recherche), chacun avec `WorldRead` et `WorldAccess`. Le générique n'existe que dans les binaires d'essai.
  - `HeldJobs` : coureur de travaux d'essai qui garde, sous un verrou, la file des travaux avec, pour chaque travail donné, le nom de sa commande et sa bande ; un essai qui voit un travail donné, sur un autre fil, le trouve à jouer. Il compte les paniques dites. `BackgroundRunner` en écrit `spawn` et `handler_panicked` ; `cancelled` garde le défaut (le pas suivant lit l'annulation). Méthodes : `run_once(registry) -> usize` (un pas de chaque travail en attente), `finish(registry)` (chaque travail mené à sa fin, tour à tour), `take_all`, `take_first`, `hold`, `reserve(more)` (à appeler avant toute zone comptée qui donne des travaux), `given`, `given_of(name)`, `bands`, `held`, `first`, `panics`. Le registre reçoit `Box::new(Arc::clone(&jobs))` par le relais d'`Arc`. L'aide d'installation s'appelle `held_jobs(registry)`.
  - `CommandGate` : la porte des commandes d'un module. `open(&Arc<Registry>)` ouvre la piste principale (limites de jeu à la cadence d'essai), un monde de frontière `ResourceList` qui tient `BoundaryReads` et une table de joueurs à un joueur local, l'historique aux plus petites bornes de ses réglages (`HISTORY_MAX_STEPS_LEAST`, `HISTORY_MAX_BYTES_LEAST`), l'état de S2 et une source de personne à qui toutes les classes sont accordées. `answer(&mut self, lent: &mut dyn WorldAccess, request) -> Result<Box<Envelope>, String>` joue la frontière puis S2 (`lent` est ce qu'un lot de service prête à S2) en au plus `ANSWER_LOTS` lots (quatre). `job_result::<T>(lent, name, args, wait)` : pour une commande de travail, rendue `pending` d'abord, puis par sa fin que S2 sort à un lot suivant, au plus `wait`. Le pas de la piste principale se lit de l'hôte du registre (`steps_per_second`). `result::<T>`, `refused`, `refusal`, `result_of(name, envelope)`.
  - `TestServiceLot` : le lot de service que `CommandGate` joue (frontière de la piste principale, puis S2 sur le monde prêté). `open_with(registry, more)` tient en plus les ressources `more` ; `run_boundary(registry)` joue un lot de la frontière de la piste principale seule, sans S2.
  - Sources : `local_person(admin) -> CallSource` (toutes les classes, `admin` si demandé), `interface_person()` (toutes les classes), `ordinary_interface_person()` (les seules classes que l'interface accorde), `interface_person_numbered(number)`. `Grants::admits` lit la classe d'un appel contre les droits (accordée, à confirmer, refusée) ; la porte et les commandes de réglages dont la classe suit leurs arguments le prennent.
  - Registres : `test_command_settings()` (les défauts de leurs règles sur un gibioctet), `test_registry_builder(directory, host)`, `test_registry(sets, published)` (gelé, sur l'hôte d'essai), `test_registry_after(directory, sets, previous)` (après une génération précédente), et le module `surface_modules` : trois modules que les essais des surfaces déclarent avec les macros comme un jeu (`garden`, `weather`, `archive`, avec `MODULES`, `every()`, `registry(present, previous)` et `compositions(seed)`, les trois compositions d'un essai de parité).
  - `CountingSink<'r>` (`new(registry, ids)`, champs publics `registry`, `steps`, `ids`, `rank`, `done`, `unchanged`, `failed`, `pending` ; son pas 1, sa piste `TrackId::MAIN`) : le puits des commandes qu'envoient les systèmes dans un essai ; il compte ce que rapportent les envois et ne garde rien, donc un essai d'envois n'alloue rien. Un envoi laissé en attente se compte à part (`pending`), jamais refusé.
  - `KeptAnswers` : garde, dans l'ordre de sortie, les enveloppes qu'un essai a prises dans la file de sortie en cherchant la réponse d'un autre appel (le nœud 2 joue ses lectures en parallèle : leurs réponses sortent dans n'importe quel ordre, et une boucle qui jette ce qu'elle ne cherche pas perd la réponse d'un appel voisin). `take(registry, invocation)` rend la première réponse à cet appel ; `take_final` passe et rend ses réponses `pending` ; `take_next(registry)` rend la première gardée, sinon la suivante de la file, une seule prise ; `take_all(registry)` rend tout. Un essai qui cherche plusieurs fois garde la même `KeptAnswers`. Dans `crates/t3dd_command/src/tests/mod.rs`, `answer_to` (message `NO_ANSWER`) est la seule recherche d'une réponse qui échoue avec message.
  - Pour les essais de la crate : le numéro de la piste principale s'écrit `TrackId::MAIN` partout (jamais une constante de plus) ; un drapeau de vie ou d'arrêt est levé par la garde `t3dd_base::test_support::Lift`, jamais par un `store` écrit à la main ; une attente est bornée par `TEST_WAIT_LIMIT` (`until_within`) ; un réveil qui compte ses réveils s'écrit une fois (`count_service_wakes`, qui vérifie que son réveil est bien le premier posé, `Registry::set_service_waker` n'en prenant qu'un).
  - Réponses : `call_now` / `answered_now` / `result_now` (un appel répondu tout de suite), `queued(ticket)` (l'invocation d'un appel qui attend ; une réponse immédiate fait échouer l'essai), `envelope_json`, `answer_json`.
  - Événements : `listen(registry, names, listener)` (sujets nommés, abonnés, trieur) et `Heard` (`of`, `all`, `since`) : les événements des sujets qu'un essai écoute, un plafond dépassé faisant échouer l'essai au lieu de couper en silence. Le classement par rang de sujet reste une fonction privée de `Heard`.
  - `refusals_written_again(dossier)` : rend les fichiers d'un hôte qui écrivent de nouveau l'un des quatre refus des clés de requête (§3.9.3), reconnu par les mots de son texte avant le premier deux-points ou par un message fait nommant l'un des codes `BUSY`, `TIMEOUT`, `ANSWER_TOO_LARGE`, `IO_FAILED`.
  - `written_as_kept(values: &[&dyn Reflect], kept: &str, texts_changed: &[&str]) -> Result<(), String>` : vrai quand les valeurs, toutes d'un type (sinon l'échec les nomme), s'écrivent dans `kept`, la forme que l'essai a prise de ce type avant un changement qui doit la laisser telle quelle : nom stable, empreinte (`shape_hash`), schéma sans textes, JSON de chaque valeur tel qu'une réponse l'écrit, ordre des champs compris. Avec les textes (`descriptions`), le schéma avec textes est comparé aussi, sauf pour les champs de `texts_changed`, dont la documentation doit différer et rester écrite. Une forme se prend sur le code d'avant le changement, jamais sur le code qu'elle éprouve ; elle ne se reprend que si la réponse change de forme exprès.
  - `read_back<T: Reflected>(value: &T) -> Result<T, String>` : écrit `value` comme une réponse l'écrit, la relit comme des arguments (champ inconnu refusé) ; sert à l'aller-retour des types à champs aplatis.
- **`MemoryStorage`** garde son type livré (stockage par défaut d'un registre sans stockage) : ses opérations restent livrées. Ses **quatorze leviers** (`fail_writes_after`, `exclusive_locks`, `apply_at_release`, `begun`, `locks_tried`, `unanswered`, `answer_later`, `release`, `held`, `snapshot`, `fail_removes`, `fail_removes_ending`, `hold_lock`, `listed`) sont sous les deux barrières, et tout l'état qu'ils commandent vit dans un seul champ, `levers: TestLevers`, sous la même barrière : hors de la barrière, `MemoryStorage` ne garde que ses fichiers et ses noms en attente ; `begin` répond tout de suite ; aucune opération ne prend de verrou ni d'atomique pour les leviers. `listed()` compte les lectures du dossier `pending/`.

