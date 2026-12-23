# Audio — 3.37 à 3.50 : les sons, la cuisson, les événements sonores, la musique, le rendu hors temps réel
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

### 3.37 Les trois formes de lecture d'un son (Q-5, EX-15, EX-25)

La preuve du choix est en partie 011 (« Q-5 »). Les formes :

| Forme | Ce qui vit en mémoire | Qui décode, quand | Départ | Reprise d'une voix virtuelle | Défaut de la règle de cuisson |
|-------|----------------------|-------------------|--------|------------------------------|-------------------------------|
| **décodé** | les échantillons du son entier, au taux du périphérique, en `i16` (ou `f32` par projet) | une tâche de fond, une fois, à la préparation de l'asset (017, `RuntimeKind::prepare`) | lecture directe, à tout échantillon | à l'échantillon, sans coût | taille décodée ≤ `audio.resident.max_decoded_kib` (512 Kio) |
| **compressé** | les paquets Opus du son, plus une **tête décodée** de `audio.decode.head_ms` (défaut 100 ms) | décodage d'avance en fond, par voix, dans l'anneau d'échantillons de la voix | la tête décodée part sans attente ; le décodage d'avance prend le relais | 80 ms de pré-roulement décodés en fond avant le retour (RFC 7845 §4.6), demandés en avance (partie 013, §3.19) | entre les deux seuils |
| **diffusé** | le premier morceau (dans le paquet, DEC-329), puis les morceaux dans le cache du client « sons » (017) | décodage d'avance en fond | le premier morceau, décodé en tête, part sans lecture du disque | morceau demandé à la position, puis pré-roulement | durée > `audio.stream.min_seconds` (20 s) |

- La **poignée** d'un son est un `AssetHandle` (018, DEC-338) ; le mélangeur n'a jamais un pointeur vers un
  objet du jeu. Une voix lit les échantillons par un indice de la table des sons résidents du module ; le
  planificateur tait la voix par un fondu **avant** que l'asset parte (EX-15), et la table des résidents de
  017 ne libère qu'au point de service suivant.
- Un son en **échantillons bruts** est la forme « décodé » : il passe par la même table et le même noyau de
  lecture (EX-25), sans copie par bloc ni conversion par tâche (contre spec §7, lecteur des sons bruts).

**Mémoire, exemples chiffrés** (calculs, 48 kHz) :

| Son | Durée, canaux | Décodé `i16` | Décodé `f32` | Compressé (Opus 64 kb/s par canal) + tête de 100 ms en `i16` | Forme par la règle |
|-----|---------------|--------------|--------------|------------------------------------------------------------|--------------------|
| impact | 0,4 s, mono | 37,5 Kio | 75 Kio | 3,1 Kio + 9,4 Kio | décodé |
| pas | 0,25 s, mono | 23,4 Kio | 46,9 Kio | 2 Kio + 9,4 Kio | décodé |
| tir avec queue | 2,5 s, stéréo | 469 Kio | 938 Kio | 39 Kio + 18,8 Kio | décodé (sous 512 Kio en `i16`) |
| réplique de dialogue | 6 s, mono | 563 Kio | 1 125 Kio | 47 Kio + 9,4 Kio | compressé |
| boucle d'ambiance | 15 s, stéréo | 2,8 Mio | 5,5 Mio | 234 Kio + 18,8 Kio | compressé |
| musique | 180 s, stéréo | 33 Mio | 66 Mio | 2,8 Mio | diffusé |

Un projet de 2 000 sons courts de 0,5 s en mono tient en 92 Mio décodés en `i16` : au-dessus du budget par
défaut d'une machine de 16 Gio (64 Mio) ; les moins déclenchés redescendent en compressé, sans perte de son.

### 3.37.1 La préparation d'un son (`RuntimeKind` de 017)

| Pas (`prepare`, en pas reprenables) | Ce qu'il fait | Coût visé |
|-------------------------------------|---------------|-----------|
| 1 | lire la fiche cuite en place, vérifier la version | O(1) |
| 2 | forme « décodé » : décoder les paquets par lots de `audio.prepare.packets_per_step` (défaut 50, une seconde) | ≈ 2 ms par seconde de son stéréo (532 fois le temps réel, `opus-pure`) |
| 3 | si le taux du périphérique diffère du taux de cuisson : rééchantillonner par FFT synchrone (`rubato`) | à mesurer (B-AUD-17) |
| 4 | forme « compressé » ou « diffusé » : décoder la tête seulement | ≈ 0,2 ms |
| 5 | rendre `PreparedAsset` ; l'installation (`install`, au point de service) inscrit le son dans la table des résidents du module | O(1) |

### 3.38 Le budget des sons décodés

- Budget `audio.resident.budget_bytes` (défaut : règle, 1/256 de la mémoire physique lue au démarrage,
  bornée à 8 Mio et 2 Gio ; 64 Mio sur 16 Gio). Compte mémoire `audio.resident` (`memory.status`).
- Au-delà du budget, un son « décodé » **redescend** en « compressé » (sa tête décodée reste), le moins
  récemment déclenché d'abord ; il remonte quand le budget le permet et qu'il est déclenché souvent
  (`audio.resident.promote_triggers_per_min`, défaut 6).
- Sous pression mémoire du système (`core.md` §6.4, étape `trim`), le budget baisse d'abord sur les sons non
  joués depuis `audio.resident.trim_age_s` (défaut 30 s).
- `audio.resident.status` donne, par son : forme cuite, forme courante, taille, déclenchements par minute.

### 3.39 Le décodage d'avance (EX-6, D13)

- Chaque voix compressée ou diffusée a un **anneau d'échantillons** (`SpscRing`, un producteur : sa tâche
  de décodage ; un lecteur : le rappel) de `audio.decode.ahead_ms` (défaut 60 ms), réservé à la création de
  l'emplacement de voix.
- Le planificateur lance un **travail de fond en pas** (`JobTask`, classe `Prompt`) pour chaque voix dont
  l'anneau descend sous la moitié ; le travail décode des paquets entiers jusqu'à remplir l'anneau et rend la
  main entre deux paquets (`should_yield`).
- **Retard de décodage** : si l'anneau est vide au moment de lire, **cette voix seule** rend du silence pour
  la période, le retour `VoiceStarved` part, le planificateur relève la priorité du travail et compte
  `voice_starved` ; les autres voix ne voient rien (EX-6, contre `AUD-F4`). Essai
  `late_decode_silences_one_voice`.
- **Coût** : B-AUD-19 mesure le coût par voix compressée ; la règle de la forme « décodé » (Q-5) garde les
  sons fréquents hors de ce chemin.

### 3.40 Le client de résidence « sons » (EX-14)

Le module remplit le `ResidencyClient` de 017 :

- `touched_units` : les sons diffusés dont une voix joue, et les sons demandés en avance ;
- `evaluate` : pour une voix, les morceaux de `[tête − stream.sound.behind_ms, tête + stream.sound.ahead_ms]`
  (réglages existants de 017 : 250 ms et 2 000 ms) ; priorité = audibilité de la voix ; classe `Visible`,
  `Blocking` si le morceau suivant manque à moins de `stream.sound.starve_ms` de la tête (017, §3.31) ;
- `apply`, `drop_level` : remplir ou rendre la table des morceaux du son.

**Famine** : morceau absent à l'heure, la voix se tait seule (§3.39) et `audio.stream_starved` part avec le
son et le retard (contre `AUD-F14`, `CL-15`). Le cache se dimensionne pour `stream.sound.min_voices` voix
(défaut 32, 018 EX-35).

### 3.41 La cuisson des sons (T-AUD-5, Q-19, EX-28)

Le cuiseur `t3dd_audio_cook` se branche par le **contrat par type** de 018 (moitié « cuisson ») : il
s'inscrit par `CookKind` (`KindTable::register_cook`, 018 `013-…` §3.38) sous le `KindId` **`sound`** de
018, avec une empreinte de code neuve qui remplace la sorte `sound` PCM 16 bits provisoire de 018 (018
`014-…` §3.46 ; demande accordée, `009-…` §2.13) ; tous les sons se recuisent alors une fois. Étapes :

1. **Import** (un seul chemin, DEC-328) : WAV (PCM entier ou flottant), FLAC (`claxon`), Vorbis (`lewton`),
   Opus (décodeur retenu), à n'importe quel taux et nombre de canaux.
2. **Rééchantillonnage** au **taux de cuisson** du projet (`audio.cook.rate`, défaut 48 000 Hz) par le
   rééchantillonneur **FFT synchrone** de `rubato` (repliement −233 dB d'après le rapport tiers du
   2026-07-27, `008-…` §18.1) ; aucun rééchantillonnage si le taux est déjà le bon.
3. **Descripteurs** : niveau quadratique pondéré K par fenêtre de 100 ms (partie 013, §3.16), crête vraie,
   sonie intégrée (pour la normalisation éventuelle, `normalize_lkfs` par asset).
4. **Forme de lecture** : par la règle de Q-5 ou forcée par l'asset.
5. **Codage** (formes « compressé » et « diffusé ») : **Opus**, débit `audio.cook.opus_kbps_per_channel`
   (défaut 64 kb/s par canal : la valeur par défaut de l'implémentation de référence, 50,4 kb/s, d'après la
   documentation de FMOD, est proche ; à choisir par l'écoute), trames de 20 ms ; les options neuronales
   d'Opus 1.5 et 1.6 (DRED, LACE, NoLACE, BWE) **éteintes** : non normalisées et absentes des décodeurs Rust
   (`008-…` §20). **Codeur** : `opus-pure` (Rust pur) si le banc montre des **octets identiques** sur ARM et
   x86-64 (DEC-328) et une qualité égale à libopus ; sinon libopus 1.6.1 par `t3dd_opus_encode_bridge`
   (DEC-332). Ambiances ambisoniques : ordre 1 à 3 dans le même codec.
6. **Morceaux** (forme « diffusé ») : la règle de 018 (`014-…` §3.46) : coupés « aux frontières de trames
   du codec », donc aux limites de paquets Opus, au plus `cook.sound.chunk_max_bytes` (réglage de 018,
   défaut 256 Kio, une étendue zstd) ; avertissement au-delà de `cook.sound.chunk_warn` morceaux ; premier
   morceau en ligne de `cook.sound.first_chunk_inline_ms` (réglage de 018, défaut 500 ms, DEC-329). Ce design
   ne redéclare aucun de ces réglages.
7. **Tête décodée** (forme « compressé ») : 100 ms en PCM, dans la donnée riche de la sorte `sound`.
8. **Fiche cuite** : **donnée riche de la sorte `sound`**, écrite dans l'étendue d'en-tête du paquet, en
   ligne (018 `014-…` §3.46) ; 018 n'en fixe pas les champs, ce design les fixe ci-dessous ; lue en place (D5).

**La fiche cuite d'un son** (lue en place, alignée sur 8 octets) :

| Champ | Taille | Sens |
|-------|:---:|------|
| `version` | 2 octets | version du format |
| `form`, `cooked_form` | 1 + 1 octet | forme forcée et forme de la règle |
| `rate`, `channels`, `layout` | 4 + 2 + 2 octets | taux de cuisson, canaux, disposition (mono, stéréo, ambisonique d'ordre N) |
| `frames` | 8 octets | longueur exacte en trames, pré-saut d'Opus retiré |
| `preskip` | 2 octets | pré-saut d'Opus (RFC 7845) |
| `loop_start`, `loop_end` | 8 + 8 octets | boucle, en trames |
| `descriptor_offset`, `descriptor_count` | 4 + 4 octets | niveaux par fenêtre de 100 ms (i8 en demi-décibels) |
| `true_peak_db`, `integrated_lkfs` | 4 + 4 octets | crête vraie, sonie |
| `head_offset`, `head_frames` | 4 + 4 octets | tête décodée (forme « compressé ») |
| `packets_offset`, `packet_count` | 4 + 4 octets | table des paquets Opus (taille, trames) |
| `chunks_offset`, `chunk_count` | 4 + 4 octets | table des morceaux (forme « diffusé ») : premier paquet, trame de départ, étendue du conteneur |

**Unreal fait** cinq formats, dont deux en bibliothèques fermées, un format différent par plateforme, et une
conversion de taux linéaire à l'exécution (`AUD-F21`, `AUD-F24`) ; **nous faisons** Opus partout, converti à
la cuisson par FFT ; gain : un seul décodeur, aucune licence fermée, aucune conversion à l'exécution (sauf si
le périphérique n'est pas au taux de cuisson : conversion FFT synchrone **une fois**, à la préparation) ;
bancs B-AUD-5, B-AUD-17.

### 3.42 Le décodeur Opus (DEC-187)

- Trait `SoundDecoder` (partie 016, §4) ; une seule mise en œuvre retenue par **B-AUD-5** parmi `opus-pure`
  0.2.6, `opus1` 0.3.0 et `opus-decoder` 0.1.1 : conformité aux vecteurs de la RFC 8251, débit, mémoire,
  bloc le plus lent, zéro allocation par trame.
- Aucun décodeur ne gagne : nous écrivons le nôtre d'après la RFC 6716 (DEC-187) ; jamais `symphonia`.
- Le même décodeur servira la voix en réseau (P9, module `voice`).

### 3.43 Les événements sonores en données (T-AUD-12, DEC-186)

On joue un **événement nommé**, jamais un fichier (`commandes.md` §3.16). `SoundEventDef` :

| Champ | Sens |
|-------|------|
| `name` | nom stable (`weapon.rifle.fire`) |
| `variants` | sons avec poids ; tirage **sans répétition** (sac mélangé, taille `no_repeat`), aléa semé par la clé stable de l'événement (rejouable) |
| `layers` | sons joués ensemble, avec décalages en millisecondes |
| `gain_db`, `gain_jitter_db`, `pitch`, `pitch_jitter` | gains et hauteur, avec variation aléatoire bornée |
| `category`, `bus` | catégorie (curseurs, Doppler) et bus de sortie |
| `distance` | loi, `d_ref`, `rolloff`, `max_distance` facultative |
| `spatial` | `world` (placé), `head` (attaché à l'écouteur), `screen` (interface, non placé) |
| `admission` | groupe, portée, préréglage ou poids (partie 013, §3.18) |
| `priority` | 0 à 255 |
| `looping`, `on_evict` | bouclé ; arrêter ou virtualiser à l'éviction |
| `parameters` | paramètres nommés du jeu (vitesse, force d'impact) vers des courbes de gain, de hauteur, de filtre |
| `surface_map` | pour un son de pas ou d'impact : variante par matériau acoustique (§3.32 de la partie 014) |
| `line` | facultatif, pour une réplique : `text_key`, `speaker_key`, `channel` ; le son émet `audio.line_started` et `audio.line_ended` (demande de 016, partie 011) |
| `caption_key` | facultatif : clé de légende d'un son non parlé, portée par l'événement `audio.caption` (demande de 016) |

### 3.44 Le mixage en données (DEC-186, T-AUD-11)

Données de projet cuites : arbre de bus, envois, effets (avec `optional`), instantanés, règles de ducking
(bus qui commande, bus qui baisse, bandes, attaque, relâchement), chaînes latérales, cibles de sonie par
plateforme. Le bus `ui` ne suit pas le temps du jeu. Le planificateur compile ; l'éditeur modifie par
commandes ; le rechargement à chaud échange le programme (partie 013, §3.10).

### 3.45 Le graphe sonore (Q-17, EX-22)

Un **graphe sonore** est une donnée (nœuds et liens) qui décrit une source **générée** : oscillateurs,
bruits, filtres, enveloppes, retards, mélangeurs, lecteurs de sons, déclencheurs, mathématiques. Un graphe
de son décrit un signal, pas une logique de jeu : il est permis (AGENTS.md, « Tout en Rust »).

- **Compilation** hors du rappel en un programme plat de nœuds de `t3dd_audio_dsp` (le même jeu de noyaux
  que les bus), avec ses tampons réservés ; aucune interprétation nœud par nœud (D9).
- **Tant que le programme n'est pas prêt**, le son n'est pas admis : l'admission attend, la voix ne part pas
  en silence (contre spec flux F, sources générées muettes).
- **Budget** : chaque programme porte un coût mesuré à sa compilation sur la machine (un rendu à blanc de
  10 périodes) ; il compte dans le budget des voix (partie 013, §3.20). Mémoire : réservée à la compilation,
  bornée par `audio.graph.max_bytes` (défaut 256 Kio par instance).
- **Une source qui ne rend rien** sans se dire finie est un défaut signalé : `audio.generated_silent` part
  après `audio.graph.silent_ms` (défaut 500 ms) et la voix se libère (contre `CL-21`).
- **Briques** écrites par nous ; `fundsp` (MIT ou Apache-2.0) reste une source d'idées, pas une dépendance
  (une seule écriture des noyaux, `t3dd_audio_dsp`).

**Familles de nœuds de la première version** (chacune est un `DspNode` de `t3dd_audio_dsp`, partie 016,
§4.4) :

| Famille | Nœuds | Remarque |
|---------|-------|----------|
| sources | lecteur de son (une des trois formes), oscillateurs (sinus, dent de scie, carré, triangle à bande limitée), bruits (blanc, rose, brun) | les oscillateurs à bande limitée évitent le repliement |
| enveloppes | attaque-déclin-maintien-relâchement, rampe, suiveur d'enveloppe | dates à l'échantillon |
| filtres | biquadratiques (passe-bas, passe-haut, passe-bande, étagères, en cloche), à variables d'état, à un pôle | coefficients en rampe |
| retards | retard fixe, retard variable (sinc), peigne | historique réservé |
| dynamique | gain, compresseur, porte, limiteur | le limiteur est celui de la sortie |
| mélange | somme, produit, fondu enchaîné, panoramique | — |
| contrôle | déclencheur, compteur, aléa semé, échantillonneur-bloqueur, paramètre du jeu | aléa semé par la clé stable |
| mathématiques | addition, multiplication, conversion décibels et linéaire, courbe en données | — |

Les nœuds d'une synthèse de moteur de véhicule (granulaire, par régime) attendent la lecture de US 12,243,510
par le conseil ; la voie prévue n'emploie pas de superposition synchrone à la hauteur (§3.36 de la partie 014).

### 3.46 Les horloges musicales (EX-21, EX-33, T-AUD-13, Q-10, Q-15)

- `MusicClock` vit **dans le rappel** : tempo (en `RationalTime` de battements par minute), mesure (numérateur,
  dénominateur), position en trames, prochaines limites précalculées (temps, mesure, fractions 1/32 à 1,
  pointées, triolets).
- **Départ quantifié** : la commande `ClockCommand::StartAt { voice, boundary }` attend la prochaine limite
  et démarre la voix **à l'échantillon** de la limite (coupure de la période, partie 013, §3.11). Un
  changement de tempo placé sur une limite recale les départs en attente à l'échantillon.
- **Préparation** : le planificateur prévient le jeu `audio.music.prepare_ms` avant la limite (réglage **par
  horloge**, défaut auto : l'avance de datation plus l'avance de décodage de la forme du son, soit environ
  5 ms pour un son décodé, 65 ms pour un son compressé sans tête ; contre les 40 ms en dur d'Unreal,
  spec flux F).
- **Lecture de l'état sans verrou** : le rappel pousse `ClockState` (position, tempo, mesure) dans l'anneau
  des retours à chaque période ; le planificateur le publie comme `SoundStateView` (deux copies) ; le jeu lit
  sans verrou (contre `AUD-F20`).
- **Couches** : des voix démarrées sur la même limite sont alignées à l'échantillon ; une couche s'ouvre ou se
  ferme par une rampe de gain datée.

**Calcul exact d'une limite.** Avec un tempo `T` battements par minute (rationnel), un taux `R` et une
position de départ `p0` en trames, la limite du battement `k` tombe à `p0 + k × 60 × R / T` trames, calculé en
`RationalTime` puis arrondi **une seule fois** à la trame la plus proche (`Rounding` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : aucune
erreur ne s'accumule d'une mesure à l'autre (contre un compteur en flottant). Un triolet divise la croche par
3 dans le même calcul ; une pointée multiplie par 3/2.

| Limite | Durée en battements (mesure en 4/4) | À 120 bpm et 48 kHz |
|--------|-------------------------------------|---------------------|
| mesure | 4 | 96 000 trames |
| temps | 1 | 24 000 trames |
| croche | 1/2 | 12 000 trames |
| croche de triolet | 1/3 | 8 000 trames |
| noire pointée | 3/2 | 36 000 trames |
| triple croche | 1/8 | 3 000 trames |

Essai `quantized_start_on_sample` (10⁴ transitions, écart nul) ; essai `music_clock_takes_no_lock`.

### 3.47 Les raccords avec le jeu, la physique, l'animation

- **Contacts de la physique** (spec brouillon 027) : un système du module lit les événements `ContactHit`
  du pas (`027-…/014-…` §3.9.1 : événement de présentation « pour les sons et les éclats », émis quand la
  vitesse d'approche dépasse `physics.events.hit_speed_mps`, 1 m/s, et que la forme le demande). Aucun seuil
  à nous en double : `audio.impact.min_speed_mps` vaut par défaut ce même réglage. La variante suit la paire
  `material_a`, `material_b` (`surface_map`) ; le gain suit la vitesse d'approche par la courbe de
  l'événement (plate si l'événement n'en donne pas) ; le point vient du champ `point`.
- **Pas de l'animation** (spec brouillon 019, partie 012) : `AnimEventRecord` (48 octets, trié par pas,
  entité, événement, lecteur), suivi pour un pied posé d'un `AnimContactRecord` qui porte le matériau du sol
  (`u16`, lu avant le calcul, DEC-339) et le point relatif à la racine ; le son se place par la racine du même
  pas. DEC-349 : les pas des figurants lointains sont remplacés par une **ambiance de foule** (un bus de zone,
  partie 013, §3.14) ; les proches gardent leurs pas.
- **Particules** (spec brouillon 026, R-PTC-10) : les effets demandent leurs sons par **lot**
  (`AudioPlay::play_batch`), déjà triés par instance et indice de naissance, au plus
  `effects.audio.max_per_image` (32, réglage de 026) par image et par effet ; le planificateur les admet
  **dans l'ordre donné**, en une passe, et compte les refus par lot ; le choix des voix suit la règle commune
  (DEC-333 Q-9). La valeur de `effects.audio.max_per_image` se mesure à l'écoute par B-AUD-24.
- **Séquenceur** : commandes datées `SequenceTime` ; la voix part à l'échantillon ; aucune
  resynchronisation à corriger (notion de Trillion3D dépassée, tête §8).

### 3.48 Le rendu hors temps réel (EX-24, DEC-333 Q-12, T-AUD-15)

- **Même chaîne** : le même planificateur, le même `MixProgram`, le même rappel, appelés par un **pilote hors
  temps réel** au lieu du périphérique. Aucune autre mise en œuvre.
- **Pas fixe** : la boucle est en `lockstep` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 2) ; à chaque image de sortie, le pilote
  rend exactement les trames de l'image ; à une cadence non entière, la longueur suit la suite exacte de la
  cadence rationnelle : à 30000/1001 et 48 kHz, `1602, 1601, 1602, 1601, 1602` pour 8 008 trames en cinq
  images (`005-…` §2.15, calcul vérifié : 48 000 × 1001 / 30 000 = 1 601,6) ; à 24000/1001, exactement 2 002.
- **Planification synchrone** : le pilote lance un cycle du planificateur avant chaque image, attend sa fin
  (hors temps réel, l'attente est permise), puis rend.
- **Déterminisme** : aléa semé par la clé stable ; ordre de sommation fixe, indépendant de la largeur SIMD
  (sommes par 8 voies émulées, puis réduction dans un ordre fixe) ; rayons de propagation semés par le pas.
  **Identité au bit près sur une même machine** ; entre machines : à mesurer (B-AUD-9).
- **Plus vite ou plus lent que le temps réel** : le pilote n'attend aucun périphérique ; il suit le pas de
  la boucle.

**Unreal fait** une plateforme de sortie séparée choisie par la ligne de commande, qui écrit un fichier de
16 bits à l'en-tête figé à 5 s (`AUD-F28`) ; **nous faisons** la même chaîne pilotée par l'image, en 32 bits
flottants ; gain : précision de film, longueurs exactes.

### 3.49 L'export

- **WAV et BW64, toujours** (DEC-337) : 32 bits flottants, une piste par bus choisi
  (`audio.offline.stems`), plus le mélange ; en-tête écrit à la fin avec la longueur exacte ; BW64 au-delà de
  4 Gio `[norme ADM/BW64 non relue le 2026-12-18, `008-…` §22 ; à lire au lot]`.
- **IAMF** : module `audio_iamf`, **éteint** (DEC-337) ; encodeur écrit d'après la spécification IAMF 2.0.0
  (AOM, 2026-08-10), sans reprendre le code de l'AOM (licence BSD-3-Clause-Clear absente de `deny.toml`) ;
  la licence de brevets de l'AOM est à lire avant le lot `[non lue]`.
- **Code temporel** : un point de départ en `Timecode` est écrit dans l'en-tête BW64 ; la piste LTC
  appartient au design du film et de la régie.

| Format | Module | Échantillons | Pistes | Taille maximale | État |
|--------|--------|--------------|--------|-----------------|------|
| WAV | `audio_offline` | 32 bits flottants (24 bits entiers en option) | une piste par fichier, ou entrelacée jusqu'à 8 canaux | 4 Gio (limite du format RIFF) | toujours |
| BW64 | `audio_offline` | 32 bits flottants | plusieurs pistes, disposition déclarée | au-delà de 4 Gio | toujours, après lecture de la norme |
| IAMF | `audio_iamf` | Opus ou PCM selon la spécification | éléments audio par bus | — | module éteint (DEC-337) |

Le nom de chaque piste suit le nom de son bus ; la sortie est **identique au bit près** d'un rendu à l'autre
sur une même machine (§3.48), ce que l'essai `offline_is_bit_identical` compare par empreinte BLAKE3 (clé
`blake3` existante).

### 3.50 Ce que le hors temps réel garde et perd

| Fonction | Hors temps réel | Pourquoi |
|----------|:---:|----------|
| voix, bus, limiteur, réverbération, propagation | gardées | même chaîne |
| budget des voix | **gardé mais ample** : `audio.offline.budget_fraction` (défaut 8, huit fois une période) | la qualité passe avant le temps ; aucune voix virtuelle pour le coût |
| sortie du périphérique | perdue | aucun périphérique |
| mode repos, période adaptée | perdus | pas fixe |
| rayons sur la carte | gardés si présents, avec **plus de rayons** (`audio.offline.rays_scale`, défaut 4) | le temps n'est pas compté |

### 3.50.1 « Unreal fait, nous faisons » : sons, musique, hors temps réel

| Unreal fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|---|---|---|---|
| sons compressés redécodés à chaque lecture, sans cache PCM (`AUD-F7`) | sons courts décodés une fois, sous budget (Q-5) | décodage hors de la boucle ; reprise sans pré-roulement | B-AUD-19, `bench/audio-formes` |
| décodage par tâche qui fait attendre le rendu (`AUD-F4`) | décodage d'avance en fond, anneau par voix | une voix en retard se tait seule | `late_decode_silences_one_voice` |
| sons bruts recopiés et convertis par bloc (spec §7) | lecture directe des échantillons décodés | aucune copie par bloc | B-AUD-19 |
| source générée muette tant que son graphe se construit (flux F) | admission seulement quand le programme est prêt | aucun départ muet | `sound_graph_compiles_to_program` |
| horloges quantifiées sous un verrou partagé avec le jeu (`AUD-F20`) | horloges dans le rappel, état publié sans verrou | aucun retard de bloc dû au jeu | `music_clock_takes_no_lock` |
| préparation d'un départ quantifié figée à 40 ms (flux F) | préparation réglée par horloge, calculée de la forme | départs justes même pour un son compressé | `quantized_start_on_sample` |
| hors temps réel en 16 bits, en-tête de 5 s (`AUD-F28`) | 32 bits flottants, longueur exacte, multipiste | précision de film | B-AUD-9, `bw64_header_is_exact` |
