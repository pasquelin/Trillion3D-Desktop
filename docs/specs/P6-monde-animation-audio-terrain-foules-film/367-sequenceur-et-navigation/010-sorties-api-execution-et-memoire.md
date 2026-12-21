# Séquenceur et film — 3.16 à 3.18 : sorties d'image et vidéo ; 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire (partie 4)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

### 3.16 Les sorties d'image

**Toujours écrites : les suites d'images** (EX-16, `005` §2.9). Une sortie vidéo ne remplace jamais la
suite d'images : elle s'y ajoute.

| Format | Crate | Contenu | Défaut |
|--------|-------|---------|--------|
| EXR multicouche | `exr` 1.74.3 (BSD-3-Clause ; crates.io lu le 2026-12-18 ; « sans aucun `unsafe` » selon son dépôt, `005` §2.8) | une couche par passe ; 32 bits flottants (finale) ou 16 bits (`half`) ; fenêtre de données et d'affichage ; attributs : recette, code temporel, espace de travail, chromaticités | **ZIP** sans perte (DEC-358) |
| EXR d'aperçu | idem | mêmes couches | **DWAB** (DEC-358) ; écrit par `exr` depuis 1.74.2 (journal de la crate, `005` §2.8) |
| PNG | `png` 0.18.1 (MIT OR Apache-2.0 ; crates.io lu le 2026-12-18) | image d'affichage, 8 ou 16 bits | pour la vidéo et les aperçus rapides |
| WAV, BW64 | 020 (§3.49) | son de la plage | toujours, si la séquence a du son |

**Compression EXR.** ZIP par défaut ; PIZ au choix ; DWAB pour les aperçus ; HTJ2K seulement si un banc
le justifie : la crate ne l'écrit pas encore (`005` §2.8), et deux mesures publiées le disent plus lent
que ZIP au décodage (Pranckevičius, 2025-07-08 ; Valgaeren, 2026-02-02 ; `005` §2.8). Le banc
`prep-film-exr` mesure le débit d'écriture de ZIP, PIZ et DWAB sur la machine de mesure et vérifie la
relecture à l'identique.

**L'espace des valeurs.** L'EXR est en lumière linéaire, dans l'espace de travail du rendu, nommé par
son `ColorSpace` (`core.md` §3.13) dans l'en-tête, avec ses chromaticités. La gestion des couleurs
(OpenColorIO, ACES) n'est pas ici (§2.7) : ce design écrit ce que le rendu donne, et le dit.

**L'image d'affichage** (pour la vidéo et le PNG) vient de l'étage `ImageStage::Final` de 024
(`capture(view, stage, path)`, API §4.6), avec un **profil de sortie nommé** au lieu de l'écran de la
machine (`film.video.output_profile` : `sdr_rec709` par défaut, `hdr_pq` au choix ; demande à 024, §13).

### 3.16.1 La disposition d'un fichier EXR du film

| Élément | Contenu |
|---------|---------|
| couches | une par passe demandée : `rgba` (couleur), puis les passes de 014 §3.19 sous leur nom (`depth`, `normal`, `velocity`, `albedo`, `id.object`, `id.material`…) ; les noms de couche sont ceux du catalogue des passes de 014, jamais réécrits ici |
| type des canaux | `f32` pour la finale et les passes de géométrie ; `f16` au choix (`film.output.half`) pour la couleur |
| fenêtres | fenêtre d'affichage = définition de sortie ; fenêtre de données = la même (aucun débord en première version) |
| attributs standard | `chromaticities` (primaires et blanc de l'espace de travail), `framesPerSecond` (la `Rate` en fraction), `timeCode` (si la frise en porte un) |
| attributs du moteur | `t3dd.recipe` (recette en texte TOML), `t3dd.recipe_hash`, `t3dd.sample_key` (K, S), `t3dd.color_space` (nom du `ColorSpace`), `t3dd.sequence`, `t3dd.shot`, `t3dd.take` |
| découpe | lignes de balayage ; la taille des blocs ZIP est celle du format (16 lignes) |

Une image de 3 840 × 2 160 en RVBA non compressée pèse 132,7 Mo en 32 bits et 66,4 Mo en 16 bits
**[calcul]** ; le taux de ZIP sur nos images se mesure (`prep-film-exr`), aucun chiffre n'est promis
avant.

### 3.17 Les sorties vidéo, par l'encodeur du système

**La règle (DEC-358, DEC-332).** Le moteur ne contient **aucun codeur ni décodeur vidéo**. Il donne des
images à l'encodeur du système ou du pilote, dont le fabricant tient la licence **[inférence, `005`
§2.9]**. Aucun encodeur AV1 dans le moteur ; ni `rav1e` ni SVT-AV1 livrés. La voie reste hors de la
revendication 1 de US 11,539,979 B2 et hors des pools AV1, AVC et HEVC : nous n'écrivons aucune partie
d'un codec.

**L'étape `encode`.** Elle lit les images d'affichage écrites (§3.14), les donne à l'encodeur dans
l'ordre, et range le flux dans un conteneur. Les images d'affichage sont effacées à la fin (DEC-131).
Elle se refait en entier après une coupure.

| Plateforme | Encodeur | Codecs offerts (selon le matériel lu) | Conteneur | Crate-frontière | État |
|------------|----------|---------------------------------------|-----------|-----------------|------|
| macOS, iOS, iPadOS | VideoToolbox | H.264, HEVC ; ProRes sur les puces qui ont ses moteurs (M2 Max : deux moteurs, communiqué Apple 2023-01-17, `005` §2.9) ; AV1 : décodage seul sur M3 et M4, aucun encodage (pages d'Apple, `005` §2.9) | MOV, MP4 par AVAssetWriter | `t3dd_film_video_apple` (`objc2-video-toolbox` 0.3.2, `objc2-av-foundation` 0.3.2) | mesurable ici |
| Windows, Xbox | Media Foundation (transformations d'encodage du système et du pilote) | H.264, HEVC ; AV1 si une transformation matérielle existe | MP4 par l'écrivain de Media Foundation | `t3dd_film_video_windows` (`windows` 0.101.0) | conçu sans être mesuré |
| Linux | Vulkan Video (encodage H.264 et H.265 ; AV1 par `VK_KHR_video_encode_av1`, ratifiée le 2024-09-23, `005` §2.9, si le pilote l'expose) | selon le pilote | **Matroska écrit par nous** (RFC 9559, IETF, octobre 2024, lue le 2026-12-18) | `t3dd_film_video_vulkan` (`ash`) | conçu sans être mesuré |
| Android | MediaCodec | selon l'appareil | MP4 par MediaMuxer | `t3dd_film_video_android` (`ndk` 0.9.0) | conçu sans être mesuré |
| PlayStation | celui du kit | non vérifié | celui du kit | celle du kit | non vérifié |
| Web | — | — | — | — | sans objet : pas de film dans le navigateur |

**Le repli est visible (EX-16).** Un codec demandé qui n'existe pas sur la machine :

- l'essai à blanc le dit (`film.encoder_unavailable {codec, platform, offered}`) ;
- au rendu, les images sont faites, l'étape `encode` échoue avec ce code, et le résultat du travail le
  dit ; **aucun autre codec n'est pris en silence** ;
- `film.video.fallback` (défaut : vide) donne une liste de codecs de repli choisie par la personne ; le
  codec pris est écrit dans le résultat.

`film.encoders.list` lit, au démarrage de l'hôte `film`, ce que le système offre : codec, profils,
définition maximale, matériel ou logiciel. Rien n'est supposé (DEC-148).

**ProRes.** Seulement par l'encodeur du système (T-FILM-8) ; Apple liste les produits autorisés et dit
qu'une mise en œuvre non autorisée « peut » donner des erreurs (`005` §2.9). Nous n'en écrivons aucune.

**APV (`film_apv`).** Module **éteint** (DEC-358). Il n'est écrit qu'après la lecture de ses brevets ;
d'ici là, il est déclaré et refuse (`film.apv_not_cleared`). Écart dit au §13.

**Le conteneur Matroska.** Écrit en Rust par nous (`MatroskaWriter`, dans `t3dd_film`) d'après la RFC
9559 : en-tête EBML, segment, pistes, grappes, index. Il range un flux élémentaire et le son WAV de 020.
Il sert sous Linux, et partout où la personne le demande. Aucune crate de muxage n'est prise : `mp4`
0.14.0 est abandonné depuis 2023-08-01 ; `muxide` 0.5.0 tire `tokio`, `clap` et `serde_json` pour un
outil en ligne de commande (crates.io lu le 2026-12-18).

### 3.17.1 L'étape `encode`, pas à pas

1. Lire `film.encoders.list` ; choisir l'encodeur du codec demandé, ou le premier de
   `film.video.fallback` ; sinon échouer avec `film.encoder_unavailable` (les images restent).
2. Ouvrir une session de l'encodeur du système à la définition et à la cadence de sortie (la `Rate`
   exacte : 24000/1001 reste 24000/1001 dans le conteneur, jamais 23,976).
3. Pour chaque image valide, dans l'ordre : lire l'image d'affichage, la donner avec son instant
   (`RationalTime`), attendre que la file bornée de l'encodeur ait de la place.
4. Fermer la session ; ranger le flux et le son de 020 dans le conteneur ; écrire le conteneur par
   `persist`.
5. Effacer les images d'affichage (DEC-131) ; écrire le codec pris et l'encodeur (matériel ou logiciel du
   système) dans le résultat du travail.

### 3.18 Ce que le film ne fait pas

| Sujet | Pourquoi | Où |
|-------|----------|----|
| débruiteur | l'accumulation pure converge seule ; un débruiteur est un module de P10 (T-FILM-6) | P10 |
| encodeur logiciel | brevets et DEC-358 | jamais dans le moteur |
| JPEG, BMP | le PNG et l'EXR DWAB couvrent l'aperçu ; un format de moins à tenir | — |
| gestion des couleurs | design « sorties et couleur » du chantier, 024 §3.63 | ailleurs |
| piste LTC | régie de P9 (020 §3.49) | P9 |

## 4. API publique

Esquisses. Aucune générique dans une API publique entre crates (D14) : registres par pointeurs de
fonction et objets de trait.

```rust
// t3dd_sequence (module `sequence`)
pub struct SequenceModule;                         // ModuleEntry: declare, install, stop

#[derive(Component, Reflect)] pub struct SequenceTimeline { pub rate: Rate, pub start: RationalTime,
    pub end: RationalTime, pub working_scene: Option<DocumentRef>, pub timecode: Option<TimecodeFormat> }
#[derive(Component, Reflect)] pub struct SequenceBinding { pub name: NameKey, pub target: BindingTarget,
    pub frame: BindingFrame }
pub enum BindingTarget { Object(ObjectRef), Role { player: u8 }, Brought(ObjectRef) }
pub enum BindingFrame { World, Parent, Role }

#[derive(Component, Reflect)] pub struct SequencePlayer { pub sequence: AssetId, pub autoplay: Autoplay,
    pub loops: i32, pub speed: SpeedRatio, pub start_at: Option<RationalTime>, pub end_mode: EndMode,
    pub view: Option<NameKey>, pub priority: i16, pub cadence: PlayerCadence, pub allow_shots: bool,
    pub blocks_player_input: bool, pub hides_player: bool, pub hides_hud: bool,
    pub bindings: Vec<BindingOverride> }
#[derive(Component, Reflect)] pub struct SequenceHead { pub state: HeadState, pub anchor_step: TickIndex,
    pub anchor_time: RationalTime, pub speed: SpeedRatio, pub loops_left: i32, pub plan_version: u32 }
pub struct SpeedRatio { pub num: i32, pub den: u32 }
pub enum Autoplay { Off, OnWorldShown, OnEvent(NameKey) }
pub enum EndMode { Keep, Restore }
pub enum HeadState { Stopped, Playing, Paused }

pub struct TimeMap { pub section_start: RationalTime, pub offset: RationalTime,
    pub scale_num: i32, pub scale_den: u32 }       // composed and reduced at compile time
impl TimeMap {
    pub fn compose(self, inner: TimeMap) -> Result<TimeMap, SequenceError>;   // sequence.time_map_overflow
    pub fn tick_at(&self, at: RationalTime, curve_rate: Rate) -> (i64, f64);  // whole tick, part in [0, 1)
}

pub struct SectionGenreDesc {                       // registered by a module at install
    pub name: NameKey, pub key_schema: ReflectKey, pub writes_world: bool,
    pub compile: fn(&SectionCompileInput<'_>, &mut SectionOps) -> Result<(), SequenceError>,
}
pub fn register_section_genre(table: &mut SectionGenreTable, desc: SectionGenreDesc) -> Result<(), SequenceError>;

pub struct AnimatableComponentDesc {               // the typed write path of one component
    pub component: ComponentKey,
    pub write: fn(&mut FieldWriteBatch<'_>) -> Result<(), SequenceError>,
}
pub fn register_animatable(table: &mut AnimatableTable, desc: AnimatableComponentDesc) -> Result<(), SequenceError>;
// #[derive(Animatable)] on a component writes this registration (024 uses it on CameraLens)

pub trait RecordingSource: Send + Sync {           // named by 019 §3.37
    fn name(&self) -> NameKey;
    fn fields(&self, out: &mut Vec<RecordedField>);
    fn sample(&self, world: &World, step: TickIndex, out: &mut RecordedValues<'_>);
}

pub struct SequenceEventRecord { pub player: EntityHandle, pub sequence: AssetId, pub event: NameId,
    pub at: RationalTime, pub backward: bool, pub payload: u32 }          // 40 bytes, sorted

pub fn evaluate_at(world: &mut World, player: EntityHandle, at: RationalTime) -> Result<(), SequenceError>;
```

```rust
// t3dd_film (module `film`)
pub enum FilmStateRegime { Pure, Checkpointed, Cached }            // declared per system with state
pub trait FilmCheckpoint: Send + Sync {                            // module state outside the ECS
    fn name(&self) -> NameKey;
    fn write(&self, world: &World, out: &mut Vec<u8>) -> Result<(), FilmError>;
    fn read(&self, world: &mut World, bytes: &[u8]) -> Result<(), FilmError>;
}
pub struct SampleKey { pub image: u64, pub sample: u32 }
pub struct ShutterFraction { pub open_num: i32, pub open_den: u32, pub length_num: u32, pub length_den: u32 }
pub fn shutter_instant(image: u64, k: u32, rate: Rate, shutter: ShutterFraction,
    max_temporal: u32) -> Result<RationalTime, FilmError>;       // van der Corput u_k, child rate
pub struct FilmRecipe { pub engine: EngineFingerprint, pub documents: Vec<(AssetId, ContentHash)>,
    pub settings: ContentHash, pub seed: u64, pub device: DeviceFingerprint }
pub struct FrameRecord { pub image: u64, pub content: ContentHash, pub recipe: ContentHash, pub render_ns: u64 }

pub trait VideoEncoder: Send {                                     // one per boundary crate
    fn info(&self) -> EncoderInfo;
    fn push(&mut self, image: &DisplayImage<'_>, at: RationalTime) -> Result<(), FilmError>;
    fn finish(self: Box<Self>) -> Result<EncodedStream, FilmError>;
}
pub struct EncoderInfo { pub codec: VideoCodec, pub hardware: bool, pub max_size: [u32; 2],
    pub profiles: Vec<NameKey>, pub container: ContainerKind }
pub enum VideoCodec { H264, Hevc, Av1System, ProRes, Apv }        // Av1System: the system's, never ours
pub fn register_video_encoder(table: &mut EncoderTable, make: fn(&EncoderRequest) -> Result<Box<dyn VideoEncoder>, FilmError>);
```

Les noms de domaine des erreurs sont `sequence.*` et `film.*` ; chaque code est au §9.

### 4.1 Les codes d'erreur

Chaque code dit sa cause avec les valeurs en jeu (PIL de `09-tout-pilotable.md` : un refus se lit).

| Code | Quand | Détails rendus |
|------|-------|----------------|
| `sequence.binding_unresolved` | une liaison ne trouve ni objet ni rôle au départ | nom de la liaison, cible écrite |
| `sequence.subsequence_cycle` | cycle de sous-séquences, à l'édition ou au chargement | chaîne des documents |
| `sequence.subsequence_too_deep` | profondeur au-delà de `sequence.subsequence.max_depth` | profondeur, borne |
| `sequence.time_map_overflow` | une application de temps composée déborde 128 bits | section, valeurs |
| `sequence.range_too_long` | frise plus longue que `sequence.range.max_hours` | durée, borne |
| `sequence.blend_kind_unknown` | courbe de fondu d'un genre inconnu | genre lu |
| `sequence.genre_unknown` | section d'un genre non inscrit (gardée, non évaluée) | nom du genre |
| `sequence.field_not_animatable` | piste vers un champ que la réflexion ne déclare pas animable | composant, champ |
| `sequence.key_out_of_bounds` | clé hors des bornes réfléchies, refusée seule | valeur, bornes |
| `sequence.scene_change_pending` | lancement pendant un changement de scène | scène en cours |
| `sequence.not_playing` | commande de transport sur un lecteur arrêté qui le demande | état |
| `film.state_regime_missing` | système à état sans régime (DEC-358) | module, système |
| `film.sample_rate_overflow` | la cadence fille déborde | cadence, nombre admis |
| `film.recipe_mismatch` | reprise d'un travail dont la recette a changé | champ qui diffère |
| `film.encoder_unavailable` | codec absent sur la machine | codec, plateforme, codecs offerts |
| `film.apv_not_cleared` | module APV demandé avant la lecture de ses brevets | — |
| `film.no_gpu` | hôte `film` sans carte | — |
| `film.no_host` | aucun hôte `film` possible (export web) | plateforme |
| `film.gpu_memory_short` | les plans d'accumulation ne tiennent pas | mémoire voulue, mémoire lue |
| `film.disk_short` | l'espace estimé manque | espace voulu, espace libre |
| `film.residency_timeout` | une unité de la vue n'est pas résidente à temps | unité, niveau voulu |
| `film.frame_mismatch` | une image vérifiée diffère | image, empreintes, ou écart FLIP |

Les messages de ces codes sont écrits une fois, dans les tables de textes du moteur, en anglais
(`07-conventions-rust.md`) ; l'éditeur les traduit par la même table que les autres codes.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| compilation d'une séquence (par piste touchée) | travail de fond, famille `Deferred` | à une édition, au chargement | rend un plan possédé ; aucun accès au monde |
| échange du plan | lot de service de la piste qui joue (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) | entre deux pas | une écriture de poignée ; la tête reste |
| `sequence.write` : instants, évaluation par blocs, gagnants | workers de la piste, blocs de `sequence.eval.block_channels` | à chaque pas où un lecteur joue | accès déclarés ; aucun verrou |
| écritures typées | systèmes parallèles ordinaires, par composant | dans le même pas, après l'évaluation | accès déclarés |
| écritures réfléchies (repli) | un nœud exclusif | idem | `&mut World` |
| événements, commandes datées | fin de `sequence.write` | idem | canal d'événements de l'ECS ; registre des commandes |
| vérification d'écrasement | phase `publish` | si `sequence.verify_writes` | lecture seule |
| projection des objets apportés | lot de service, sous budget | au départ d'une lecture | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| monde d'évaluation de l'éditeur | sa propre piste de simulation | tant que l'aperçu est ouvert | projections de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| hôte `film` : `prepare` | ses workers | au départ | — |
| passe d'état | piste du monde isolé, `lockstep`, sans étage de rendu | une fois | points de contrôle par `persist` (tâche bloquante de service) |
| image : évaluation, rendu, accumulation | piste du monde isolé, `lockstep`, étage de sortie du film ; carte | par image | l'étage de sortie attend la fin de la carte (`lockstep`) |
| lecture de l'accumulateur | lecture différée de la carte, attendue | fin d'image | hors temps réel, l'attente est permise |
| compression EXR, PNG ; écriture | tâches de fond, image n pendant que l'image n + 1 se rend | après la lecture | `persist` ; `exr` sans son option `rayon` (aucun fil hors de l'ordonnanceur) |
| encodage vidéo | tâche de fond qui nourrit l'encodeur du système ; les fils internes de l'encodeur sont ceux du système | étape `encode` | file bornée d'images |
| son du film | pilote hors temps réel de 020 | étape `audio` | — |

**Le recouvrement (D3).** Dans l'hôte `film`, la compression et l'écriture de l'image n tournent pendant
le rendu de l'image n + 1 : deux jeux de tampons de lecture, réservés à `prepare`
(`film.images_in_flight`, défaut 2).

**L'éditeur reste libre.** Le rendu tourne dans d'autres processus : l'éditeur ne paie que la
soumission (l'envoi des octets des documents non enregistrés) et la lecture des événements
`job.progress`. Il peut continuer à éditer ; le film rend l'état soumis, fixé par la recette.

**Les hôtes sans processus enfant (DEC-360 : film permis, risque dit).** Là où le système interdit un processus enfant (iOS, iPadOS, et
Android selon sa politique), le monde isolé vit dans le processus de l'application, sur sa propre piste
de simulation : le monde du jeu n'est pas touché ; seule la protection contre un plantage (D11) est
perdue, et `film.status` le dit.

## 6. Mémoire

**Séquenceur.**

| Donnée | Taille | Durée de vie |
|--------|--------|--------------|
| canal du plan | environ 48 octets (rangs, clé de composant, chemin de 8 indices de 16 bits, tranche de courbe, application de temps, fenêtre) **[estimation, à mesurer]** | celle du plan |
| clé de courbe | celle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : tick de 64 bits plus valeur et pentes | celle du plan |
| colonne de valeurs | une valeur par canal (au plus 64 octets : la plus grande valeur animable) | celle du plan |
| `PriorValues` | une valeur par champ piloté | de la lecture à l'arrêt |
| anneau d'événements | `sequence.events.ring` messages de 40 octets | celle du lecteur |
| monde d'évaluation | ce que la projection partielle y met | tant que l'aperçu est ouvert |

Zéro allocation par pas (C-2) : tout est réservé à la compilation et au départ. Rien ne change quand
rien ne joue (D16).

**Film.**

| Donnée | Taille, exemple à 3 840 × 2 160 **[calcul]** | Durée de vie |
|--------|-----------------------------------------------|--------------|
| somme RVBA en 32 bits | 8 294 400 pixels × 16 octets = 132,7 Mo par passe | le travail |
| poids en 32 bits | 8 294 400 × 4 = 33,2 Mo par passe | le travail |
| tampons de lecture | 2 × (somme + poids) = 331,8 Mo pour la seule passe de couleur | le travail |
| point de contrôle | photo complète plus état des modules ; à mesurer (`prep-film-points-de-controle`) | le travail, effacé à la fin (DEC-131) |
| fiche d'image | quelques centaines d'octets | gardée avec le film |
| somme et poids gardés pour l'affinage | 165,9 Mo par image et par passe, en EXR 32 bits compressé ZIP | seulement si `film.accumulator.keep` |

La mémoire de la carte se lit au démarrage ; un travail qui ne tient pas est refusé à l'essai à blanc
(`film.gpu_memory_short`, avec la définition admise), jamais rendu en tuiles en silence.

**Après le travail** (DEC-131) : points de contrôle, images d'affichage, fichiers de travail et son
temporaire sont effacés ; restent les sorties, leurs fiches et le rapport.

**Le disque d'un travail.** L'essai à blanc estime l'espace : images × couches × octets par pixel ×
taux de compression mesuré (`prep-film-exr`), plus les points de contrôle mesurés, plus les images
d'affichage si une vidéo est demandée. Un disque trop petit refuse le travail (`film.disk_short`, avec
l'espace demandé et l'espace libre lu). Pendant le travail, une écriture qui échoue arrête le processus
qui l'a faite, garde ses fiches, et le travail reste reprenable.
