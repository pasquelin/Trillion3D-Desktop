# Animation — 3.8 Le squelette … 3.14 Les événements (partie 2)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

### 3.8 Le squelette (EX-5, EX-31)

**Format d'exécution** (`SkeletonAsset`, cuit, lu sans désérialisation : tableaux `Pod` alignés sur
16 octets, en-tête versionné, `D13`) :

| Champ | Type | Sens |
|-------|------|------|
| `version` | `u16` | version du format (constante nommée `SKELETON_FORMAT_VERSION`) |
| `bone_count` | `u16` | au plus 65 535 os ; `u16::MAX` réservé (« aucun os ») |
| `lod_count` | `u8` | nombre de niveaux de détail d'os, au plus `anim.skeleton.max_lods` (défaut 4) |
| `lod_bone_count` | `[u16; lod_count]` | nombre d'os du niveau `l` : le niveau `l` est le **préfixe** `[0, lod_bone_count[l])` |
| `parent` | `[u16; bone_count]` | parent de chaque os ; `u16::MAX` pour une racine ; **toujours** `parent[i] < i` |
| `depth` | `[u8; bone_count]` | profondeur (0 pour une racine) ; profondeur maximale dans l'en-tête |
| `rest_local` | pose de repos locale, en SoA : rotations `[Quat]`, translations `[Vec3]`, échelles `[Vec3]` | la pose neutre |
| `inverse_bind` | `[[f32; 12]; bone_count]` | matrice 3 × 4 inverse de la pose de liaison, espace du modèle |
| `bone_key` | `[u32; bone_count]` | 32 bits bas de `name_head(nom)` (`t3dd_collections`) : appariement au chargement, au reciblage et par commande ; unique par squelette, vérifié à la cuisson |
| `leaf_bones` | `[u16]` | os sans enfant, rangés par profondeur décroissante (passe GPU, §3.33) |
| `mirror` | `[u16; bone_count]` | os miroir (lui-même pour un os central) et plan de symétrie dans l'en-tête |
| `virtual_set_hash` | `ContentHash` | empreinte du jeu d'os virtuels (EX-31) |
| `shape_hash` | `ContentHash` | empreinte de la topologie et des noms (compatibilité des clips) |
| `combat_bones` | `[u16]` | os des boîtes de combat (§3.4), avec leurs ancêtres |
| `goal_model` | référence | modèle d'objectifs cuit (§3.19), facultatif |

**L'ordre des os** est fixé à la cuisson par une règle unique : chaque os reçoit `garde(i)` = le plus
grossier niveau où il reste ; `garde(parent) ≥ garde(enfant)` est imposé (un parent d'un os gardé est
gardé) ; les os sont rangés par `garde` décroissante, puis dans l'ordre d'un parcours en profondeur.
Les deux propriétés tiennent ensemble : parent avant enfant, et niveau `l` = préfixe. Conséquence
(ANI-F8, EX-5) : **aucune table de conversion par niveau**, aucun cache d'os à reconstruire ; changer
de niveau change une longueur. Un os hors du niveau garde la pose de repos, et la peau du niveau
reporte son poids sur l'ancêtre gardé (cuit par niveau de maillage, `014-rendu-de-la-scene` §3.12).

**Os virtuels** (EX-31) : un os défini par deux os réels (suivre l'un, viser l'autre) est **cuit en os
ordinaire**, avec ses pistes calculées à la cuisson de chaque clip. `virtual_set_hash` est écrit dans
chaque clip ; un clip dont l'empreinte diffère de celle du squelette est **refusé à la cuisson**
(`anim.cook.virtual_bones_stale`), jamais corrigé à l'exécution.

**Plusieurs maillages, un squelette** : un personnage modulaire (corps, tête, vêtements) a **une**
pose ; chaque maillage porte sa table « os du maillage → os du squelette » cuite (`u16` par os du
maillage) : aucune recherche par nom à l'exécution.

### 3.9 La pose et le lot (EX-3, EX-4)

**Pose locale** : par os, rotation (quaternion unitaire, 4 `f32`), translation (3 `f32`), échelle par
axe (3 `f32`) : **40 octets**. L'échelle non uniforme est gardée partout (Unreal la ramène à un flottant
sur GPU, ANI-F35) ; la cinématique directe la compose sans cisaillement dans la pose locale, et la
matrice du modèle accepte le cisaillement qui en sort (même règle que `GlobalPlacement`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
§3.12).

**Lot** (`PoseBatch`) : `L` personnages, en tableaux **par composante, par os, par voie** :

```text
pour l'os b : qx[L] qy[L] qz[L] qw[L] tx[L] ty[L] tz[L] sx[L] sy[L] sz[L]     (10 × L flottants contigus)
```

Ainsi un mélange de deux lots est une suite de produits et de sommes sur des vecteurs de `L` voies :
aucune réorganisation, aucune branche par personnage. La forme est celle que décrit ozz-animation
(« SoA », quatre valeurs à la fois ; documentation d'ozz) et que marrow mesure à 4,3 fois ozz à 16 384
instances sur un Ryzen 7 7700X (README de marrow, chiffres de l'auteur, MIT, non lié : comparateur).

**Ce que ce design ajoute à `t3dd_math`** (et seulement là ; règle « les maths viennent de
`t3dd_math` ») : un module de séries `pose_lanes`, sur des tranches de lots, sans allocation, même
résultat au bit près quelle que soit la place dans la tranche (règle de `lanes`) :

| Série | Ce qu'elle fait |
|-------|-----------------|
| `quat_nlerp_lanes` | interpolation normalisée de deux tranches de quaternions, poids par voie, chemin court |
| `quat_mul_lanes`, `quat_mul_conj_lanes` | produit et produit par le conjugué |
| `quat_slerp_lanes` | interpolation sphérique (pour les transitions longues et les essais) |
| `pose_blend_lanes` | mélange pondéré de deux poses (rotations, translations, échelles) |
| `pose_add_local_lanes`, `pose_add_model_lanes` | additif local, additif en espace du modèle |
| `pose_to_model_lanes` | cinématique directe d'un préfixe d'os, parents avant enfants |
| `model_to_skin_lanes` | matrice du modèle × inverse de liaison → 3 × 4 |
| `quat_to_angle_axis_lanes`, `angle_axis_to_quat_lanes` | pour l'inertialisation et les ressorts |
| `dual_quat_from_lanes` | quaternions duaux pour la peau par région (§3.30), et leur équivalent CPU de repli |

Sous l'option `deterministic`, ces séries suivent la règle de la crate : aucune multiplication-addition
fusionnée, ordre fixe ; la classe A les appelle seules (§3.4). Le lot `animation-series-de-maths`
les écrit avec leurs essais (`pose_lanes_same_bits_at_any_place`, `fk_matches_scalar_reference`).

**Registres de travail** : un programme compilé déclare son nombre de registres de pose (§3.15) ; la
tâche prend `registres × 40 × os × L` octets dans l'arène de son worker et les rend en bloc. Exemple :
huit registres pour un lot de huit héros de 150 os = 384 000 octets par tâche.

### 3.10 Le codec, niveau d'exécution (EX-6, DEC-179, DEC-339)

Le format en mémoire, **à accès direct** : on lit la pose d'un instant sans décoder le clip entier.
Idée publiée par ACL (MIT) et décrite par son auteur ; **aucun code d'ACL n'est repris**, ACL est
l'étalon du banc (DEC-179). Ce qui est retenu de l'état de l'art, et d'où :

| Élément | Choix | Source |
|---------|-------|--------|
| pistes séparées | rotation, translation et échelle par os, plus les pistes scalaires (courbes) | ACL (README), ozz |
| pistes constantes et par défaut retirées | une piste égale à la pose de repos (à la tolérance près) n'est pas écrite ; une piste constante tient une valeur | ACL, étapes lues par la spec §18.2 |
| plage par clip, puis par segment | normalisation des échantillons dans la plage du clip, puis dans celle du segment | idem |
| segments | tranches de `anim.codec.segment_samples` échantillons (défaut 16) ; un en-tête par segment | idem |
| bits variables par piste et par segment | table de largeurs (0, 3 à 16, puis 23 bits bruts) ; la largeur la plus petite qui garde l'erreur sous le seuil | idem |
| rotation | quaternion **sans sa plus grande composante**, plus un indice de 2 bits par piste et par segment | ACL 2.2 (blog de l'auteur, 2026-12-12) ; technique connue des « trois plus petits » (Glenn Fiedler, « Snapshot Compression », gafferongames.com, 2015) |
| erreur | distance sur une **coque virtuelle** autour de chaque os (défaut 3 cm, 100 cm pour les os marqués « critiques »), seuil 0,01 cm, mesurée **avec l'arithmétique de l'exécution** : le même décodeur, la même cinématique directe en `f32` | ACL 2.2 (« exact arithmetic of your runtime »), spec §13 |
| boucle | si le dernier échantillon égale le premier (à l'erreur près), il est retiré et la lecture reboucle | spec §18.2 |
| échelle nulle | plancher par axe pendant la recherche des largeurs (évite qu'un ancêtre d'échelle nulle cache l'erreur d'un enfant) | ACL 2.2 |
| cadence | **cadence source gardée**, en `Rate` (30, 60, 24000/1001…) ; jamais rééchantillonnée à 30 Hz | DEC-181 ; Unreal rééchantillonne ses clips GPU à 30 Hz (spec §18.1) |

**Mise en page d'un clip** (`ClipAsset`) :

```text
en-tête (64 o) : version, rate (num u32, den u32), sample_count u32, bone_count u16, curve_count u16,
                 segment_count u16, flags (boucle, additif, espace), shape_hash du squelette (16 o, tronqué),
                 décalages des tables
plages du clip : par piste animée, min et étendue (f32 × 3 ou × 4)
classes de pistes : 2 bits par piste (par défaut, constante, animée) ; valeurs constantes à part
segments : en-tête (largeurs de 5 bits par piste animée, indice de rotation 2 bits, plages du segment en 8 bits)
           puis les échantillons empaquetés, piste par piste, os dans l'ordre du squelette (préfixe de niveau d'abord)
racine : piste de déplacement de racine à part (§3.22), toujours décodable seule (classe A)
événements, marques, fenêtres : tables cuites (§3.14)
bornes cuites (§3.12)
```

**Décodage sélectif** : pour un instant `t` (ticks du clip), segment et échantillons voisins se
trouvent par division entière ; seules les pistes des os `[0, n_l)` du niveau sont décodées (les os
du préfixe sont devant dans chaque segment) ; interpolation normalisée entre les deux échantillons.
Le décodeur écrit **directement dans une voie d'un `PoseBatch`** : chaque voie décode son clip
(données différentes), puis les mélanges sont en SIMD sur toutes les voies.

**Un codec, deux décodeurs** : le même format est lu par le décodeur Rust (CPU) et par un décodeur
Slang (carte, §3.33), écrits d'après la même spécification de bits. Essai `cpu_gpu_decode_agree` :
sur le corpus d'essai, l'écart entre les deux reste sous `anim.codec.cpu_gpu_tolerance_m` (défaut
0,0001 m) sur la coque.

**Cible** : octets égaux ou plus petits qu'ACL 2.2 au même seuil sur le même corpus, temps de
`decompress_pose` égal ou meilleur, mesurés par `prep-anim-codec` (ACL 2.2.0 en étalon, version
publiée le 2026-12-10). Ce que l'auteur d'ACL publie pour 2.2 (2026-12-12) : 25,74 pour 1 sur 6 558
clips de jeu, 21,47 pour 1 sur 2 534 clips de capture, 99,99 % et 100,00 % des échantillons sous
0,01 cm.

### 3.11 Le niveau d'archive et la cuisson (DEC-339, DEC-332)

**Le niveau d'archive** est la forme du clip **sur le disque, dans les paquets et en téléchargement** ;
il se **transcode** vers le niveau d'exécution au chargement, par pas, dans `RuntimeKind::prepare`
(`017-chargement-des-assets-en-continu` §4), jamais dans un pas de simulation.

Forme retenue (une seule, écrite par nous, sans réseau de neurones) :

1. On part des **mêmes valeurs quantifiées** que le niveau d'exécution (même plages, mêmes largeurs) :
   le transcodage redonne les **mêmes octets** d'exécution, bit pour bit (essai
   `archive_round_trip_bytes`).
2. Chaque piste est **prédite de son propre passé** (différence d'ordre 1 ou 2, choisie par piste et
   par segment à la cuisson), dans l'ordre du temps ; on garde les résidus entiers.
3. Les résidus de tout le clip sont compressés par **zstd**, déjà dans le moteur pour les paquets
   (DEC-329), avec un dictionnaire cuit par projet (`anim.codec.archive_dictionary`).

Ce que dit l'état de l'art : CurveCodec 2 (préimpression, étude 006 §14.3) attribue son plus grand gain
à « prédire chaque courbe quantifiée à partir de son propre passé » et annonce 0,37 fois les octets
d'ACL au même seuil, avec un modèle d'entropie appris dont « les interpolateurs appris n'ont rien
rapporté ». Nous prenons la prédiction, pas le modèle appris (DEC-332 : la compression neuronale est à
éviter quand une autre voie suffit). **Le gain réel est à mesurer** (`prep-anim-codec-disque` : notre
archive contre ACL 2.2 nu, ACL 2.2 plus zstd, CurveCodec quand son code est public ; temps de
transcodage par clip). Défaut `anim.codec.archive = auto` : l'archive n'est écrite que si elle gagne
au-delà du bruit sur le corpus du projet (DEC-103, DEC-130), sinon le paquet porte le niveau
d'exécution compressé par zstd comme tout bloc.

**La moitié de cuisson** de chaque type d'animation (une implémentation de `CookKind`, contrat par type de `018`, DEC-328 ; ses entrées passent par `CookInputs`, ses domaines sont `animation` et, pour la peau, `render`) vit dans
`t3dd_animation_cook`, appelée par le cuiseur, programme à part (DEC-332) :

| Type | Entrées | Sorties | Clé de cache |
|------|---------|---------|--------------|
| squelette | squelette importé, niveaux d'os voulus, os virtuels, os de combat, modèle d'objectifs | `SkeletonAsset` | contenu + réglages de cuisson |
| clip | clip importé (clés brutes), squelette, réglages du codec | `ClipAsset` d'exécution, archive, bornes, événements, contacts | contenu + `shape_hash` + réglages |
| peau | maillage, poids importés | peau compacte (§3.30), table des os du maillage, régions de quaternions duaux | contenu + squelette |
| visage | définition de visage, formes | `FaceAsset` (§3.27) | contenu + réglages de factorisation |
| base de recherche | clips choisis, schéma de traits | `MatchDatabase` (§3.28) | contenus + schéma |
| carte de reciblage | deux squelettes, chaînes, poses de reciblage, pile | `RetargetMap` (§3.24) ; clips reciblés (§3.24) | contenus + carte |
| programme | description du programme (données ou Rust enregistré) | `AnimProgram` compilé (§3.15) | contenu |

La cuisson est **reproductible octet pour octet** (DEC-328) : ordre fixe, aucune lecture de
l'horloge, flottants en ordre défini ; essai `cook_is_byte_identical` sur deux machines (x86-64,
arm64) en CI. Elle est parallèle par clip (tâches de fond du cuiseur) et adressée par contenu
(`ContentHash`).

**Contacts annotés** (servent au verrouillage d'orteil et aux sondes, §3.21) : à la cuisson de chaque
clip, un contact par pied et par échantillon quand la vitesse horizontale de l'orteil est sous
`anim.cook.contact_speed_mps` (défaut 0,3 m/s, dans la plage 0,1 à 0,5 de Holden, « Foot Locking IK »,
2026-07-30) et sa hauteur sous `anim.cook.contact_height_m` (défaut 0,1 m, même source), nettoyé par
vote majoritaire sur une fenêtre de `anim.cook.contact_vote_samples` échantillons (défaut 5) ; stocké
en intervalles de ticks.

### 3.12 Les bornes cuites par clip (EX-20, Q-6, DEC-335)

Unreal garde des bornes fixes, ou celles de l'asset physique, ajustées par la racine ; une animation qui
en sort est coupée, et sa banque GPU a un coefficient de bornes à régler à la main (CL-11).

**Ce que nous cuisons**, pour chaque paire (clip, squelette) : la boîte, dans l'espace de la racine
**sans** le déplacement de racine, qui contient la coque virtuelle de chaque os gardé à chaque
échantillon, plus la marge `anim.bounds.margin_permille` (défaut 50 ‰ de la diagonale), plus le
rayon maximal de la peau autour de ses os (cuit par maillage : la plus grande distance d'un sommet à
son os dominant). Un clip additif cuit la boîte de son effet maximal ajoutée à la pose de repos.

**À l'exécution**, la borne d'un personnage est l'**union** des boîtes des clips qui jouent (au plus
quatre lecteurs, plus l'action), étendue par :

- la portée maximale de ses chaînes de solveurs (cuite dans le modèle d'objectifs : longueur de chaîne
  plus étirement maximal) quand un solveur est actif ;
- quand la poupée est active : la boîte des corps simulés, lue dans `RagdollBlendedPose` (`027`) du pas.

Cette union est une série sur huit boîtes au plus (`t3dd_math` : `Aabb`), sans échantillonnage de la
pose. Elle est publiée au rendu comme **borne de déplacement** de l'instance (réservée par
`014-rendu-de-la-scene` §3.21) et sert aussi à la visibilité de l'animation (§3.7.5). Essai
`clip_bounds_enclose_every_sample` : sur le corpus, chaque sommet déformé à chaque échantillon est dans
la borne ; un manquement fait échouer la cuisson (`anim.cook.bounds_violated`, avec le clip, l'os,
l'échantillon).

**Pourquoi pas des bornes calculées sur la carte** : elles arriveraient une image trop tard pour
l'élimination de l'image (DEC-173) ; Remedy calcule ses bornes sur la carte pour une végétation dont
l'élimination est aussi sur la carte (compte rendu tiers de la GDC 2024, étude 006 §14.4), ce que nous
gardons en tête pour la géométrie virtualisée de P10, sans le promettre ici.

### 3.13 Les courbes : trois niveaux d'identité (EX-7, Q-7, DEC-339)

Unreal tient ses courbes **par nom** et fusionne des tableaux triés à chaque mélange ; son visage lit ses
contrôles par nom, avec un cache d'index « sûr seulement si l'ordre ne change jamais » (CL-22) ; ses
poids de morphs sont un tableau dense de tous les morphs (ANI-F6, ANI-F20).

| Niveau | Forme | Où il vit | Qui s'en sert |
|--------|-------|-----------|---------------|
| nom | texte | outils, éditeur, commandes, débogage | la personne, un agent |
| `AnimCurveId` | `u32` : 32 bits bas de `name_head(nom)` (BLAKE3, `t3dd_collections`), **unique par projet, vérifié à la cuisson** | code de jeu, réseau, fichiers cuits | une collision est une **erreur de cuisson** (`anim.cook.curve_id_collision`, avec les deux noms), jamais un bogue en jeu |
| `CurveLane` | `u16` : case dense **par squelette**, attribuée à la cuisson pour les seules courbes que ce squelette emploie | lots, clips cuits, visage, morphs | le mélange additionne des tableaux de cases en SIMD |

Pourquoi un hachage de 32 bits suffit : la probabilité d'au moins une collision parmi 10 000 noms est
d'environ 1,2 % (1 − e^(−N²/2³³), calcul de l'étude 008 §16.2) ; la cuisson la détecte et refuse, donc
le jeu n'en voit jamais. Le hachage réutilise `name_head` (aucune fonction de hachage neuve). Le code de
jeu obtient un `AnimCurveId` par `AnimCurveId::of("nom")` **à l'installation de son module**, jamais dans un pas.

**Dans un lot** : `curve_values[case][L]` en `f32` et un mot de présence de 64 bits par 64 cases et par
voie ; une courbe absente vaut sa valeur par défaut (cuite par case). Mélanger deux registres :
`valeur = a × (1 − w) + b × w` sur les cases présentes d'un côté ou de l'autre, avec l'union des
présences ; aucune recherche, aucune fusion triée.

**Dans un clip**, une courbe est une **piste scalaire du même codec** (§3.10), remappée vers les cases
du squelette à la cuisson : un clip cuit pour un squelette porte directement ses numéros de cases.

**Vers le reste du moteur** : une courbe qui pilote un paramètre de matière, un poids de morph ou une
valeur de jeu est déclarée par une **liaison cuite** (`CurveBinding { lane, target }`) ; la cible est
un poids de morph (§3.32), un paramètre de matière (publié avec l'échantillon de pose, lu par le rendu
comme un paramètre d'instance) ou une colonne de jeu (`AnimCurveOut`, `cosmetic`, au plus
`anim.curves.game_outputs` valeurs par personnage). Un script ne lit jamais une courbe par nom dans un
pas : la table nom → `AnimCurveId` sert aux outils.

Gain : coût proportionnel aux courbes **présentes**, pas au total ; preuve par `prep-anim-courbes`
(ns par mélange à 8, 64, 800 courbes et 2, 4, 8 entrées : cases denses contre une fusion par nom
**écrite par nous** dans le banc, jamais le code d'Unreal).

### 3.14 Les événements : messages triés par intervalle de pas (EX-10, Q-8, DEC-339)

Unreal modélise ses événements comme des objets à rappels virtuels qui « peuvent tout faire, même
détruire le composant », tirés sur le thread de jeu ; un événement est tiré si la position précédente
est avant lui et la courante après, et il se perd quand le maillage n'est pas rendu, quand la vitesse
est extrême, ou quand une file est vidée deux fois (étude 008 §16.1, sources datées).

**Cuisson** : chaque événement d'un clip a un `ClipEventId` (`u32`, même règle que `AnimCurveId`), un genre
(`Instant`, `WindowBegin`, `WindowEnd`, `WeightAbove`), un tick (dans la cadence du clip), un masque
de niveaux (`u8`, bit `l` = émis au niveau `l`), un poids minimal (`u8`, en 1/255 du poids du lecteur)
et une charge de 8 octets. La table est triée par tick.

**Émission** (`anim_authority` pour les événements de classe A, `anim_pose` pour la classe B) : pour
chaque lecteur, on émet **tous** les événements de l'intervalle **(tick précédent, tick courant]**,
en ticks entiers (DEC-181) ; une boucle émet la fin puis le début ; une lecture en sens inverse ou en
miroir émet dans l'ordre inverse ; un pas sauté (cadence de 60 ou 30 Hz) émet l'intervalle entier du
pas d'animation : **aucun événement n'est perdu**, quels que soient la vitesse, le niveau ou la
visibilité. Ce choix suit la détection de front d'ozz-animation (« considère ce qui se passe entre deux
échantillons », documentation d'ozz) et le message typé de Bevy 0.15 (2024-11-29) ; il évite l'oubli
que Bevy a pour une animation pilotée image par image (issue n° 21122, 2025-09-18) parce que notre
intervalle est en ticks, pas en échantillons.

**Forme** (`AnimEventRecord`, 48 octets, `Copy`, déclaré `#[event(presentation)]` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5) :

| Champ | Type | Sens |
|-------|------|------|
| `key` | `PresentationKey` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : `source: StableIdentity` (le personnage), `kind: EventKey` (le type d'événement du monde), `tick: TickIndex` (pas d'émission), `rank: u32` (rang dans le pas) | identité stable, réémise à l'identique par une resimulation |
| `event` | `ClipEventId` | identité de l'événement de clip |
| `tick_in_clip` | `u32` | instant exact dans le clip (phase exacte) |
| `player` | `u8` | lecteur (0 à 3, 4 = action) |
| `kind` | `u8` | genre |
| `weight` | `u16` | poids du lecteur au tick, en 1/65 535 |
| `payload` | `[u8; 4]` | quatre premiers octets de la charge ; la charge entière se relit dans le clip par (`event`, `tick_in_clip`) |

Les messages sont écrits dans le **canal d'événements du monde** (`t3dd_ecs::event`), en sortie rangée
par bloc ; au bilan du pas ils sont **triés** par (`tick`, `source`, `event`, `player`), ordre total et
déterministe. Les consommateurs (son, effets, jeu) les lisent au pas suivant, comme tout événement :
**aucun rappel ne s'exécute pendant l'évaluation** ; détruire un personnage est une commande appliquée
au point suivant (CL-7).

**Les contacts de pied** (demande du design du son, `020-audio`, sa partie 011 : « un événement de pas
porte le point de contact et l'identifiant de matériau du sol lu avant le calcul ») : un événement de
genre `Instant` marqué « contact » à la cuisson (pied posé, depuis les contacts annotés, §3.11) est suivi,
dans le même canal, d'un second événement de présentation, `AnimContactRecord` (48 octets) :
`PresentationKey` (même règle), pied (`u8`), drapeaux (`u8`), matériau du sol (`u16`, lu dans
`GroundColumns`, donc avant le calcul, DEC-339), point de contact relatif à la racine (`f32` × 3). Pour
les figurants lointains (niveaux 2 et 3), les pas sont **remplacés par une ambiance de foule** ; les
personnages proches gardent leurs pas (DEC-349). Le son le place dans le monde par le
placement de la racine du même pas. Sans colonne de sol (module `anim_solve` non pris), le matériau vaut
« inconnu » et le son prend son matériau par défaut, comme son design le prévoit.

**Classe A** (fenêtres de coup, d'annulation, d'invulnérabilité ; pas qui font du bruit pour l'IA) : les
fenêtres sont une **table par tick** consultée comme fonction pure de (clip, tick) :
`windows_at(clip, tick) -> WindowSet` (bits d'`ClipEventId` actifs), sans message à rejouer au retour en
arrière (forme de la table par image d'un greffon tiers de retour en arrière et d'événements datés,
étude 008 §16.3, option D). **Classe B** (pas sonores, particules) : la clé de présentation d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`PresentationKey`) suffit
pour qu'une resimulation ne rejoue pas l'effet ; aucune clé de plus.

Preuve : `prep-anim-evenements` (ns par événement émis à 1 000 et 10 000 personnages ; **perdus = 0**
sur un balayage de 0,1 à 8 fois la vitesse et de 30 à 120 Hz ; ordre identique entre x86-64 et arm64).
