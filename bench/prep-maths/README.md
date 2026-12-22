# Banc — prep-maths

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` le 2026-11-17. Il compare les
bibliothèques qui peuvent se trouver sous `t3dd_math` ; il ne contient aucune logique du
moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-M1 à Q-M6 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`[à mesurer : banc préparatoire prep-maths]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » ; la rotation d'une série par `wide` seule (DEC-123) : voir « La rotation d'une série par `wide`, mesurée seule » |
| **Sortie** | `bench/resultats/P1/prep-maths.json` ; pour la rotation seule, `bench/resultats/P1/prep-maths-rotation.json` ; sorties brutes (logs des builds, un JSON par lancement) dans `bench/resultats/brut/prep-maths/<date>/`, ignoré par git |
| **Durée** | mesurée, mesure complète sur 59 cas pour `apple-m2` (sans les formes `wide` de M4-rotate) : 802,8 s de mesure (environ 13,4 min) et 93,8 s de builds, de pause et d'attente ; estimée, pour les 63 cas : environ 14,1 min de mesure (voir « Durée ») ; la rotation seule, environ 1 min de mesure, estimée (voir sa section) |

**Résultats : le résultat complet est publié**, dans `bench/resultats/P1/prep-maths.json` :
commit `0d8b7af`, le 2026-11-17 à 12:50:03 UTC, machine au repos selon le banc
(`machine_at_rest` vrai), mesuré en mode DEC-103 (refus des compilateurs levé, sans
attente). `bench/resultats/P1/prep-maths-rotation.json` (DEC-123, les formes `wide` de
M4-rotate) est mesuré aussi : commit `7cc865a`, le 2026-11-17 à 16:33:09 UTC, machine au repos
selon le banc (`machine_at_rest` vrai), mesuré en mode DEC-103 lui aussi, seule la variante
`apple-m2`.

Le lot de la passe de cohérence du 2026-11-19 ne change aucun code mesuré : la règle du bruit
passe par celle de `bench/shared` (la même règle), et seul le texte de `noise_rule` change
dans un résultat à venir. Relus avec elle, sans remesure, les verdicts versés sont les mêmes :
les 384 comparaisons de `prep-maths.json` et les 48 de `prep-maths-rotation.json`.

## Ce que le banc mesure

Pour onze boucles de maths (M1 à M11), le temps par élément de chaque candidate, en
`f32` et en `f64`, à quatre tailles de données, et l'exactitude de ses résultats face à
ceux de la bibliothèque de Trillion3D (le moteur web). Il dit aussi, case par case, ce que
chaque candidate sait faire (DEC-102) : la table de couverture.

Il ne mesure pas : le coût d'une boucle dans le moteur (aucun code du moteur n'existe), le
parallélisme (un seul thread), le temps de compilation des candidates, ni une autre
machine que la machine de mesure.

### Candidates

| Candidate | Version résolue | Options | Licence |
|-----------|-----------------|---------|---------|
| `glam` | 0.34.3 | `default-features = false`, `features = ["std", "f64"]` | MIT OR Apache-2.0 |
| `glam`, sans SIMD | 0.34.3 | idem + `scalar-math`, dans un build à part (feature `glam-scalar` du banc) | idem |
| `trillion3d-math` | 0.1.0, du dépôt `Trillion3D-Motor`, au commit où il se trouve (`HEAD`), relevé dans le résultat : diffère de la demande, qui fixe le commit `4daee7ff4c` (voir « Accès à la bibliothèque de Trillion3D ») | aucune feature ; `libm` 0.2.16, la version du `Cargo.lock` de son dépôt | PolyForm-Noncommercial-1.0.0 (voir « Licence ») |
| `wide` | 1.7.1 | `default-features = false`, `features = ["std"]` | Zlib OR Apache-2.0 OR MIT |
| `ultraviolet` | 0.10.0 | aucune option : la demande nommait `f64`, qu'aucune case ne lit (les cases `ultraviolet` demandées sont en `f32`) ; retirée. Tire `wide` 0.7.33 (doublon signalé par `cargo deny`, avec `safe_arch`, que seule la cible x86 compile) | MIT OR Apache-2.0 OR Zlib |

Les versions sont celles de la demande, toutes résolues et compilées avec la toolchain
1.99.1 ; elles sont épinglées (`=`) dans `kernels/Cargo.toml` et figées par
`kernels/Cargo.lock`. Les séries publiées ont été prises en 1.99.1 ; la toolchain est
1.100.0 depuis (DEC-118). On les reproduit au commit des résultats (`0d8b7af`).

## Charge

Chaque boucle traite **N éléments**, N ∈ {16, 1 024, 65 536, 1 048 576}. Un élément est un
point, une paire de matrices, une boîte, un test rayon-boîte… selon la boucle ; la
métrique est en nanosecondes par élément. 16 mesure surtout le coût d'appel et de boucle.
Le niveau de cache que touche une taille **dépend de la boucle** : chaque mesure du JSON
porte les octets lus et écrits par passe (`bytes_read_per_pass`,
`bytes_written_per_pass`). Pour situer : le cache L1 de données d'un cœur performance fait
128 Kio, le L2 16 Mio. M1 `f32` avec `Vec3A` (16 octets lus, 16 écrits par élément) tient
dans le L1 à 1 024 éléments (32 Kio), dans le L2 à 65 536 (2 Mio), et le dépasse à
1 048 576 (32 Mio) ; M2 `f64` (256 octets lus, 128 écrits) dépasse déjà le L1 à 1 024
éléments (384 Kio) et le L2 à 65 536 (24 Mio).

| # | Boucle | Ce qu'est un élément |
|---|--------|----------------------|
| M1 | transformer des points par **une** matrice affine | un point |
| M2 | produit de deux matrices 4×4 (parent × local) | une paire de matrices |
| M3 | composer une matrice depuis translation, rotation, échelle | un triplet |
| M4-rotate | tourner un vecteur par un quaternion | une paire |
| M4-slerp | interpoler deux quaternions par slerp, `t` tiré au hasard | une paire et `t` |
| M5 | transformer une boîte englobante alignée sur les axes par une matrice | une boîte et sa matrice |
| M6 | test rayon contre boîte (méthode des dalles), réussites et échecs mêlés | une boîte ; un rayon en teste quatre à la suite |
| M7 | sphère contre les six plans d'un frustum | une sphère |
| M8 | normaliser un vecteur | un vecteur |
| M9 | position du monde en `f64` ramenée en `f32` relative à la caméra | une position |
| M10 | interpoler deux transformations (lerp, slerp, lerp) puis composer la matrice | une paire et `t` |
| M11 | inverser une matrice affine | une matrice |

### Données

Pseudo-aléatoires, générées par SplitMix64 avant toute mesure, à graine fixe
(`20261117` par défaut), un flux par boucle (la graine mêlée au nom de la boucle). Les
éléments sont tirés l'un après l'autre : les données d'une taille sont le début de celles
d'une taille plus grande. **Toutes les candidates reçoivent les mêmes valeurs**, chacune
dans sa disposition (types de glam, tableaux de Trillion3D, structure de tableaux de
`wide` et `ultraviolet`), préparée hors de la mesure. **Aucune entrée ne porte de
bourrage** : là où un n-uplet en ajouterait (M3, M4-slerp, M6 `wide`, M10), les entrées
sont rangées en deux tableaux. Chaque type d'entrée déclare ses octets utiles (trait
`Packed`), et un test vérifie, pour chaque cas de chaque boucle, que le bourrage par passe
est nul ; le JSON l'écrit aussi (`padding_bytes_per_pass`).

Toute entrée est un nombre qu'un `f32` représente exactement, sauf **les positions du monde
de M9**, en `f64` pleine précision : c'est l'objet de la boucle.

Les quaternions sont tirés pour que leur arrondi en `f32` soit unitaire à 1e-9 près (la
somme des carrés, calculée en `f64`) : un tirage qui ne l'est pas est rejeté. Le tri est
sévère : **0,66 % des points tirés donnent un quaternion gardé**, soit environ 151 points
par quaternion (un point du cube tombe dans la coquille gardée 31 % du temps, puis son
arrondi passe la tolérance environ 2 % du temps). C'est un compte, pas un temps : le tirage
est déterministe à graine fixe, et le chiffre ne dépend pas de la machine. Le test versionné
`the_keep_rate_of_quaternions_is_the_documented_one` (`kernels/src/data.rs`) fait ce compte
sur 10 000 quaternions, à la graine par défaut, et le borne entre 140 et 160 points par
quaternion ; il se lance par `cargo test --manifest-path
bench/prep-maths/kernels/Cargo.toml the_keep_rate`. Les deux
précisions lisent donc le même quaternion à 1e-9 près. Seule exception, **M4-rotate en
`f64`** : ses formes (glam, Trillion3D, et `wide` depuis DEC-123) lisent le quaternion
renormalisé en `f64` (`unit64`). Pour faire tourner un vecteur, glam (`DQuat * DVec3`)
suppose un quaternion unitaire et `quaternion::rotate` ne le suppose pas. Les deux écartent
donc de (|q|² − 1)·v, et l'exactitude en `f64` mesurerait cet écart d'unité, des millions
d'ULP, au lieu du calcul.
Un test vérifie qu'après renormalisation les deux formes s'accordent à 1e-14 près en
relatif. M3, M4-slerp et M10 lisent le quaternion tiré tel quel : les deux bibliothèques y
traitent l'écart de la même façon. Au-delà de 100 000 tirages pour un quaternion, le
générateur s'arrête en erreur plutôt que de rendre un quaternion hors protocole.

Les bornes des tirages sont des constantes nommées, en tête de `kernels/src/data.rs`
(bloc « Protocol ») ; un test vérifie que les nommer n'a pas changé un bit des tirages.
Le résultat les écrit toutes (`result.protocol`). Ce ne sont pas des réglages, et c'est
voulu : elles définissent la charge elle-même. Elles sont figées par le commit et par le
test `the_draws_are_those_of_the_protocol`, pour que deux mesures du même commit
comparent la même charge. Les réglages du banc (tailles, échantillons, graine…) changent
la façon de mesurer, pas ce qui est mesuré.

| Donnée | Tirage |
|--------|--------|
| point, vecteur | cube [-100, 100]³ (vecteur : longueur au carré ≥ 1e-6) |
| quaternion | tiré uniforme sur la sphère unité (dans [-1, 1]⁴, gardé si sa longueur au carré est dans [0,01 ; 1], normalisé), arrondi en `f32`, gardé si cet arrondi est unitaire à 1e-9 près : la loi uniforme filtrée par ce tri, donc plus exactement uniforme |
| matrice affine | composée en `f64` depuis une translation dans [-100, 100]³, un quaternion tiré et une échelle dans [0,5 ; 2]³, puis arrondie en `f32` : bien conditionnée |
| boîte | centre dans [-100, 100]³, demi-côtés dans [0,1 ; 10] |
| rayon (M6) | origine dans [-100, 100]³, direction unitaire tirée dans [-1, 1]³ (longueur ≥ 0,1), dont aucune composante n'est sous 0,05 (l'inverse reste fini pour toutes les candidates) ; longueur 1 000. Chacune de ses quatre boîtes est posée sur le rayon, à une distance de 1 à 50, décalée d'au plus la moitié de chaque demi-côté (touchée), ou à côté, écartée de deux demi-diagonales plus 1 (manquée), une chance sur deux : 51 % de touchées à l'essai à blanc |
| frustum (M7) | perspective vers `-z` depuis l'origine, angle droit en largeur et en hauteur, de 1 à 150 ; sphères de centre dans [-100, 100]² × [-160, 10], rayon dans [0,5 ; 5] : 53 % de visibles à l'essai à blanc |
| monde (M9) | caméra tirée dans [-10 000 km, 10 000 km] sur chaque axe, donc jusqu'à environ 17 300 km de l'origine ; positions à moins de 5 km d'elle sur chaque axe, en `f64` pleine précision |
| `t` d'interpolation | [0, 1] |

## Ce que fait chaque candidate, boucle par boucle

La table de couverture (DEC-102) est aussi dans le JSON, champ `result.coverage`.

- « Offerte » : la bibliothèque a l'opération, appelée une fois par élément ; « offerte, par
  lot » : une fonction de la bibliothèque appelée une fois par passe, sur des tampons
  entiers.
- « Écrite, n l. » : la bibliothèque n'a pas l'opération mais offre, **dans cette
  précision**, les opérations dont elle est faite ; le banc écrit la boucle la plus courte
  avec elles. n est le nombre de lignes du corps par élément, fonctions d'aide et fermetures
  passées comprises, tel que rustfmt l'écrit (largeur 100). Cette règle vaut partout.
  Comme le veut la demande, toute fonction qui écrit une telle boucle porte le préfixe
  `reference_` dans `kernels/src/cases.rs`. Les formes par structure de tableaux de `wide`
  et `ultraviolet` y sont comprises (`reference_affine_soa`, `reference_cull_soa`,
  `reference_normalize_soa`, `reference_rotate_soa`). Une seule fonction de boucle n'a pas
  ce préfixe : `ray_t3d`, qui appelle pour chaque boîte le test offert par la bibliothèque
  (`ray_box::ray_aabb`).
  Ces noms n'apparaissent pas dans les résultats ; seuls les noms des formes y sont
  écrits, et ils n'ont pas changé.
- « Absente » : la case est retirée, sans maths écrites par le banc pour la combler ; la
  raison est donnée.

**Une seule règle pour `trillion3d-math`.** Une case est écrite quand la bibliothèque offre,
**dans la précision de la case**, les opérations dont la boucle est faite (ses fonctions
génériques de vecteurs et de matrices). L'arithmétique, `abs`, `min` et `max` de la
bibliothèque standard comblent là où elle n'a pas d'aide scalaire à elle. Une case est
absente dans deux cas :

- la combler demanderait d'écrire des maths dans le banc : M11, pas d'inverse ;
- elle mettrait une fonction de la plateforme à la place de celle de la bibliothèque : le
  slerp en `f32` (M4-slerp et M10), parce que l'arc cosinus et le sinus de fdlibm sont en
  `f64` seulement.

| Boucle | Type | glam | trillion3d-math | wide | ultraviolet |
|--------|------|------|-----------------|------|-------------|
| M1 | f32 | offerte : `Affine3A::transform_point3a`, `Mat4::transform_point3` | offerte : `transform_point_f32` (matrice `f64`, calcul en `f64`) | écrite, 3 l. : `f32x4`, `f32x8` | écrite, 2 l. : `Mat3x8 * Vec3x8 + Vec3x8` |
| M1 | f64 | offerte : `DAffine3::transform_point3` | offerte : `transform_point` | écrite, 3 l. : `f64x2`, `f64x4` | absente, non demandée (`DVec3x2`, `DVec3x4` existent) |
| M2 | f32 | offerte : `Mat4 * Mat4`, `Affine3A * Affine3A` | offerte : `multiply_matrix4::<f32>` | absente, non demandée | absente, non demandée |
| M2 | f64 | offerte : `DMat4 * DMat4` | offerte : `multiply_matrix4::<f64>` ; offerte, par lot : `multiply_matrix4_batch` (forme à part) | absente, non demandée | absente, non demandée |
| M3 | f32 | offerte : `Affine3A::from_scale_rotation_translation` | écrite, 8 l. : `rotation::rotation_matrix` (générique), chaque colonne multipliée par son échelle, la translation écrite (`compose_trs` est en `f64` seulement) | absente, non demandée | absente, non demandée |
| M3 | f64 | offerte : `DAffine3::from_scale_rotation_translation` | offerte : `compose_trs` | absente, non demandée | absente, non demandée |
| M4-rotate | f32 | offerte : `Quat * Vec3A` | écrite, 3 l. : la formule de `quaternion::rotate` avec `vec3::cross`, `vecn::scale`, `vecn::add`, génériques | écrite, 11 l. : `f32x4`, `f32x8`, la même méthode, opération pour opération (DEC-123) | offerte : `Rotor3x8 * Vec3x8` (pour information) |
| M4-rotate | f64 | offerte : `DQuat * DVec3` | offerte : `quaternion::rotate` | écrite, 11 l. : `f64x2`, `f64x4`, idem (DEC-123) | absente, non demandée |
| M4-slerp | f32 | offerte : `Quat::slerp` | absente : écrit en `f32`, le slerp emploierait l'arc cosinus et le sinus de la plateforme à la place de ceux de la bibliothèque (fdlibm, en `f64` seulement, sous `slerp_arc` et `slerp_weights`) | absente, non demandée | absente : offerte (le trait `Slerp` de `Rotor3x8`), non mesurée car non demandée |
| M4-slerp | f64 | offerte : `DQuat::slerp` | écrite, 2 l. : `slerp_arc`, `slerp_weights`, `vecn::weighted_sum` | absente, non demandée | absente, non demandée |
| M5 | f32 | écrite, 5 l. : centre et demi-étendue, `Mat3A::abs` | écrite, 5 l. : la même méthode, `vecn::weighted_sum` des colonnes et de leurs valeurs absolues (`box_transform` est en `f64` seulement) | écrite, 11 l. : `f32x4`, quatre boîtes | absente, non demandée |
| M5 | f64 | écrite, 5 l. : idem avec `DMat3::abs` | offerte, par lot : `box_transform_batch` | absente, non demandée | absente, non demandée |
| M6 | f32 | écrite, 5 l. : `Vec3A` | écrite, 8 l. : `vecn::sub`, les produits, `min` et `max` de la bibliothèque standard, les axes dans l'ordre de `ray_span` (`ray_box` est en `f64` seulement) ; sans la branche de `ray_span` pour un inverse infini, que le protocole n'atteint jamais (aucune composante de direction sous 0,05) | écrite, 8 l. : `f32x4`, quatre boîtes par rayon | absente, non demandée |
| M6 | f64 | écrite, 5 l. : `DVec3` | offerte : `ray_box::ray_aabb` | absente, non demandée | absente, non demandée |
| M7 | f32 | écrite, 3 l. : `Vec4::dot` | écrite, 3 l. : `vecn::dot` | écrite, 6 l. : `f32x4`, `f32x8` | écrite, 5 l. : `Vec3x8::dot` |
| M8 | f32 | offerte : `Vec3A::normalize` | écrite, 1 l. : `vec3::divide` par `vecn::length` (elle offre aussi `normalize_finite_f32`, qui rend un `Option`) | écrite, 2 l. : `f32x4`, `f32x8` | absente : offerte (`Vec3x8::normalized`), non mesurée car non demandée |
| M8 | f64 | offerte : `DVec3::normalize` | offerte : `vec3::normalize` | écrite, 2 l. : `f64x2`, `f64x4` | absente, non demandée |
| M9 | f64 → f32 | offerte : `(DVec3 - DVec3).as_vec3()` | écrite, 1 l. : `vecn::sub`, puis chaque axe en `f32` | écrite, 3 l. : `f64x4`, puis chaque voie en `f32` (`wide` 1.7.1 n'a pas de conversion `f64x4` → `f32x4`) | absente, non demandée |
| M10 | f32 | écrite, 1 l. : `Vec3::lerp`, `Quat::slerp`, `Affine3A::from_scale_rotation_translation` | absente : écrit en `f32`, son slerp emploierait l'arc cosinus et le sinus de la plateforme (voir M4-slerp) | absente, non demandée | absente, non demandée |
| M10 | f64 | écrite, 1 l. : `DVec3::lerp`, `DQuat::slerp`, `DAffine3::from_…` | écrite, 5 l. : `vecn::lerp`, le slerp de M4-slerp (2 l.), `compose_trs` | absente, non demandée | absente, non demandée |
| M11 | f32 | offerte : `Affine3A::inverse` | **absente : pas d'inverse** ; `matrix::linear` offre déterminants, cofacteur et `decompose_trs` | absente, non demandée | absente : offerte (`Mat4x8::inversed`, un inverse 4×4 général), non mesurée car non demandée |
| M11 | f64 | offerte : `DAffine3::inverse` | **absente**, idem | absente, non demandée | absente, non demandée |

`wide` n'offre que des voies SIMD (`f32x4`, `f64x4`…), sans type vecteur, matrice ni
quaternion : toute boucle y est à écrire. Pour `ultraviolet`, seules les cases notées ont
été vérifiées dans son source (version du `Cargo.lock`) ; « non vérifié » ailleurs.

**Même travail pour toutes.** Le slerp de Trillion3D (M4-slerp, M10) est mesuré **sans** la
normalisation qui le suit dans l'échantillonneur d'animation du moteur web : la voie slerp
de `glam` ne normalise pas, et les deux formes doivent faire le même travail. En M7, toutes
les formes lisent une sphère en quatre nombres `(x, y, z, r)` (16 octets en `f32`) et un plan
en sa normale `n`, complétée d'un 1 là où la forme lit quatre nombres, et sa distance `d` ;
la plus petite marge part du premier plan et prend les cinq autres (cinq `min`), sans
sortie anticipée. Chaque forme somme comme sa bibliothèque le fait le mieux, donc **pas
dans le même ordre** :

- glam, `Vec4::dot` de `(nx, ny, nz, 1)` et `(x, y, z, r)`, puis `+ d` : avec NEON, les
  quatre produits sont sommés par paires, `(nx·x + ny·y) + (nz·z + 1·r)` ; sans SIMD
  (`scalar-math`), dans l'ordre, `((nx·x + ny·y) + nz·z) + 1·r` ;
- trillion3d-math, `vecn::dot` des mêmes : dans l'ordre à partir de `-0`, puis `+ d` ;
- `wide` : `((nx·x + ny·y) + nz·z) + r + d`, `r` sans multiplication ;
- `ultraviolet`, `Vec3x8::dot` de la normale et du centre, puis `+ r + d`.

Les derniers bits d'une marge proche de zéro en dépendent : la part de décisions d'accord
avec la référence (`agreeing_share`) mesure aussi cet ordre, pas seulement la précision.

**Largeurs de `wide`.** Celles de la demande : `f32x4` et `f32x8`, `f64x2` et `f64x4` en M1 ;
`f32x4` en M5 et M6 (quatre boîtes par rayon) ; `f32x4` et `f32x8` en M7 ; `f64x4` vers
`f32x4` en M9. Là où la demande ne précise pas (M8, et M4-rotate, ajoutée par DEC-123), les
deux largeurs de chaque précision sont mesurées.

## Exactitude

Mesurée sur les sorties de la plus grande taille, au premier lancement de chaque variante,
hors de toute mesure de temps, et écrite dans le même JSON (champ `exactness` de chaque
cas). Seules les sorties des références sont aplaties ; celles d'un cas sont lues élément
par élément.

- une forme `f64` face à la même boucle de Trillion3D en `f64` : part des éléments
  identiques au bit près, écart maximal en ULP, erreur relative maximale d'un élément ;
- une forme `f32` (glam, Trillion3D en `f32`, `wide`, `ultraviolet`) face au résultat `f64`
  de Trillion3D arrondi en `f32` (face à glam `f64` pour M11, où Trillion3D n'a rien : glam
  `f64` y tient lieu de référence, et n'a donc pas de mesure d'exactitude à lui) :
  part identique au bit près, erreur relative maximale d'un élément ;
- M9 (`f64` → `f32`) : face à Trillion3D, au bit près, en ULP de `f32` ;
- M6 et M7, qui décident : part des décisions identiques à celles de Trillion3D en `f64`
  (pour M7, une forme `f64` de Trillion3D calculée pour cela seulement, jamais chronométrée) ;
- une forme SoA (`wide`, `ultraviolet`), en plus, face à la première forme glam de même
  précision, sa forme scalaire.

L'erreur relative d'un élément est son plus grand écart divisé par la plus grande valeur
absolue de l'élément de référence : une composante proche de zéro ne l'enfle pas, comme
elle enfle un écart en ULP. Un NaN d'un côté ou de l'autre la rend « non finie » (`null`),
jamais nulle. Les sorties 4×4 sont comparées sur leurs 12 nombres utiles (trois lignes des
quatre colonnes) : la quatrième ligne d'une matrice affine n'existe pas dans les types
affines de glam.

## Protocole

- **Où vit le banc.** Trois projets Cargo autonomes, chacun avec sa table `[workspace]` :
  hors du workspace du moteur, leurs dépendances n'entrent ni dans son `Cargo.lock` ni
  dans le contrôle de ses crates. Le `Cargo.toml` de la racine n'a rien à exclure : Cargo
  s'arrête au premier `[workspace]` qu'il trouve en remontant.
  - `bench/prep-maths/` : la commande ; elle ne dépend que de `bench/shared/` et de
    `serde_json`. Elle porte tous les réglages du banc et leurs défauts.
  - `bench/prep-maths/kernels/` : les boucles et les candidates, construites une fois par
    variante ; elles reçoivent leurs réglages de la commande.
  - `bench/shared/` : la partie « machine », commune aux bancs préparatoires (sa fiche).
  Chacun porte les lints du workspace (`unsafe_code = "forbid"`), et son `Cargo.lock` est
  committé. Hors du workspace, ils ne passent par aucune étape par défaut de
  `tools/check.sh` : l'étape nommée `tools/check.sh bench` les contrôle (format, lints,
  tests, licences).
- **Build.** Profil `release` du moteur, redéfini à l'identique dans `kernels/Cargo.toml`
  (les profils de la racine ne s'appliquent pas à un projet hors du workspace) : `opt-level
  = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`
  (T-BUILD-1). Sans instrumentation (DEC-094) : aucun client de profileur n'est une
  dépendance. **Les clés de ce profil sont redites à chaque build par `--config`**
  (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`,
  `debug-assertions=false`, `overflow-checks=false`, `incremental=false`). Un fichier de
  configuration de Cargo (`~/.cargo/config.toml`, un `.cargo/config.toml` au-dessus du
  dépôt) passe avant le manifeste, et `--config` passe avant tous les fichiers : ces clés-là
  ne peuvent pas être changées en douce. Un test parcourt toutes les clés du
  `[profile.release]` de `kernels/Cargo.toml` et exige chacune, avec sa valeur, dans les
  `--config`. Seule `strip` est écartée : elle retire les symboles une fois le programme
  construit et ne change aucune instruction mesurée. Les trois dernières clés, que le
  manifeste n'écrit pas, sont les valeurs de Cargo en `release`.

  **Ce que cela ne couvre pas.** Un tel fichier peut encore changer un build par :
  - des `target.<cible>.rustflags`, ajoutés avant ceux du banc ;
  - `build.rustc` ou `build.rustc-wrapper` ;
  - un profil propre à des paquets (`[profile.release.package."*"]` ou
    `[profile.release.package.glam]`), qui passe avant le profil lui-même.

  Le banc le dit : le résultat nomme chaque fichier hors du dépôt et ses clés qui changent un
  build (`cargo_configuration_outside`, `bench/shared/README.md`), et la commande l'écrit au
  départ. Le 2026-11-17, aucun fichier de configuration de Cargo n'existait hors du dépôt sur
  la machine de mesure. Les variables d'environnement
  équivalentes, elles, sont refusées (plus bas). La commande elle-même se construit en
  profil dev : elle ne mesure rien.
- **Trois variantes**, chacune dans son dossier de build
  (`target/bench/prep-maths-kernels/<variante>`), pour que l'une n'invalide pas l'autre et
  que les features ne s'unifient pas :

  | Variante | Niveau de CPU | Options | Cas chronométrés | Sert |
  |----------|---------------|---------|------------------|------|
  | `apple-m2` | `apple-m2` | — | tous | Q-M1 à Q-M4 |
  | `apple-m2-glam-scalar` | `apple-m2` | `glam/scalar-math` | glam | Q-M5 |
  | `apple-m1` | `apple-m1` (plancher) | — | `f32` | Q-M6 |

  Dans chaque lancement, seuls les cas chronométrés sont construits, échauffés et mesurés.
  Au premier lancement de chaque variante, à la plus grande taille seulement, tous les cas
  sont construits et ceux qui ne sont pas chronométrés calculés une fois, pour
  l'exactitude : glam sans SIMD a ainsi la sienne. `T3DD_PREP_MATHS_VARIANTS` choisit les
  variantes (toutes par défaut ; un nom inconnu est refusé).
- **Niveau de CPU.** Choisi comme `.cargo/config.toml` le dit : `--config
  'target."<hôte>".rustflags=["-C","target-cpu=…"]'` (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; un niveau que le compilateur ne connaît pas est refusé, `CpuLevel::named`) et un dossier de build par
  niveau, jamais `RUSTFLAGS`. `.cargo/config.toml` et `rust-toolchain.toml` de la racine
  s'appliquent : Cargo et rustup les lisent depuis le dossier courant en remontant, et la
  commande lance chaque build depuis `kernels/`. **Vérifié par un essai** (`cargo build -v`
  de la variante `apple-m2`, le 2026-11-17) : chaque appel de `rustc` reçoit `-C
  target-cpu=apple-m1` (le fichier de la racine) puis `-C target-cpu=apple-m2` (`--config`),
  le dernier l'emporte ; `apple-m1` y figure deux fois depuis un arbre de travail rangé dans
  la copie principale du dépôt, dont Cargo lit aussi le fichier, identique. Le profil
  donne bien `-C lto=fat -C codegen-units=1 -C panic=abort -C opt-level=3`.
  **À chaque lancement**, essai compris, la commande refuse (sortie 2), avant le verrou et
  le premier build, une variable qui changerait un build derrière ces `--config` ; elle relève
  celles qui situent un build dans `bench_settings.build_environment`, triées par nom. Les deux
  listes, et ce qu'elles laissent passer, sont écrites dans `bench/shared/README.md`, « Les listes de variables, communes avec `xtask` » : celles de
  `bench-runner` (`bench_runner::changes_a_build`, `bench_runner::situates_a_build`, lues
  par `bench_runner::build_environment_or_stop`), les seules : `xtask` les prend aussi, aucune copie
  n'est tenue à côté. Après chaque build, elle
  demande au programme pour quoi il a été compilé (`--describe`) et le vérifie par le
  contrôle commun par niveau de processeur (`CpuLevel::check_release_described`, voir
  `bench/shared/README.md`), au niveau de chaque variante (`apple-m2` ou `apple-m1`), chaque
  niveau lu une fois sur la machine avant tout build (DEC-148) ; `glam` sans SIMD seulement
  dans sa variante ; sinon le lancement s'arrête (sortie 1), avec la raison.
- **Lancements alternés.** Chaque variante est lancée `T3DD_PREP_MATHS_RUNS` fois (3 par
  défaut), les variantes à tour de rôle et dans un ordre décalé à chaque tour (A, B, C,
  puis B, C, A, puis C, A, B) ; les échantillons d'un cas sont répartis entre ses
  lancements, et les statistiques portent sur l'ensemble. Une dérive de la machine pendant
  la mesure tombe ainsi sur toutes les variantes, pas sur une seule. Les conditions de la
  machine sont relevées après chaque lancement (`result.runs`). Q-M5 et Q-M6 comparent
  quand même deux processus distincts, qui ne tournent jamais au même instant : elles
  restent plus exposées au bruit que Q-M1 à Q-M4, dont les candidates alternent dans le
  même processus, échantillon par échantillon.
- **Un seul thread, sur un cœur performance : non garanti.** Les boucles tournent sur le
  fil principal du programme, sans autre thread. La classe de qualité de service
  « interactive pour l'utilisateur » n'est pas demandée : il faut pour cela un appel au
  système (`pthread_set_qos_class_self_np`), donc du code `unsafe` ou une dépendance de plus
  qui le cache, ce que la demande n'admet pas pour ce banc. Le fil garde la classe par
  défaut d'un programme lancé du terminal ; d'après la documentation d'Apple, seules les
  classes « utility » et « background » vont de préférence aux cœurs efficacité
  `[à vérifier]`. Ce que cela change : sur une machine au repos, rien de visible ; **sur une
  machine chargée (DEC-103)**, quand les huit cœurs performance sont pris, le système peut
  poser un échantillon sur un cœur efficacité, nettement plus lent : cela élargit l'écart
  interquartile, et déplace la médiane si cela arrive à beaucoup d'échantillons. Les
  charges relevées avant, entre et après les lancements disent dans quelle mesure c'était
  possible ; rien ne le prouve.
- **Échauffement.** Avant ses échantillons, dans chaque lancement, chaque cas de chaque
  taille tourne par lots de passes doublés, chaque lot coupé pour finir près de la fin de
  l'échauffement : il dure `T3DD_PREP_MATHS_WARMUP_MS` (300 ms par défaut, au moins 1) plus
  au plus une passe. Ce temps n'est pas compté ; le rythme qu'il mesure fixe le nombre de
  passes d'un échantillon.
- **Échantillons.** `T3DD_PREP_MATHS_SAMPLES` (21 par défaut, au moins 10 pour une mesure)
  échantillons par cas et par taille, répartis entre les lancements, chacun d'au moins
  `T3DD_PREP_MATHS_SAMPLE_MS` (20 ms par défaut, au moins 1) ; un échantillon est le temps
  de ses passes divisé par le nombre d'éléments calculés. Les cas d'une même boucle sont
  mesurés **en alternance**, un échantillon de chacun par tour, **dans un ordre mélangé à
  chaque tour** à partir de la graine ; **chaque échantillon est précédé d'une passe non
  chronométrée** de son cas, pour qu'il parte de ses propres données dans les caches quel
  que soit le cas d'avant. Statistique : médiane, quartiles et écart interquartile de tous
  les échantillons ; jamais le meilleur essai. Les échantillons bruts sont dans le JSON.
- **Règle « dans le bruit »** (DEC-103, `docs/regles/05-criteres-chiffres.md`, règle 9) :
  celle de `bench/shared`, la seule (`bench_runner::noise_gap`, entre deux médianes) : un
  écart entre deux médianes ne se lit que s'il dépasse deux fois le plus grand des deux écarts
  interquartiles ; sinon le résultat dit `in the noise`, et le design applique sa règle de
  repli. Le banc ne donne pas de pas d'horloge : chaque échantillon chronomètre une durée
  bien au-dessus du pas, puis se divise par le nombre d'éléments : il ne tombe pas en pas
  entiers, et le cas « sous la résolution de l'horloge » ne se présente pas. Le texte de la
  règle (`result.noise_rule`) et le seuil publié (`noise_threshold`) viennent de `bench/shared`
  (`noise_rule_text`, `noise_threshold`) : depuis le lot de nettoyage du 2026-11-19, le texte
  écrit est « DEC-103, the noise rule of bench_runner between two medians (noise_gap), no step
  of the clock given: a gap is read only past 2 times the larger interquartile range of the two;
  otherwise: in the noise » (avant : « the rule of bench_runner (noise_gap, between two medians,
  no clock step given): … ») ; le seuil est le même nombre, aucun verdict ne change. Le banc
  calcule, pour chaque question, les comparaisons qu'elle lit (champ `result.comparisons`),
  **toujours entre cas de la même boucle et de la même précision** : Q-M1 chaque forme glam
  face à chaque forme de Trillion3D ; Q-M3 `wide` face à glam ; `DEC-123`, en M4-rotate
  seulement, chaque forme `wide` face à la méthode de Trillion3D ; Q-M4 `ultraviolet` face à
  `wide` ; Q-M5 un même cas glam avec et sans SIMD ; Q-M6 un même cas `f32` à `apple-m2` et
  `apple-m1`. Il donne les médianes, leur rapport et le verdict de bruit ; il n'applique pas
  les règles de décision : c'est le design qui les lit. Elles n'ont plus de seuil relatif :
  celui de 1,5 fois est tombé avec DEC-123, celui de 10 % de Q-M4 avec DEC-130 (demande,
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; la plus rapide au-delà du bruit est prise, quelle que soit la taille du gain.
- **Cadre de mesure : diffère de la demande.** La demande nomme `criterion` 0.8.2 ou `divan`
  0.1.21. Le banc a son propre chronométrage : `calibrate` et `measure` dans
  `kernels/src/main.rs`, les statistiques par `summarise` dans `src/main.rs`, sur le quantile
  commun des bancs (`bench_runner::quantile`).

  *Pourquoi.* Le protocole demande trois choses qu'aucun des deux n'offre :
  - les cas d'une même boucle **alternés échantillon par échantillon**, dans un ordre
    mélangé à chaque tour, chaque échantillon précédé d'une passe non chronométrée.
    `criterion` et `divan` mesurent un banc après l'autre : une dérive de la machine
    tomberait sur une seule candidate ;
  - les échantillons d'une variante **répartis sur plusieurs processus alternés** (A, B, C
    puis B, C, A), avec des statistiques sur leur ensemble. Ni l'un ni l'autre ne fusionne
    des échantillons venus de plusieurs processus ;
  - le **contrôle des sorties** (valeurs fausses par construction, puis recalcul) et
    l'exactitude, dans le même JSON, sur les mêmes tampons que les temps.

  Le comptage des allocations de `divan` sert la partie B de `prep-memoire`, pas ce banc.

  *Ce que l'outil maison garantit à la place :*
  - une horloge monotone (`std::time::Instant`) ;
  - un échauffement par cas et par taille ;
  - un nombre de passes calibré pour qu'un échantillon dure au moins
    `T3DD_PREP_MATHS_SAMPLE_MS` ;
  - une barrière `black_box` par passe ;
  - la médiane, les quartiles et l'écart interquartile de tous les échantillons, au moins
    10 pour une mesure, jamais le meilleur ;
  - les échantillons bruts publiés ;
  - le calcul des quantiles testé dans `bench/shared` (`quantiles_are_interpolated_between_ranks`,
    `an_empty_series_has_no_quantile_and_no_mean`).

  *Ce qu'il ne donne pas :* l'analyse de `criterion` (intervalles de confiance par
  rééchantillonnage, repérage des valeurs aberrantes). La règle de bruit de la demande en
  tient lieu.

### Validité de la mesure

- **Aucune allocation ni génération dans la région chronométrée.** Les entrées et le tampon
  de sortie d'un cas sont alloués et remplis à sa construction ; une passe ne fait
  qu'écrire `sortie[i] = f(entrée[i])` dans ce tampon (ou appeler la fonction de lot de la
  candidate sur des tampons déjà alloués). Les vecteurs constants d'une boucle par
  structure de tableaux sont construits avant elle (constantes `HALF_X4`, `ZERO_X4`,
  `RAY_LIMIT_X4`, plans et matrices répliqués, le `2` de la rotation, à la construction du
  cas).
- **Rien d'éliminé par le compilateur, sans fausser la boucle.** La barrière
  (`std::hint::black_box`) est posée une fois par passe, pas par élément : les entrées sont
  relues à travers elle au début de la passe, le tampon de sortie lui est passé à la fin.
  Aucune passe ne peut être fusionnée avec une autre ni supprimée, et la boucle sur les
  éléments reste libre d'être compilée comme dans une application.
- **Chaque boucle fait le travail annoncé : un contrôle hors de la région chronométrée.**
  Le tampon de sortie est d'abord rempli de valeurs fausses **par construction** : chaque
  nombre est un NaN (ou 0 là où le résultat attendu est NaN), chaque décision est
  l'inverse de la décision attendue ; pour une fonction de lot, des NaN, comparés à un
  attendu qui part de zéro. Après les passes chronométrées, chaque sortie doit être
  identique au bit près à `f` recalculée sur son entrée. Une sortie qu'aucune passe n'a
  écrite échoue donc toujours (`check_failed` dans le JSON, et le programme sort en
  erreur) ; des tests le vérifient, pour une boucle qui n'écrit rien et pour une qui n'écrit
  qu'une partie. L'exactitude face à une autre bibliothèque contrôle en plus que `f`
  calcule l'opération annoncée.

### Code généré

Vérifié le 2026-11-17, de nouveau après le troisième tour de relecture, sur un build
`release` à `apple-m2` gardant ses symboles (`--config profile.release.strip=false`), par
`objdump -d` des 60 fonctions `run` des boucles :

- M5, M6 et M7 `wide` (`f32x4` et `f32x8`), et les formes `f32` de Trillion3D écrites par
  le banc (M3, M5, M6) : **aucun appel** dans la boucle, ni direct, ni indirect, ni
  `memset_pattern16` (les vecteurs constants sont des constantes, les fermetures passées à
  `reference_cull_soa` sont des paramètres génériques intégrés) ;
- toutes les boucles : **aucun appel indirect** (`blr`) ;
- appels directs restants, tous vers une bibliothèque mesurée ou vers une fonction par
  élément : `multiply_matrix4_batch` et `box_transform_batch` (formes « par lot »),
  `trig::sin` de Trillion3D dans son slerp, l'arc cosinus et le sinus du système (`acos`,
  `sin`) dans le slerp `f64` de glam ; et, en M6 `f64` (glam et Trillion3D) et M10 `f64`
  (glam et Trillion3D), la
  fonction par élément elle-même, que le compilateur n'intègre pas dans la boucle malgré
  `#[inline(always)]` (Rust stable ne permet pas de l'imposer au point d'appel) : un appel
  direct par élément, **pour les deux candidates de la comparaison**, à égalité.

M4-rotate `wide` (`f32x4`, `f32x8`, `f64x2`, `f64x4`, DEC-123), vérifié le 2026-11-17 de la
même façon sur le code de ce lot (build à part, hors de `target/`) : **aucun appel** dans les
quatre fonctions `run`, ni direct ni indirect ; le `2` est chargé une fois avant la boucle ;
par paquet, 18 multiplications et 12 additions ou soustractions (le double pour les largeurs
de deux registres), sans multiplication-addition fusionnée : les opérations de la méthode,
ni plus ni moins.

## Accès à la bibliothèque de Trillion3D

Elle se lit, ne se modifie jamais, et son code n'entre pas dans le dépôt.

- `kernels/Cargo.toml` en dépend par le chemin `trillion3d-math`, un **lien** que la
  commande crée à chaque lancement vers `packages/math/rust` du dépôt de Trillion3D, et que
  `kernels/.gitignore` écarte de git. Aucun chemin de la machine n'est écrit dans un
  fichier suivi.
- Le dépôt est celui que nomme `T3DD_TRILLION3D_MOTOR` (pris tel quel puis rendu canonique :
  un chemin relatif ou un lien donnent le même dépôt depuis tous les dossiers ; un chemin
  qui n'est pas du texte, ou qui ne mène pas à la bibliothèque, est refusé) ; à défaut,
  `Trillion3D-Motor` à côté de la copie principale de ce dépôt, trouvée par `git rev-parse
  --git-common-dir` : ainsi le banc le trouve aussi depuis un arbre de travail de lot, rangé
  plus profond, ce qu'un chemin relatif écrit dans le manifeste ne permettrait pas.
- **Diffère de la demande : le commit.** La demande fixe le commit `4daee7ff4c` du dépôt
  de Trillion3D ; le banc lit le dépôt **à son `HEAD`**. Se placer sur un autre commit
  écrirait dans ce dépôt (un `checkout`, ou un arbre de travail de plus), et il ne
  s'écrit jamais. Le commit complet lu est écrit dans le résultat
  (`result.trillion3d.commit`) ; s'il n'est pas `4daee7ff4c`, le rapport le dit. À l'essai
  à blanc du 2026-11-17, c'était `4daee7ff4c15542f9ca551e409a1e1b7b178f0f3`, le commit
  demandé.
- **Diffère de la demande : où le dépôt est trouvé.** La demande prévoit le fichier local des
  chemins des bases d'étude (ignoré par git) ; le banc prend `T3DD_TRILLION3D_MOTOR`, ou
  à défaut le dépôt voisin de la copie principale. Un dépôt voisin absent est un échec
  (sortie 1) : il manque à la machine ; une variable qui nomme un mauvais dossier est un réglage
  à corriger (sortie 2). Deux raisons :
  - ce fichier est du texte écrit pour une personne, sans format qu'un programme puisse
    lire sans risque ;
  - ignoré par git, il n'existe pas dans un arbre de travail de lot (vérifié dans celui de
    ce lot).

  Une variable se règle comme tout autre réglage du banc et s'écrit dans le résultat
  (`environment`, `bench_settings.trillion3d_located_by`).
- `[workspace] exclude = ["trillion3d-math"]` : sans cela, une dépendance par chemin
  placée dans le dossier deviendrait membre du workspace du banc, et une commande Cargo
  lancée là (`cargo fmt --all`…) toucherait son code.
- **Le dépôt voisin n'est jamais écrit.** Toute commande git qui y est lancée passe par
  `git --no-optional-locks`, sans aucune des variables qui pointeraient git ailleurs : elle
  ne prend pas `index.lock` et ne réécrit pas l'index, et un `git add` ou un `git commit` du
  mainteneur au même instant n'est pas gêné.
- La commande relève le **commit complet** du dépôt au départ, refuse une mesure (sortie 3)
  quand le paquet de maths a des changements (un essai à blanc les liste dans
  `result.trillion3d.package_changes`), et vérifie après le build et après les mesures que
  **le paquet** est inchangé : l'arbre du paquet dans le commit relevé (`<commit>:packages/math/rust`)
  et ses fichiers suivis et non suivis (les fichiers ignorés exceptés). Elle ne compare pas
  le commit du dépôt entier, qui reçoit plusieurs commits par jour sans lien avec le paquet.
  Un écart, après le build ou après la mesure, arrête le lancement en échec. Le message
  donne alors les deux états, celui du départ et celui relu ; il est écrit dans le résultat
  mis de côté (`failed.json`). Un résultat écrit normalement est donc toujours celui d'un
  paquet resté tel que lu au départ.

### Licence

La licence que déclare `trillion3d-math` (`PolyForm-Noncommercial-1.0.0`) n'est pas dans la
liste blanche de `deny.toml`. C'est le code du mainteneur, lu par un banc exclu du
workspace, jamais dans le moteur ; sa mise à disposition du moteur se règle à la porte de
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Le contrôle des licences se fait avec le `deny.toml` de la racine, inchangé, et
une seule exclusion, nommée sur la ligne de commande (`cargo-deny` 0.21.0 l'offre :
`--exclude`, qui retire le paquet et ce qui n'est tiré que par lui, ici `libm`, sous
MIT) :

```
cargo deny --manifest-path bench/prep-maths/kernels/Cargo.toml --config deny.toml --locked \
  --exclude trillion3d-math check licenses bans sources
cargo deny --manifest-path bench/prep-maths/Cargo.toml --config deny.toml --locked check licenses bans sources
cargo deny --manifest-path bench/shared/Cargo.toml --config deny.toml --locked check licenses bans sources
```

Sans `--exclude`, le contrôle échoue sur `trillion3d-math` seulement. L'étape
`tools/check.sh bench` lance ces trois contrôles.

**Le trou que cela laisse, assumé.** `--exclude` retire aussi tout ce que seule
`trillion3d-math` tire, donc la licence de ces paquets n'est pas contrôlée. Aujourd'hui,
c'est `libm` seul, sous MIT, et le résultat l'écrit avec sa licence
(`result.resolved_versions`). Une dépendance que cette bibliothèque ajouterait passerait
sans contrôle. Elle n'entre que dans ce banc, jamais dans le moteur.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut, tous lus et vérifiés
avant le verrou et le premier build ; les variables `T3DD_*` posées sont écrites dans le
résultat (`environment`), les valeurs effectives aussi (`bench_settings`, `settings`) :

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MATHS_SIZES` | `16,1024,65536,1048576` | tailles, chacune multiple de 8 et au moins 16 |
| `T3DD_PREP_MATHS_SAMPLES` | `21` | échantillons par cas et par taille, sur tous les lancements d'une variante ; au moins 10 hors essai |
| `T3DD_PREP_MATHS_RUNS` | `3` | lancements de chaque variante, alternés ; au plus les échantillons |
| `T3DD_PREP_MATHS_SAMPLE_MS` | `20` | durée minimale d'un échantillon, en ms ; au moins 1 |
| `T3DD_PREP_MATHS_WARMUP_MS` | `300` | échauffement de chaque cas et taille dans chaque lancement, en ms ; au moins 1 |
| `T3DD_PREP_MATHS_SEED` | `20261117` | graine des données et de l'ordre des échantillons |
| `T3DD_PREP_MATHS_VARIANTS` | les trois | variantes à construire et à lancer ; toutes les boucles dans une partie des variantes s'écrivent par défaut dans `prep-maths-partial.json` |
| `T3DD_PREP_MATHS_LOOPS` | les douze | boucles à mesurer, par nom (`M1`, `M4-rotate`…), séparées par des virgules, dans l'ordre de la demande quel que soit l'ordre donné ; un nom inconnu est refusé. Une partie des boucles écrit par défaut dans son propre fichier, jamais dans `prep-maths.json` : `prep-maths-rotation.json` pour `M4-rotate` seule, `prep-maths-partial.json` pour toute autre partie |
| `T3DD_TRILLION3D_MOTOR` | `Trillion3D-Motor` à côté de la copie principale | dépôt de Trillion3D |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

La commande compile et tourne **sous macOS seulement**. Sous Windows, elle ne compile pas
(le lien vers la bibliothèque est un lien symbolique Unix, `std::os::unix::fs::symlink`).
Sous Linux, elle compilerait, mais ses relevés (`pmset`, `notifyutil`, `sysctl -n
vm.loadavg`) n'y existent pas.

Options de la commande : `--trial` (essai à blanc, voir `bench/shared/README.md` ; sans
`--output`, il écrit `trial.json` dans le dossier brut de son lancement) et
`--output <fichier>`.

## La rotation d'une série par `wide`, mesurée seule (DEC-123)

DEC-123 ajoute à M4-rotate une forme par structure de tableaux avec `wide`, et demande de la
mesurer seule, sans reprendre les onze autres boucles.

**Ce qui s'ajoute.** Quatre cas de M4-rotate, `wide`, écrits par le banc
(`reference_rotate_soa`, 11 lignes) : `f32x4 SoA` et `f32x8 SoA` en `f32`, `f64x2 SoA` et
`f64x4 SoA` en `f64` (la demande ne fixe pas de largeur : les deux de chaque précision). Ils
font **la méthode de Trillion3D, opération pour opération et dans le même ordre** :
`t = (u × v)·2`, puis `(v + t·w) + u × t`. Un test
(`the_wide_rotations_are_the_method_of_trillion3d_bit_for_bit`) vérifie que leurs sorties
sont, au bit près, celles de la méthode élément par élément (écrite en `f32`, offerte en
`f64`) : seule la disposition change, pas le calcul. Mêmes données que les autres formes de
M4-rotate (en `f64`, le quaternion renormalisé, comme glam et Trillion3D) ; les quaternions
et les vecteurs en deux tableaux, sans bourrage (28 octets lus par élément en `f32`, comme
Trillion3D ; glam en lit 32) ; même contrôle de sortie, même exactitude (face à Trillion3D
`f64`, et face à glam de même précision, comme toute forme SoA) ; mêmes tailles ; les cas de
M4-rotate alternés échantillon par échantillon, dans un ordre mélangé à chaque tour.

**Ce qui se compare.** Pour chaque forme `wide` et chaque taille : face à la méthode de
Trillion3D (`"question": "DEC-123"`, la plus rapide des formes admises) et face à glam
(`Q-M3`), avec la règle du bruit du banc ; `ultraviolet`, mesuré aussi pour information,
face à `wide` (`Q-M4`). Le banc ne tranche pas : la plus rapide hors du bruit est retenue par
le design (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/007-core-t3dd-math-ce-dont-le-moteur-a-b.md` §3.11.3).

**La commande.** Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_PREP_MATHS_LOOPS=M4-rotate T3DD_PREP_MATHS_VARIANTS=apple-m2 \
  cargo run --locked --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --
```

Sur une machine qui travaille à côté (DEC-103), ajouter devant
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` (voir la section suivante).
Le résultat va dans `bench/resultats/P1/prep-maths-rotation.json` (le fichier par défaut
de `M4-rotate` seule) ; `prep-maths.json` n'est pas touché. Seule la variante `apple-m2`
est construite et lancée : les comparaisons lues sont toutes dans la même variante. Les
autres réglages gardent leurs défauts (quatre tailles, 21 échantillons sur 3 lancements,
20 ms, 300 ms d'échauffement, graine `20261117`).

**Durée, estimée sur la mesure complète.** Par lancement, 9 cas chronométrés (glam,
Trillion3D, `ultraviolet` et les deux `wide` en `f32` ; glam, Trillion3D et les deux `wide`
en `f64`) à quatre tailles, soit 36 couples cas-taille, donc 108 couples sur les trois
lancements. La mesure complète a pris 802,8 s pour 1 380 couples (115 cas à quatre tailles,
trois tours), soit environ 0,58 s par couple, génération des données et exactitude
comprises : **environ 1 minute** (63 s) pour les 108 couples, estimée, et plutôt moins,
puisque la rotation seule ne génère que 1,1 million de quaternions par lancement. Avant : un
seul build (20 s à 1 min), 60 s de pause et l'attente réglée (0 avec
`T3DD_BENCH_WAIT_LIMIT_SECONDS=0`). **Au total, environ 2,5 à 3 minutes**, plus l'attente.
Mesurée ensuite, sur `7cc865a` : 54,1 s de mesure (`seconds.run`) et 72,3 s de build, de
pause et d'attente (`seconds.build_cooldown_and_wait`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Les bancs préparatoires de P1 se mesurent même si d'autres sessions compilent sur la
machine. Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --
```

- `T3DD_BENCH_ALLOW_COMPILERS=1` lève le refus qu'un compilateur ou Cargo tourne ; un autre
  banc, l'outil de temps de build (`xtask`) ou un programme de boucles
  (`prep-maths-kernels`, laissé par un lancement interrompu) fait toujours refuser : un
  seul banc à la fois.
- `T3DD_BENCH_WAIT_LIMIT_SECONDS=0` part sans attendre une charge sous la limite ; la pause
  après les builds (`T3DD_BENCH_COOLDOWN_SECONDS`, 60 s) reste, pour que la puce refroidisse
  après trois builds en LTO complète.
- Le résultat le dit en tête : `"machine_at_rest": false` et la raison
  (`not_at_rest_because` : charge au départ au-dessus de la limite, compilateurs vus avant ou
  après, charge après la mesure, pression thermique au-dessus de
  `T3DD_BENCH_THERMAL_PRESSURE_LIMIT`, 0 par défaut, ou illisible, avant ou après) ; il porte la charge avant et après (par `ps`, et les
  moyennes sur 1, 5 et 15 minutes de `vm.loadavg`), le niveau de pression thermique
  (`notifyutil`), les programmes les plus actifs, les compilateurs vus, et les mêmes
  relevés après chaque lancement d'une variante (`result.runs`) ; une ligne d'avertissement
  le répète à la fin sur la sortie d'erreur. Le rapport le reprend : la machine n'était pas
  au repos, et de combien.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_element.median`, `q1`, `q3`, `iqr` | ns | médiane, premier et troisième quartiles (interpolés entre les rangs voisins), écart interquartile de tous les échantillons d'un cas à une taille, tous lancements ; un échantillon = durée de ses passes ÷ (passes × N) |
| `samples_ns_per_element` | ns | chaque échantillon, lancement après lancement |
| `passes_per_sample`, `samples_per_run` | nombre | par lancement |
| `bytes_read_per_pass`, `bytes_written_per_pass` | octets | entrées lues et sorties écrites par une passe |
| `padding_bytes_per_pass` | octets | bourrage des entrées lu par une passe : 0 pour chaque cas, vérifié par un test |
| `identical_share` | part | éléments dont toutes les composantes sont identiques au bit près à la référence |
| `max_ulp` | ULP | plus grand écart en unités de dernière position entre une composante et sa référence (dans la précision indiquée) |
| `max_relative_error` | sans unité | plus grande erreur relative d'un élément (voir « Exactitude ») ; `null` si une sortie est NaN |
| `agreeing_share` | part | décisions identiques à la référence (M6, M7) |
| `comparisons[].ratio_b_over_a`, `verdict` | — | rapport des médianes ; `a faster`, `b faster` ou `in the noise` selon la règle de bruit |

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-maths.json` (ou, pour une partie des boucles, le
fichier de cette partie, au même format, voir `T3DD_PREP_MATHS_LOOPS` : les boucles
mesurées y sont écrites, `bench_settings.loops` et `params.loops` de chaque variante, et
la table de couverture ne porte que sur elles) :

- l'enveloppe de `bench/shared/` : banc, essai ou non, machine au repos ou non et pourquoi,
  date, commit (lu au départ, relu à la fin), changements de l'arbre au départ et à la fin,
  commande (rejouable depuis la racine), réglages `T3DD_*` posés, machine et OS, réglages,
  programmes mesurés, attente faite, conditions avant et après, compilateurs vus avant et
  après, durées ;
- `result.trillion3d` : dépôt, paquet, comment il a été trouvé, commit, arbre du paquet,
  changements du paquet au départ (un écart ensuite arrête le lancement, voir plus haut) ;
- `result.toolchain`, `result.resolved_versions` (nom, version, licence des candidates) ;
- `result.protocol` (les bornes des tirages, voir « Données ») ;
- `result.coverage` (la table ci-dessus), `result.noise_rule`, `result.runs` (ordre des
  lancements et conditions après chacun), `result.comparisons` ;
- `result.variants[]` : nom, niveau, options, la commande de build telle qu'elle se rejoue
  depuis la racine, puis le résultat des boucles : extensions de CPU compilées, paramètres
  du premier lancement, et pour chaque cas son identifiant (`boucle/type/candidate/forme`),
  sa disposition, comment la candidate l'offre, ses mesures par taille, son exactitude, ses
  contrôles échoués.

Les chemins sous le dossier personnel y sont écrits `<home>` et le nom d'utilisateur
`<user>`.

## Seuils

Aucun seuil de critère. Les règles de décision sont celles de la demande et du design
(`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, Q-M1 à Q-M6) ; le banc donne les chiffres et le verdict de bruit, il ne
tranche pas.

## Durée

**Mesurée** (commit `0d8b7af`, le 2026-11-17, `bench/resultats/P1/prep-maths.json`, champs
`seconds`) : 802,8 s pour la mesure (`run`, environ 13,4 min, génération des données et
exactitude comprises) et 93,8 s pour les builds, la pause et l'attente
(`build_cooldown_and_wait`). Cette mesure a porté sur 59 cas pour `apple-m2` (sans les
formes `wide` de M4-rotate), 24 pour `apple-m2-glam-scalar` et 32 pour `apple-m1`, soit 460
couples cas-taille par tour. **Estimée** pour les 63 cas d'aujourd'hui (484 couples par
tour) : à environ 0,58 s par couple et par tour, environ 845 s, soit 14,1 minutes de
mesure. L'ancienne estimation, de 17 à 22 minutes, était trop haute.

Le décompte, par lancement : 63 cas chronométrés pour
`apple-m2`, 24 pour `apple-m2-glam-scalar`, 34 pour `apple-m1` (59 et 32 comptés dans l'essai
à blanc, plus les quatre formes `wide` de M4-rotate ajoutées par DEC-123, dont deux en `f32`),
à quatre tailles, soit 484 couples cas-taille par tour des trois variantes. Chaque
couple prend environ 0,3 s d'échauffement et 7 échantillons d'au moins 20 ms précédés d'une
passe non chronométrée (davantage quand une passe est longue, à N = 1 048 576). Trois
tours.

**Génération des données**, refaite dans chacun des neuf lancements (un processus
chacun). **Estimation, non mesurée à part** (elle est comprise dans les 802,8 s) : environ
17,5 s par lancement pour les quatre tailles, dont 16,5 s à N = 1 048 576, soit environ 2,6 minutes sur les neuf lancements. Ce chiffre
vient d'une seule lecture, le 2026-11-17, sur une machine occupée par d'autres
compilations, par un test temporaire qui n'est pas dans le dépôt (la construction de
toutes les boucles à chaque taille, en `release`). Il n'a ni commande ni commit qui le
rejouent : les champs `seconds` ne séparent pas cette part du reste.

Presque tout ce temps va aux quaternions : environ 10 millions par lancement à la plus
grande taille (M2, M3, M4, M5, M10, M11). Ce nombre est un compte des tirages du code. Le
coût de chacun, environ 1,5 µs du fait du tri par rejet, vient de la même lecture.

Générer une seule fois, à la plus grande taille, et prendre le début pour les petites
n'est pas fait. Les données d'une taille sont bien le début de celles d'une plus grande
(vérifié dans chaque boucle), mais d'après la même estimation, cela n'économiserait
qu'environ 1 s par lancement : la part des trois petites tailles.

S'y ajoutent l'exactitude, au premier lancement de chaque variante, et, avant tout cela,
1 à 3 minutes de builds, 60 s de pause et l'attente réglée. La durée réelle de ces builds,
de la pause et de l'attente est `build_cooldown_and_wait` (voir plus haut).

## Pièges connus

- La machine qui travaille à côté (DEC-103) : la dispersion le montre, et un écart dans le
  bruit ne tranche rien ; voir « Un seul thread, sur un cœur performance » pour ce que la
  charge peut faire à un échantillon.
- La limitation thermique : la mesure dure un quart d'heure sur un seul cœur ; la pression
  thermique est relevée avant, entre les lancements et après, et l'alternance des cas et
  des variantes répartit une dérive sur toutes les candidates.
- N = 16 mesure surtout le coût d'appel et de boucle : la barrière par passe et la passe
  non chronométrée y pèsent davantage, également pour toutes les candidates.
- Les formes SoA traitent 4 ou 8 éléments par itération, ce qui n'a de sens qu'à N
  multiple de 8 : la commande refuse une autre taille.
- Les mesures partielles : deux mesures partielles successives hors M4-rotate visent le même
  `prep-maths-partial.json` (la seconde est refusée : passer `--output`) ; un `--output` vers
  `prep-maths.json` avec une partie des boucles est refusé : c'est le nom du résultat complet.

## Essai à blanc

Le 2026-11-17, sur la machine de mesure, sur le code de ce lot avant son commit (après
les corrections du troisième tour de relecture), avec `T3DD_PREP_MATHS_SIZES=16,1024`, 3
échantillons répartis sur 3 lancements par variante, 1 ms par échantillon, 2 ms
d'échauffement, sortie hors de `bench/resultats/`. Il a montré que les trois variantes se
construisent avec le profil redit, ont le niveau demandé, sans assertion de débogage, et
tournent à tour de rôle ; que chaque boucle de chaque candidate passe son contrôle de
résultat, sans bourrage ; qu'aucune mesure d'exactitude n'est en erreur, et qu'en M4-rotate
`f64` glam et Trillion3D s'accordent à 9e-16 près en relatif ; que la table de couverture
et les comparaisons sortent (Q-M6 en `f32` seulement) ; et que le JSON a tous ses champs.
Lors du tour précédent, un essai sans `--output` avait écrit `trial.json` dans le dossier
brut de son lancement, et un autre, lancé pendant qu'un programme nommé
`prep-maths-kernels` tournait, avait été refusé (sortie 3). Les deux verrous sont rendus à
la fin. La machine n'était pas au repos (des compilateurs tournaient) : aucun de ses
chiffres n'est une mesure, aucun
n'est publié.

Le 2026-11-17, sur la machine de mesure, sur le code du lot de la rotation par `wide`
(DEC-123) avant son commit, avec `T3DD_PREP_MATHS_LOOPS=M4-rotate`,
`T3DD_PREP_MATHS_VARIANTS=apple-m2`, `T3DD_PREP_MATHS_SIZES=16,1024`, 3 échantillons sur
3 lancements, 1 ms par échantillon, 2 ms d'échauffement, sortie dans le dossier brut. Il a
montré que seule M4-rotate est construite et mesurée (`loops` dans le résultat) ; que les
neuf cas passent leur contrôle de résultat, sans bourrage ; que les quatre formes `wide` ont
leurs deux mesures d'exactitude sans erreur, celles en `f64` identiques au bit près à
Trillion3D, celles en `f32` avec la même part identique à la référence que la méthode de
Trillion3D écrite en `f32` ; que les comparaisons `DEC-123`, `Q-M3` et `Q-M4` sortent ; et
que le résultat est écrit dans le dossier brut, `prep-maths.json` intact. Les compilations
d'autres sessions tournaient (charge d'environ 1 100 %) : aucun de ses chiffres n'est une
mesure, aucun n'est publié.
