# Particules — 3.7 à 3.12 Le langage d'effet et sa compilation (partie 2/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.7 Le modèle d'auteur

DEC-202 : modules plus graphe de valeurs. DEC-297 (1) : un seul langage, compilé vers le processeur et
la carte, même résultat. DEC-341 : programmes par famille de modules, expressions et réglages en données.

**Un effet** (`EffectDoc`) contient :

| Élément | Contenu | Règle |
|---------|---------|-------|
| Paramètres | nom, type (`f32`, `vec3`, `color`, `int`, `bool`), défaut, bornes | noms uniques `[a-z_][a-z0-9_]*` ; un paramètre changé ne recompile rien |
| Émetteurs | 1 à `effects.asset.max_emitters` (16 par défaut) | chacun a sa pile de modules, ses rendeurs, sa disposition d'état |
| Pile de modules | ordonnée, par étape : `spawn`, `update`, `on_event`, `render` | l'ordre des familles est fixé (§3.10) ; l'auteur ordonne dans une famille |
| Graphe de valeurs | dans un module, chaque champ est une constante, un intervalle tiré, une courbe sur la vie, ou une expression | compilé en petit programme (§3.9) |
| Événements | déclarés par émetteur : nom, charge (jusqu'à 3 valeurs de 16 bits) | lus par un autre émetteur du même effet ou par le jeu |
| Profil de mise à l'échelle | référence à un `ScalingProfile` (§3.48) | `default` si absent |
| Replis | planche cuite (palier bas, §3.37), cache (§3.44) | facultatifs ; utilisés par les niveaux et par l'export |

**Ce que l'auteur ne peut pas écrire.** Aucune boucle, aucun appel au jeu, aucune écriture dans le monde
(T-NON-40, DEC-174). Un effet réagit à des événements ; il ne décide rien pour le jeu.

**Le source.** Le document d'effet est un type Rust réfléchi (`#[derive(Reflect)]`, `ecs` §3) écrit dans
le format texte du document de `scene` ; `018` le range comme tout asset (DEC-329 : aucune copie pour
l'éditeur). L'extension est `.effect`. Un fichier `.particles.json` de Trillion3D s'importe par
l'importeur de `018` (correspondance tenue par `t3dd_effects_tools`, lot `particules-export-web`).

## 3.8 Les modules et le graphe de valeurs

Les modules sont à nous : noms, découpage et défauts (`007` §9.2 interdit le découpage tiers). Chaque
module appartient à une **famille** ; la famille fixe sa place dans le pas.

| Famille | Modules | Ce que le module fait |
|---------|---------|-----------------------|
| `rate` (processeur) | `steady_rate`, `rate_curve`, `burst`, `distance_rate`, `on_event_spawn`, `channel_spawn` | combien naissent à ce pas : débit par seconde avec reste fractionnaire ; débit sur une courbe de la boucle ; rafale à un instant ; débit par mètre parcouru ; naissance par événement ; naissance aux points d'un canal de données (§3.23 bis) |
| `shape` | `at_point`, `in_box`, `in_sphere`, `in_cylinder`, `in_ring`, `on_mesh`, `on_skinned_mesh`, `along_spline`, `along_path` | lieu de naissance ; surface ou volume ; triangle tiré par l'aire (table d'alias) ; maillage animé lu chez `019` ; chemin parcouru par l'émetteur depuis le pas d'avant |
| `init` | `initial_speed`, `cone`, `inherit_velocity`, `initial_size`, `initial_spin`, `lifetime`, `variant` | valeurs de naissance tirées par Philox |
| `force` | `gravity`, `acceleration`, `drag`, `wind`, `curl_noise`, `attract`, `vortex`, `vector_field`, `speed_limit` | accélérations ; `drag` intégrée exactement ; `wind` lit `wind_at` de `024` ; `vortex` tourne aussi la vitesse (D-17) |
| `collide` | `collide` (un seul module, à sources), `kill_volume`, `kill_plane`, `ground_contact` | contrat du §3.24 ; `ground_contact` lit `terrain_height_at` et le champ de contact de `030` (R-TV-11), en lecture seule |
| `integrate` | implicite, toujours présent | intégration exacte sous accélération constante sur le pas ; quantification ; mort par l'âge |
| `event` | `on_death`, `on_collision`, `on_threshold`, `on_age`, `to_channel` | écrit un événement (§3.22) ; `to_channel` le copie dans un canal de données (§3.23 bis) |
| `render` | `sprite`, `mesh`, `ribbon`, `light`, `decal`, `volume_splat`, `distortion` | §3.28, §3.35, §3.36 ; leurs couleurs, tailles et images sont des valeurs lues à l'âge |

**Le graphe de valeurs.** Un champ de module prend l'une de quatre formes :

| Forme | Exemple | Compilée en |
|-------|---------|-------------|
| constante | `speed = 4.0` | une entrée de la table des constantes ; repliée dans le programme |
| intervalle tiré | `speed = 2.0..6.0` | `lerp(a, b, unit(draw(seed, birth, k)))`, `k` = rang du tirage dans l'émetteur |
| courbe | `size = curve(age_norm)` | une entrée de la table des courbes (clés, §ci-dessous) |
| expression | `size = 0.2 * curve(age_norm) * param(scale)` | un programme à pile (§3.9) |

**Les courbes** (question Q-10 de Trillion3D ; DEC-349). Une courbe d'effet **est** une courbe à clés de
`t3dd_scene` : même format (`CurveView`), même évaluateur (`evaluate_curve`, écrit une fois par un lot de
`019`, `019/018` §4.10). Ce design n'écrit aucun évaluateur ni aucune validation de courbe : il donne le
temps (l'âge normalisé, porté sur l'échelle de temps de la courbe) et lit la valeur. Jamais de cuisson en
128 échantillons (valeur d'origine tierce, `007` §9.2). **La version Slang** de l'évaluateur a un seul
propriétaire : le lot de `019` qui écrit l'évaluateur de `t3dd_scene`, dans la bibliothèque Slang de
cette crate ; ce design l'importe (demande R-PTC-9 (c)). Un essai commun compare les deux versions,
valeur par valeur ; il vit avec elles.

**Valeurs par défaut des modules neufs.** Elles ne viennent pas de l'app de référence. Celles que
Trillion3D a d'origine non établie (taille 0,1 m, vie 1 s, vitesse 1 m/s, `007` §9.3) sont des indices,
revus au lot `particules-langage` contre les effets de la bibliothèque de démonstration (T3D-9).
Gravité : celle du monde physique (`027`) ; sans module physique, la pesanteur normale 9,80665 m/s²
(constante physique, admise en dur, §Constantes de la partie 019).

### 3.8 bis Les champs des modules, leurs unités et leur part dans les bornes

Unités du moteur : mètre, seconde, radian, couleur RVB linéaire (`006` §2.1 de Trillion3D donne les
mêmes ; ce sont des unités du SI, pas un choix tiers). Les défauts marqués « à mesurer » sont revus au lot
`particules-langage` sur les effets de démonstration ; aucun ne vient de l'app de référence.

| Module | Champs (unité) | Défauts | Sans état possible ? | Part dans la boîte (§3.18) |
|--------|----------------|---------|:---:|-----------------------------|
| `steady_rate` | débit (1/s) | 20, indice de l'éditeur de Trillion3D (`006` §6.2), à mesurer | oui | — |
| `rate_curve` | courbe du débit sur la boucle ; durée de boucle (s) | — ; 2 | oui | — |
| `burst` | instant (s), nombre, répétitions, intervalle (s) | 0 ; 20 (indice de Trillion3D, à mesurer) ; 1 ; 0 | oui | — |
| `distance_rate` | particules par mètre parcouru | 4, à mesurer | non (dépend du chemin) | — |
| `on_event_spawn` | événement source, enfants par événement, vitesse héritée (part) | — ; 1 ; 0 | non | portée des enfants ajoutée à celle de la source |
| `channel_spawn` | canal, enfants par fiche, distance d'élimination (m) | — ; 1 ; `effects.channel.default_cull_m` (150) | non | mesurée (les points viennent du jeu) |
| `at_point` | décalage (m) | 0 | oui | point |
| `in_box`, `in_sphere`, `in_cylinder`, `in_ring` | demi-tailles, rayons, hauteur (m) ; volume ou surface | 1 m ; volume | oui | la forme |
| `on_mesh` | maillage (asset), pondération par l'aire (table d'alias cuite) | — | oui | boîte du maillage |
| `on_skinned_mesh` | entité animée, os (facultatif) | — | non | boîte de la pose (lue chez `019`) |
| `along_spline` | courbe (asset), paramètre | — | oui | boîte de la courbe |
| `along_path` | — (chemin de l'émetteur depuis le pas d'avant) | — | oui | chemin du pas |
| `initial_speed` | vitesse (m/s), intervalle | 1, indice de Trillion3D à mesurer | oui | `v_max` |
| `cone` | axe, demi-angle (rad) | +Y ; 0,26 (15°, indice de l'éditeur de Trillion3D, à mesurer) | oui | — |
| `inherit_velocity` | part de la vitesse de l'émetteur | 0 | oui | `v_max` augmentée de `effects.inherit.max_speed_mps` × part |
| `initial_size` | demi-largeur (m), rapport hauteur sur largeur | 0,1, indice de Trillion3D à mesurer ; 1 | oui | ajoutée à la boîte |
| `initial_spin` | angle (rad), vitesse angulaire (rad/s) | 0 ; 0 | oui | — |
| `lifetime` | durée (s), intervalle | 1, indice de Trillion3D à mesurer | oui | fixe `vie_max` |
| `variant` | nombre de variantes (image de planche, maillage) | 1 | oui | — |
| `gravity` | — (lue au monde) | gravité du monde | oui | `|g|·vie_max²/2` |
| `acceleration` | vecteur (m/s²), repère monde ou effet | 0 | oui | `|a|·vie_max²/2` |
| `drag` | coefficient (1/s), vitesse de repos (m/s) | 0 ; 0 | oui | borne la portée par la vitesse de repos |
| `wind` | part du vent du monde suivie, coefficient (1/s) | 1 ; 1 | non (lit `024`) ; oui si vent de l'effet | vent maximal du champ (`024`) × `vie_max` |
| `curl_noise` | force (m/s²), fréquence (1/m), dérive (m/s), graine | 0 ; 1 ; 0 ; 0 | non | `force·vie_max²/2` |
| `attract` | cible, force (m/s²), rayon (m), décroissance, rayon de mort (m) | — | non | mesurée si la force est un paramètre |
| `vortex` | axe, centre, vitesse angulaire (rad/s), attraction (m/s²) | +Y ; 0 ; 1 ; 0 | oui si fixes | rayon de naissance |
| `vector_field` | texture 3D ou champ de grille, force | — | non | mesurée |
| `speed_limit` | vitesse maximale (m/s) | aucune | oui | borne `v_max` |
| `collide` | sources permises, réponse (`bounce`, `stop`, `slide`, `kill`), restitution, frottement, rayon (part de la taille), `behind` | toutes ; `bounce` ; 0,3 ; 0,2 ; 1 ; `unknown` | non (sauf source `plane`) | — |
| `kill_volume`, `kill_plane` | forme, côté | — | oui | — |
| `ground_contact` | réponse au sol (`stop`, `kill`, `slide`), lecture du champ de contact (oui ou non) | `stop` ; non | non | — |
| `on_death`, `on_age` | événement, âge (part de la vie) | — | oui | — |
| `on_collision`, `on_threshold` | événement, attribut, seuil | — | non | — |
| `to_channel` | événement source, canal, correspondance des champs | — | non | — |
| `sprite` | orientation, planche, douceur (m), étirement (s), mélange (`additive`, `premultiplied`, `ordered`), couleur et opacité sur la vie | face à la caméra ; aucune ; taille max ; 0 ; `premultiplied` | — | — |
| `mesh` | maillage, orientation (`tumble`, `velocity`, `fixed`), opaque ou translucide | — ; `tumble` ; opaque | — | — |
| `ribbon` | groupe, largeur sur la vie, coordonnée (`length`, `age`), face (`camera`, `normal`) | — ; taille ; `length` ; `camera` | — | — |
| `light` | couleur et intensité sur la vie, rayon sur la vie, ombre (`off`, `hero`) | — ; — ; `off` | — | — |
| `decal` | matière de décalcomanie, taille, durée, fondu | — | — | — |
| `volume_splat` | densité (1/m), rayon (m) | — | — | — |
| `grid_source` | quantités déposées (combustible, température, fumée, vitesse) | — | — | — |
| `distortion` | force (pixels), texture de normales | — | — | — |

Un module dont un champ dépend d'un paramètre de l'effet prend, pour sa part dans la boîte, la borne
haute déclarée du paramètre. Un paramètre sans borne haute rend la boîte « mesurée » (§3.18).

## 3.9 La compilation : un effet devient des tables

`t3dd_effects_lang::compile(doc) -> CompiledEffect` est une fonction pure. Elle tourne dans l'outil de
cuisson (`018`) et, pour l'édition à chaud, sur un worker de fond de l'éditeur. Le même document donne
les mêmes octets sur toute machine (DEC-328 : cuisson reproductible ; essai `compile_same_bytes_anywhere`).

**Ce que produit la compilation**, par émetteur :

| Table | Format | Taille |
|-------|--------|--------|
| en-tête d'émetteur | disposition d'état, capacité (règle et paramètres), bornes, familles présentes (masque de 32 bits), indices des tables | 128 octets |
| liste des modules | une entrée de 16 octets par module : genre (`u16`), famille (`u8`), drapeaux (`u8`), décalage de ses champs dans la table des champs (`u32`), nombre de champs (`u16`), réserve | 16 octets × modules |
| table des champs | un mot de 32 bits par champ : forme (2 bits) et indice (30 bits) vers constante, intervalle, courbe ou programme | 4 octets × champs |
| constantes | `f32` | 4 octets chacune |
| courbes | copies des courbes de `t3dd_scene` au format de `CurveView`, rangées dans l'arène des tables | celle du format de `t3dd_scene` |
| programmes | mots de 32 bits | au plus `effects.expr.max_ops` mots par expression |
| plan des événements | sources, consommateurs, charges | 16 octets par lien |
| rendeurs | descripteurs (§3.28) | 64 octets chacun |

**Le jeu d'instructions des expressions.** Un mot de 32 bits : code (8 bits), opérande A (12 bits),
opérande B (12 bits). Une pile de valeurs `f32` de profondeur `EXPR_STACK_DEPTH` (8, constante de
structure). Aucune boucle, aucun saut : seul `select` choisit. Un programme fait au plus
`effects.expr.max_ops` mots (64 par défaut) : le temps est borné (D9).

| Famille d'opérations | Codes |
|----------------------|-------|
| entrées | `const i`, `param i`, `attr k` (âge normalisé, âge, vitesse, taille, position x y z, temps d'effet, indice de naissance), `draw k` (tirage `k` de Philox), `curve i`, `noise3 i` (bruit de gradient à période fixe), `chan k` (champ `k` de la fiche de canal, à la naissance seulement, §3.23 bis) |
| étapes de l'auteur (§3.10 bis seulement) | `grid_read c`, `grid_cell c d` (cellule voisine, décalage constant de −1 à +1 par axe), `grid_add c` (dépôt en virgule fixe), `nbr_sum p`, `nbr_min p`, `nbr_max p`, `nbr_count` (réduction du sous-programme `p` sur les voisins) ; dans un sous-programme de voisin : `nbr_attr k`, `nbr_dist`, `nbr_dir i` |
| arithmétique | `add`, `sub`, `mul`, `div`, `neg`, `abs`, `min`, `max`, `clamp`, `lerp`, `fract`, `floor` |
| fonctions | `sqrt` (correctement arrondie des deux côtés), `sin`, `cos`, `exp2`, `log2`, `pow` (par `exp2` et `log2`) |
| choix | `lt`, `gt`, `select` |

**Les fonctions transcendantes et le tirage** ne sont pas écrits ici. Côté processeur : le seul chemin
transcendant de `t3dd_math` (DEC-154) et `t3dd_math::draw`. Côté carte : la bibliothèque Slang du socle,
seul propriétaire du miroir de `draw` (R-TV-10 de `030`, DEC-351) ; ce design lui demande d'y tenir aussi
le miroir des quatre fonctions `sin`, `cos`, `exp2`, `log2` de `t3dd_math`, mêmes coefficients, produits
non fusionnés (qualificatif `precise`) (demande R-PTC-13). Que le compilateur de Metal respecte `precise`
est **à vérifier** au lot `particules-noyaux-simulation` (essai `cpu_gpu_same_within_ulps`). Raison :
DEC-154 (un seul chemin transcendant), DEC-351 (un seul générateur) et EX-1.

**Repliement.** Une expression sans entrée variable devient une constante ; un intervalle de bornes égales
devient une constante ; un module dont tous les champs sont nuls et sans effet est retiré (rapport de
compilation). Les attributs jamais lus par un rendeur ni par un module ne sont pas stockés : c'est la
disposition d'état qui le dit (§3.13).

**L'ordre des tirages.** Chaque champ tiré reçoit à la compilation un rang `k` fixe dans son émetteur.
Ajouter un module en fin de pile ne change pas les tirages des autres (graine enfant par indice stable,
`draw::child_key`, T-EFX-25).

## 3.10 Les programmes par famille : un nombre fixe de pipelines

DEC-341 : « aucune explosion de pipelines ». Le chiffre à battre est celui d'un jeu livré : 6 787
pipelines pour 1 689 effets, 761 Mo, plus de 30 minutes de compilation (`009` §17, **source** Feller,
GPC 2025).

**Les noyaux.** Chaque noyau lit les tables d'un émetteur par son indice. Tous les émetteurs de tous les
effets d'une même famille partagent le même noyau.

| Noyau | Ce qu'il fait | Variantes (axes `Constant`) |
|-------|---------------|-----------------------------|
| `effects_spawn` | naissances : place, valeurs initiales, insertion dans la liste | largeur d'onde (3) |
| `effects_update` | forces, collision, intégration, événements, pour une tranche de 64 particules | largeur d'onde (3) × disposition d'état (`Minimal`, `Standard`, `Wide` : 3) |
| `effects_update_hot` | même chose, pile de modules figée à la compilation | jusqu'à `effects.kernels.hot_variants` (8) piles les plus coûteuses, choisies par mesure |
| `effects_compact` | partition stable, comptes, boîtes, arguments indirects | largeur d'onde (3) |
| `effects_events` | gestion des événements, naissances d'enfants | 1 |
| `effects_render_prep` | culture par particule, choix du chemin de rendu, arguments | 1 |
| rendeurs | sprite, maillage, ruban, infime, distorsion, éclairage par particule | une recette chacun, axes de sortie |

Total des pipelines de simulation : 3 + 9 + 8 + 3 + 1 + 1 = **25**, rendeurs compris **au plus 48**
(axes de sortie de `013`), pour tout le projet, quel que soit le nombre d'effets. Cible de
`prep-effets-pipelines` : ≤ 48 pipelines, ≤ 8 Mo de binaires, compilation au chargement ≤ 2 s sur la
machine de mesure (à mesurer).

**L'interprète du noyau générique.** Pour chaque particule, il parcourt la liste des modules de son
émetteur et branche par genre (un `switch` sur un mot lu une fois par vague, uniforme quand la vague ne
contient qu'un émetteur). Les tranches de 64 particules sont rangées par émetteur (§3.17) : une vague de
32 ou 64 fils ne mêle deux émetteurs qu'à leur frontière. Coût de l'interprétation contre un noyau
compilé par effet : **à mesurer** (`prep-effets-pipelines` ; la variante chaude existe pour le réduire).

**Les variantes chaudes.** Après mesure (`effects.cost.read` par pile), l'outil de cuisson choisit les
piles de modules les plus coûteuses d'un projet et en fait des variantes figées. Elles sont préparées au
chargement comme les autres (`Need::ForLoad`). Une variante chaude pas encore prête n'est **jamais**
attendue : le noyau générique joue la même pile, avec le même résultat (essai
`hot_and_generic_same_bits`).

**L'ordre dans un pas** (T-EFX-1) : naissance, forces, collision, intégration, événements, compaction,
gestion des événements, puis dessin. Le `vortex` tourne la vitesse avant la collision (D-17 de
Trillion3D, essai `vortex_turns_velocity_before_collision`). L'auteur ordonne les modules d'une famille ;
il ne change pas l'ordre des familles (refus `effects.module_order`).

## 3.10 bis Les étapes de simulation écrites par l'auteur, et les grilles de voisinage

Le besoin (spec `001` §3, ligne « Étape de simulation ») : une passe de plus par pas, sur les particules ou
sur une grille. Elle sert aux essaims (oiseaux, poissons, insectes), aux fluides de particules (SPH, pour
« Smoothed Particle Hydrodynamics ») et aux grilles 2D ou 3D propres à un effet (ondes sur l'eau,
diffusion de chaleur, champ de densité). Les familles fixes du §3.8 ne le couvrent pas.

**Ce que fait Unreal** (`001` §3 et §4 flux B) : chaque étape est un script compilé par émetteur, donc un
programme de calcul de plus par effet (PTC-F10, CL-20). C'est la source des 6 787 pipelines d'un jeu livré
(§3.10). Sa grille de voisinage s'arrête et avertit au-delà de son plafond (CL-20).

**Ce que nous faisons.** Une étape est **une donnée du langage d'effet**, comme un module. Elle se compile
en tables à la cuisson (§3.9) ; des noyaux fixes la jouent. Un effet neuf n'ajoute **aucun** pipeline (D6).

**Une étape** (`StageDoc`, dans `EmitterDoc`) déclare :

| Champ | Contenu | Borne |
|-------|---------|-------|
| domaine | `particles` (chaque particule vivante de l'émetteur), `grid2d` ou `grid3d` (une grille de l'auteur) | — |
| place | `before_forces` ou `after_integrate` (avant la compaction, §3.10) | l'ordre des familles reste fixé |
| itérations | nombre **fixe** de passes (relaxation de Jacobi, contraintes) | 1 à `effects.stages.max_iterations` (16) |
| corps | une liste d'affectations `cible = expression` ; cible : attribut de particule, ou canal de la grille | `effects.stages.max_ops` (128) mots par expression |
| voisinage | rayon (m) des voisins lus par `nbr_*`, ou aucun | rayon borné par la boîte de l'émetteur |

Un émetteur porte au plus `effects.stages.max_per_emitter` (8) étapes. Elles tournent dans l'ordre écrit.

**Toujours pas de boucle pour l'auteur** (D9, T-NON-40). Les boucles sont dans les noyaux et bornées :

- **les itérations** : un nombre fixe, connu à la compilation ;
- **les voisins** : l'auteur écrit un petit sous-programme « par voisin » (il lit `nbr_attr k`, `nbr_dist`,
  `nbr_dir i`) et choisit une réduction (`nbr_sum`, `nbr_min`, `nbr_max`, `nbr_count`). Le noyau parcourt
  les voisins à moins du rayon, au plus `effects.stages.max_neighbors` (64) par particule. Au-delà, les
  voisins sont comptés et ignorés (`neighbors_capped`, dit par `effects.cost.read`) ;
- **les cellules** : `grid_cell c d` lit une cellule voisine à un décalage constant (−1 à +1 par axe).
  C'est le gabarit d'une diffusion ou d'une pression.

**Les grilles de l'auteur.** Une étape `grid2d` ou `grid3d` déclare une grille dense : cellules par axe,
taille d'une cellule (m), 1 à 8 canaux (`f16` ou `f32`), suivi de l'ancre de l'effet par adressage
circulaire (même règle qu'au §3.38). Taille au plus `effects.stages.grid_max_cells` (262 144, soit 64³).
La mémoire se calcule à la déclaration (D4) ; exemple : 64³ × 4 canaux `f16` = 2 Mio (calcul). Les
particules déposent par `grid_add` en **addition entière en virgule fixe** (échelle
`effects.stages.fixed_point_scale`, 2¹⁶) : l'ordre des fils ne change pas le résultat (DEC-201, même voie
qu'au §3.43). Une étape de domaine `particles` lit la grille par `grid_read` (interpolation trilinéaire).
Un autre émetteur du même effet peut la lire. Ces grilles sont plates : ni arbre, ni sous-cellule
(US 12,651,098, §3.43).

**La grille de voisinage** (bâtie seulement si une étape lit `nbr_*`). Elle est refaite à chaque pas, sans
liste de voisins stockée :

1. clé de cellule de chaque particule (cellule = rayon de l'étape) ; table dense si la boîte de l'émetteur
   tient dans `effects.stages.hash_cells` cellules, sinon hachage des coordonnées dans cette table ;
2. compte par cellule (addition atomique entière : ordre sans effet) ;
3. somme préfixe sans attente active (`t3dd_gpu_kernels`, demande R-PTC-5) ;
4. rangement des indices par cellule. Avec `effects.order = stable` (défaut, toujours en film), un tri par
   base stable des paires (cellule, rang de compaction) range les voisins dans un ordre fixe : même somme,
   même bits. Avec `fast`, un rangement par atomique ; ordre libre, jamais en film.

**Source de la technique** : le tri par comptage avec somme préfixe, sans liste de voisins, est la méthode
la plus rapide publiée pour les voisins à rayon fixe sur la carte. Hoetzlein, « Fast Fixed-Radius Nearest
Neighbors: Interactive Million-Particle Fluids », GTC 2014 (cité par
https://wikipedia.org/wiki/Fixed-radius_near_neighbors) ; reprise sur la carte avec somme préfixe et
données par colonnes, « +30 à 45 % » annoncés : MDPI Applied Sciences 15(17) 9706, 2025
(https://www.mdpi.com/2076-3417/15/17/9706, chiffre de l'auteur, non vérifié). Les listes de voisins
compressées (arXiv 2602.19873, 2026) coûtent de la mémoire par particule : rejetées ici. Aucun brevet
trouvé sur le tri par comptage d'une grille uniforme (recherche du 2026-12-19) ; la ligne va au conseil
(partie 019, §10.3).

**Les noyaux fixes.** Les étapes ajoutent 4 pipelines pour tout le projet : `effects_stage` (domaine
particules ou grille, largeur d'onde : 3) et `effects_neighbor_build` (1, largeur lue). Total de
simulation : 29. La cible de `prep-effets-pipelines` (au plus 48 en tout) reste ; si les rendeurs ne
tiennent plus dans le reste, la question remonte au mainteneur (DEC-264). L'interprète joue le corps de
l'étape comme une expression (§3.9). **Compilation au chargement** : les étapes les plus coûteuses d'un
projet, mesurées par `effects.cost.read`, deviennent des variantes chaudes (§3.10), préparées au
chargement (`Need::ForLoad`), jamais au premier usage. Une variante pas encore prête n'est jamais
attendue : le noyau générique joue la même étape, mêmes bits (`hot_and_generic_same_bits`).

**Le processeur.** `run_reference` et la version processeur (§3.19) jouent aussi les étapes, voisins
compris, jusqu'à `effects.stages.cpu_max_particles` (16 384). Au-delà, l'émetteur reste sur la carte
(répartiteur, §3.20). Un émetteur qui porte une étape a un état (§3.11).

**Trois exemples** (bibliothèque de démonstration du lot `particules-etapes`) :

| Effet | Étapes | Ce que fait le corps |
|-------|--------|----------------------|
| essaim d'oiseaux (règles de Reynolds, 1987 : séparation, alignement, cohésion) | 1 étape `particles`, rayon 2 m | `nbr_sum` des directions pondérées par la distance ; `nbr_sum` des vitesses ; `nbr_sum` des positions ; une accélération bornée |
| eau en particules (SPH) | 2 étapes `particles` : densité, puis pression et viscosité | densité = `nbr_sum(masse × noyau(nbr_dist))` ; force = `nbr_sum` du gradient de pression |
| ondes sur une flaque | 1 étape `grid2d` à 2 canaux, 4 itérations | équation des ondes par gabarit `grid_cell` ; les gouttes de pluie déposent par `grid_add` |

**Validation** (codes ajoutés au §3.12) : `effects.stage_too_long` (corps au-delà de
`effects.stages.max_ops`), `effects.stage_grid_too_big` (au-delà de `effects.stages.grid_max_cells`),
`effects.stage_radius_unbounded` (rayon sans borne).

**Défauts touchés.** D4 (mémoire calculée à la déclaration), D6 (aucun pipeline par effet), D7 (un
lancement par étape et par famille, pour toutes les instances), D9 (boucles bornées dans le noyau, pas chez
l'auteur), D16 (émetteur endormi : aucune étape jouée).

**Essais.** `stage_adds_no_pipeline`, `stage_iterations_are_bounded`, `neighbors_same_bits_stable_order`
(deux exécutions, deux nombres de groupes : mêmes bits), `neighbors_capped_are_counted`,
`grid_add_order_free`, `stage_cpu_gpu_same_within_ulps`, `boids_reference_image`.

**Banc.** `prep-etapes-voisinage` : SPH et essaim, de 10⁴ à 10⁶ particules ; ms par pas, ms de la grille de
voisinage, voisins ignorés, `stable` contre `fast`. `bench/cmp-effets` rejoue l'essaim avec une étape de
voisinage d'Unreal sur la même machine.

## 3.11 Sans état et avec état : un seul modèle

EX-16 : les effets simples se calculent en forme fermée ; le même modèle d'auteur couvre les deux.

**Le compilateur décide.** Un émetteur est **sans état** quand chacun de ses modules a une forme fermée
de l'âge et de la graine :

| Module | Forme fermée ? | Forme |
|--------|:---:|-------|
| `gravity`, `acceleration` constantes | oui | `p0 + v0·t + a·t²/2` |
| `drag` sans autre force variable | oui | `v(t) = v∞ + (v0 − v∞)·e^(−k·t)` ; position intégrée exactement (D-1, D-2) |
| `wind` constant de l'effet | oui | vitesse de repos `v∞` = vent |
| `vortex` d'axe et de vitesse fixes | oui | rotation d'angle `ω·t` autour de l'axe |
| courbes de couleur, de taille, de rotation | oui | lues à l'âge |
| `curl_noise`, `vector_field`, `attract`, `wind` lu dans le monde, `collide` | non | demande l'état |
| `on_death`, `on_age` | oui | instant connu à la naissance |
| `on_collision`, `on_threshold` | non | demande l'état |

**Un émetteur sans état** n'a **aucun octet** par particule : la particule d'indice `i` est née à un
instant connu (les naissances d'un débit fixe ou d'une courbe se recalculent) ; sa durée de vie et ses
valeurs viennent de Philox ; sa position se calcule au dessin. Le nombre actif est le nombre de
naissances dans `(t − vie_max, t]` ; le dessin couvre cette plage d'indices ; une particule morte avant
`vie_max` est rejetée au sommet. La position de l'image d'avant se calcule à `t − Δt` : le vecteur de
mouvement ne coûte rien. Un saut dans le temps coûte zéro (D-5, D-6).

**Ce que le sans état d'Unreal n'a pas** (PTC-F19, CL-19) : ici, le même effet passe d'un mode à
l'autre quand l'auteur ajoute un module à état ; aucun plafond de 8 groupes de naissance ; les événements
de mort et d'âge existent ; une collision analytique de plan existe en forme fermée (rebond calculé
au temps d'impact, `kill_plane` et `collide` à source `plane` sans état).

**Un émetteur avec état** prend la disposition du §3.13 et la simulation du §3.15 au §3.17.

## 3.12 Le format de l'asset, la validation, le repli

**L'asset compilé** (`CompiledEffect`) est un conteneur de `018` lu sans désérialisation (`rkyv`, D13) :
en-tête (version du format `EFFECT_FORMAT_VERSION`, empreinte du document), tables du §3.9, références
aux assets liés (maillages, textures, planches, caches) par leurs numéros uniques (DEC-328). Il est
enregistré par le contrat par type de `018` sous le type `effect` (R-PTC-8).

**La validation** (`effects.asset.validate`) refuse par nom, là où l'auteur écrit (D-22 de Trillion3D) :

| Code | Cas |
|------|-----|
| `effects.module_order` | un module hors de sa famille, ou une famille dans le mauvais ordre |
| `effects.range_malformed` | intervalle à bornes inversées, non finies, ou d'un seul nombre là où deux sont dus |
| `effects.expr_too_long` | programme au-delà de `effects.expr.max_ops` |
| `effects.expr_stack_overflow` | profondeur de pile au-delà de `EXPR_STACK_DEPTH` |
| `effects.param_unknown` | référence à un paramètre absent |
| `effects.event_cycle` | une chaîne d'événements qui revient à son émetteur sans borne de profondeur |
| `effects.capacity_over_platform` | capacité calculée au-delà du plafond lu de la plateforme cible (EX-23) |
| `effects.reach_unbounded` | avertissement : un module ne donne pas de borne ; l'émetteur prend des bornes mesurées (§3.18) |
| `effects.module_absent` | avertissement : un module d'un sous-module non pris (grille, fluide) ; repli dit |
| `effects.stage_too_long`, `effects.stage_grid_too_big`, `effects.stage_radius_unbounded` | étape de l'auteur hors de ses bornes (§3.10 bis) |
| `effects.channel_unknown`, `effects.channel_field_unknown` | canal ou champ de canal absent du projet (§3.23 bis) |

**Le rechargement à chaud** (D10). Un document modifié est recompilé sur un worker de fond ; le résultat
remplace les tables à un point de service, par la poignée de `018` qui suit le remplacement. Une instance
garde sa réserve si sa nouvelle capacité tient ; sinon elle en prend une neuve à ce point de service et
repart de son début (dit par `effects.instance_restarted`). Aucun pipeline n'est créé : le délai est
celui de la compilation des tables, visé sous 10 ms pour un effet de 16 émetteurs (à mesurer,
`prep-effets-pipelines`).

**Un pipeline manquant** (EX-28). Les noyaux de famille sont demandés `Need::ForLoad` à l'installation du
module : la porte de chargement de `013` les attend avant la première image. Un effet neuf n'en demande
aucun. Seules les variantes chaudes peuvent manquer ; le noyau générique les remplace sans attendre. Un
rendeur dont la recette manque (cas d'un chargement raté) laisse l'émetteur non dessiné, compté et dit
(`effects.renderer_not_ready`), jamais l'image en attente (C-3).

**Les tables sur la carte.** Toutes les tables de tous les effets chargés vivent dans un seul tampon
d'arène par appareil (`EffectTables`), indexé par l'en-tête d'émetteur ; un effet chargé ou retiré
change une plage, envoyée au point de service. Rien n'est envoyé quand rien ne change (D16).

### 3.12 bis Un exemple : des étincelles d'impact

Le document : un émetteur ; `burst` (40) ; `at_point` ; `cone` (axe = normale de l'impact, 0,6 rad) ;
`initial_speed` (4 à 9 m/s) ; `lifetime` (0,3 à 0,7 s) ; `gravity` ; `drag` (2/s) ; `collide`
(formes et profondeur, `bounce`, restitution 0,3) ; `on_collision` (événement `spark_hit`, son nommé
`spark_tick`) ; `sprite` étiré par la vitesse, couleur sur la vie ; `light` (une lumière par étincelle,
intensité qui décroît).

Ce que la compilation en fait :

| Décision | Pourquoi |
|----------|----------|
| disposition `Minimal` (20 octets) | ni rotation ni mot libre lus ; `collide` demande l'état, donc pas sans état |
| capacité 64 (40 arrondi à 64) | une rafale, aucun débit |
| boîte analytique : point, plus `9 m/s × 0,7 s`, plus `9,81 × 0,7² / 2` | chaque module donne sa part ; `drag` la réduit (vitesse de repos nulle) |
| noyau `effects_update` générique, pile `gravity, drag, collide, integrate, on_collision` | pile courte ; variante chaude seulement si la mesure la place parmi les plus coûteuses |
| collision par la profondeur : l'émetteur tourne en section `Atmosphere` ; ses lumières suivent avec une image de retard | §5 de la partie 018 : l'arbre de lumières de `015` se bâtit avant `Atmosphere` ; le rapport de compilation le dit (`light_lag_images: 1`) |
| tables : 12 constantes, 2 courbes, 0 programme | toutes les valeurs sont des constantes, des intervalles ou des courbes |

**Esquisse des types publics** (détail en partie 018) :

```text
pub struct EffectDoc { /* reflected: params, emitters, scaling profile, fallbacks */ }
pub struct CompiledEffect { /* rkyv archive: header, per-emitter tables */ }
pub fn compile(doc: &EffectDoc, target: &CompileTarget) -> Result<(CompiledEffect, CompileReport), EffectLangError>;
pub fn validate(doc: &EffectDoc, target: &CompileTarget) -> ValidationReport;
pub struct CompileTarget { /* platform caps read for EX-23, layout policy, hot variants chosen */ }
pub enum EffectLangError { /* one variant per code above, each with its path in the document */ }
pub fn run_reference(effect: &CompiledEffect, emitter: u16, state: &mut ReferenceState, step: &EffectStepInput);
```

`run_reference` est l'interprète de référence, en Rust scalaire : la version processeur (§3.19) et les
essais d'égalité s'y comparent.
