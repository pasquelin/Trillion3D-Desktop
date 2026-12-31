# reglages — 4. API publique
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Aucun générique dans l'API du registre entre crates (D14) :
les ensembles de réglages passent par un objet de trait et une table statique, les
réglages par une référence statique. La seule forme générique, `KeyedSetting<T>`, est un
conteneur, comme ceux de `001-core-sommaire-et-validation.md` §4.

```rust
// t3dd_settings_macros
#[proc_macro_derive(Settings, attributes(settings, setting))]   // emits a static SettingSetDecl and the impl below
#[proc_macro_derive(SettingChoice)]                               // closed choices; variant names in snake_case

// t3dd_settings — what a declaration produces (static data)
pub struct SettingSetDecl {
    pub domain: &'static str, pub type_name: &'static str, pub group: GroupName,
    pub settings: &'static [SettingDecl],
    pub new_default: fn(&DefaultContext<'_>) -> Box<dyn SettingSetValue>,   // host profile and facts, for `by_host` and `derived`
    pub check: Option<fn(&dyn SettingSetValue) -> Result<(), CombinationError>>,
}
pub struct SettingDecl { /* path, ty: &'static TypeDesc (reflection: bounds, unit, doc), default: DefaultRule,
                            machine: MachineRule, origin: DefaultOrigin, sources: SourceSet, writer: Writer,
                            scope: Scope, simulation: bool, takes_effect: TakesEffect, group, rebuilds, keys,
                            since, renamed_from, deprecated */ }
pub enum DefaultRule { Fixed(SettingValue), ByHost { development: SettingValue, shipped: SettingValue },
                       Derived { rule: fn(&FactView<'_>) -> SettingValue, reads: &'static [FactName] } }
pub enum Scope { Global, Track, Output, User }   // Output: second pass; User: third pass (one value per user profile)
pub struct UserProfileId(pub NameKey);          // a local person: console account, system user, profile made in the menu
pub enum Source { Declared, Project, Platform, Scene, User, Session }
pub enum Writer { Author, Player }
pub enum TakesEffect { NextBoundary, Reload { target: ReloadTarget, reason: &'static str }, Build { reason: &'static str } }
pub enum ReloadTarget { Resource(&'static str), Scene, Module, Host }
pub enum SettingValue { Bool(bool), Signed(i64), Unsigned(u64), Float(f64), Choice(u16), Vector([f32; 4]),
                        Text(Box<str>), List(Box<[SettingValue]>) }      // 24 bytes (checked by the trial)
pub struct SettingRef { pub set: &'static SettingSetDecl, pub field: FieldIndex }   // one constant per field
pub use t3dd_base::{TrackId, TickIndex};   // from the foundation (core-L1), not declared here

/// Implemented by the derive. Read and write by index: commands, provenance, publication.
pub trait SettingSetValue: Send + Sync + 'static {
    fn decl(&self) -> &'static SettingSetDecl;
    fn read(&self, field: FieldIndex) -> SettingValue;
    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch>;   // never converts
    fn as_any(&self) -> &dyn core::any::Any;
}
pub struct KeyedSetting<T> { /* Box<[T]> sized at freeze, indexed by the key id */ }
pub struct FieldBits;   // changed fields of one set, cleared at the next step 1c

// facts (DEC-105)
pub struct FactSet;     // typed facts, levels of any count, each with its provider and whether it can change
pub struct FactView<'f>;   // what a derived rule reads; test builds check it reads only its declared facts
pub struct CpuLevel { pub name: NameKey, pub available: u32, pub max: u32, pub l1d_bytes: u64, pub l2_bytes: u64, pub cores_per_l2: u32, pub threads_per_core: u32, pub available_cores: u32, pub frame_workers: u32 }   // one level of cpu.levels, from the fastest
impl CpuLevel { #[inline] pub fn units_in_use(&self) -> u32; pub fn fewest_cores_in_use(&self) -> u32; pub fn cores_in_use(&self) -> u32; }   // units: the least of available and max, the one test of a level in use; cores: the fewest that hold these units, then those the level says

// building, before the first frame (the façade)
pub struct SettingsBuilder;
impl SettingsBuilder {
    pub fn new(directory: &'static [KnownModule], host: HostKind, profile: HostProfile) -> Self;   // t3dd_base types (001-core-sommaire-et-validation.md §4)
    pub fn add_set(&mut self, module: ModuleName, set: &'static SettingSetDecl) -> Result<(), SettingsError>;
    pub fn add_facts(&mut self, facts: FactSet);
    pub fn add_source_file(&mut self, parsed: ParsedSettingsFile);       // parsed by a background task
    pub fn add_command_line(&mut self, arguments: &[RawSetting]);        // `--set`, `--settings-file`, `--fact`
    pub fn freeze(self) -> Result<(SettingsRegistry, FreezeReport), SettingsError>;
}

// the registry: one owner (held by the conductor, moved into the settings service task)
pub struct SettingsRegistry;
impl SettingsRegistry {
    pub fn current(&self, set: &'static SettingSetDecl, track: Option<TrackId>) -> &dyn SettingSetValue; // start, commands
    pub fn schema(&self) -> &SchemaBytes;                                                                // built once
    /// Called by node S2 of the service batch, after it created the world (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.8).
    pub fn track_born(&mut self, track: TrackId, scene: Option<PreparedSource>) -> TrackSnapshot;       // its copies
    /// Called by node S2 when it removes the track.
    pub fn track_removed(&mut self, track: TrackId);
    /// The settings service task: applies a batch in order, returns the version and the replies.
    pub fn apply_batch(&mut self, batch: &mut SettingsBatch, out: &mut VersionOut) -> Option<SettingsVersion>;
}
pub enum SettingsEntry { Write(WriteRequest), Clear(ClearRequest), SwapSource(PreparedSource),
                         Facts(FactSet), Reloaded(ReloadTarget), Read(ReadRequest) }
pub struct SettingsVersion { /* number; per track: a recycled buffer of (set, field, value) entries */ }
pub struct TrackDelta;   // what one track applies at step 1c; moved, never shared between tracks

/// Step 1c of a track (002-boucle-d-image/001-frame-sommaire-et-validation.md), on the boundary node that owns the world: no resolution, no lookup.
pub trait SettingsPublisher {
    fn apply_delta(&mut self, delta: &mut TrackDelta);   // field writes, version mark, changed bits; old texts moved out
}

// files, off the frame (background tasks); syntax by toml_edit (author files) or by our JSON reader
// (player file), meaning by the reflection reader
#[cfg(feature = "author-files")]   // the build setting setting.author_files (§3.13)
pub fn parse_settings_file(text: &str, origin: FileOrigin, index: &DeclIndex) -> ParsedSettingsFile;  // never panics
#[cfg(feature = "author-files")]
pub fn edit_settings_file(text: &str, edits: &[FileEdit]) -> Result<String, SettingsFileError>;       // keeps comments and order
pub fn parse_player_file(text: &str, origin: FileOrigin, index: &DeclIndex) -> ParsedSettingsFile;    // JSON; never panics
pub fn write_player_file(source: &SourceSnapshot, kept: &KeptEntries, out: &mut String);              // JSON, one key per line
/// Every entry of the last player file read that was not applied as written (unknown name, absent
/// module, removed setting, refused value, old name): its key, its original value text, its reason.
pub struct KeptEntries { /* per object: (key, original text, KeptReason), in reading order */ }
pub fn prepare_source(old: &SourceSnapshot, new: ParsedSettingsFile) -> PreparedSource;               // diff off the frame
```

Une structure de réglages publiée se lit dans un système par l'accès aux ressources de
l'ECS (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10) ; un code d'interface, un outil ou un test **écrit** un réglage
seulement par une commande (`setting.set`, avec un `SettingRef` et une valeur typée) : il
n'existe pas d'autre chemin d'écriture (REG-4), et un système de simulation n'en a aucun
(§3.10). `t3dd_settings` ne dépend pas de `t3dd_ecs` : la publication passe par le trait
`SettingsPublisher`, que le monde implémente.

**L'origine d'une valeur publiée.** Une copie dit aussi, pour chaque champ, si sa valeur vient
de la règle du réglage (`PublishedCopies::by_rule`, `sets_with_origin`).

- Une valeur vient de la règle quand son défaut est une règle, ou quand une source écrit
  `auto` (`Position::by_rule`). Une valeur écrite ne vient jamais de la règle, même égale.
- Un lecteur lit cette origine. Il ne la devine jamais en comparant deux valeurs.
- Quand l'origine change et que la valeur reste, la version porte l'origine seule
  (`TrackDelta::moves_values` rend alors `false`). Aucun champ n'est marqué changé, aucun
  événement `setting.changed` ne part, la version de la copie ne monte pas, rien ne se recharge.
- Une origine qui change seule part dans le sujet `setting.origin.changed` (`ORIGIN_CHANGED`), quand
  un client le suit : les mots de `setting.changed` (clé, source, cause, version, cible, appel), sans
  ancienne ni nouvelle valeur. Il suit tout changement de `Position`, la valeur restée, pour la valeur
  commune et pour chaque monde, sortie ou profil. Il prend le numéro de la passe, réservé pour lui
  quand aucune version ne part : un client le range après ce qu'il a lu avant. Le service dit au
  registre, à chaque lot et à chaque appel, si le sujet a un abonné
  (`SettingsRegistry::follow_origins`, et `follow_changes` pour `setting.changed`) : un client qui
  s'abonne pendant un lot, puis écrit, reçoit l'événement de son écriture, même appliquée dans ce lot
  (demande 307 ; essai `a_subscriber_come_during_the_lot_hears_the_call_made_after`). Sans abonné,
  rien n'est fait (`VersionOut::origin_events` reste vide). `setting.changed` garde sa promesse : il
  part seulement quand la valeur effective change. La fenêtre des réglages de l'éditeur le suit
  (demande 22) ; essais `an_origin_moved_alone_tells_its_followers_only`,
  `an_origin_moved_alone_by_auto_or_in_each_target_tells_its_target` (`t3dd_settings`) et
  `an_origin_moved_alone_by_another_caller_shows_in_the_open_window` (`t3dd_editor`).
- Les mots de `setting.changed` et de `setting.origin.changed` portent la source, et une marque :
  `SettingChangedEvent::told_by_source` (demande 91). La marque dit si la source suffit à nommer ce
  qui donne la valeur. La règle vit une seule fois, dans `Position::told_by_source`. La source suffit
  pour une valeur posée dans une source et pour le défaut. Elle ne suffit pas pour un profil (la
  source est celle de son sélecteur), une plateforme (son nom manque) ni une valeur imposée par un
  monde (elle compte pour la séance). Le client lit alors la position par `setting.get`. La marque
  prend le bit haut, libre, de l'octet de la source : aucun autre nombre ne bouge. L'agent qui
  conduit a accepté cet ajout au sujet public le 2026-12-21 (demande 91). Essai
  `an_event_says_when_its_source_is_not_the_whole_position`.
- **Choix fait en l'absence du mainteneur** (demande 22) : le sujet public `setting.origin.changed`.
  Raison : `setting.changed` garde sa promesse, il ne part pas pour une origine seule ; un sujet à
  part dit l'origine sans réveiller les copies ni les modules. La personne voit la marque « remise au défaut »
  suivre la valeur et son origine, sans rechargement.
- Une origine seule s'applique tout de suite, même pour un réglage qui attend un rechargement.
  Quand une autre valeur attend, la copie garde l'origine de la valeur en cours
  (`SettingsRegistry::running_by_rule`) ; le rechargement publie la valeur et son origine.
- Une valeur écrite égale à celle que la règle faisait attendre n'attend plus, quand son réglage
  prend effet tout de suite : elle entre en vigueur à la frontière suivante.
- L'ordonnanceur lit aussi l'origine de la valeur en cours (`SettingsRegistry::running_from`). Il
  garde sa propre règle pour un défaut et pour `auto`. Il prend la valeur en cours du registre dans
  trois cas : une source l'écrit, une source écrit celle qui attend, une limite de l'appareil la borne.
- Le cœur apprend aussi une origine qui change seule, même quand le défaut est une valeur fixe.
  La passe donne le rang du jeu dans `take_changed_sets`, une seule fois. `changed_set` ne rend rien
  pour ce rang : aucun module n'est prévenu. `set_decl` et `marked_decls` nomment le jeu.
- Le cœur relit alors les réglages de ce jeu. `task.preparation.status` et `task.topology.get`
  montrent donc la bonne origine dès le lot suivant.
- Le cœur croit les rangs qu'il reçoit, jamais les champs marqués. Un lot passé sans l'hôte lui est
  redit plus tard, quand une autre passe a déjà baissé ces marques.
- Un réglage par clé a une origine par clé. Son champ ne la porte pas dans les copies ;
  `setting.get` la dit.
- L'application d'une origine n'alloue rien et ne prend aucun verrou.

Technique vérifiée (DEC-313, 2026-12-20) : WPF range la source d'une valeur à part de la valeur
(`ValueSource.BaseValueSource`), et son rappel de changement suit la valeur effective
(`PropertyChangedCallback`). Sources : <https://learn.microsoft.com/en-us/dotnet/api/system.windows.valuesource>,
<https://learn.microsoft.com/en-us/dotnet/api/system.windows.propertychangedcallback>. Nous
publions en plus le changement de source seul, pour que le monde ne garde pas une origine périmée.

Contre-exemple : Firefox retire la valeur d'une personne quand elle égale le défaut, sauf pour une
préférence « sticky ». Sa documentation demande elle-même une notion claire de « retour au défaut ».
Source : <https://firefox-source-docs.mozilla.org/modules/libpref/index.html>. Nous gardons donc
l'origine écrite, et `auto` ou un effacement rend la valeur à la règle.

Ajouts de DEC-136 (§3.17), esquisses :

```rust
// `simulation` implies `scope = track` (checked by the macro)
impl SettingsRegistry {
    /// Impose on a client track the values of its authority, valid from `tick` (S1 or S2 only).
    pub fn impose(&mut self, track: TrackId, values: &ImposedValues, tick: TickIndex) -> Result<(), SettingsError>;
    pub fn release_imposed(&mut self, track: TrackId);                 // the track leaves its pair
    pub fn simulation_fingerprint(&self, track: TrackId) -> ContentHash;   // by name, canonical values
}
pub struct ImposedValues { /* (SettingRef, value) of the `simulation` settings of the authority */ }
// SettingsError gains: ImposedByAuthority { authority: TrackId }
```

