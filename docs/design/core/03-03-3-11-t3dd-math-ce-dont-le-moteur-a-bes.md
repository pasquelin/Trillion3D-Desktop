# core — 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous … 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136)
Index : [core.md](../core.md)

### 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous

Le choix se fait sur les trois critères de DEC-102, dans cet ordre : **capable** (ce dont le
moteur aura besoin, chantiers à venir compris), **rapide** (la mesure), **réversible** (ce
que changer de bibliothèque toucherait). Cette lecture de DEC-102 est confirmée par le
mainteneur (DEC-108, question 7 du §13).

**La bibliothèque de maths de Trillion3D n'est ni une dépendance ni une source de code**
(DEC-122, qui remplace DEC-109). Le cœur prend, **calcul par calcul, la forme la plus rapide
mesurée** : glam en général, `wide` pour toute série où il est plus rapide que glam hors du
bruit (DEC-123). Là où la bibliothèque
de Trillion3D est plus rapide **hors du bruit** (règle de DEC-103), sa **méthode** est
réécrite dans `t3dd_math`, sous nos noms et sur nos types : c'est une réécriture, pas une
copie de son code, et rien de ce qu'elle tient d'Unreal n'entre (DEC-071). Dans les tables
qui suivent, « Trillion3D » désigne donc une **méthode mesurée**, comparée aux
bibliothèques ; jamais une crate dont le moteur dépendrait, ni du code qu'il reprendrait.
**L'égalité au bit près avec le moteur web n'est plus un critère du cœur** (DEC-122) : elle se
traite à l'export (`export-web.md`, P8b ; exigence au §13).

**Après la mesure** (`bench/resultats/P1/prep-maths.json`, §3.11.3) : la méthode de Trillion3D
gagne hors du bruit pour quatre calculs — la rotation d'un vecteur par un quaternion (`f32` et
`f64`), le test rayon contre boîte, le test sphère contre frustum et la normalisation, ces trois
en `f32` — et ces méthodes sont réécrites chez nous (§3.11.4, « Les méthodes réécrites »). glam
est le dessous de tout le reste, slerp compris ; `wide` porte les séries de M1 (`f32`, `f64`),
M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9, plus rapide que glam hors du bruit à toutes
les tailles mesurées (Q-M3, DEC-123) ; `ultraviolet` est écarté (Q-M4). La série de rotations
prend elle aussi `wide` (`f32x4`, `f64x2`), mesurée plus rapide hors du bruit que la méthode
réécrite et que glam (`bench/resultats/P1/prep-maths-rotation.json`, §3.11.3).

#### 3.11.1 Capable : les besoins, et ce que chaque candidate offre

Lu dans les sources le 2026-11-17 : glam 0.34.3 (dont `src/f32/neon/`, `src/camera/`),
`wide` 1.7.1, `ultraviolet` 0.10.0, la bibliothèque de Trillion3D (`packages/math/rust`,
commit `4daee7ff4c`). « Offert » veut dire : la candidate le fait telle quelle.

| Besoin du moteur (et le chantier où il arrive) | glam | Trillion3D | `wide` | `ultraviolet` | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------------|--------|---------------|-----------------------------------------------|
| vecteurs, matrices 3×3 et 4×4, transformations affines, quaternions en `f32` (P1, partout) | offert ; NEON, SSE2, `simd128` pour les types alignés | partiel : tableaux `[f64; N]`, quelques fonctions génériques en `f32` | primitives seulement | offert | — |
| les mêmes en `f64` ; positions du monde et rendu relatif à la caméra (D12 ; P1, P6) | offert, scalaire | offert, scalaire | lots `f64x2`, `f64x4` | offert (option `f64`) | `WorldPosition` et `relative_to` : quelques dizaines de lignes chez nous, quel que soit le dessous |
| lots vectorisés sur des tranches, disposition SoA (T-CPU-2 ; P1, P3, P6b) | absent | absent | offert (primitives : `f32x4`, `f32x8`, `f64x4`, masques, `mul_add`) | offert (types SoA bâtis sur `wide` 0.7, une version en retard) | la couche de lots (`lanes`) s'écrit chez nous sur `wide`, ou sur `ultraviolet` si Q-M4 le donne |
| volumes englobants, rayons, frustum, tests d'intersection : culling (P3), picking (P3b), requêtes (P5, la physique a les siennes dans Jolt) | absent (seulement les matrices de frustum) | partiel : boîte alignée, rayon contre boîte, rayon contre triangle, point le plus proche, fusion de sphères ; pas de frustum | primitives | absent | `Aabb`, `Sphere`, `Ray`, `Plane`, `Frustum` et leurs tests, chez nous : quelques centaines de lignes et leurs tests |
| interpolation pour l'animation : slerp, nlerp ; quaternions doubles pour le skinning (P6b) | slerp, lerp ; pas de quaternion double | slerp de l'animation du web | — | rotors, slerp ; pas de quaternion double | le quaternion double, chez nous |
| matrices de projection : profondeur inversée, infinie, orthographique, regard (P2, P3) | **offert** (`perspective_infinite_reverse`, `orthographic`, `frustum`, `look_at`, droitier et gaucher) | absent (une pente de champ de vision) | — | offert (plusieurs conventions) | — |
| couleurs, espaces et courbes de transfert : sRGB, PQ et HLG pour la sortie à grande plage dynamique (T-RND-16, P3c) | absent | sRGB seulement | — | absent | les calculs des courbes (`color::TransferMath`) et les matrices d'espaces, chez nous ; le **nom** des courbes, `TransferCurve`, est à `t3dd_base` (amendement 2, §3.13) |
| bruit et suites à graine : générateurs, hachages, Sobol brouillé, bruit procédural (P6, P10) | absent (une option `rand`) | générateurs à graine, hachages Murmur, Sobol brouillé d'Owen ; pas de bruit | — | absent | le bruit procédural et les suites, chez nous |
| entiers et vecteurs entiers : grilles, cellules, voxels, coordonnées de texels (P3, P6) | **offert** (vecteurs entiers de 8 à 64 bits, signés et non signés) | une distance entière | `i32x4`, `i32x8`, `u32x8` | offert (option `int`) | — |
| demi-flottants et formats compressés pour le GPU : `f16`, `snorm`/`unorm`, normales octaédriques, formats partagés (P3, P4) | absent | normales octaédriques sur deux octets, octet unitaire | — | absent | les conversions, chez nous ; `f16` par la crate `half` (MIT OR Apache-2.0) si la bibliothèque standard ne l'offre pas encore en stable |
| géométrie des triangles : normales, aires, barycentriques, normale de Newell (P3, P4) | absent | **offert** | — | absent | chez nous |
| décomposition d'une matrice, Euler, inverse (P1, P3b) | offert | offert (décomposition, ordres d'Euler) | — | partiel | — |
| résultats identiques au bit près à ceux du moteur web (P4 cook, P8b export) | **non garanti** : ordre des opérations à lui ; l'option `libm` rend les fonctions transcendantes déterministes, pas l'ordre | **offert, par construction** | les opérations de base sont IEEE, pas les fonctions transcendantes | non garanti | **plus un besoin du cœur** (DEC-122) : l'égalité avec le web se traite à l'export (`export-web.md`, P8b ; exigence au §13) ; ligne gardée pour information |
| mêmes résultats d'une machine à l'autre (rejeu, réseau en P9) | avec l'option `libm` | offert | opérations de base | non établi | choisir la voie déterministe dans `t3dd_math` (réglage de build) : l'option `deterministic` prend la crate `libm` (amendement 2, §3.12, §10), pour glam par son option `libm` et pour nos propres fonctions en direct |
| cibles : x86-64 (SSE2, AVX2), aarch64 (NEON), WebAssembly (`simd128`) | SSE2, NEON, `simd128` ; pas d'AVX | scalaire ; `simd128` pour le produit de matrices | **SSE2, AVX, AVX2, NEON, `simd128`** | par `wide` 0.7 | les lots AVX2 passent par `wide` |
| sérialisation par notre réflexion (P1 `scene.md`, P4) | options `serde`, `rkyv` | — | — | options | nos types portent notre dérivation de réflexion ; rien à demander à la bibliothèque |

**Lecture.** Aucune candidate ne couvre tout. glam couvre le plus large (types, projections,
entiers, cibles) mais rien des volumes, des couleurs, du bruit, des formats GPU, ni de
l'identité avec le web ; Trillion3D couvre l'identité avec le web et la géométrie des
triangles, pas les lots ni les projections ; `wide` est la seule à couvrir les lots et AVX2.
L'identité avec le web n'est plus un besoin du cœur (DEC-122) : Trillion3D n'y est comparé
que par la vitesse de ses méthodes.

#### 3.11.2 La règle : pas de compromis

**Quand aucune candidate ne gagne partout, chacune sert là où elle est la meilleure,
derrière la même interface, et ce qui manque s'écrit chez nous** (DEC-102). Pour chaque
famille de besoins, la candidate retenue est, **parmi celles qui couvrent le besoin**, la
plus rapide à la mesure ; une candidate qui ne couvre pas un besoin ne gagne pas sur sa
seule vitesse. Concrètement, avant la mesure :

| Famille | Dessous proposé | Pourquoi |
|---------|-----------------|----------|
| types de base, projections, entiers, décompositions | glam (`f32` et `f64`) | le seul qui couvre tout cela sur toutes les cibles ; vitesse confirmée par Q-M1 |
| lots vectorisés | `wide` (ou `ultraviolet` selon Q-M4) | les seuls qui couvrent les lots, et `wide` seul couvre AVX2 ; Q-M3 dit pour quelles boucles un lot gagne |
| voie exacte (cook, export) | le code de Trillion3D, pour les boucles où Q-M2 l'exige ; sinon chez nous | le seul qui couvre l'identité avec le web — **abandonnée par DEC-122** : l'identité se traite à l'export |
| volumes et intersections, couleurs, bruit, formats GPU, quaternion double | chez nous, sur les types ci-dessus | aucune candidate ne les offre |

**Après la mesure, et après DEC-122** (chiffres et règles appliquées : §3.11.3) — calcul par
calcul, la forme la plus rapide mesurée :

| Famille | Dessous retenu | Par quelle règle |
|---------|----------------|------------------|
| types de base, projections, entiers, décompositions ; transformer des points (M1), produit de matrices (M2), composer une matrice (M3), slerp (M4-slerp), boîte transformée (M5), interpolation de transformations (M10), inverse (M11), en `f32` et en `f64` ; rayon contre boîte (M6) et normalisation (M8) en `f64` ; position relative à la caméra (M9) — en opération isolée, et en série là où aucune forme `wide` ne gagne (ligne des séries, plus bas) | glam, derrière nos enveloppes (§3.11.4, R2) | Q-M1 : glam plus rapide hors du bruit (et d'au moins 10 %, l'ancien seuil que DEC-130 retire) ; dans le bruit (M1 `f64`, M9), glam par repli ; seule candidate qui couvre M4-slerp `f32`, M10 `f32` et M11 |
| rotation d'un vecteur par un quaternion (M4-rotate, `f32` et `f64`) ; rayon contre boîte (M6), sphère contre frustum (M7) et normalisation (M8) en `f32`, opération isolée | la **méthode** de Trillion3D, **réécrite** dans `t3dd_math` sous nos noms (DEC-122 ; pas une copie de son code), sur nos types stockés (`Vec3`, `Quat`, `Ray`, `Aabb`, `Sphere`, `Frustum`, et `WorldPosition::offset_rotated` pour la rotation en `f64`) | Q-M1 et DEC-122 : Trillion3D plus rapide **hors du bruit** aux deux tailles pour chacun, et d'au moins 10 % (l'ancien seuil, que DEC-130 retire sans changer la liste) (§3.11.3) |
| séries (`lanes`) de M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9 | `wide` 1.7, disposition SoA, cachée par nos types | Q-M3 et DEC-123 : plus rapide que glam en AoS **hors du bruit**, aux quatre tailles mesurées pour chacune (§3.11.3) |
| série de rotations (M4-rotate, `f32` et `f64`) | `wide`, disposition SoA : `f32x4` en `f32`, `f64x2` en `f64` | DEC-123 : la plus rapide hors du bruit, face à la méthode réécrite (1,82 à 2,03 fois en `f32`, 1,32 à 1,36 fois en `f64`) et face à glam (3,73 à 4,11 ; 1,78 à 1,87), aux quatre tailles (§3.11.3) |
| autres séries (M2, M3, M4-slerp, M10, M11 ; M5 et M6 en `f64`) | glam en AoS **d'ici leur mesure** | aucune forme `wide` mesurée ; DEC-123 veut `wide` partout où il gagne : chacune se mesure en `wide` à `bench/maths-enveloppe` (L9), même règle (plus rapide que glam hors du bruit, DEC-103) |
| égalité au bit près avec le web | **aucune voie dans le cœur** ; traitée à l'export (`export-web.md`, P8b) | DEC-122 ; Q-M2 gardée comme information (§3.11.3) |
| volumes et intersections hors M6 et M7, couleurs, bruit, formats GPU, quaternion double | chez nous, sur les types ci-dessus | aucune candidate ne les offre (inchangé) |

`ultraviolet` n'entre pas (Q-M4). Les fonctions transcendantes de la bibliothèque de
Trillion3D (`scalar::acos`, `scalar::trig`, tirées de fdlibm) n'entrent pas (DEC-122) : le
slerp (M4-slerp) et l'interpolation de transformations (M10) prennent ceux de glam, la forme
la plus rapide mesurée (§3.11.3). **Sous l'option `deterministic`** (amendement 2), les
fonctions transcendantes viennent de la crate **`libm`** (§3.12, §10) : une dépendance tenue par
l'équipe de Rust (dépôt `rust-lang/compiler-builtins`), la même source que les replis de la
bibliothèque `core` (README de `libm` 0.2.16 : « fallback implementations for Rust's float math
functions in `core` »), sous licence MIT ; rien n'est repris de la bibliothèque de Trillion3D.
Sans l'option, elles restent celles de la bibliothèque standard, les plus rapides de chaque cible.

**Le repère et la projection, fixés ici** (amendement 2 ; `core-L2` les avait pris sans que le
design les dise). Le repère du monde et de la vue est **droitier**, **y vers le haut** ; la
caméra **regarde vers −z**. `perspective_infinite_reverse` rend une projection sans plan
lointain et à **profondeur inversée** : le plan proche va à la profondeur 1, l'infini à 0, sur
un intervalle de profondeur **[0, 1]**, celui de Metal, de Direct3D 12 et de Vulkan ; la
profondeur inversée garde la précision des réels au loin, là où elle manque. Ce que l'API
graphique attend de plus (le sens de l'axe vertical de l'écran, propre à chacune) est réglé par
P2 au moment de présenter, jamais dans `t3dd_math` : une seule convention dans tout le moteur,
les documents et les commandes. `orthographic` et `look_at` suivent le même repère. Test
`projection_convention_holds` (L2) : le point `(0, 0, -near)` va à la profondeur 1, un point
très lointain sur l'axe tend vers 0, `+y` reste en haut, `+x` à droite.

#### 3.11.3 Rapide : ce que tranche la mesure

Les questions du banc préparatoire `prep-maths` (demande versée à
`docs/plan/P1-bancs-preparatoires/core.md`, §12), avec leurs règles réécrites pour DEC-102 :

| Question | Règle de décision | Réponse de la mesure (`bench/resultats/P1/prep-maths.json`) |
|----------|-------------------|------|
| sous chaque famille de boucles chaudes (M1 à M11), quelle candidate ? | **parmi les candidates qui couvrent la famille** (§3.11.1) : la plus rapide au-delà du bruit, quelle que soit la taille du gain (DEC-130 ; le seuil de 10 % de la première règle tombe, sans changer aucun verdict : aucun écart hors du bruit n'y était sous 10 %) ; dans le bruit, celle qui couvre le plus de besoins (glam). Si c'est Trillion3D, hors du bruit, sa **méthode** est **réécrite** dans `t3dd_math`, sous nos noms et sur nos types (DEC-122) ; son code n'entre pas | **Q-M1, tranchée** (table « Q-M1 » ci-dessous) : **glam** pour M1 `f32`, M2, M3, M4-slerp, M5, M6 `f64`, M8 `f64`, M10, M11 ; **dans le bruit, donc glam** par repli, pour M1 `f64` et M9 ; **méthode de Trillion3D réécrite** (DEC-122), hors du bruit, pour M4-rotate (`f32` et `f64`), M6 `f32`, M7 `f32` et M8 `f32` |
| Trillion3D est-il indispensable là où l'identité avec le web compte ? | **n'est plus un critère du cœur** (DEC-122) ; l'identité avec le web se traite à l'export (`export-web.md`, P8b) | **information seulement** (table « Q-M2 ») : glam `f64` identique au bit près à la bibliothèque du moteur web compilée en natif sur la machine de mesure pour M1, M2, M3, M6 et M9 (la cible WebAssembly reste à vérifier à l'export) ; pas pour M4-rotate, M4-slerp, M5, M8 et M10 ; sans objet pour M7 et M11. Rien n'en découle dans le cœur |
| une voie SoA par `wide` dans les lots (T-CPU-2) ? | pour une boucle, dès que `wide` est plus rapide que glam AoS **hors du bruit** (DEC-123, qui remplace le seuil de 1,5 fois de la demande) ; les lots existent de toute façon (seule candidate qui couvre AVX2 et les tranches) | **Q-M3, tranchée** (table « Q-M3 ») : **lots SoA `wide`** pour M1 `f32` et `f64`, M5 `f32`, M6 `f32`, M7 `f32`, M8 `f32` et `f64`, M9 — hors du bruit aux quatre tailles mesurées pour chacune ; et, mesurée à part (DEC-123), la rotation en série M4-rotate (`f32x4`, `f64x2`) |
| `ultraviolet` plutôt que `wide` direct ? | seulement s'il est plus rapide au-delà du bruit (DEC-130 ; était : 10 %) **et** qu'il couvre ce que les lots demandent ; il tire `wide` 0.7 : deux versions de `wide` dans l'arbre, à peser | **Q-M4, tranchée** : `ultraviolet` **n'entre pas** ; il n'est jamais plus rapide que `wide` direct (table « Q-M4 ») |

##### Résultats de `prep-maths`

**Source.** `bench/resultats/P1/prep-maths.json`, mesuré le 2026-11-17 (départ
`2026-11-17T12:50:03Z`) sur la machine de mesure (MacBook Pro `Mac14,6`, Apple M2 Max,
8 cœurs performance et 4 efficacité, 96 Gio, macOS 27.0 `26A428`), au commit
`0d8b7af29aa4f04c5390644bf8db20b8942b2d0d` (relu identique à la fin, arbre propre au départ et
à la fin), toolchain `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`. Commande, depuis la
racine, avec les deux variables que le résultat relève (`environment`) :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --
```

Versions résolues : glam 0.34.3, `wide` 1.7.1, `ultraviolet` 0.10.0 (qui tire `wide` 0.7.33),
`trillion3d-math` 0.1.0 au commit `4daee7ff4c15542f9ca551e409a1e1b7b178f0f3` du dépôt
`Trillion3D-Motor` (celui que demandait la demande), arbre du paquet
`dc437a0c6cd3e1fb9e5f5e9f527d5f0bb2202083`, sans changement local ; `libm` 0.2.16. Trois
variantes construites à part : `apple-m2` (Q-M1 à Q-M4), `apple-m2-glam-scalar` (Q-M5),
`apple-m1` (Q-M6). Par cas et par taille : 21 échantillons (7 dans chacun de 3 lancements
alternés), chacun d'au moins 20 ms, après 300 ms d'échauffement ; graine `20261117`.
Métrique : nanosecondes par élément ; médiane et écart interquartile (IQR) de tous les
échantillons. Durée : 802,8 s de mesure, 93,8 s de builds et de pause.

**Conditions de la machine.** Le résultat se dit **au repos** (`machine_at_rest: true`,
`not_at_rest_because` vide) au sens des critères du banc : aucun compilateur vu avant ni
après, charge au départ (182 %) sous la limite du banc (400 %), pression thermique 0 avant et
après, secteur, mode d'énergie `powermode 2`. Mais il a été lancé dans le mode de DEC-103
(refus des compilateurs levé, aucune attente), et la machine n'était pas vide : charge relevée
par `ps` de 179 % avant et de 91 % après (somme sur les cœurs), entre 36 % et 173 % après
chacun des neuf lancements ; moyennes de charge (1, 5, 15 min) 2,57 / 4,69 / 6,19 avant et
2,21 / 3,21 / 4,41 après ; programmes les plus actifs : une machine virtuelle (service
`Virtualization`, de 12 % à 69 %), le serveur de fenêtres, Docker, un terminal, une session
d'agent. Le fil de mesure n'avait pas de classe de qualité de service imposée (fiche du
banc) : la dispersion publiée est celle de ces conditions.

**Règle du bruit appliquée** (DEC-103, `result.noise_rule`) : un écart entre deux médianes ne
se lit que s'il dépasse deux fois le plus grand des deux IQR ; ce seuil est calculé par le
banc pour chaque comparaison (`noise_threshold`), et son verdict (`a faster`, `b faster`,
`in the noise`) est repris tel quel. Le seuil de décision de Q-M1 (10 %) était lu ici sur le
rapport des médianes (`ratio_b_over_a`, calculé par le banc) ; DEC-130 le retire : seul le
verdict du bruit décide. Une famille, ci-dessous, est
une boucle dans une précision : le banc ne compare jamais deux précisions entre elles.

**Q-M1** — N = 1 024 ; N = 65 536 (les deux tailles de la demande). Médiane (IQR) en ns par
élément. Rapport = Trillion3D ÷ glam, calculé : au-dessus de 1, glam est plus rapide.

| Famille | glam | Trillion3D | Seuil du bruit | Rapport | Décision |
|---------|------|------------|----------------|---------|----------|
| M1 `f32` | `Affine3A::transform_point3a` 0,458 (0,009) ; 0,456 (0,021) — `Mat4::transform_point3` 0,536 (0,010) ; 0,543 (0,009) | `transform_point_f32` 1,032 (0,028) ; 1,028 (0,024) | 0,057 ; 0,049 | 2,253 ; 2,256 (face à `Mat4` : 1,925 ; 1,894) | glam |
| M1 `f64` | 0,911 (0,020) ; 0,917 (0,022) | `transform_point` 0,917 (0,023) ; 0,911 (0,026) | 0,046 ; 0,052 | 1,007 ; 0,993 | **dans le bruit** : glam par repli |
| M2 `f32` | `Mat4 * Mat4` 2,133 (0,068) ; 2,136 (0,075) — `Affine3A * Affine3A` 1,600 (0,045) ; 1,912 (0,045) | `multiply_matrix4::<f32>` 15,758 (0,330) ; 15,720 (0,215) | 0,659 ; 0,430 | 7,388 ; 7,360 (`Affine3A` : 9,849 ; 8,220) | glam |
| M2 `f64` | 4,788 (0,126) ; 5,103 (0,126) | `multiply_matrix4::<f64>` 16,640 (0,326) ; 16,899 (0,349) — par lot 16,277 (0,521) ; 16,512 (0,303) | 0,651 ; 0,698 (par lot : 1,041 ; 0,606) | 3,476 ; 3,312 (par lot : 3,400 ; 3,236) | glam |
| M3 `f32` | 3,122 (0,060) ; 3,098 (0,035) | écrite, 8 l. : 3,606 (0,074) ; 3,605 (0,053) | 0,148 ; 0,105 | 1,155 ; 1,163 | glam |
| M3 `f64` | 2,893 (0,068) ; 2,963 (0,041) | `compose_trs` 3,581 (0,131) ; 3,682 (0,047) | 0,262 ; 0,094 | 1,238 ; 1,243 | glam |
| M4-rotate `f32` | `Quat * Vec3A` 2,339 (0,046) ; 2,324 (0,045) | écrite, 3 l. (formule de `quaternion::rotate`) : 1,139 (0,039) ; 1,140 (0,022) | 0,092 ; 0,090 | 0,487 ; 0,490 | **méthode de Trillion3D réécrite** : écart 1,199 ; 1,185, hors du bruit |
| M4-rotate `f64` | `DQuat * DVec3` 2,102 (0,066) ; 2,112 (0,041) | `quaternion::rotate` 1,533 (0,032) ; 1,528 (0,038) | 0,133 ; 0,081 | 0,729 ; 0,724 | **méthode de Trillion3D réécrite** : écart 0,569 ; 0,583, hors du bruit |
| M4-slerp `f32` | `Quat::slerp` 6,710 ; 6,726 | absente (son slerp est en `f64` seulement) | — | — | glam, seule candidate qui couvre |
| M4-slerp `f64` | 21,175 (1,015) ; 37,072 (0,381) | `slerp_arc` + `slerp_weights` 27,108 (1,264) ; 42,157 (0,440) | 2,527 ; 0,880 | 1,280 ; 1,137 | glam |
| M5 `f32` | écrite, 5 l. : 1,519 (0,034) ; 1,541 (0,044) | écrite, 5 l. : 3,695 (0,076) ; 3,675 (0,046) | 0,152 ; 0,092 | 2,432 ; 2,384 | glam |
| M5 `f64` | écrite, 5 l. : 3,433 (0,056) ; 3,408 (0,090) | `box_transform_batch` 24,986 (1,288) ; 38,090 (0,562) | 2,576 ; 1,124 | 7,279 ; 11,177 | glam |
| M6 `f32` | écrite, 5 l. : 1,749 (0,047) ; 1,763 (0,018) | écrite, 8 l. (ordre de `ray_span`) : 1,098 (0,028) ; 1,111 (0,024) | 0,094 ; 0,048 | 0,628 ; 0,630 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,651 ; 0,652, hors du bruit |
| M6 `f64` | écrite, 5 l. : 1,965 (0,061) ; 1,993 (0,037) | `ray_box::ray_aabb` 4,765 (0,164) ; 4,830 (0,103) | 0,327 ; 0,207 | 2,426 ; 2,423 | glam |
| M7 `f32` | écrite, 3 l. (`Vec4::dot`) : 2,273 (0,056) ; 2,251 (0,025) | écrite, 3 l. (`vecn::dot`) : 1,327 (0,027) ; 1,333 (0,021) | 0,111 ; 0,049 | 0,584 ; 0,592 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,946 ; 0,918, hors du bruit |
| M8 `f32` | `Vec3A::normalize` 0,918 (0,022) ; 0,917 (0,016) | écrite, 1 l. (`vec3::divide` par `vecn::length`) : 0,723 (0,021) ; 0,715 (0,018) | 0,044 ; 0,037 | 0,788 ; 0,780 | **méthode de Trillion3D réécrite** (opération isolée) : écart 0,195 ; 0,202, hors du bruit |
| M8 `f64` | 0,840 (0,016) ; 0,842 (0,018) | `vec3::normalize` 1,044 (0,023) ; 1,040 (0,017) | 0,045 ; 0,036 | 1,243 ; 1,235 | glam |
| M9 `f64` → `f32` | 0,457 (0,011) ; 0,451 (0,007) | écrite, 1 l. : 0,458 (0,012) ; 0,451 (0,008) | 0,024 ; 0,016 | 1,002 ; 1,000 | **dans le bruit** : glam par repli |
| M10 `f32` | 16,748 ; 16,721 | absente (slerp en `f64` seulement) | — | — | glam, seule candidate qui couvre |
| M10 `f64` | 34,255 (1,332) ; 44,737 (0,910) | écrite, 5 l. : 41,857 (1,885) ; 51,857 (1,270) | 3,771 ; 2,540 | 1,222 ; 1,159 | glam |
| M11 `f32`, `f64` | 3,216 ; 3,241 (`f32`) — 5,180 ; 5,318 (`f64`) | absente : pas d'inverse | — | — | glam, seule candidate qui couvre |

Aucun écart hors du bruit n'y tombe sous 10 % : le cas que la première règle ne disait pas
(hors du bruit mais à moins de 10 %) ne se présente pas, et DEC-130, qui prend tout gain
au-delà du bruit, ne change donc aucune décision de cette table. Les verdicts sont les mêmes à N = 16 et à
N = 1 048 576 (information). « Écrite, n l. » : la boucle la plus courte écrite par le banc
avec les opérations de la candidate dans cette précision (fiche du banc) ; par la règle de
couverture du banc, la candidate couvre alors la famille. L'exactitude des formes `f32` de
Trillion3D qui gagnent ne coûte rien face à glam : part identique au résultat `f64` arrondi
de 4,92 % contre 5,55 % (M4-rotate) et de 42,2 % contre 33,9 % (M8), erreur relative maximale
4,7·10⁻⁷ contre 5,1·10⁻⁷ et 1,9·10⁻⁷ contre 2,0·10⁻⁷ ; 100 % des décisions identiques en M6
et M7 pour les deux.

**Vérification de DEC-122, point 2** (« seulement si son avantage est hors du bruit »). Pour
les cinq familles où Trillion3D est devant — quatre méthodes, la rotation comptant pour deux
familles (`f32` et `f64`) — l'écart des médianes (calculé ici) dépasse le seuil
du bruit du banc aux deux tailles, et le banc donne le verdict `b faster` à chacune :
M4-rotate `f32` 1,199 ; 1,185 contre 0,092 ; 0,090 — M4-rotate `f64` 0,569 ; 0,583 contre
0,133 ; 0,081 — M6 `f32` 0,651 ; 0,652 contre 0,094 ; 0,048 — M7 `f32` 0,946 ; 0,918 contre
0,111 ; 0,049 — M8 `f32` 0,195 ; 0,202 contre 0,044 ; 0,037. Le verdict est le même à N = 16 et
à N = 1 048 576. Aucun de ces cinq avantages n'est dans le bruit : les quatre méthodes sont
réécrites (cinq familles). Pour M6, M7 et M8 en `f32`, cela vaut pour l'opération **isolée** ; **en série**, la
forme la plus rapide mesurée est le lot `wide` (Q-M3), plus rapide aussi que la méthode de
Trillion3D (médianes à N = 1 024 : 0,614 contre 1,098 ; 0,970 contre 1,327 ; 0,283 contre
0,723 ; comparaison lue ici, que le banc ne fait pas).

**Q-M2 (information seulement, DEC-122)** — exactitude de glam `f64` face à Trillion3D `f64`,
sur les 1 048 576 éléments de la plus grande taille (variante `apple-m2` ; les mêmes chiffres
dans les trois variantes). L'égalité au bit près avec le web n'est plus un critère du cœur :
ces chiffres ne décident rien ici ; ils servent à l'export (`export-web.md`, P8b), qui saura
d'avance quels calculs du cœur diffèrent. « Identique » veut dire ici : identique à la bibliothèque du moteur web compilée en natif sur la machine de mesure ; l'identité avec la cible WebAssembly reste à vérifier à l'export.

| Boucle | Part identique au bit près | ULP max | Erreur relative max | glam `f64` identique à la bibliothèque du moteur web (natif, machine de mesure) ? |
|--------|---------------------------|---------|---------------------|-------------------------------|
| M1 | 100 % | 0 | 0 | oui, sur cette machine |
| M2 | 100 % | 0 | 0 | oui, sur cette machine |
| M3 | 100 % | 0 | 0 | oui, sur cette machine |
| M4-rotate | 3,889 % | 1 146 880 | 1,3·10⁻¹⁵ | non (et la méthode réécrite n'est pas tenue de l'être) |
| M4-slerp | 4,455 % | 1 482 077 | 7,1·10⁻¹⁶ | non |
| M5 | 76,610 % | 393 216 | 1,5·10⁻¹⁵ | non |
| M6 | 100 % des décisions (la sortie de la boucle est la décision) | — | — | oui, sur cette machine |
| M7 | pas de forme glam `f64` (la demande n'en a pas) | — | — | sans objet ; les formes `f32` de glam et de Trillion3D rendent 100 % des décisions de la forme `f64` de Trillion3D |
| M8 | 44,551 % | 1 | 1,9·10⁻¹⁶ | non |
| M9 (`f64` → `f32`) | 100 % (au bit près, en `f32`) | 0 | 0 | oui, sur cette machine |
| M10 | 5,585 % | 62 065 846 | 1,0·10⁻¹⁵ | non |
| M11 | Trillion3D n'a pas d'inverse | — | — | sans objet |

Ces parts sont celles de la machine de mesure (aarch64), de cette toolchain et de cette
charge ; l'identité de glam avec le web n'est garantie par rien.

**Q-M3** — `wide` face à glam en AoS ; règle de DEC-123 : `wide` entre dès que son avantage
est hors du bruit. Rapport glam ÷ `wide` (calculé par le banc) : au-dessus de 1, `wide` est plus
rapide. N = 16 ; 1 024 ; 65 536 ; 1 048 576. Médianes de `wide` en ns par élément ; glam dans la
forme que le moteur emploie (`Affine3A` en M1 `f32`, la plus rapide de glam).

| Boucle | `wide` (largeur la plus rapide) | Rapport face à glam | Seuil du bruit | Verdict du banc | Décision |
|--------|--------------------------------|---------------------|----------------|-----------------|----------|
| M1 `f32` | `f32x4` 0,349 ; 0,340 ; 0,343 ; 0,345 | 1,316 ; 1,347 ; 1,330 ; 1,383 (face à `Mat4` : 1,642 ; 1,576 ; 1,585 ; 1,619) | 0,028 ; 0,019 ; 0,042 ; 0,077 | `wide` plus rapide aux quatre | **`wide`** |
| M1 `f64` | `f64x2` 0,687 ; 0,681 ; 0,682 ; 0,771 | 1,396 ; 1,337 ; 1,343 ; 1,219 | 0,051 ; 0,040 ; 0,044 ; 0,132 | `wide` plus rapide aux quatre | **`wide`** |
| M5 `f32` | `f32x4` 1,177 ; 1,149 ; 1,157 ; 1,327 | 1,292 ; 1,323 ; 1,332 ; 1,369 | 0,043 ; 0,074 ; 0,089 ; 0,296 | `wide` plus rapide aux quatre | **`wide`** |
| M6 `f32` | `f32x4`, quatre boîtes par rayon : 0,645 ; 0,614 ; 0,624 ; 0,628 | 2,739 ; 2,850 ; 2,826 ; 2,796 | 0,040 ; 0,094 ; 0,037 ; 0,106 | `wide` plus rapide aux quatre | **`wide`** |
| M7 `f32` | `f32x4` 0,999 ; 0,970 ; 0,972 ; 0,985 — `f32x8` 0,992 ; 0,965 ; 0,964 ; 0,999 | 2,271 ; 2,344 ; 2,316 ; 2,348 — 2,287 ; 2,355 ; 2,335 ; 2,316 | 0,075 ; 0,111 ; 0,049 ; 0,169 | `wide` plus rapide aux quatre | **`wide`** |
| M8 `f32` | `f32x4` 0,337 ; 0,283 ; 0,282 ; 0,286 (`f32x8` 0,324 à N = 16) | 2,744 ; 3,244 ; 3,256 ; 3,226 (`f32x8` : 2,848 ; 3,240 ; 3,265 ; 3,240) | 0,036 ; 0,044 ; 0,031 ; 0,047 | `wide` plus rapide aux quatre | **`wide`** |
| M8 `f64` | `f64x4` 0,638 ; 0,593 ; 0,591 ; 0,755 | 1,376 ; 1,416 ; 1,423 ; 1,128 (`f64x2` : 1,381 ; 1,406 ; 1,395 ; 1,134) | 0,061 ; 0,031 ; 0,036 ; 0,048 | `wide` plus rapide aux quatre | **`wide`** |
| M9 | `f64x4` puis `f32` : 0,289 ; 0,239 ; 0,279 ; 0,402 | 1,754 ; 1,915 ; 1,616 ; 1,355 | 0,025 ; 0,021 ; 0,160 ; 0,028 | `wide` plus rapide aux quatre | **`wide`**, aux quatre tailles |

Pour M9, l'avantage est hors du bruit aux quatre tailles, mais de peu à N = 65 536 : écart des
médianes 0,172 (calculé ici) pour un seuil de 0,160. Les seules comparaisons dans le bruit sont
celles des largeurs moins rapides (`f32x8` face à `Affine3A` en M1 à N = 16 et 1 048 576,
`f64x4` face à `DAffine3` en M1 à N = 1 048 576) : sans effet, la largeur la plus rapide est
hors du bruit. M8 n'est pas dans la liste des boucles de Q-M3 de la demande ; le banc l'a
mesurée parce que la table des boucles nomme `wide` pour elle, et la règle vaut « pour une
boucle » : elle s'y applique. La largeur d'un lot est un choix de L2, par cible (huit voies
servent AVX2) ; sur la machine de mesure, `f32x4` est nettement devant `f32x8` en M1
(0,340 contre 0,414 à N = 1 024). Ces séries ne valent que **en série** : une opération isolée
reste sur glam, ou sur la méthode réécrite (Q-M1). Nos types cachent la forme par paquets au
reste du moteur (DEC-123, §3.11.4).

**Rotation d'une série de vecteurs (DEC-123), mesurée.** Source :
`bench/resultats/P1/prep-maths-rotation.json`, mesuré le 2026-11-17 (départ
`2026-11-17T16:33:09Z`), commit `7cc865a5885ddb73d46d7d968e6f786667fb4229`, `rustc 1.100.0
(0ef1bc386 2026-11-09)`, variante `apple-m2` seule, boucle M4-rotate seule ; même commande que
le banc des maths, avec `T3DD_PREP_MATHS_LOOPS=M4-rotate` et `T3DD_PREP_MATHS_VARIANTS=apple-m2`
(et, comme la première mesure, `T3DD_BENCH_ALLOW_COMPILERS=1`, `T3DD_BENCH_WAIT_LIMIT_SECONDS=0`).
Le résultat se dit au repos (`machine_at_rest: true`) : charge par `ps` 80 % avant, 111 % après,
moyennes de charge 3,41 / 8,00 / 7,18 avant et 3,87 / 7,35 / 6,99 après, pression thermique 0 ;
machine virtuelle et serveur de fenêtres actifs (environ 21 % chacun au départ). 54,1 s de
mesure. **Règle : la plus rapide hors du bruit gagne** (DEC-103). Médianes en ns par élément,
N = 16 ; 1 024 ; 65 536 ; 1 048 576 ; rapports calculés par le banc.

| Précision | `wide` retenu | Face à la méthode réécrite (comparaison « DEC-123 ») | Face à glam (« Q-M3 ») | Verdict |
|-----------|---------------|------------------------------------------------------|------------------------|---------|
| `f32` | `f32x4` : 0,602 ; 0,581 ; 0,577 ; 0,638 | méthode 1,199 ; 1,167 ; 1,172 ; 1,160 — rapport 1,991 ; 2,010 ; 2,029 ; 1,818 — seuil 0,048 ; 0,035 ; 0,048 ; 0,065 | glam `Quat * Vec3A` 2,374 ; 2,385 ; 2,369 ; 2,377 — rapport 3,941 ; 4,108 ; 4,102 ; 3,727 — seuil 0,090 ; 0,038 ; 0,069 ; 0,148 | `wide` plus rapide hors du bruit aux quatre tailles, face aux deux |
| `f64` | `f64x2` : 1,167 ; 1,164 ; 1,181 ; 1,204 | méthode 1,584 ; 1,564 ; 1,562 ; 1,584 — rapport 1,357 ; 1,344 ; 1,323 ; 1,316 — seuil 0,034 ; 0,052 ; 0,074 ; 0,070 | glam `DQuat * DVec3` 2,178 ; 2,159 ; 2,146 ; 2,144 — rapport 1,866 ; 1,855 ; 1,817 ; 1,780 — seuil 0,076 ; 0,080 ; 0,061 ; 0,148 | `wide` plus rapide hors du bruit aux quatre tailles, face aux deux |

**Largeur.** Le banc ne compare pas les largeurs entre elles ; lues ici avec la même règle sur
les médianes et IQR du résultat (calcul de l'architecte) : `f32x4` est devant `f32x8` hors du
bruit à N = 16 et 65 536 (écarts 0,052 et 0,026 pour des seuils de 0,025 et 0,022), dans le
bruit à 1 024 et 1 048 576 ; `f64x2` est devant `f64x4` hors du bruit à N = 16 et 1 024 (0,086 et
0,034 pour 0,028 et 0,031), dans le bruit à 65 536 et 1 048 576. La plus large n'est jamais
devant : `f32x4` et `f64x2` sont retenues sur la machine de mesure ; la largeur reste un
choix de L2 par cible (AVX2). `f32x8` et `f64x4` battent aussi la méthode réécrite et glam hors
du bruit aux quatre tailles. **Exactitude** : les formes `wide` `f64` rendent 100 % des
résultats de la méthode réécrite au bit près (même formule) ; en `f32`, la part identique au
résultat `f64` arrondi est la même que celle de la méthode (4,92 %), erreur relative maximale
4,7·10⁻⁷. **Rappel, information** : `ultraviolet` (`Rotor3x8`), écarté, est plus lent que
`wide` `f32x4` hors du bruit aux quatre tailles (0,839 ; 0,804 ; 0,799 ; 0,798). Les
comparaisons Q-M1 de cette mesure redisent celles de la première (méthode devant glam hors du
bruit, rapports 0,488 à 0,505 en `f32`, 0,725 à 0,739 en `f64`).

**Décision** : la rotation **en série** prend `wide` (`f32x4`, `f64x2`) ; la rotation
**isolée** reste la méthode réécrite (Q-M1). Le cas « dans le bruit » ne se présente pas : la
lecture provisoire qui le couvrait tombe.

**Q-M4** — `ultraviolet` face à `wide` direct, N = 1 024 ; 65 536 ; 1 048 576. M1 `f32` :
`Mat3x8 * Vec3x8 + Vec3x8` 0,421 ; 0,419 ; 0,422 contre `wide` `f32x4` 0,340 ; 0,343 ; 0,345
(`wide` plus rapide hors du bruit) et contre `f32x8` 0,414 ; 0,408 ; 0,416 (dans le bruit). M7
`f32` : `Vec3x8::dot` 0,974 ; 0,965 ; 0,991, dans le bruit face aux deux largeurs de `wide`.
`ultraviolet` n'est jamais plus rapide au-delà du bruit (lu avec DEC-130 ; il ne l'était pas
non plus de 10 %) : **il n'entre pas**, et l'arbre garde une seule
version de `wide`.

**Q-M5 (information)** — glam avec et sans sa voie NEON, N = 1 024 ; 65 536 : l'écart **n'est
pas dans le bruit** partout. La voie NEON gagne sur M1 `Affine3A` (sans elle : 1,48 et 1,46 fois
plus lent), M2 `f32` (`Mat4` 1,11 et 1,12 ; `Affine3A` 3,41 et 2,85), M4-slerp `f32` (1,79 et
2,96), M5 `f32` (3,01 et 3,01) et M10 `f32` (1,49 et 2,30). Elle **perd** sur M1 `Mat4` (sans
elle : 0,88 et 0,84), M4-rotate `f32` (0,66 et 0,67), M6 `f32` (0,76 et 0,75), M7 `f32` (0,58 et
0,59) et M8 `f32` (0,83 et 0,83). M3 `f32` et M11 `f32` : sans NEON plus rapide à N = 1 024
(0,96 et 0,92), dans le bruit à 65 536. Toutes les formes `f64`, scalaires dans les deux
builds, sont dans le bruit. Ce que cela dit des familles où
Trillion3D gagne : en M7, glam sans NEON (1,326 ; 1,327) égale la forme de Trillion3D
(1,327 ; 1,333) — c'est la forme scalaire qui gagne, plus que le code de Trillion3D ; en
M4-rotate, M6 et M8 `f32`, Trillion3D reste devant glam sans NEON (1,139 contre 1,550 ;
1,098 contre 1,330 ; 0,723 contre 0,764 à N = 1 024). La règle de Q-M1 ne compare pas glam
scalaire : la décision reste celle de Q-M1.

**Q-M6 (information)** — les 128 comparaisons `apple-m2` face à `apple-m1` (toutes les formes
`f32`, quatre tailles) sont **dans le bruit** : le niveau `apple-m2` n'apporte rien de
mesurable aux maths. Information pour T-BUILD-2 et P7 (DEC-096).

**Information hors des règles.** En M4-rotate `f32`, la forme SoA d'`ultraviolet`
(`Rotor3x8 * Vec3x8`, mesurée pour information) fait 0,774 ; 0,782 ns par élément, contre
1,139 ; 1,140 pour la méthode de Trillion3D et 2,339 ; 2,324 pour glam ; aucune question ne porte sur un
lot de rotation, et aucune forme `wide` n'en a été mesurée. `ultraviolet` étant écarté (Q-M4,
DEC-122), la forme SoA de la rotation se mesure avec `wide` (DEC-123, plus haut).

##### Ce que la mesure ne tranche pas proprement

1. **La méthode réécrite n'est pas la forme mesurée.** En M4-rotate `f32`, M6 `f32`, M7 `f32`
   et M8 `f32`, la forme de Trillion3D qui gagne est une boucle de 1 à 8 lignes écrite par le
   banc avec les fonctions génériques de la bibliothèque, pas une fonction qu'elle offre en
   `f32`. Ce qui est réécrit chez nous est la méthode (§3.11.4, « Les méthodes réécrites »),
   pas ce code. En M6, la forme mesurée omet la branche d'un inverse infini, que le protocole
   n'atteint jamais : notre fonction doit la garder, et sa vitesse avec la branche n'est pas
   mesurée. `bench/maths-enveloppe` (§12) mesure chaque méthode réécrite face à glam ; le
   design n'en tire pas de règle nouvelle, le mainteneur dira s'il en veut une.
2. **Le repos de la machine.** Le résultat se dit au repos au sens du banc ; il a pourtant été
   lancé sans attente, refus des compilateurs levé, avec une machine virtuelle et Docker
   actifs. Les écarts qui décident sont tous loin du seuil du bruit, sauf M9 à N = 65 536
   (Q-M3). Une mesure sur une machine vide reste possible au rapport de P1 (DEC-103).

#### 3.11.4 Réversible : nos types, la bibliothèque à l'intérieur

DEC-102 veut que changer de bibliothèque ne limite rien. Trois formes possibles :

| Forme | Ce qu'un changement de bibliothèque toucherait | Temps de build | Vitesse | Ce qui empêche une autre crate de dépendre de la bibliothèque |
|-------|-----------------------------------------------|----------------|---------|----------------------------------------------------------------|
| **R1** types de la bibliothèque réexportés | **tout appel d'une méthode** de ces types dans tout le moteur, et tout format qui écrirait leur disposition | le plus court | aucun coût | rien : leurs méthodes sont celles de la bibliothèque |
| **R2** types à nous qui enveloppent, partout (`#[repr(transparent)]`, champ privé, méthodes `#[inline]` qui délèguent) | **l'intérieur de `t3dd_math` seulement** | plus long : `t3dd_math` compile les méthodes qui délèguent ; ne touche que `t3dd_math`, et seulement ce qui est employé est générique | nul si chaque méthode est mise en ligne : **à vérifier** (ci-dessous) | le champ privé : aucune crate ne peut atteindre le type de la bibliothèque |
| **R3** types à nous, simples (`#[repr(C)]`, `x, y, z`), pour les données stockées et les lots ; opérations par des fonctions de `t3dd_math` ; types de la bibliothèque seulement à l'intérieur | l'intérieur de `t3dd_math` seulement | le plus long côté API (chaque opération écrite) | une conversion à chaque opération isolée (chargement dans un registre SIMD) ; nulle dans un lot | aucun type de la bibliothèque n'est visible |

**Retenue : R2**, avec la disposition mémoire de R3 pour ce qui est **stocké** : les
composants et les documents stockent nos types simples (`Vec3`, `Quat`, `Mat4` à nous, champs
publics, sans alignement SIMD imposé), et les opérations isolées passent par les types
enveloppes (`Vec3A`, `Affine`…) dont la conversion depuis un type stocké est une méthode
`#[inline]`. C'est la forme qui laisse le choix ouvert au moindre coût : un changement de
bibliothèque ne touche que `t3dd_math`, la vitesse est celle de la bibliothèque si la mise en
ligne tient, et nos formats ne dépendent pas d'une disposition étrangère. L'API grandit à la
demande : une méthode n'existe chez nous que quand une crate en a besoin (pas de recopie
des centaines de méthodes de glam). `dev.math_usage.measure` le suit : par crate du moteur,
les éléments publics de `t3dd_math` (types, fonctions, méthodes, constantes) qu'elle nomme,
et les éléments publics que personne ne nomme — candidats au retrait. C'est une lecture du
texte, comme `dev.math_api.check` ; un relevé pour le rapport, sans seuil ni étape.

**Comment se vérifie le « sans coût ».** Banc annoncé `bench/maths-enveloppe` (code du
moteur, mesuré après l'implémentation) : les boucles M1 à M11 écrites avec nos types et
avec glam directement, sur la machine de mesure ; **seuil : dans le bruit** (écart sous
deux fois le plus grand écart interquartile). Plus un test de la crate qui compare, pour
quelques fonctions témoins, le code machine produit en `release` avec et sans
l'enveloppe (même nombre d'instructions).

**Comment le contrôle empêche une autre crate de dépendre de la bibliothèque.**

1. `crate-graph` refuse toute crate autre que `t3dd_math` qui dépend de `glam`, `wide` ou
   `ultraviolet` (DEC-072, déjà la règle ; le contrôle s'ajoute au lot d'outillage) ;
2. ces dépendances sont **privées** dans les métadonnées de `t3dd_math` (`public-deps` ne
   les nomme pas) ;
3. dans `t3dd_math`, un test refuse toute signature publique qui nomme `glam::`, `wide::`
   ou `ultraviolet::` (lecture du source par l'outillage, `dev.math_api.check`), et le
   champ des enveloppes est privé : une autre crate ne peut ni nommer ni atteindre un type
   de la bibliothèque. Limite : c'est une lecture du texte ; Cargo ne vérifie pas encore les
   dépendances privées (§2, EX-2), il le fera quand l'option sera stable.

**Aucune voie exacte dans le cœur** (DEC-122). L'égalité au bit près avec le moteur web
n'est plus un critère du cœur : aucun module `exact`, aucun code de Trillion3D dans le dépôt,
aucun test de valeurs de référence du web dans `t3dd_math`. Elle se traite à l'export
(`export-web.md`, P8b ; exigence au §13), qui reçoit les chiffres de Q-M2 (§3.11.3) comme
information. **Garde-fou** : `crate-graph` refuse toute dépendance vers la crate
`trillion3d-math`, partout dans le workspace (et `cargo-deny` refuse sa licence) ; seuls les
projets de banc hors du workspace la lient.

**Les méthodes réécrites (DEC-122).** Pour les seuls calculs où la méthode de Trillion3D est
plus rapide que glam **hors du bruit** (§3.11.3, vérification de DEC-122 ; le seuil de 10 % tombe par DEC-130, sans changer la liste), la
méthode est **réécrite** dans `t3dd_math` :

- **une réécriture, pas une copie** : notre code, écrit sous nos noms, sur nos types stockés
  (`Vec3`, `Quat`, `Ray`, `Aabb`, `Sphere`, `Frustum`, `WorldPosition` : R2), selon
  `07-conventions-rust.md` (Rust sûr, aucune valeur en dur, commentaires en anglais) ; aucun
  fichier, aucun identifiant ni commentaire de Trillion3D n'entre ;
- **rien de ce qu'elle tient d'Unreal** (DEC-071) : les méthodes ci-dessous sont des
  procédés publics du métier, et la lecture du §8 n'a rien trouvé d'Unreal dans cette
  bibliothèque ; la relecture de conformité du lot L2 le vérifie méthode par méthode ;
- **rien d'autre** : ni ses fonctions transcendantes (`scalar::acos`, `scalar::trig`, tirées
  de fdlibm, origine Sun : elles n'entrent pas, et la question de leur licence tombe), ni son
  slerp, ni ses boîtes, ni sa décomposition, ses suites, ses couleurs ou sa géométrie des
  triangles ; slerp (M4-slerp) et interpolation de transformations (M10) prennent glam ;
- **mesurée après coup** : `bench/maths-enveloppe` (§12) compare chaque méthode réécrite à
  glam ; l'identité avec le web n'est pas demandée.

| Calcul | Méthode mesurée (forme de Trillion3D, pour mémoire) | Ce que nous écrivons | Où elle sert |
|--------|------------------------------------------------------|----------------------|--------------|
| M4-rotate `f64` | rotation d'un vecteur par un quaternion par deux produits vectoriels, en scalaire sur trois composantes | la même méthode, chez nous, en `f64` | `WorldPosition::offset_rotated` (§4) et toute rotation `f64` isolée ; en série : le lot `wide` (`f64x2`), DEC-123, §3.11.3 |
| M4-rotate `f32` | la même méthode, en `f32` scalaire (non par les types SIMD de glam) | la même, en `f32` | la rotation d'un `Vec3` par un `Quat` (types stockés), isolée ; en série : le lot `wide` (`f32x4`), DEC-123, §3.11.3 |
| M6 `f32` | test rayon contre boîte par dalles, en scalaire, axes l'un après l'autre | la même, **branche de l'inverse infini comprise** (§3.11.3, « Ce que la mesure ne tranche pas proprement », point 1) | `Ray` contre `Aabb`, isolé ; en série : le lot `wide` |
| M7 `f32` | marge d'une sphère contre six plans par produits scalaires sommés dans l'ordre, en scalaire | la même | `Sphere` contre `Frustum`, isolé ; en série : le lot `wide` |
| M8 `f32` | normalisation par division de chaque composante par la longueur, en scalaire | la même | normalisation d'un `Vec3` isolé ; en série : le lot `wide` |

Partout ailleurs, nos enveloppes (`Vec3A`, `Affine`, et celles qui naîtront à la demande, en
`f32` comme en `f64`) délèguent à glam (R2) ; les séries (`lanes`) de M1 (`f32`, `f64`), M5
`f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`) et M9 sont écrites sur `wide` (DEC-123) ; leurs
signatures ne nomment que nos types (tranches de `Vec3`, `WorldPosition`, `Aabb`…), la
disposition par paquets reste à l'intérieur de `t3dd_math`.

`std::simd` n'est toujours pas stable en 2026 (suivi https://github.com/rust-lang/rust/issues/86656,
lu le 2026-11-17) : la voie SIMD portable reste `wide` sur le canal stable (DEC-097).

### 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136)

**La règle.** Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules
du réseau et du serveur, et ne paie alors rien pour eux (DEC-136 et sa précision du
2026-11-18 : « qui peut le plus peut le moins »). Le socle porte trois choses pour cela : les
**compositions** de modules qu'un projet produit, les **rôles** qu'un même programme sait
prendre, et la place exacte de **`math.deterministic`**.

**Trois compositions, un seul code de jeu** (DEC-101 : un programme est un choix de modules, pas
une autre base de code).

| Composition | Hôte (`HostKind`) | Modules | Ce qui n'y est pas |
|-------------|-------------------|---------|--------------------|
| **jeu solo** | `Game` | les modules choisis par le projet, **sans** `net` (P9) ni `server` (P9b) | rien du multijoueur : ni les options `rollback`, `paired-tracks`, `replication` des crates du socle (`commandes.md` §3.16, `ecs.md` §3.17, `frame.md` §3.15), ni transport ; un seul monde, qui fait foi |
| **jeu en réseau** (rejoindre une partie, en héberger une) | `Game` | les mêmes, plus `net`, qui active ces trois options | — |
| **serveur dédié** (P9b) | `Server` | les seuls modules dont les métadonnées nomment l'hôte `server` (`hosts`, §3.6), plus `net` et `server` | fenêtre, entrées, carte graphique, rendu, son, interface du jeu : leurs modules ne nomment pas `server` |

Ce que P1 en pose : l'hôte `Server` existe déjà (§4) ; chaque design de module dit, dans ses
métadonnées, s'il vit sur un serveur (`hosts`), et l'annuaire porte ces hôtes
(`KnownModule::hosts`, §3.6) ; le contrôle `dev.crate_graph.check` refuse, dans le graphe d'un
programme construit pour l'hôte `server`, un module qui ne le nomme pas (§3.6, ligne ajoutée,
passe LT1, test `server_graph_refuses_client_module`) ; la **marque de construction** (§3.6) dit
en plus si les options `rollback`, `paired-tracks` et `replication` sont là, et
`project.module.check_presence` le rend : c'est la preuve, sur le binaire livré, qu'un jeu solo
n'embarque rien du multijoueur. La commande qui produit le programme serveur d'un projet est à
P9b.

**Le réseau, pris par défaut** (DEC-147, qui ferme la question 13 du §13). Un nouveau projet
prend `net` (P9), pas `server` (P9b), qui ne sert qu'aux projets qui livrent un serveur dédié ;
`project.module.suggest` dit à l'auteur d'un jeu qui n'emploie aucune commande ni aucun type du
réseau qu'il peut retirer `net`. D'ici P9, le module n'existe pas ; la table du §3.2 le nomme,
comme la lumière indirecte d'ici P10.

**Les rôles d'un même programme** (`engine.role`, réglage de la façade, lu au démarrage, posé par
le projet ou par la ligne de commande `--role`). Le rôle décide des pistes que la façade crée ;
il ne change pas le code du jeu. Les noms disent ce que fait la machine du joueur ; ils
remplacent ceux du métier (« listen », « dedicated », « bot »), moins clairs pour l'auteur, et ne
reprennent ni les rôles des pistes (`frame.md` §3.15) ni les origines d'une action
(`commandes.md` §3.16) :

| Rôle | Pistes au démarrage | Il faut | Sans ce qu'il faut |
|------|---------------------|---------|--------------------|
| `solo` (défaut) | une piste `authority` | un programme `Game` ou `Editor` (amendement 32) | `engine.role_needs_host {host: "game"}` dans un programme `Server` ou `Tool` |
| `local_pair` | une `authority` et un `mirror`, appariés (`frame.md` §3.15) : le test local à plusieurs, la preuve de l'accord | l'option `paired-tracks` | démarrage refusé : `engine.role_needs_option {option}` |
| `host` (le joueur héberge) | une paire, plus un transport ouvert aux autres joueurs ; DEC-168 : deux ordinateurs jouent ainsi ensemble sans serveur externe, en réseau local ou en connexion directe | le module `net` (P9), qui prend `paired-tracks` : l'option sert donc aussi un jeu livré qui héberge, pas seulement le test | `engine.role_needs_module {module: "net"}`, avec la commande qui l'ajoute |
| `join` (le joueur rejoint une partie distante) | une piste `predicting`, son autorité est distante | `net` (P9) | idem |
| `server` | une piste `authority` par canal, aucun étage de sortie | un programme construit pour l'hôte `Server`, avec `net` et `server` (P9b) | `engine.role_needs_host {host: "server"}` dans un autre programme |
| `scripted_player` | un joueur sans fenêtre qui joue par commandes (DEC-132), branché par `join` | `net` (P9) ; P9b pour en lancer beaucoup | idem |

**Hôte, profil de lancement, rôle.** `HostKind` dit **pour quoi le programme est construit**
(`Game`, `Editor`, `Tool`, `Server`) ; `HostProfile` dit **comment il est lancé** (`Development`,
`ShippedGame`, `Headless`) ; le rôle dit **ce qu'il joue**. Un programme `Server` se lance
toujours en `Headless` et n'admet que le rôle `server` ; un programme `Game` lancé en `Headless`
(la CI, un banc) admet `solo`, `local_pair` et `scripted_player`.

**Comment la façade crée les pistes d'un rôle, sans dépendre des options.** Pour tout rôle qui
joue sur la machine (`solo`, `local_pair`, `host`), la façade crée d'abord la piste principale
**comme en solo** : la première piste créée, donc la même `WorldSeed` (tirée de la graine de
session et du rang de création, `ecs.md` §3.17) qu'un monde solo de la même session — l'égalité de
`solo_matches_paired` (`frame.md` §12) en dépend. Pour `local_pair`, la piste est créée en pause ;
la façade envoie alors, avant de lancer le conducteur, la commande `frame.pairing.create` (par son
nom, au registre), qui s'exécute au nœud S2 de la première frontière de cette piste : elle lui
adjoint un miroir neuf (rang 1, qui reçoit la graine de l'autorité) et fait du miroir la piste
principale ; aucune piste n'est créée puis retirée. Puis la façade reprend la paire. Si l'option
manque, la commande n'existe pas, et le démarrage est refusé avec `engine.role_needs_option`. La
façade ne nomme ainsi aucun type de l'option, et aucun lot n'attend un lot qui naît après lui (le
test du rôle `local_pair` avec l'option est à `frame-L9`, dans un fichier de test de l'exemple ;
celui des refus à `core-L7`). Les autres rôles passent de même par les commandes de leurs modules
(P9, P9b).

**`math.deterministic` : où il est exigé, ce qu'il garantit, ce qu'il ne garantit pas.** DEC-136
garde le calcul identique d'une machine à l'autre comme **option du projet**, pas comme défaut :
le monde qui fait foi corrige les clients, qui n'ont donc pas à calculer au bit près comme lui.

| Usage | `math.deterministic` exigé ? | Pourquoi |
|-------|:---:|----------|
| jeu solo, serveur qui fait foi et ses clients (le défaut) | non | la correction rattrape les écarts (`frame.md` §3.15) |
| rejeu, tests, accord solo contre pistes appariées, sur **le même binaire et la même plateforme** | non | la même suite d'opérations donne le même résultat sur la même cible (`frame.md` §3.11) |
| rejouer sur une autre architecture une partie enregistrée ailleurs (un rapport de bug d'un joueur, x86-64, rejoué sur un Mac) | **oui** | sinon les fonctions transcendantes et la fusion multiplication-addition diffèrent au dernier bit |
| jeu entre pairs sans serveur qui fait foi (marche liée ou retour en arrière entre pairs : combat, stratégie), si un projet le choisit (P9) | **oui** | chacun calcule la vérité ; un bit d'écart est une partie différente |
| comparer au bit près, entre deux architectures, les empreintes d'un client et du serveur (`ecs.md` §3.17) | **oui** | sans l'option, P9 compare avec une tolérance, ou seulement sur la même famille de machines |

Ce que l'option **garantit**, pour tout ce qui passe par `t3dd_math` : les fonctions
transcendantes (sinus, cosinus, tangente, arc sinus, arc cosinus, arc tangente et `atan2`,
exponentielle, logarithme, puissance…) par une implémentation portable, **la crate `libm`**
(amendement 2 ; la voie `libm` de §3.11.1, ligne « mêmes résultats d'une machine à l'autre »),
jamais celle du système : glam la prend par son option `libm` (qui tire `libm` sans ses options,
donc sans le chemin propre à une architecture), et `t3dd_math` l'appelle en direct pour ses
fonctions à lui. Ses seules routines propres à une architecture (`sqrt`, `fma`, `rint`) rendent
le résultat exact de la norme IEEE 754, le même que la voie logicielle ; la clé du workspace la
prend sans options de toute façon. **Précision publiée** : le test
`deterministic_transcendentals_error_published` mesure, fonction par fonction, l'écart le plus
grand en unités du dernier chiffre (ulp) contre une référence calculée en `f64` puis arrondie,
sur le jeu d'entrées de `deterministic_values_match_fixture` et un balayage régulier de chaque
domaine ; seuil : 1 ulp pour les fonctions `f32` ; une fonction au-delà est publiée et revient
par amendement. Les versions écrites par `core-L2` avant cet amendement (sin, cos, exp, ln,
atan, asin, acos, atan2, tan, pow, de 1 à 3 ulp) sont retirées : moins précises, et une surface
de calcul à prouver seuls (§11). Aucune fusion multiplication-addition implicite (une seule opération arrondie deux
fois, partout) ; un ordre fixe dans les réductions des séries (`lanes`), indépendant de la
largeur des registres. **Seconde passe (T-CPU-13, DEC-154)** : la largeur des lots est fixée à
la compilation, la même sur toutes les cibles (quatre `f32`, deux `f64`), jamais « la plus large
disponible » ; le `mul_add` de `wide`, qui arrondit une fois avec une instruction fusionnée et
deux fois sans (documentation de `wide`, `f32x8::mul_add`, citée par l'étude
`etude-p1-socle-memoire.md` §2.9), est interdit sous l'option et remplacé par une
multiplication puis une addition ; un choix du jeu d'instructions à l'exécution (si
`fearless_simd` est adopté, T-CPU-12) ne bascule jamais, sous l'option, entre un chemin avec et
un chemin sans fusion. Un test de la crate refuse, sous l'option, tout appel à `mul_add` des
séries (lecture du texte, comme `dev.math_api.check`). **Ce qui le prouve** : un test (`deterministic_values_match_fixture`) compare
à des valeurs figées dans le dépôt les résultats d'un jeu d'entrées choisies (bornes,
sous-normaux, grands arguments des fonctions trigonométriques), au bit près ; la CI le joue sur les
trois systèmes, donc en x86-64 et en aarch64. wasm32 est conçu sans être prouvé en P1 : le même
test entre dans la sortie web à P8b (`export-web.md`). Ce qu'elle **ne garantit pas** : l'ordre
d'une réduction écrite par le jeu (une somme sur des lignes passe par `ReduceInOrder` d'`ecs.md`
§3.8, qui la fixe) ; le parcours d'une table de hachage (aucune donnée du monde ne se calcule en
parcourant une `FastMap`, ce que la relecture vérifie) ; les bibliothèques tierces (la physique,
P5, dit ce que Jolt garantit) ; la carte graphique. Les empreintes ramènent toujours les NaN à un
seul motif (`ecs.md` §3.17), avec ou sans l'option. Son coût se mesure par `bench/maths-enveloppe`
avec l'option allumée `[à mesurer : bench/maths-enveloppe, option deterministic]`.

**Des joueurs, et plusieurs mondes, dès le socle.** `PlayerId` (32 bits) vit dans `t3dd_base`,
avec deux valeurs réservées, `PlayerId::WORLD` (une commande envoyée par un système) et
`PlayerId::FIRST_LOCAL` (0, le joueur d'un jeu solo) ; les commandes de jeu en portent un
(`commandes.md` §3.16). Rien dans le socle ne suppose un seul monde ni un seul joueur : les
compteurs du processus (`WorldId`, sources d'identifiants) sont des identifiants, jamais un état
de jeu ; la graine d'un monde se tire de la graine de session et de son rang de création
(`ecs.md` §3.17), donc la même au rejeu. La fonction à compteur que `Random` emploie (`ecs.md`
§3.17) est une des « suites à graine » de `t3dd_math` (§3.8).

**Le serveur sans fenêtre, dès P1.** Un hôte `Headless` tourne déjà sans fenêtre (`T-PIL-2`),
son journal se lit par commande (`journal.read`, §3.5) et il s'arrête dans l'ordre par
`engine.stop` (§9). Ce que P9b ajoute, et pourquoi pas ici : le programme serveur et sa
commande de construction, la sortie de son journal dans un format que lit un orchestrateur, et
l'arrêt avec délai sur un signal du système — ils n'ont de sens qu'avec un programme déployé.

