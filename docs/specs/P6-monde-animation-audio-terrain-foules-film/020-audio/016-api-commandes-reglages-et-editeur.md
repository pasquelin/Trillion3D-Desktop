# Audio — 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Aucun générique dans une API publique entre crates (D14) : traits objets,
identifiants, tranches. Les types du socle (`NameKey`, `RationalTime`, `Rate`, `Nanos`, `StableId`,
`AssetHandle`, `ErrorCode`) viennent de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et 018.

### 4.1 `t3dd_audio` : composants, jouer, lire l'état

```rust
// Components (ECS data, no Rc/Arc).
pub struct SoundEmitter {
    pub event: SoundEventId,            // cooked name, resolved at load
    pub autoplay: bool,
    pub parameters: [ParamValue; 4],    // named game parameters, by slot
    pub attenuation_from: Option<EntityId>, // optional: another entity's place
}
pub struct SoundListener { pub player: PlayerIndex, pub attenuation_offset: Vec3f, pub output: OutputIndex }
pub struct AcousticZone { pub shape: ZoneShape, pub inside: ZoneMix, pub outside: ZoneMix,
                          pub fade_in: GameDuration, pub fade_out: GameDuration,
                          pub reverb: Option<ReverbParams>, pub priority: i16, pub air: Option<AirState> }
pub struct AcousticSurface { pub material: AcousticMaterialId }
pub type AcousticMaterialId = u16;   // = `Material::id` of t3dd_physics_rules (027 §3.11, MATERIAL_ID_BITS, DEC-334); no second id

// Playing: always a named event, never a path (007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.16).
t3dd_base::define_handle! { pub struct SoundHandle; }    // over RawHandle (crates/t3dd_base/src/handle.rs); no new handle type
pub struct PlayRequest {
    pub event: SoundEventId,
    pub at: PlayDate,                    // when
    pub place: SoundPlace,               // where
    pub key: PresentationKey,            // 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.22.5: { source, kind, tick, rank }; de-duplication and seed
    pub params: [ParamValue; 4],
}
pub enum PlayDate {
    Earliest,
    Date(t3dd_command::DateTarget),      // crates/t3dd_command/src/play.rs: Tick, SequenceTime, AudioSample, Timecode; not redefined
    NextMusicBoundary { clock: MusicClockId, boundary: Boundary },   // the only form of our own: a musical boundary
}
pub enum SoundPlace { World(Vec3d), Attached(EntityId), Head, Screen }

pub trait AudioPlay {                                   // offered by the module to game systems
    fn play(&mut self, request: &PlayRequest) -> Result<SoundHandle, PlayRefusal>;  // never blocks; Refusal: unknown event, module off
    fn stop(&mut self, sound: SoundHandle, fade: Option<Duration>);
    fn set_param(&mut self, sound: SoundHandle, slot: u8, value: ParamValue);
    // R-PTC-10 of 026: a batch of named sounds, admitted in the order given (effects sort by instance and
    // birth index before the call); one admission pass, no reordering; refusals counted per batch.
    fn play_batch(&mut self, requests: &[PlayRequest], out: &mut [Result<SoundHandle, PlayRefusal>]);
    // Request of 016 (narration bus): a PCM stream written by another module (the `Speech` trait of 016),
    // played as a generated source on `bus`; the writer pushes frames into a SpscRing, never blocks.
    fn open_stream(&mut self, bus: BusId, rate: Rate, channels: u16) -> Result<(SoundHandle, PcmStreamWriter), PlayRefusal>;
}

// State read by the game, without lock, at any time (Q-3).
pub enum SoundState { Pending, Playing, Virtual, Paused, Ended, Refused(RefusalCause) }
pub enum RefusalCause { Distance, Occlusion, BusMuted, Budget, GroupFull, Starved, NotReady, ModuleOff }
pub struct SoundStateRow { pub state: SoundState, pub position: RationalTime, pub envelope_db: f32, pub age: Nanos }
pub trait SoundStateView { fn get(&self, sound: SoundHandle) -> Option<SoundStateRow>; fn read_age(&self) -> Nanos; }
```

### 4.2 `t3dd_audio` : périphérique, horloge, rappel

```rust
pub struct AudioDeviceFacts {
    pub name: NameKey, pub host: AudioHost, pub rate: Rate, pub channels: ChannelLayout,
    pub period_frames: u32, pub period_range: (u32, u32), pub output_latency: Nanos,
    pub form: OutputForm,                    // Headphones, Speakers, Bluetooth, Unknown
    pub epoch: u16,
}
pub enum AudioHost { CoreAudio, Wasapi, Alsa, AndroidNdk, Web, Console(NameKey) }
pub struct AudioClockReading { pub epoch: u16, pub frames: u64, pub rate: Rate }
pub trait AudioClock: Send + Sync { fn now(&self) -> AudioClockReading; }   // one atomic load

pub enum RealtimeClassState { Posed(PosedClass), Refused { reason: ErrorCode, fallback: ThreadClass }, NotNeeded }

// The render entry, the only code the device callback runs.
pub struct RenderContext<'a> { pub out: &'a mut [f32], pub frames: u32, pub info: CallbackTimes }
pub struct CallbackTimes { pub callback: Nanos, pub playback: Nanos }
// The render time of a period is read by t3dd_base::ThreadStopwatch (crates/t3dd_base/src/time.rs), started and
// lapped on the callback thread; no clock of our own.
pub trait AudioRenderer: Send { fn render(&mut self, cx: RenderContext<'_>); }   // no alloc, no lock, no syscall
```

### 4.3 `t3dd_audio` : commandes au rappel (internes au module, montrées pour les essais)

```rust
#[repr(C)] #[derive(Clone, Copy)]
pub struct RenderCommand { pub at: u64, pub epoch: u16, pub kind: CommandKind, pub flags: u8, pub target: u32, pub payload: [u8; 32] } // 48 bytes
#[repr(C)] #[derive(Clone, Copy)]
pub struct RenderFeedback { pub at: u64, pub kind: FeedbackKind, pub flags: u8, pub target: u32, pub payload: [u8; 18] } // 32 bytes
// `target` of a voice: the compact code of a RawHandle of the render's slot pool (index 16 bits,
// generation 16 bits); built from and checked against the RawHandle the planner holds; never a second kind of handle.
pub struct VoiceSlot(u32);
impl VoiceSlot { pub fn pack(raw: RawHandle) -> Option<VoiceSlot>; pub fn matches(self, raw: RawHandle) -> bool; }
pub enum CommandKind { StartVoice, VoiceParams, StopVoice, BusParams, SwapProgram, ClockCommand, Pause, Resume, MasterParams }
pub enum FeedbackKind { VoiceEnded, VoiceStarved, RenderTime, BusLevels, ProgramReleased, ClockState, Underrun }
```

### 4.4 `t3dd_audio_dsp` : noyaux

```rust
pub struct Block<'a> { pub channels: &'a mut [&'a mut [f32]], pub frames: u32 }   // planar, 64-byte aligned
pub trait DspNode: Send {                       // every node: no alloc after `prepare`, any frame count
    fn prepare(&mut self, rate: Rate, max_frames: u32);
    fn process(&mut self, input: &Block<'_>, output: &mut Block<'_>);
    fn tail_frames(&self) -> u32;               // for measured silence (Q-6)
    fn reset(&mut self);
}
pub struct SincInterpolator { /* phases, taps, Kaiser beta */ }
impl SincInterpolator {
    pub fn new(phases: u16, taps: u16, kaiser_beta: f32) -> Self;
    pub fn read(&self, source: &[f32], position: f64, ratio: f32) -> f32;        // ratio > 1 lowers the cut-off
    pub fn read_block(&self, source: &[f32], start: f64, step_from: f32, step_to: f32, out: &mut [f32]);
}
pub struct TruePeakLimiter { /* lookahead max filter, 4x oversampled detector, cascaded hold */ }
impl TruePeakLimiter {
    pub fn new(rate: Rate, channels: u16, lookahead_frames: u32, ceiling_dbtp: f32, release_ms: f32) -> Self;
    pub fn latency_frames(&self) -> u32;
    pub fn process(&mut self, block: &mut Block<'_>);
}
pub struct DelayNetworkReverb { /* lines, orthogonal matrix, 12-band attenuation EQ per line */ }
impl DelayNetworkReverb {
    pub fn new(rate: Rate, lines: u8, max_room_m: f32) -> Self;
    pub fn set_params(&mut self, params: &ReverbParams, ramp_frames: u32);      // coefficients only, never weighted fixed filters
}
pub struct ReverbParams { pub decay_s: [f32; 10], pub early_db: f32, pub late_db: f32, pub late_delay_ms: f32, pub size_m: f32 }
pub struct PartitionedConvolver { /* realfft, uniform partitions of the period */ }
pub struct AmbisonicEncoder { /* order 1..=3, SN3D, ACN */ }
pub struct MagLsBinauralDecoder { /* per-order table, built when the HRTF loads */ }
pub struct StructuralBinaural { /* interaural delay + head-shadow filter */ }
pub fn constant_power_pan(azimuth: f32, out: &mut [f32; 2]);
pub struct VbapPanner { /* speaker triangulation, built per layout */ }
pub struct LoudnessMeter { /* BS.1770-5: K filter, 400 ms blocks, gating */ }
```

### 4.5 `t3dd_audio_codecs`

```rust
pub trait SoundDecoder: Send {
    fn channels(&self) -> u16;
    fn rate(&self) -> Rate;
    fn decode_packet(&mut self, packet: &[u8], out: &mut [f32]) -> Result<u32, DecodeError>;   // frames written, no alloc
    fn reset(&mut self);                                       // before a pre-roll of 80 ms (RFC 7845 §4.6)
    fn preroll_frames(&self) -> u32;
}
pub fn opus_decoder(channels: u16) -> Box<dyn SoundDecoder>;   // the one the bench keeps
```

### 4.6 `t3dd_audio` : propagation, sons, horloges musicales

```rust
// Processor path: no batch type of ours. The service fills a t3dd_physics_query::QueryBatch (kind Ray, mode
// Closest or All { max }, reused from cycle to cycle) and reads HitColumns (distance, normal, material: u16),
// through QueryGate::lease_published + run, off the step (027 §3.8.4, §3.8.11 row « son : occlusion »).
// GPU path: the same columns, written by the background pass into buffers of ours (instance, primitive, t),
// the material read from the instance → AcousticMaterialId buffer the module keeps.
pub trait AcousticRaySource: Send + Sync {                   // two implementations: PhysicsRays, GpuRays
    fn submit(&self, batch: &t3dd_physics_query::QueryBatch, cycle: u64) -> RayTicket;  // never blocks
    fn poll(&self, ticket: RayTicket, out: &mut t3dd_physics_query::HitColumns) -> RayPoll;  // Ready, Pending, Failed(ErrorCode)
    fn path(&self) -> RayPath;                                // Gpu, Cpu
}

pub enum SoundForm { Decoded, Compressed, Streamed }
pub struct SoundAssetInfo { pub form: SoundForm, pub cooked_form: SoundForm, pub frames: u64, pub rate: Rate, pub channels: u16, pub bytes: u64 }

pub struct MusicClockId(pub u16);
pub enum Boundary { Beat, Bar, Fraction { num: u8, den: u8 }, Dotted(u8), Triplet(u8), Now }
pub trait MusicClocks {
    fn create(&mut self, tempo_bpm: RationalTime, meter: (u8, u8)) -> MusicClockId;
    fn schedule(&mut self, clock: MusicClockId, boundary: Boundary, action: ClockAction) -> Result<(), PlayRefusal>;
    fn state(&self, clock: MusicClockId) -> Option<MusicClockState>;      // without lock
}

pub trait SoundFieldRenderer: Send {                          // extension point (EX-23)
    fn render(&mut self, field: &Block<'_>, order: u8, head: Quatf, out: &mut Block<'_>);
}
pub trait RealtimeClassPoser: Send + Sync {                   // asked of 005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md (part 011)
    fn pose(&self, thread: ThreadRef) -> Result<PosedClass, ErrorCode>;
}
```

## 9. Surface de commande

Domaine `audio` (réservé, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3), grammaire et classes de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, enveloppe
`t3dd.result.v1`. Classes : `observe` (lecture), `control` (appliquée au point de service ou au cycle du
planificateur), `input` (commande de jeu, datée, rejouable). Aucun chemin de fichier comme argument de jeu.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `audio.status` | — | état du module, faits du périphérique, classe temps réel posée ou refusée, voix par sorte, budget, surcharge, sous-alimentations, latence courante | `observe` | non | — |
| `audio.device.list` | — | hôtes, appareils, taux, canaux, plages de périodes, forme | `observe` | non | — |
| `audio.device.select` | `output` (nom ou `system`) | appareil ouvert | `control` : réouverture sans perte (§3.7) | non | `audio.device_opened`, `audio.device_changed` |
| `audio.device.reopen` | `period_frames?`, `rate?` | faits relus | `control` | non | `audio.device_period_changed`, `audio.device_period_refused` |
| `audio.latency.get` | — | budget par étage (partie 012, §3.6), centiles mesurés, latence du matériel | `observe` | non | — |
| `audio.event.play` | `event`, `at` (date de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), `place`, `params` | `SoundHandle` | `input` (jeu) ou `control` (outil, aperçu) | non | `audio.sound_refused` |
| `audio.sound.stop` | `sound`, `fade_ms?` | — | `input` ou `control` | non | `audio.sound_ended` |
| `audio.sound.set_param` | `sound`, `name`, `value` | — | `input` | non | — |
| `audio.sound.get` | `sound` | ligne de `SoundStateView` | `observe` | non | — |
| `audio.stop_all` | `bus?`, `fade_ms?` | nombre de sons arrêtés | `control` | **oui** (confirmation de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `audio.sound_ended` × n |
| `audio.voice.list` | `filter?` (sorte, bus, émetteur) | voix réelles et virtuelles, audibilité, motif | `observe` | non | — |
| `audio.voice.why` | `sound` ou `emitter` | la cause de l'inaudibilité, avec ses chiffres (T-AUD-12) | `observe` | non | — |
| `audio.decision.journal` | `since_cycle?`, `limit?` | entrées du journal | `observe` | non | — |
| `audio.bus.list` | — | arbre, gains, pause, niveaux s'ils sont abonnés | `observe` | non | — |
| `audio.bus.get` | `bus` | gain, pause, effets, niveaux | `observe` | non | — |
| `audio.bus.set` | `bus`, `gain_db?`, `mute?`, `solo?`, `follows_game_time?` | — | `control`, en rampe | non | — |
| `audio.bus.meter.subscribe` | `bus`, `period_ms` | flux de niveaux et de sonie | `observe` (abonnement) | non | `audio.bus_levels` |
| `audio.snapshot.push` / `audio.snapshot.pop` | `snapshot`, `fade_ms?` | pile courante | `control` ou `input` | non | — |
| `audio.mix.reload` | — | version du programme | `control` | non | `audio.mix_swapped` |
| `audio.loudness.get` | `bus?` | sonie courte, intégrée, crête vraie, cible de la plateforme | `observe` | non | — |
| `audio.pause` / `audio.resume` | `scope` (`audio`, `game_buses`) | — | `control` | non | — |
| `audio.listener.list` | — | écouteurs, mode, zones, FDN | `observe` | non | — |
| `audio.listener.mode.set` | `per_player` ou `shared` | — | `control` | non | — |
| `audio.concurrency.list` / `audio.concurrency.set` | `group`, poids, limite, portée | groupe | `observe` / `control` | non | — |
| `audio.propagation.status` | — | chemin (carte, processeur, bloqué et pourquoi), rayons par cycle, retards, échecs | `observe` | non | — |
| `audio.propagation.path.set` | `gpu`, `cpu`, `auto` | chemin pris | `control` | non | `audio.propagation_path_changed` |
| `audio.propagation.debug` | `emitter?`, `rays: bool`, `etc: bool` | rayons et histogrammes pour la vue | `observe` | non | — |
| `audio.probes.bake` | `region?`, `rays?` | travail long, annulable, avec progression (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `control` (outil) | non | `audio.probes_baked` |
| `audio.probes.status` | — | sondes, couverture, âge | `observe` | non | — |
| `audio.hrtf.list` / `audio.hrtf.select` / `audio.hrtf.import` | `profile` ; `asset` d'un fichier SOFA cuit | profil courant | `control` (portée utilisateur) | non | `audio.hrtf_changed` |
| `audio.resident.status` | `sound?` | forme cuite et courante, taille, déclenchements | `observe` | non | — |
| `audio.codec.status` | — | décodeur retenu, conformité, coût mesuré | `observe` | non | — |
| `audio.music.clock.create` / `.start` / `.stop` / `.tempo` / `.get` | `clock`, `tempo`, `meter`, `boundary` | état sans verrou | `input` ou `control` | non | `audio.music_boundary` (abonnement) |
| `audio.music.schedule` | `clock`, `boundary`, `event` ou `layer`, `action` | — | `input` | non | — |
| `audio.render.offline` | `range`, `rate`, `stems`, `format` (`wav`, `bw64`, `iamf` si le module est pris), `destination` | travail long, annulable, reprenable, avec progression | `control` (outil) | non (écrit un fichier neuf ; écraser demande `overwrite: true`, destructrice) | `audio.offline_progress`, `audio.offline_done` |
| `audio.preview.set` | `on` | aperçu sonore de l'éditeur (interrupteur « Son en temps réel ») | `control` | non | — |
| `audio.stats.reset` | — | — | `control` | non | — |

**Événements** (abonnements de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) : `audio.line_started`, `audio.line_ended`,
`audio.caption` (demandes de 016 : sous-titres et légendes), `audio.sound_ended`, `audio.sound_refused`,
`audio.voice_stolen`, `audio.voice_starved`, `audio.stream_starved`, `audio.underrun`, `audio.overload`,
`audio.plan_over_budget`, `audio.device_opened`, `audio.device_changed`, `audio.device_period_changed`,
`audio.device_period_refused`, `audio.latency_warning`, `audio.realtime_refused`, `audio.mix_swapped`,
`audio.mix_cycle`, `audio.generated_silent`, `audio.propagation_path_changed`, `audio.probes_baked`,
`audio.hrtf_changed`, `audio.music_boundary`, `audio.offline_progress`, `audio.offline_done`.

Rien n'est accessible seulement par l'interface graphique. Aucune action ne reste sans commande.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Préfixe `audio.`. « Règle » = défaut calculé des faits lus
(DEC-105). Les réglages de 017 (`stream.sound.*`) et de l'ordonnanceur (`task.*`) ne sont pas redéclarés.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `audio.enabled` | booléen | vrai (module actif par défaut) | — | — | projet, utilisateur | immédiat | — |
| `audio.device.output` | texte | `system` | nom ou `system` | — | utilisateur | immédiat (réouverture) | — |
| `audio.device.rate` | entier ou `auto` | `auto` : taux du périphérique (DEC-333) | 8 000 à 384 000 | Hz | projet, utilisateur | réouverture | — |
| `audio.device.min_period_frames` | entier ou `auto` | `auto` : 128 trames à 48 kHz, à l'échelle du taux (128 au plus bas du pilote de base de Windows) | 16 à 8 192 | trames | plateforme, utilisateur | réouverture | — |
| `audio.device.max_period_frames` | entier ou `auto` | `auto` : le maximum de la plage lue, au plus 4 096 | 64 à 16 384 | trames | plateforme | réouverture | — |
| `audio.device.grow_step_frames` | entier ou `auto` | `auto` : la rafale lue, sinon 32 | 8 à 1 024 | trames | plateforme | immédiat | — |
| `audio.device.shrink_after_s` | entier | 60 (à mesurer, B-AUD-2) | 5 à 3 600 | s | plateforme | immédiat | — |
| `audio.device.poll_ms` | entier | 1 000 | 100 à 10 000 | ms | plateforme | immédiat | — |
| `audio.device.switch_fade_ms` | flottant | 10 | 1 à 100 | ms | projet | immédiat | — |
| `audio.output.form` | choix | `auto` (lu sous Windows et Apple ; `speakers` si inconnu). Sous Linux et Android, la forme n'est pas lue : la personne la choisit une fois dans la page `audio` des réglages, ou par `setting.set audio.output.form headphones` ; l'éditeur et le jeu proposent ce choix au premier lancement ; au casque, le binaural est actif par défaut (DEC-297, DEC-347) | `auto`, `headphones`, `speakers` | — | utilisateur | immédiat | — |
| `audio.thread.plan_class` | classe | `critical` | classes de `t3dd_topology` | — | plateforme | rechargement | — |
| `audio.thread.device_class` | classe | `prompt` | idem | — | plateforme | rechargement | — |
| `audio.thread.rt_priority` | entier | 50 (Linux, FIFO ; à mesurer) | 1 à 99 | — | plateforme | rechargement | — |
| `audio.render.quantum_frames` | entier | 256 | 16 à 4 096 | trames | moteur | réouverture | — |
| `audio.render.command_capacity` | entier | 4 096 | 256 à 65 536 | cases | projet | réouverture | — |
| `audio.render.feedback_capacity` | entier | 4 096 | 256 à 65 536 | cases | projet | réouverture | — |
| `audio.render.dated_per_period` | entier | 256 | 16 à 4 096 | commandes | projet | réouverture | — |
| `audio.render.budget_fraction` | flottant | 0,5 | 0,1 à 0,9 | fraction de période | plateforme | immédiat | bas 0,35 ; moyen 0,5 ; haut 0,6 ; sans plafond 0,7 |
| `audio.render.overload_periods` | entier | 4 | 1 à 100 | périodes | projet | immédiat | — |
| `audio.render.recover_ms` | entier | 2 000 | 100 à 60 000 | ms | projet | immédiat | — |
| `audio.render.helper_threads` | entier | 0 (B-AUD-20 décide) | 0 à 8 | fils | plateforme | réouverture | — |
| `audio.plan.period` | durée ou `auto` | `auto` : une période du périphérique, bornée à 2 à 10 ms | 1 à 50 | ms | plateforme | immédiat | — |
| `audio.plan.budget_fraction` | flottant | 0,25 | 0,05 à 0,9 | fraction | plateforme | immédiat | — |
| `audio.plan.parallel_min` | entier | 256 | 16 à 1 000 000 | émetteurs | moteur | immédiat | — |
| `audio.plan.extrapolate_max_ms` | entier | 50 | 0 à 1 000 | ms | projet | immédiat | — |
| `audio.device.start_silence_periods` | entier | 2 | 0 à 64 | périodes | moteur | réouverture | — |
| `audio.prepare.packets_per_step` | entier | 50 (une seconde de trames de 20 ms) | 1 à 10 000 | paquets | moteur | immédiat | — |
| `audio.schedule.lead` | durée ou `auto` | `auto` : une période du périphérique | 0 à 100 | ms | projet | immédiat | — |
| `audio.sync.target` | choix | `earliest` | `earliest`, `image` | — | projet, séquence | immédiat | — |
| `audio.clock.fit_window` | durée | 2 s | 0,1 à 60 | s | moteur | immédiat | — |
| `audio.clock.drive_frames` | entier | 0 (l'audio ne dirige pas la boucle) | 0 à 16 384 | trames | projet | immédiat | — |
| `audio.latency.warn_ms` | flottant | 40 | 5 à 500 | ms | utilisateur | immédiat | — |
| `audio.idle.mode` | choix | `on_battery` | `off`, `on_battery`, `always` | — | utilisateur | immédiat | — |
| `audio.idle.enlarge_after_ms` | entier | 2 000 | 100 à 60 000 | ms | plateforme | immédiat | — |
| `audio.idle.period_frames` | entier ou `auto` | `auto` : la plus grande période offerte, au plus 1 024 | 128 à 8 192 | trames | plateforme | immédiat | — |
| `audio.voices.slots` | entier ou `auto` | `auto` : budgets plus réserve, au plus 4 096 | 16 à 65 536 | emplacements | projet | réouverture | — |
| `audio.voices.max_full` | entier ou `auto` | `auto` : ce que le budget permet, au plus 256 | 0 à 4 096 | voix | projet | immédiat | bas 16 ; moyen 32 ; haut 64 ; sans plafond `auto` |
| `audio.voices.fade_reserve` | entier | 32 | 0 à 1 024 | emplacements | projet | réouverture | — |
| `audio.voice.fade_in_frames` | entier | 32 | 0 à 4 800 | trames | projet | immédiat | — |
| `audio.voice.fade_out_frames` | entier | 240 (5 ms à 48 kHz ; à mesurer à l'écoute) | 16 à 48 000 | trames | projet | immédiat | — |
| `audio.voice.light_taps` | entier | 8 | 2 à 32 | points | projet | immédiat | bas 4 ; moyen 8 ; haut 16 |
| `audio.voice.audible_floor_db` | flottant | −60 (sous le niveau du bus principal ; jamais au-dessus de −90 dBFS) | −120 à −20 | dB | projet | immédiat | — |
| `audio.voice.hysteresis_db` | flottant | 3 | 0 à 20 | dB | projet | immédiat | — |
| `audio.voice.preroll_margin_db` | flottant | 6 | 0 à 30 | dB | projet | immédiat | — |
| `audio.resample.phases` | entier | 256 | 16 à 4 096 | phases | moteur | réouverture | — |
| `audio.resample.taps` | entier | 32 (sinc à 31 points) | 8 à 128 | points | projet | immédiat | bas 16 ; moyen 32 ; haut 64 |
| `audio.pitch.min` / `audio.pitch.max` | flottant | 0,25 / 4 (à mesurer, B-AUD-17) | 1/16 à 1 / 1 à 16 | rapport | projet | immédiat | — |
| `audio.mix.swap_fade_ms` | flottant | 10 | 0 à 500 | ms | projet | immédiat | — |
| `audio.master.headroom_db` | flottant | 0 | −24 à 0 | dB | plateforme | immédiat | — |
| `audio.master.limiter.lookahead_frames` | entier | 64 (Hämäläinen 2002 : « 64 donne déjà de bons résultats », sans écoute) | 0 à 1 024 | trames | projet | réouverture | — |
| `audio.master.limiter.ceiling_dbtp` | flottant | −1 | −12 à 0 | dBTP | plateforme | immédiat | — |
| `audio.master.limiter.release_ms` | flottant | 80 (à mesurer, B-AUD-18) | 5 à 2 000 | ms | projet | immédiat | — |
| `audio.loudness.target_lkfs` | flottant | par plateforme : −24 de salon, −18 portable (sources secondaires, à relire) | −40 à −10 | LKFS | plateforme | immédiat | — |
| `audio.decision.journal_capacity` | entier | 16 384 | 0 à 1 048 576 | entrées | projet | rechargement | — |
| `audio.rollback.fade_ms` | flottant | 20 | 0 à 500 | ms | projet | immédiat | — |
| `audio.listeners.mode` | choix | `shared` | `shared`, `per_player` | — | projet | immédiat | — |
| `audio.listeners.outputs` | entier | 1 | 1 à 8 | sorties | projet | réouverture | — |
| `audio.distance.edge_fade_m` | flottant | 0,1 × la distance maximale | 0 à 1 000 | m | projet | immédiat | — |
| `audio.air.temperature_c` | flottant | 20 | −50 à 60 | °C | scène, zone | immédiat | — |
| `audio.air.humidity_pct` | flottant | 50 | 0 à 100 | % | scène, zone | immédiat | — |
| `audio.air.speed_of_sound` | flottant ou `auto` | `auto` : calculée de la température | 100 à 2 000 | m/s | projet, catégorie | immédiat | — |
| `audio.doppler.amount` | flottant | 1 (physique, DEC-333) | 0 à 1 | — | catégorie | immédiat | — |
| `audio.doppler.history_ms` | entier | 250 | 0 à 2 000 | ms | projet | réouverture | — |
| `audio.propagation.delay` | choix | `physical` (DEC-347 : physique par défaut, adouci par le curseur de réalisme) | `physical`, `none` | — | catégorie | immédiat | — |
| `audio.motion.jump_speed_mps` | flottant ou `auto` | `auto` : 0,9 × c | 10 à 10 000 | m/s | projet | immédiat | — |
| `audio.motion.jump_fade_ms` | flottant | 20 | 1 à 200 | ms | projet | immédiat | — |
| `audio.spatial.hrtf_taps` | entier | 256 | 32 à 1 024 | points | projet | rechargement | bas 128 ; moyen 256 ; haut 512 |
| `audio.spatial.hrtf_taps_min` | entier | 64 | 16 à 512 | points | projet | immédiat | — |
| `audio.spatial.hrtf_profile` | texte | profil ouvert livré par défaut (après lecture des licences) | profils listés | — | utilisateur | immédiat | — |
| `audio.spatial.ambisonic_order` | entier | 2 (à choisir à l'écoute, B-AUD-8) | 1 à 3 | ordre | projet | rechargement | bas 1 ; moyen 2 ; haut 3 |
| `audio.category.<nom>.realism.<effet>` | flottant | 1 (physique, DEC-337) | 0 à 1 | — | projet | immédiat | — |
| `audio.propagation.path` | choix | `auto` | `auto`, `gpu`, `cpu`, `off` | — | projet, utilisateur | immédiat | — |
| `audio.propagation.min_interval_ms` | durée ou `auto` | `auto` : un pas | 1 à 1 000 | ms | projet | immédiat | — |
| `audio.propagation.max_interval_ms` | entier | 200 | 10 à 5 000 | ms | projet | immédiat | bas 400 ; moyen 200 ; haut 100 |
| `audio.propagation.budget_ms` | flottant | 0,3 (carte, par image) ; 0,5 (processeur, par cycle) | 0 à 10 | ms | plateforme | immédiat | bas ÷ 2 ; haut × 2 |
| `audio.propagation.rays_per_batch` | entier | 256 | 32 à 65 536 | rayons | moteur | immédiat | — |
| `audio.propagation.occlusion_rays` | entier | 8 | 1 à 64 | rayons | projet | immédiat | bas 4 ; moyen 8 ; haut 16 |
| `audio.reverb.lines` | entier | 16 | 4 à 64 | lignes | projet | rechargement | bas 8 ; moyen 16 ; haut 32 |
| `audio.reverb.max_source_groups` | entier | 2 | 0 à 16 | groupes | projet | immédiat | — |
| `audio.reverb.early_taps` | entier | 8 | 0 à 64 | réflexions | projet | immédiat | bas 4 ; moyen 8 ; haut 16 |
| `audio.reverb.etc_smoothing_ms` | flottant | 500 | 10 à 10 000 | ms | projet | immédiat | — |
| `audio.probes.spacing_m` | flottant | 4 | 0,5 à 64 | m | projet | cuisson | — |
| `audio.probes.rays` | entier | 16 384 | 256 à 1 048 576 | rayons | projet | cuisson | — |
| `audio.resident.budget_bytes` | entier ou `auto` | `auto` : 1/256 de la mémoire physique, borné à 8 Mio et 2 Gio | 1 Mio à 64 Gio | octets | plateforme | immédiat | — |
| `audio.resident.max_decoded_kib` | entier | 512 (Q-5 ; à mesurer, `bench/audio-formes`) | 16 à 65 536 | Kio | projet | cuisson | — |
| `audio.resident.sample_format` | choix | `i16` (DEC-347) | `i16`, `f32` | — | projet | rechargement | — |
| `audio.resident.promote_triggers_per_min` | flottant | 6 | 0 à 10 000 | déclenchements par minute | projet | immédiat | — |
| `audio.resident.trim_age_s` | entier | 30 | 1 à 3 600 | s | plateforme | immédiat | — |
| `audio.stream.min_seconds` | flottant | 20 (Q-5 ; à mesurer) | 1 à 3 600 | s | projet | cuisson | — |
| `audio.decode.head_ms` | entier | 100 (couvre l'avance de décodage) | 0 à 2 000 | ms | projet | cuisson | — |
| `audio.decode.ahead_ms` | entier | 60 | 10 à 2 000 | ms | projet | réouverture | — |
| `audio.cook.rate` | entier | 48 000 | 8 000 à 192 000 | Hz | projet | cuisson | — |
| `audio.cook.opus_kbps_per_channel` | flottant | 64 (à choisir à l'écoute) | 6 à 256 | kb/s | projet, asset | cuisson | — |
| `audio.cook.descriptor_window_ms` | entier | 100 | 10 à 1 000 | ms | projet | cuisson | — |
| `audio.graph.max_bytes` | entier | 262 144 | 4 096 à 16 Mio | octets | projet | rechargement | — |
| `audio.graph.silent_ms` | entier | 500 | 10 à 60 000 | ms | projet | immédiat | — |
| `audio.music.prepare_ms` | durée ou `auto` | `auto` : avance de datation + avance de décodage de la forme | 0 à 2 000 | ms | horloge | immédiat | — |
| `audio.impact.min_speed_mps` | flottant ou `auto` | `auto` : la valeur de `physics.events.hit_speed_mps` (1 m/s, réglage de 027 qui filtre déjà les `ContactHit`) ; une valeur plus haute ne garde que les chocs plus forts | 0 à 1 000 | m/s | projet, événement | immédiat | — |
| `audio.reverb.etc_bins` | entier | 32 (cases de l'histogramme énergie-temps, de 0 à `audio.reverb.etc_span_ms`) | 8 à 256 | cases | projet | rechargement | bas 16 ; moyen 32 ; haut 64 |
| `audio.reverb.etc_span_ms` | entier | 2 000 (couvre la décroissance de 60 dB d'une grande salle) | 100 à 10 000 | ms | projet | rechargement | — |
| `audio.reverb.etc_bands` | entier | 8 (octaves de 63 Hz à 8 kHz, lues par régression puis étendues aux 10 bandes des sondes) | 3 à 10 | bandes | projet | rechargement | — |
| `audio.reverb.attenuation_sections` | entier | 12 (Ibnyahya et Reiss, DAFx 2025 : 12 bandes égalent une référence de 31 bandes) | 3 à 31 | sections en cascade | projet | rechargement | bas 6 ; moyen 12 ; haut 12 |
| `audio.render.degrade_taps` | liste d'entiers | 32, 16, 8 (paliers de l'interpolateur en surcharge ; 32 = sinc de 31 points, puis moitiés) | chaque palier 2 à 128 | points | projet | immédiat | — |
| `audio.offline.budget_fraction` | flottant | 8 | 1 à 1 000 | périodes | outil | immédiat | — |
| `audio.offline.rays_scale` | flottant | 4 | 1 à 64 | facteur | outil | immédiat | — |
| `audio.offline.stems` | liste de bus | le bus principal | bus du projet | — | outil | immédiat | — |

**Constantes gardées en dur**, et pourquoi :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille d'une commande et d'un retour | 48 et 32 octets | format binaire de l'anneau ; une taille réglable changerait le type |
| pré-roulement d'Opus | 3 840 trames à 48 kHz (80 ms) | norme (RFC 7845 §4.6) |
| suréchantillonnage de la crête vraie | ×4 | norme (BS.1770-5, annexe 2) ; « similaire ou supérieure » permis : un ×8 viendrait par un réglage si un banc le demande |
| blocs de sonie | 400 ms, 75 % de recouvrement, seuils −70 LKFS et −10 LU | norme (BS.1770-5) |
| bandes d'occlusion et de matériaux | 3 | format des tables de matériaux et des résultats de rayons |
| bandes de décroissance de la réverbération | 10 octaves | format des sondes cuites |
| normalisation et ordre des canaux ambisoniques | SN3D, ACN | format des ambiances cuites |

### Dans l'éditeur

Décision : DEC-063. Les panneaux vivent dans `t3dd_editor` (fichiers neufs) et emploient **les composants
partagés** (DEC-265) : aucun champ dessiné à la main. Chaque action appelle une commande de la table
ci-dessus.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| réglages du son (périphérique, latence, voix, propagation, HRTF) | la page `audio` **existante** des réglages, remplie par les vrais réglages `audio.*` (les lignes d'exemple partent) | `t3dd_editor` (`config.rs`, `sample_data.rs` : lignes remplacées) | `audio-editeur-mixage` | `setting.*`, `audio.device.list`, `audio.device.select`, `audio.hrtf.select` |
| **mixage** : arbre des bus, fondeurs, muet, solo, mètres de crête, sonie courte et intégrée, cible de la plateforme, instantanés | panneau | `t3dd_editor` (`panels/audio_mix.rs`, neuf) | `audio-editeur-mixage` | `audio.bus.*`, `audio.bus.meter.subscribe`, `audio.loudness.get`, `audio.snapshot.*`, `audio.mix.reload` |
| **auditeur** : écouter depuis un point de la vue ; voix réelles et virtuelles ; « pourquoi ce son est-il inaudible ? » ; journal de décision | panneau, plus un outil de la vue 3D | `t3dd_editor` (`panels/audio_listener.rs`, `tools/audio_listen.rs`, neufs) | `audio-editeur-auditeur` | `audio.voice.list`, `audio.voice.why`, `audio.decision.journal`, `audio.listener.*` |
| **propagation** : rayons, chemins diffractés, histogrammes, sondes, zones | vue de diagnostic dans la vue 3D | `t3dd_editor` (`views/audio_propagation.rs`, neuf) | `audio-editeur-auditeur` | `audio.propagation.debug`, `audio.propagation.status`, `audio.probes.*` |
| **événements sonores** : variantes, poids, couches, admission, distance, essai d'écoute | panneau d'asset | `t3dd_editor` (`panels/sound_event.rs`, neuf) | `audio-editeur-evenements` | `audio.event.play` (aperçu), commandes d'édition d'asset de 018 |
| **graphe sonore** | éditeur de graphe (le composant de graphe partagé, s'il existe ; sinon demandé, DEC-265) | `t3dd_editor` (`panels/sound_graph.rs`, neuf) | `audio-editeur-evenements` | commandes d'édition d'asset, `audio.event.play` |
| **horloges musicales** | lignes d'inspecteur et vue de la grille | `t3dd_editor` | `audio-editeur-evenements` | `audio.music.*` |
| **zones** | l'objet placé « Volume audio » **existant** crée une `AcousticZone` ; lignes d'inspecteur | `t3dd_editor` (`shell.rs` : l'entrée inerte devient active) | `audio-editeur-auditeur` | édition de composants de l'ECS |
| **rendu hors temps réel** | dialogue d'export | `t3dd_editor` | `audio-hors-temps-reel` | `audio.render.offline` |
| aperçu sonore | interrupteur existant « Son en temps réel » du menu | `t3dd_editor` (`shell.rs`) | `audio-editeur-mixage` | `audio.preview.set` |

Rien n'est accessible uniquement par ces panneaux.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Son de l'essai** | jouer le son du jeu dans l'éditeur | oui | personne | oui | tout | spec 020 (issue 335) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Son au lancement** | couper le son ou choisir ses tampons | allumé | personne | non : lu au lancement | tout | spec 020 (issue 340) |

### Audio

**But (issue 347), à prouver par un essai** : Le projet choisit la qualité et le mélange des sons, par plateforme. Le joueur choisit ses volumes et son appareil.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Volumes sonores** | choisir général, musique, effets, voix et ambiance | 1 | personne | oui | tout | spec 020 (issue 347) |
| **Appareil de sortie** | choisir l'appareil, ou suivre le système | système | personne | oui | tout | spec 020 (issue 347) |
| **Son sans premier plan** | choisir le volume quand une autre fenêtre est devant | 1 dans le jeu, 0 dans l'éditeur | projet, personne | oui | tout | spec 020 (issue 347) |
| **Écoute au casque** | allumer le son placé autour de la tête | oui | personne | oui | tout ; DEC-347 garde « oui » ; l'issue 347 demandait « non » | spec 020 (issue 347) |
| **Qualité du son choisie** | choisir le palier de son | haut | personne | oui | tout | spec 020 (issue 347) |
| **Fréquence du son** | choisir le nombre de points par seconde | celle de l'appareil | projet, plateforme | oui | tout ; DEC-333 garde « celle de l'appareil » ; l'issue 347 demandait « 48 000 » | spec 020 (issue 347) |
| **Tampon de son** | choisir taille et nombre : retard court ou marge | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Nombre de sons joués ensemble** | choisir la limite | 32 | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Fils de calcul du son** `audio.render.helper_threads` | choisir leur nombre | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Module de son** `audio.enabled` | choisir le module, et ses services de placement et d'écho | livré | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Bornes de hauteur** | choisir grave et aigu les plus forts | 0,4 à 2 | projet | oui | tout | spec 020 (issue 347) |
| **Son muet calculé** | continuer un son devenu muet | non | projet | oui | tout | spec 020 (issue 347) |
| **Son placé sur plusieurs enceintes** | choisir la règle de partage et l'enceinte du centre | égale puissance | projet | oui | tout | spec 020 (issue 347) |
| **Marge avant saturation** | choisir la marge de niveau | 0 dB | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Étirement et hauteur** | choisir l'outil et le nombre préparé | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Réserve des voix d'instrument** | choisir le nombre de voix par instrument | auto | projet | oui | tout | (issue 347) |
| **Voies de mélange du projet** | choisir voie principale, écho, égaliseur et voix | livrées | projet | oui | tout | spec 020 (issue 347) |
| **Familles de sons** | choisir la famille par défaut du jeu, des films et de la voix | livrées | projet | oui | tout | spec 020 (issue 347) |
| **Règle du nombre de copies** | choisir la règle par défaut d'un même son | 16 | projet | oui | tout | spec 020 (issue 347) |
| **Paramètres qui pilotent le mélange** | créer des paramètres liés au jeu | aucun | projet | oui | tout | spec 020 (issue 347) |
| **Mélange de départ** | choisir le mélange de base du projet et de la scène | neutre | projet, scène | oui | tout | spec 020 (issue 347) |
| **Son caché par un mur** | choisir la fréquence du contrôle | 0,25 s | projet | oui | tout | spec 020 (issue 347) |
| **Écho de la scène** | choisir écho et volume hors des zones | aucun | scène | oui | tout | spec 020 (issue 347) |
| **Ambiance dedans et dehors** | choisir volumes, filtres et temps de passage | neutre | scène | oui | tout | spec 020 (issue 347) |
| **Paysage sonore** | choisir la palette, la finesse et ses dessins | éteint | projet | oui | tout | spec 020 (issue 347) |
| **Compression par défaut** | choisir format et qualité | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Sons lus par morceaux** | choisir le cache et la taille des morceaux | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Nom des dialogues** | choisir la forme du nom des fichiers | par langue | projet | oui | tout | (issue 347) |
| **Sons rangés** | déclarer les dossiers de sons construits | aucun | projet | oui | tout | spec 020 (issue 347) |
| **Sons de l'éditeur** | jouer un son à la fin d'une action ou d'un essai | oui | personne | oui | tout | (issue 347) |
| **Son de la scène dans l'éditeur** | jouer les sons de la scène pendant le travail | non | personne | oui | tout | spec 020 (issue 347) |
| **Son pendant l'essai** | choisir quel joueur s'entend, et sa qualité | le premier | personne | oui | tout | spec 020 (issue 347) |
| **Écoute d'essai** | choisir page, plateforme et voie d'écoute | celles du projet | personne | oui | tout | (issue 347) |
| **Couper ou isoler un son** | couper un son, ou n'entendre que lui | aucun | personne | oui | tout | spec 020 (issue 347) |
| **Baisse avec la distance dans l'aperçu** | appliquer la distance dans l'aperçu | non | personne | oui | tout | spec 020 (issue 347) |
| **Portée des sons montrée** | montrer la portée dans la vue | choisis | personne | oui | tout | spec 020 (issue 347) |
| **Contenus de son dans le menu** | épingler les sortes les plus employées | livrés | personne | oui | tout | (issue 347) |
| **Couleurs du graphe de sons** | choisir la couleur de chaque sorte de prise | livrées | personne | oui | tout | (issue 347) |
| **Dessin d'une onde** | choisir couleurs, grille et graduations | charte | personne | oui | tout | (issue 347) |
| **Travail sur une onde** | choisir fondu, canaux, bruit et place du résultat | droit | personne | oui | tout | (issue 347) |
| **Micro employé** | choisir l'appareil, le gain et les canaux | système | personne | oui | tout | (issue 347) |
| **Rangement des prises** | choisir nom, dossier et piste d'une prise | livrés | projet | oui | tout | (issue 347) |
| **Calcul du son, valeurs avancées** | choisir tampons, voix, priorité et arrêt | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Sons fabriqués par graphe, valeurs avancées** | choisir cadence, réserve et contrôle | auto | projet | oui | tout | spec 020 (issue 347) |
| **Sons lus par morceaux, valeurs avancées** | choisir réserve, morceaux et priorité | auto | projet, plateforme | oui | tout | spec 020 (issue 347) |
| **Accord avec la musique** | choisir horloge, avance et correction | livré | projet | oui | tout | spec 020 (issue 347) |
| **Hauteur et effets du son, valeurs avancées** | choisir méthode, fenêtre et qualité | livrées | projet, plateforme | oui | tout | spec 020 (issue 347) |

### Vidéo et média

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Son d'une vidéo** | employer le son du moteur ou du système | moteur | projet | oui | tout | spec 020 (issue 357) |

### Contenus préparés et jeu livré

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Son et cadence de cette plateforme** | choisir la fréquence de chaque palier de son | auto | plateforme | oui | tout | spec 020 (issue 358) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Son sur téléphone** | choisir fréquence, cache et qualité | auto | plateforme | oui | tout | spec 020 (issue 359) |
