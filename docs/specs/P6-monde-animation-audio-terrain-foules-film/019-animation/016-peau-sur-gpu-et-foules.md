# Animation — 3.30 La peau compacte … 3.35.7 Les décalques sur personnages (partie 6)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

Tout ce qui suit vit dans `t3dd_animation` (passes et shaders), sauf mention. Les passes sont des
**contributions** au graphe de rendu (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §4 : `ContributionSink`, `PassSet`) ; leurs
barrières sont posées par le graphe (D8) ; leurs pipelines sont compilés au chargement par la chaîne de
`013-shaders-et-pipelines` (C-3 : zéro compilation après le chargement).

### 3.30 La peau compacte à 8 influences (EX-15, Q-11, DEC-335)

Unreal garde 4 influences par flux, 8 avec un flux de plus, ou illimitées au prix de permutations de
shaders ; quatre à cinq chemins de peau coexistent ; le cache de sommets n'est pas compilé par défaut
(CL-13, ANI-F11, ANI-F33).

**Format cuit** (`SkinAsset`, par maillage et par niveau de maillage) :

| Flux | Forme | Taille par sommet |
|------|-------|------------------:|
| classe « 1 à 4 influences » | indices `[u16; 4]`, poids `[u8; 4]` (somme exacte 255) | 12 o |
| classe « 5 à 8 influences » | indices `[u16; 8]`, poids `[u8; 8]` (somme exacte 255) | 24 o |
| régions de quaternions duaux | un bit par sommet, rangé dans un `BitSet` cuit | 1/8 o |
| table des os du maillage | `[u16]` : os du maillage → os du squelette | — |
| plages | sommets rangés par classe à la cuisson : `[0, n4)` puis `[n4, n)` | — |

**Pourquoi deux classes** : la plupart des sommets d'un personnage ont 4 influences ou moins ; les
ranger à part donne deux plages sans branche dans le shader, et la moitié de la mémoire pour ces
sommets. **Pourquoi la somme exacte de 255** : la cuisson répartit l'erreur d'arrondi sur les plus gros
poids, donc la somme des poids décodés vaut exactement 1, aucun sommet ne « respire ». **Au-delà de 8
influences** dans la source, la cuisson garde les 8 plus lourdes, renormalise, et **mesure l'écart**
(distance maximale de sommet sur les poses du jeu de clips du maillage) ; au-delà de
`anim.cook.skin_error_m` (défaut 0,0005 m), la cuisson le signale (`anim.cook.skin_truncated`, avec les
sommets). Indices en `u16` : aucune limite d'os par section, aucune section (EX-15).

**Déformation** : peau linéaire hors des régions ; **quaternions duaux actifs par défaut** sur les
régions que la cuisson **détecte** (DEC-349 : « activé par défaut mais réglable pour le désactiver ») :
os à forte torsion dans le jeu de clips (épaules, avant-bras, poignets), là où la peau linéaire écrase
le volume ; le réglage `anim.skin.dual_quat_regions` (§9, par projet et par asset) les éteint ; la méthode des auteurs coûte « 7
instructions de plus » que la peau linéaire dans un shader de sommets (Kavan et coll., I3D 2007, page
des auteurs) ; aucun brevet relevé sur cette page (étude 004 §3.8 ; absence non prouvée). Les deux
dans la même passe : le bit de région choisit. Défaut connu (chemin le plus court entre deux
rotations) : la cuisson aligne les hémisphères des quaternions de la pose de liaison.

**Correctifs** : os de torsion et de volume générés à la cuisson et pilotés par `twist_distribute`
(§3.23) ; correctifs de pose cuits en **morphs creux** pilotés par des cases (§3.32). **Décomposition
de peau au cuiseur** (étude 007 §15.4 T8) pour les caches de tissus et de muscles : convertis en os
rigides et poids creux, le jeu ne voit que de la peau ; outil du cuiseur écrit à nous (Dem Bones,
BSD-3, en comparateur seulement : C++, pas de crate-frontière demandée ici). Le déformeur appris reste
un module éteint, après P8 (T-ANI-10).

### 3.31 La pose sur la carte et la passe de peau (EX-13, EX-52, Q-12, Q-15)

**Ce qui va sur la carte** : la **pose locale** (VQS `f32`, 40 octets par os), jamais des matrices
calculées sur le processeur. La carte fait la cinématique directe et les matrices de peau, pour tous
les personnages et tous les niveaux : **un seul chemin**.

**Le canal de publication** (`PoseSampleChannel`, `ChannelValue` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, A57) : à la phase
`publish`, `anim_publish` écrit, pour chaque personnage dont la pose a **changé** au pas (comparaison
au bit avec le dernier échantillon publié), un en-tête de 32 octets (entité, pas, nombre d'os, niveau,
drapeaux) suivi de la pose locale du préfixe du niveau et de ses poids de formes non nuls ; pour un
personnage du niveau 2, seule sa classe A d'affichage (clips, ticks, poids, graine : 48 octets).

**`SceneIntake`** (`014-rendu-de-la-scene` §3.5) prend aussi ce canal, par échange de tampons, une fois
par appareil et par pas (idempotent par le numéro de pas). L'animation ajoute à sa liste un consommateur
(ligne partagée, §14).

**La mémoire sur la carte**, par personnage visible (`RangeBuffer` par blocs, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) :

| Tableau | Forme | Écrit |
|---------|-------|-------|
| anneau de poses | **deux** échantillons de pose locale (40 o par os chacun), datés par leur pas | par la passe d'envoi, seulement quand un échantillon arrive |
| matrices courantes | 3 × 4 `f32` par os (48 o) | par la passe de pose, à chaque image où τ change la pose |
| matrices précédentes | idem | **par échange** avec les courantes au début de l'image : aucun recalcul (EX-13) |
| sommets déformés | position `f32` × 3, normale et tangente octaédriques (20 o) ; position précédente (12 o) | par la passe de peau |

**Les passes**, contribuées **avant** la section `Geometry` (place réservée par
`014-rendu-de-la-scene` §3.21) :

| Passe | Ce qu'elle fait | Lancements | Éteinte quand |
|-------|-----------------|------------|---------------|
| `anim_pose_upload` | copie les échantillons pris dans l'anneau de chaque personnage (zones marquées de la copie processeur du `RangeBuffer`) | un par image | aucun échantillon pris |
| `anim_crowd_sample` (§3.33) | échantillonne la pose locale des figurants au tick affiché | un nombre fixe | aucun figurant visible |
| `anim_pose_resolve` | pour chaque personnage visible dont la pose bouge à τ : interpolation de la pose locale entre ses deux échantillons à l'instant τ de la vue, puis cinématique directe (un fil par os feuille qui remonte sa chaîne, ou préfixes par blocs au-delà de `anim.gpu.prefix_depth`, §3.33), puis × inverse de liaison → matrices courantes | un nombre fixe, indépendant du nombre de personnages | rien ne bouge |
| `anim_morph` (§3.32) | déplacements de formes | un | aucun poids changé |
| `anim_deform` | pour chaque sommet d'un personnage qui bouge : peau linéaire ou par quaternions duaux, ajout des déplacements de formes, écriture position, normale, tangente, et position précédente (lue avant écriture) | un par classe d'influences | rien ne bouge |

**Une fois pour toutes les passes** : les passes de rendu (profondeur, visibilité, ombres de chaque
lumière, rayons) lisent les **sommets déformés** dans les plages de la table creuse réservée par le
rendu (« drapeau déformé après coup », `014-rendu-de-la-scene` §3.21) ; aucune ne refait la peau, ni la
géométrie virtualisée de P10 (EX-52, ANI-F36). La borne de déplacement de l'instance est la borne cuite
de §3.12.

**Ce que d'autres lisent dans les sommets déformés** : les particules (`026-particules`, demande
R-PTC-9 : naissances sur un maillage animé, décalques en espace UV) lisent, sur la carte, les plages de
sommets déformés de la table réservée par le rendu (positions, normales, positions précédentes) et les
coordonnées UV du maillage, sans copie ; l'animation ne fait rien de plus que publier la plage de chaque
instance (déjà dans la table). La boîte de la pose qu'elles demandent est la borne cuite unie de §3.12,
publiée avec l'instance.

**Plusieurs vues à des instants τ différents** (deux fenêtres de l'éditeur à des cadences
différentes) : la pose est résolue **par instant distinct** demandé dans l'image (au plus
`anim.gpu.max_instants_per_image`, défaut 2) ; au-delà, la vue la plus lente prend l'instant de la plus
rapide, compté (`anim.gpu.instants_merged`). Les ombres d'une vue prennent l'instant de leur vue.

**Pose inchangée, gratuite** : un personnage dont aucun échantillon n'arrive et dont l'interpolation ne
change rien (deux échantillons égaux) n'est **dans aucune liste** de travail de l'image : la carte garde
ses sommets déformés et ses matrices ; la passe de peau ne lance aucun groupe pour lui
(`still_character_costs_nothing_on_gpu`). Les vecteurs de vitesse lisent la position précédente, égale
à la courante : vitesse nulle, juste.

**Première image et téléportation** (CL-10) : à l'ajout, ou quand la racine est marquée « sautée »
(`mark_jump`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12), les matrices précédentes et la position précédente reçoivent les
courantes : aucun flou de mouvement faux.

### 3.32 Les morphs creux (EX-14)

Poids de formes **creux** : la liste des non nuls, publiée avec l'échantillon. **Passe `anim_morph`** :
pour un visage factorisé (§3.27), `w × B` puis `× C` ; pour des morphs creux simples (correctifs du
corps, petits jeux), une accumulation par sommet touché (déplacements quantifiés, listes de sommets par
forme, rangées par blocs de 64 sommets à la cuisson pour que l'accumulation se fasse **sans atomique**,
un fil par sommet du bloc). Elle ne tourne que pour les personnages **dont les poids ont changé** ; sinon
les déplacements de l'image précédente restent dans le tampon de déplacements (un tableau par
personnage à formes, en demi-flottants). Le seuil d'un poids nul est `anim.morph.zero_threshold`
(défaut 1/1024) ; un poids qui passe sous le seuil s'annule **en fondu** sur
`anim.morph.fade_out_ms` (défaut 50 ms), jamais d'un coup (CL-14).

### 3.33 La foule sur la carte (EX-19, EX-47, Q-2, Q-10, Q-30, DEC-180, DEC-335)

Unreal recommande des textures d'animation cuites pour la foule (« la solution recommandée pour
l'animation de personnages à grande échelle », forum, 2025-08-05) : sans mélange ni cinématique inverse,
mémoire en clips × images × os ; son évaluateur de séquences sur carte plafonne à 1 024 os, 4 couches,
3 échantillons, échelle uniforme, et remonte la hiérarchie os par os (ANI-F35).

**Le niveau 2** : un figurant est une entité avec son placement (mobile de la scène du rendu), sa
classe A d'affichage (jusqu'à `anim.crowd.max_players` lecteurs, défaut 4 : clip, tick de début,
vitesse, poids, masque de couche), sa graine, et **rien d'autre** : aucune pose sur le CPU, aucune
entité attachée.

**La passe `anim_crowd_sample`** (une famille de lancements de nombre fixe) :

1. **Décodage** : un fil par (figurant visible, os du préfixe de son niveau d'os) décode son clip au
   tick affiché (tick de début + vitesse × (τ − instant de début)), avec le **décodeur Slang du même
   format** (§3.10) ; les ticks sont ramenés par le CPU à un décalage de 32 bits depuis le début du clip
   sur une carte sans entiers de 64 bits (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20).
2. **Mélange** : couches (remplacement ou additif, masque d'os cuit), jusqu'à `max_players` lecteurs ;
   transition par **fondu court** de deux lecteurs sur `anim.crowd.transition_ms` (défaut 200 ms) : la
   foule n'a pas d'inertialisation (pas d'état par os sur la carte) ; un figurant qui monte au niveau 1
   en prend une (§3.7).
3. **Écriture** de la pose locale dans l'anneau de pose du figurant ; la suite est la même passe
   `anim_pose_resolve` que pour les héros : **un seul chemin** de cinématique et de peau.

**La hiérarchie sur la carte** : un **fil par os feuille** qui remonte toute sa chaîne et écrit chaque
os qu'il traverse (calcul redondant, aucune barrière par niveau) : Remedy est passé de 137 envois et
barrières par image à 8, trois fois plus rapide, pour environ 5 000 maillages déformés et 7 millions
de sommets en environ 1,5 ms sur PS5 (GDC 2024, compte rendu tiers du 2026-04-23) ; au-delà de
`anim.gpu.prefix_depth` niveaux (défaut 30, **à mesurer** par `prep-anim-gpu-arbre`), la mise à jour par
**préfixes parallèles par blocs de 64 os** avec deux barrières par bloc gagne (arXiv 2505.06703,
2025-05-10 : 10 000 personnages de 300 os, profondeur 15 à 120, RTX 3080 ; meilleur au-delà de 30
niveaux). Traverse fait toute sa foule en **7 envois de calcul au total, quel que soit le nombre
d'objets animés** (billet du 2023-12-24) : nous visons un nombre fixe d'envois, publié par
`anim.stats`.

**Les limites, lues et vérifiées** (EX-47, Q-30) : la seule limite du chemin est celle de l'appareil
(taille de groupe, mémoire partagée par groupe pour les préfixes), lue au démarrage ; la cuisson vérifie
chaque squelette contre `anim.gpu.max_bones_cook` (défaut 1 024, la plus petite borne garantie des
plateformes visées, à relire par plateforme) ; un squelette qui dépasse la borne lue sur l'appareil
**reste au niveau 1 sur le CPU**, et `anim.status` le nomme (`gpu_fallback`, avec le squelette) :
**jamais silencieux** (DEC-335). Échelle par axe gérée. Le reciblage n'a pas lieu sur la carte : la
foule lit des clips **reciblés à la cuisson** (§3.24).

### 3.34 La variété de la foule

Chaque figurant tire de sa graine (`t3dd_math::draw`, clé = graine, compteur = numéro du tirage) : sa
**phase** de départ (jamais deux figurants au pas, défaut connu de la foule, étude 004 §3.10), sa vitesse
dans `anim.crowd.speed_jitter_permille`, son clip dans la liste déclarée par le jeu, sa tenue et ses
accessoires dans des listes déclarées : **tirage uniforme** dans chaque liste. **Aucune règle à poids**
sur la tenue et l'animation, aucun tableau de décalages d'animation par règle : c'est la voie d'Electronic
Arts US 10,403,018 B1 (étude 007 §15.1), que le conseil relit avant tout ajout de pondération. Deux
machines tirent la même foule (même graine, même générateur).

### 3.35 Les replis (DEC-142, DEC-180)

| Ce qui manque | Repli | Visible ? |
|---------------|-------|-----------|
| calcul sur la carte pour la peau (serveur, essais, matériel ancien) | peau sur le CPU : même format, séries de `t3dd_math`, sommets écrits dans le tampon de sommets de l'instance | oui (`anim.status`) |
| calcul suffisant pour la foule (mobile ancien, très bas de gamme) | **textures d'animation cuites** (DEC-180) : par clip de foule, matrices d'os par échantillon dans une texture, lues dans le shader de sommets ; un seul clip par figurant, aucun mélange | oui ; écrit, compilé et essayé en CI même sans ce matériel |
| SIMD | séries scalaires | oui |
| matrices coopératives | chemin `vector`, puis CPU | oui |
| entiers de 64 bits sur la carte | décalage de 32 bits par le CPU | non (aucune perte) |

**Ce qu'une texture cuite coûte** : clips × échantillons × os × 48 octets (une matrice 3 × 4 par os et
par échantillon), contre le clip compressé du niveau 2 ; `prep-foule-vs-textures` mesure les deux à
1 000 et 10 000 figurants (ms de carte, Mo).

### 3.35.1 Les structures partagées entre Rust et Slang

Chaque structure lue par la carte a **une seule source** : un fichier Slang du dossier
`crates/t3dd_animation/shaders/`, d'où la structure Rust `#[repr(C)]` est générée (règle de
`014-rendu-de-la-scene` §3.7 pour `MeshletHeader` et de `013-shaders-et-pipelines` pour les recettes).

| Structure | Fichier source | Taille | Champs |
|-----------|----------------|-------:|--------|
| `PoseSampleHeader` | `shaders/pose.slang` | 32 o | entité (indice, génération), pas (`u64`), nombre d'os (`u16`), niveau (`u8`), drapeaux (`u8` : téléporté, formes présentes, échelle non uniforme), décalage de la pose dans la voie (`u32`), nombre de poids de formes (`u16`), réserve |
| `LocalBone` | `shaders/pose.slang` | 40 o | `rotation: float4`, `translation: float3`, `scale: float3` |
| `CharacterGpu` | `shaders/pose.slang` | 64 o | place d'instance du rendu (`InstanceSlot`), squelette (`u32`), plage de l'anneau de pose, plage des matrices, plage des sommets déformés, pas des deux échantillons, nombre d'os du niveau, drapeaux |
| `SkeletonGpu` | `shaders/skeleton.slang` | 32 o + tableaux | parents (`u16`), profondeur (`u8`), os feuilles, inverses de liaison 3 × 4, blocs de 64 os pour les préfixes |
| `CrowdPlayer` | `shaders/crowd.slang` | 16 o | clip (`u32` : index de la table des clips résidents), tick de début (décalage 32 bits), vitesse (`f16`), poids (`f16`), masque de couche (`u16`), genre (`u8`), réserve |
| `CrowdRecord` | `shaders/crowd.slang` | 80 o | `CharacterGpu` et quatre `CrowdPlayer` réduits à 4 o d'index dans une table de lecteurs (la forme exacte est fixée par le lot `animation-foule`) |
| `ClipGpuHeader` | `shaders/clip_decode.slang` | 64 o | l'en-tête du format d'exécution (§3.10), tel quel |
| `SkinVertex4`, `SkinVertex8` | `shaders/deform.slang` | 12 o, 24 o | indices et poids de §3.30 |
| `DeformedVertex` | `shaders/deform.slang` | 20 o | `position: float3`, `normal: uint`, `tangent: uint` (octaédriques) |
| `MorphBlockHeader` | `shaders/morph.slang` | 16 o | premier sommet du bloc, nombre de formes qui le touchent, décalage des déplacements |

Le décodeur du clip a **deux réalisations d'après la même spécification de bits** (Rust dans
`src/clip/decode.rs`, Slang dans `shaders/clip_decode.slang`) : l'essai `cpu_gpu_decode_agree` les
compare sur le corpus d'essai à chaque contrôle (sur la carte de la machine de CI quand elle en a une ;
sinon par le chemin de calcul de repli du shader, compilé et validé comme les autres, DEC-142).

### 3.35.2 L'ordre dans l'image et les dépendances

```text
SceneIntake (014)        prend : canaux du rendu, placements, PoseSampleChannel
   │
anim_pose_upload         écrit : anneaux de poses          (copie)
   │
anim_crowd_sample        lit : CrowdRecord, clips résidents ; écrit : anneaux de poses des figurants
   │
anim_pose_resolve        lit : anneaux, τ des vues ; écrit : matrices courantes (après échange avec les précédentes)
   │                \
anim_morph           \   lit : poids de formes ; écrit : déplacements
   │                  \
anim_deform  ◄─────────┘ lit : matrices courantes et précédentes, déplacements, peau ; écrit : sommets déformés
   │
section Geometry (014) et toutes les passes qui lisent des sommets
```

Les dépendances sont déclarées par les ressources de chaque passe (`PassSetBuilder` : tampons importés
et écrits) ; le graphe de rendu pose les barrières, et peut placer `anim_crowd_sample`,
`anim_pose_resolve`, `anim_morph` et `anim_deform` dans la file de calcul asynchrone quand l'appareil
en a une (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`), le rendu de l'image précédente se recouvrant avec eux.

### 3.35.3 Ce que la carte coûte, cibles (toutes à mesurer)

| Mesure | Cible | Ce qui la fonde | Banc |
|--------|-------|-----------------|------|
| peau, par million de sommets déformés | ≤ 0,3 ms sur la machine de mesure | Remedy : ~7 millions de sommets de végétation en ~1,5 ms sur PS5, tout compris (compte rendu tiers) | `prep-skin-gpu` |
| personnage immobile | 0 µs de carte | forme de §3.31 | `prep-skin-gpu` (cas « immobile ») |
| nombre de lancements des passes de pose | constant, de 1 à 100 000 personnages | Traverse : 7 envois quel que soit le nombre ; Remedy : 8 | `prep-anim-gpu-arbre` |
| 10 000 figurants de 60 os, 2 lecteurs | ≤ 1 ms de carte (échantillonnage, pose, peau de 3 000 sommets chacun) | aucun chiffre publié comparable ; la ville de démonstration d'Unreal n'anime par squelette que 30 personnages et pose 500 maillages par sommets (étude 006 §14.5) | `bench/animation-foule` |
| mémoire de la foule de 10 000 figurants | clips compressés + 176 o par os visible | §3.7.2 ; contre textures cuites (clips × échantillons × os × 48 o) | `prep-foule-vs-textures` |

### 3.35.4 Essais de cette partie

| Essai | Ce qu'il vérifie |
|-------|------------------|
| `skin_weights_sum_exactly_one` | somme décodée des poids égale à 1 pour chaque sommet cuit |
| `skin_truncation_error_reported` | une source à 12 influences est réduite à 8 et l'écart est publié |
| `dual_quat_region_preserves_volume` | sur une torsion de 180°, le volume d'un cylindre d'essai reste à ± `anim.test.volume_tolerance` |
| `still_character_uploads_nothing` | aucun octet envoyé pour un personnage immobile |
| `still_character_costs_nothing_on_gpu` | aucun groupe lancé pour lui (compteur de la passe) |
| `previous_matrices_are_swapped_not_recomputed` | les matrices précédentes sont celles de l'image d'avant, au bit près |
| `teleport_clears_motion_vectors` | après un saut, position précédente égale à la courante |
| `deform_once_for_all_passes` | une seule écriture de sommets déformés par image, quel que soit le nombre de passes qui les lisent |
| `crowd_and_hero_share_resolve_path` | la passe de pose est la même pour un héros et un figurant (même pipeline) |
| `cpu_gpu_decode_agree` | écart CPU et carte sous la tolérance de coque |
| `gpu_limits_checked_at_cook` | un squelette au-delà de la borne est signalé à la cuisson ; au-delà de la borne lue, repli CPU nommé |
| `crowd_seed_gives_same_crowd` | même graine, même foule, sur deux machines |
| `crowd_never_marches_in_step` | phases tirées : aucune paire de figurants voisins en phase à 1/64 de cycle près au-delà du hasard attendu |
| `morph_pass_skipped_when_weights_still` | aucun lancement de `anim_morph` sans poids changé |
| `morph_weight_fades_out` | un poids qui tombe sous le seuil s'annule en fondu |
| `texture_fallback_builds_and_draws` | le repli par textures cuites se construit et dessine en CI |
| `cpu_skin_matches_gpu_skin` | la peau CPU de repli et la peau de la carte s'accordent à la tolérance |

### 3.35.5 Ce qui reste un pari

- Le seuil de profondeur entre la remontée par fil et les préfixes dépend de la carte ; il est mesuré
  sur la machine de mesure et **conçu sans être mesuré** ailleurs.
- La foule à 10 000 figurants animés par squelette sous 1 ms de carte n'a aucun chiffre publié
  comparable : c'est la cible, pas une promesse.
- Les quaternions duaux par région doivent tenir leur coût annoncé (« 7 instructions de plus ») dans
  une passe de calcul ; `prep-skin-qualite` mesure l'écart au maillage de référence en mm et le coût.

### 3.35.6 Ce que le CPU fait encore pour un figurant

Un figurant ne coûte **aucune pose** sur le CPU, mais sa classe A avance comme celle de tout
personnage, dans `anim_authority`, au rythme de sa famille (défaut `OneIn(4)`, 30 Hz, phase par
graine) :

1. **Choix des clips** : depuis l'intention de son IA (marcher, s'arrêter, tourner, regarder ; interface
   d'intentions du chantier des PNJ, T-IA-1), une petite table cuite (`CrowdClipTable` : intention,
   vitesse → clip et vitesse de lecture), sans machine d'état complète ; un changement démarre un fondu
   court (§3.33).
2. **Ticks** : tick de début et vitesse, entiers ; aucun échantillonnage.
3. **Déplacement** : la racine suit le mouvement de l'IA (pas le déplacement de racine du clip) ; la
   vitesse de lecture est réglée pour que la foulée colle à la vitesse (`anim.crowd.stride_match`) : un
   rapport, pas une retouche de pose.
4. **Événements** : émis par intervalle de ticks comme pour tous (§3.14), **si leur masque de niveaux
   contient le niveau 2**. Les pas des figurants lointains sont **remplacés par une ambiance de foule**,
   les personnages proches gardent leurs pas (DEC-349 ; réglage `anim.crowd.far_footsteps_ambience`).
   Aucun événement voulu n'est perdu.
5. **Publication** : 48 octets de classe A d'affichage, seulement quand ils changent (un figurant qui
   marche en boucle ne publie qu'à ses changements de clip, pas à chaque pas : la carte déduit le tick
   affiché de τ).

Coût visé : de l'ordre d'une centaine de nanosecondes par figurant et par appel de sa famille, en lots,
**à mesurer** par `bench/animation-foule` (partie CPU, publiée à part de la partie carte).

Un figurant qui monte au niveau 1 reçoit sa ligne dans un magasin de lots (§3.5) au point
d'application du pas ; sa première pose CPU part de l'échantillon du même tick (§3.7), son
inertialisation absorbe l'écart entre le décodeur Slang et le décodeur Rust.

### 3.35.7 Les décalques sur personnages (DEC-349, T-EFX-17, demande R-PTC-9 de `026-particules`)

DEC-349 met les décalques sur personnages dans l'animation. T-EFX-17 en fixe la forme : rendu-cible en
espace UV du personnage, positions avant peau, résolution réglable, réutilisation du rendu-cible le plus
ancien, plafond de mémoire par personnage réglable et visible ; jamais un décalque attaché à un os (il
glisse). Le design des particules (`026`, partie 019, §13.1 et R-PTC-9) le demande pour les impacts.

**Entrée** : `anim.decal.add` ou un événement de jeu (`DecalRequest` : entité, os touché, position et
direction **dans le repère de l'os**, taille, asset de décalque). L'os vient du demandeur (corps touché
de la poupée de `027` → os, ou os le plus proche du point d'impact). Le repère de l'os rend le décalque
indépendant de la pose : il est placé une fois, au pas de la demande.

**Calcul** (passe `anim_decal`, dans l'image, seulement quand une demande arrive) :

1. La boîte du décalque passe du repère de l'os à l'**espace de liaison** du maillage par la pose de
   liaison de l'os (`inverse_bind` inverse, §3.8) : c'est la place du décalque **avant peau**.
2. Un lancement trame les triangles du maillage **dans l'espace UV**, sur le rendu-cible du personnage ;
   chaque texel reçoit la position **avant peau** du maillage (positions de liaison de `SkinAsset`) ;
   le décalque s'écrit si cette position est dans la boîte, avec un fondu sur le bord et un test de
   normale (pas de décalque à travers le corps).
3. La matière du personnage lit le rendu-cible par ses UV, comme une couche de plus (demande au design
   des matières `015`, §13.3).

**Rendu-cible** : un par personnage décoré, `anim.decal.target_px` de côté (512 par défaut), pris dans
une réserve de `anim.decal.max_targets` cibles ; réserve pleine : la cible **la plus anciennement
employée** est réutilisée (effacée), compté ; mémoire par personnage plafonnée par
`anim.decal.max_bytes_per_character`, visible par `anim.decal.stats`. Rien ne coûte tant qu'aucun
décalque n'est demandé ; un personnage décoré ne coûte que la lecture de sa cible dans sa matière.

**Pourquoi c'est juste** : le décalque vit dans l'espace UV, donc il suit la peau sous toute pose sans
glisser ; les positions avant peau rendent la projection identique quelle que soit la pose au moment du
coup. Brevet relevé sur les décalques (Activision US 12,064,688 : subdivision de la vue) : sans rapport,
aucune subdivision de vue ici.

**Essais** : `decal_follows_skin_in_any_pose` (même texel sous dix poses), `decal_never_bound_to_bone`,
`decal_target_reuse_oldest`, `decal_memory_cap_respected`, `no_decal_no_pass`. **Banc** : `prep-decalques`,
partie « personnages » (ms de carte par décalque, mémoire par personnage, plafond).

