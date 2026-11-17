# Banc — prep-maths

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/design/core.md` le 2026-11-17. Il compare les
bibliothèques qui peuvent se trouver sous `t3dd_math` ; il ne contient aucune logique du
moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-M1 à Q-M6 de `core.md` (`[à mesurer : banc préparatoire prep-maths]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --` |
| **Sortie** | `bench/resultats/P1/prep-maths.json` ; sorties brutes (logs des builds, un JSON par build) dans `bench/resultats/brut/prep-maths/<date>/`, ignoré par git |
| **Durée** | estimée, pas encore mesurée : 1 à 3 min de builds (trois builds `release` à LTO complète), jusqu'à 10 min d'attente d'une machine calme, puis 10 à 15 min de mesure (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078).

## Ce que le banc mesure

Pour onze boucles de maths (M1 à M11), le temps par élément de chaque candidate, en
`f32` et en `f64`, à quatre tailles de données, et l'exactitude de ses résultats face à
ceux de la bibliothèque de Trillion3D (le moteur web).

Il ne mesure pas : le coût d'une boucle dans le moteur (aucun code du moteur n'existe), le
parallélisme (un seul thread), le temps de compilation des candidates, ni une autre
machine que la machine de référence.

### Candidates

| Candidate | Version résolue | Options | Licence |
|-----------|-----------------|---------|---------|
| `glam` | 0.34.3 | `default-features = false`, `features = ["std", "f64"]` | MIT OR Apache-2.0 |
| `glam`, sans SIMD | 0.34.3 | idem + `scalar-math`, dans un build à part (feature `glam-scalar` du banc) | idem |
| `trillion3d-math` | 0.1.0, du dépôt `Trillion3D-Motor` ; le commit est relevé dans le résultat | aucune feature ; `libm` 0.2.16, la version du `Cargo.lock` de son dépôt | PolyForm-Noncommercial-1.0.0 (voir « Licence ») |
| `wide` | 1.7.1 | `default-features = false`, `features = ["std"]` | Zlib OR Apache-2.0 OR MIT |
| `ultraviolet` | 0.10.0 | `features = ["f64"]` ; tire `wide` 0.7.33 (doublon signalé par `cargo deny`, avec `safe_arch`, que seule la cible x86 compile) | MIT OR Apache-2.0 OR Zlib |

Les versions sont celles de la demande, toutes résolues et compilées avec la toolchain
1.99.1 ; elles sont épinglées (`=`) dans `kernels/Cargo.toml` et figées par
`kernels/Cargo.lock`.

## Charge

Chaque boucle traite **N éléments**, N ∈ {16, 1 024, 65 536, 1 048 576} : 16 pour le coût
d'appel, 1 024 dans le cache L1 de données d'un cœur performance (128 Kio), 65 536 dans le
L2 (16 Mio), 1 048 576 au-delà. Un élément est un point, une paire de matrices, une boîte,
un test rayon-boîte… selon la boucle ; la métrique est en nanosecondes par élément.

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
`wide` et `ultraviolet`), préparée hors de la mesure.

Toute entrée, sauf les positions de M9, est un nombre qu'un `f32` représente exactement :
les formes `f32` et `f64` d'une boucle lisent les mêmes valeurs, et un écart entre elles
ne vient que du calcul.

| Donnée | Tirage |
|--------|--------|
| point, vecteur | cube [-100, 100]³ (vecteur : longueur ≥ 0,001) |
| quaternion | uniforme sur la sphère unité, arrondi en `f32` (unitaire à la précision d'un `f32`) |
| matrice affine | composée en `f64` depuis une translation dans [-100, 100]³, un quaternion unité et une échelle dans [0,5 ; 2]³, puis arrondie en `f32` : bien conditionnée |
| boîte | centre dans [-100, 100]³, demi-côtés dans [0,1 ; 10] |
| rayon (M6) | origine dans [-100, 100]³, direction unitaire dont aucune composante n'est sous 0,05 (l'inverse reste fini pour toutes les candidates) ; longueur 1 000. Chacune de ses quatre boîtes est posée sur le rayon (touchée) ou à côté (manquée), une chance sur deux : 51 % de touchées à l'essai à blanc |
| frustum (M7) | perspective vers `-z` depuis l'origine, angle droit en largeur et en hauteur, de 1 à 150 ; sphères de centre dans [-100, 100]² × [-160, 10], rayon dans [0,5 ; 5] : 53 % de visibles à l'essai à blanc |
| monde (M9) | caméra à au plus 10 000 km de l'origine, positions à moins de 5 km d'elle, en `f64` pleine précision |
| `t` d'interpolation | [0, 1] |

## Ce que fait chaque candidate, boucle par boucle

La table de couverture (DEC-102) est aussi dans le JSON, champ `result.coverage`. « Offerte » :
la bibliothèque a l'opération, appelée une fois par élément. « Écrite, n l. » : le banc
écrit la boucle la plus courte avec les opérations de la bibliothèque ; n est le nombre
de lignes du corps de la fonction par élément, fonctions d'aide comprises, telles que
rustfmt les écrit (largeur 100). « Absente » : la case est retirée, sans maths écrites par
le banc pour la combler.

| Boucle | Type | glam | trillion3d-math | wide | ultraviolet |
|--------|------|------|-----------------|------|-------------|
| M1 | f32 | offerte : `Affine3A::transform_point3a`, `Mat4::transform_point3` | offerte : `transform_point_f32` (matrice `f64`, calcul en `f64`) | écrite, 3 l. : `f32x4`, `f32x8` | écrite, 2 l. : `Mat3x8 * Vec3x8 + Vec3x8` |
| M1 | f64 | offerte : `DAffine3::transform_point3` | offerte : `transform_point` | écrite, 3 l. : `f64x2`, `f64x4` | absente, non demandée |
| M2 | f32 | offerte : `Mat4 * Mat4`, `Affine3A * Affine3A` | offerte : `multiply_matrix4::<f32>` | absente, non demandée | absente, non demandée |
| M2 | f64 | offerte : `DMat4 * DMat4` | offerte : `multiply_matrix4_batch` | absente, non demandée | absente, non demandée |
| M3 | f32 | offerte : `Affine3A::from_scale_rotation_translation` | absente : `f64` seulement | absente, non demandée | absente, non demandée |
| M3 | f64 | offerte : `DAffine3::from_scale_rotation_translation` | offerte : `compose_trs` | absente, non demandée | absente, non demandée |
| M4-rotate | f32 | offerte : `Quat * Vec3A` | absente : `f64` seulement | absente, non demandée | offerte : `Rotor3x8 * Vec3x8` (pour information) |
| M4-rotate | f64 | offerte : `DQuat * DVec3` | offerte : `quaternion::rotate` | absente, non demandée | absente, non demandée |
| M4-slerp | f32 | offerte : `Quat::slerp` | absente : `f64` seulement | absente, non demandée | absente, non demandée |
| M4-slerp | f64 | offerte : `DQuat::slerp` | écrite, 6 l. : `slerp_arc`, `slerp_weights`, `vecn::weighted_sum`, `quaternion::normalize`, comme l'échantillonneur d'animation du moteur web | absente, non demandée | absente, non demandée |
| M5 | f32 | écrite, 5 l. : centre et demi-étendue, `Mat3A::abs` | absente : `f64` seulement | écrite, 12 l. (8 instructions) : `f32x4`, quatre boîtes | absente, non demandée |
| M5 | f64 | écrite, 5 l. : idem avec `DMat3::abs` | offerte : `box_transform_batch` | absente, non demandée | absente, non demandée |
| M6 | f32 | écrite, 5 l. : `Vec3A` | absente : `f64` seulement | écrite, 8 l. : `f32x4`, quatre boîtes par rayon | absente, non demandée |
| M6 | f64 | écrite, 5 l. : `DVec3` | offerte : `ray_box::ray_aabb` | absente, non demandée | absente, non demandée |
| M7 | f32 | écrite, 4 l. : `Vec4::dot` | écrite, 3 l. : `vecn::dot` | écrite, 6 l. : `f32x4`, `f32x8` | écrite, 6 l. : `Vec3x8::dot` |
| M8 | f32 | offerte : `Vec3A::normalize` | absente : offre `normalize_finite_f32` (un `Option`), non demandée | écrite, 2 l. : `f32x4` | absente, non demandée |
| M8 | f64 | offerte : `DVec3::normalize` | offerte : `vec3::normalize` | écrite, 2 l. : `f64x2` | absente, non demandée |
| M9 | f64 → f32 | offerte : `(DVec3 - DVec3).as_vec3()` | écrite, 1 l. : `vecn::sub`, puis chaque axe en `f32` | écrite, 3 l. : `f64x4`, puis chaque voie en `f32` (`wide` 1.7.1 n'a pas de conversion `f64x4` → `f32x4`) | absente, non demandée |
| M10 | f32 | écrite, 5 l. : `Vec3A::lerp`, `Quat::slerp`, `Affine3A::from_scale_rotation_translation` | absente : `f64` seulement | absente, non demandée | absente, non demandée |
| M10 | f64 | écrite, 5 l. : `DVec3::lerp`, `DQuat::slerp`, `DAffine3::from_…` | écrite, 12 l. : `vecn::lerp`, le slerp de M4-slerp (6 l.), `compose_trs` | absente, non demandée | absente, non demandée |
| M11 | f32 | offerte : `Affine3A::inverse` | **absente : pas d'inverse** ; `matrix::linear` offre déterminants, cofacteur et `decompose_trs` | absente, non demandée | absente, non demandée |
| M11 | f64 | offerte : `DAffine3::inverse` | **absente**, idem | absente, non demandée | absente, non demandée |

`wide` n'offre que des voies SIMD (`f32x4`, `f64x4`…), sans type vecteur, matrice ni
quaternion : toute boucle y est à écrire. Ce que `ultraviolet` offre au-delà des cases
demandées n'a pas été vérifié.

Écarts au plafond de dix lignes de la demande : M5 `wide` (12 lignes formatées, 8
instructions) et M10 Trillion3D (12 lignes, dont les 6 du slerp de M4 ; quatre appels de la
bibliothèque mis bout à bout). Ce ne sont pas des maths écrites par le banc : la case est
gardée ; la relecture peut demander son retrait.

## Exactitude

Mesurée sur les sorties de la plus grande taille, hors de toute mesure de temps, et écrite
dans le même JSON (champ `exactness` de chaque cas) :

- une forme `f64` face à la même boucle de Trillion3D en `f64` : part des éléments
  identiques au bit près, écart maximal en ULP, erreur relative maximale d'un élément ;
- une forme `f32` (glam, Trillion3D en `f32`, `wide`, `ultraviolet`) face au résultat `f64`
  de Trillion3D arrondi en `f32` (face à glam `f64` pour M11, où Trillion3D n'a rien) :
  part identique au bit près, erreur relative maximale d'un élément ;
- M9 (`f64` → `f32`) : face à Trillion3D, au bit près, en ULP de `f32` ;
- M6 et M7, qui décident : part des décisions identiques à celles de Trillion3D en `f64`
  (pour M7, une forme `f64` de Trillion3D calculée pour cela seulement, jamais chronométrée) ;
- une forme SoA (`wide`, `ultraviolet`), en plus, face à la première forme glam de même
  précision, sa forme scalaire.

L'erreur relative d'un élément est son plus grand écart divisé par la plus grande valeur
absolue de l'élément de référence : une composante proche de zéro ne l'enfle pas, comme
elle enfle un écart en ULP. Les sorties de 4×4 sont comparées sur leurs 12 nombres utiles
(trois lignes des quatre colonnes) : la quatrième ligne d'une matrice affine n'existe pas
dans les types affines de glam.

## Protocole

- **Où vit le banc.** Trois projets Cargo autonomes, chacun avec sa table `[workspace]` :
  hors du workspace du moteur, leurs dépendances n'entrent ni dans son `Cargo.lock` ni
  dans le contrôle de ses crates. Le `Cargo.toml` de la racine n'a rien à exclure : Cargo
  s'arrête au premier `[workspace]` qu'il trouve en remontant.
  - `bench/prep-maths/` : la commande ; elle ne dépend que de `bench/shared/` et de
    `serde_json`.
  - `bench/prep-maths/kernels/` : les boucles et les candidates, construites une fois par
    variante.
  - `bench/shared/` : la partie « machine », commune aux bancs préparatoires (sa fiche).
  Chacun porte les lints du workspace (`unsafe_code = "forbid"`), et son `Cargo.lock` est
  committé.
- **Build.** Profil `release` du moteur, redéfini à l'identique dans `kernels/Cargo.toml`
  (les profils de la racine ne s'appliquent pas à un projet hors du workspace) : `opt-level
  = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`
  (T-BUILD-1). Sans instrumentation (DEC-094) : aucun client de profileur n'est une
  dépendance. La commande elle-même se construit en profil dev : elle ne mesure rien.
- **Trois variantes**, chacune dans son dossier de build
  (`target/bench/prep-maths-kernels/<variante>`), pour que l'une n'invalide pas l'autre et
  que les features ne s'unifient pas :

  | Variante | Niveau de CPU | Options | Cas chronométrés | Sert |
  |----------|---------------|---------|------------------|------|
  | `apple-m2` | `apple-m2` | — | tous | Q-M1 à Q-M4 |
  | `apple-m2-glam-scalar` | `apple-m2` | `glam/scalar-math` | glam | Q-M5 |
  | `apple-m1` | `apple-m1` (plancher) | — | `f32` | Q-M6 |

  Dans chaque variante, les cas non chronométrés sont quand même calculés une fois, pour
  l'exactitude : glam sans SIMD a ainsi la sienne. `T3DD_PREP_MATHS_VARIANTS` choisit les
  variantes (toutes par défaut).
- **Niveau de CPU.** Choisi comme `.cargo/config.toml` le dit : `--config
  'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=…"]'` et un dossier de build par
  niveau, jamais `RUSTFLAGS`. `.cargo/config.toml` et `rust-toolchain.toml` de la racine
  s'appliquent : Cargo et rustup les lisent depuis le dossier courant en remontant, et la
  commande lance chaque build depuis `kernels/`. **Vérifié par un essai** (`cargo build -v`
  de la variante `apple-m2`, le 2026-11-17) : chaque appel de `rustc` reçoit `-C
  target-cpu=apple-m1` (le fichier de la racine) puis `-C target-cpu=apple-m2` (`--config`),
  le dernier l'emporte ; `apple-m1` y figure deux fois depuis un arbre de travail rangé dans
  la copie principale du dépôt, dont Cargo lit aussi le fichier, identique. Le profil
  donne bien `-C lto=fat -C codegen-units=1 -C panic=abort -C opt-level=3`. Le programme
  écrit en outre dans le résultat les extensions du processeur pour lesquelles il a été
  compilé (`compiled.target_features`) : à l'essai à blanc, `bf16` et `i8mm`, propres au
  M2, sont présentes dans les variantes `apple-m2` et absentes de `apple-m1`.
- **Machine.** Secteur, mode haute performance, applications fermées, aucun autre banc ni
  compilateur ; Unreal fermé (le banc ne le vérifie pas). La partie « machine »
  (`bench/shared/`) tient le verrou, refuse de partir quand un compilateur ou Cargo tourne
  ou que l'arbre a des changements, construit, attend une machine calme, relève les
  conditions avant et après (alimentation, mode d'énergie, état thermique, charge, les
  programmes les plus actifs) et les range dans le même JSON.
- **Un seul thread, sur un cœur performance : non garanti.** Les boucles tournent sur le
  fil principal du programme, sans autre thread. La classe de qualité de service
  « interactive pour l'utilisateur » n'est pas demandée : il faut pour cela un appel au
  système (`pthread_set_qos_class_self_np`), donc du code `unsafe` ou une dépendance de plus
  qui le cache, ce que la demande n'admet pas pour ce banc. Le fil garde la classe par
  défaut d'un programme lancé du terminal ; d'après la documentation d'Apple, seules les
  classes « utility » et « background » vont de préférence aux cœurs efficacité
  `[à vérifier]`. Ce que cela change : un échantillon passé sur un cœur efficacité serait
  nettement plus lent ; il élargirait l'écart interquartile sans déplacer la médiane, sauf
  s'il en touchait la moitié. La machine calme le rend improbable ; rien ne le prouve.
- **Échauffement.** Avant ses échantillons, chaque cas de chaque taille tourne par lots de
  passes doublés jusqu'à `T3DD_PREP_MATHS_WARMUP_MS` (300 ms par défaut ; jusqu'à deux fois
  plus quand une passe est longue) ; ce temps n'est pas compté et sert à fixer le nombre de
  passes d'un échantillon.
- **Échantillons.** `T3DD_PREP_MATHS_SAMPLES` (21 par défaut, au moins 10 pour une mesure)
  échantillons par cas et par taille, chacun d'au moins `T3DD_PREP_MATHS_SAMPLE_MS` (20 ms
  par défaut) ; un échantillon est le temps de ses passes divisé par le nombre d'éléments
  calculés. Les cas d'une même boucle sont mesurés **en alternance**, un échantillon de
  chacun par tour, l'ordre décalé à chaque tour : une dérive de la machine pèse sur toutes
  les candidates. Statistique : médiane, quartiles et écart interquartile ; jamais le
  meilleur essai. Les échantillons bruts sont dans le JSON.
- **Règle « dans le bruit »** (celle de la demande) : un écart entre deux médianes ne se lit
  que s'il dépasse deux fois le plus grand des deux écarts interquartiles ; sinon le
  résultat dit `in the noise`. Le banc calcule, pour chaque question, les comparaisons
  qu'elle lit (champ `result.comparisons`) : Q-M1 chaque forme glam face à chaque forme de
  Trillion3D de la même boucle ; Q-M3 `wide` face à glam, même précision ; Q-M4
  `ultraviolet` face à `wide` ; Q-M5 un même cas glam avec et sans SIMD ; Q-M6 un même cas
  `f32` à `apple-m2` et `apple-m1`. Il donne les médianes, leur rapport et le verdict de
  bruit ; il n'applique pas les seuils de décision (10 %, 1,5 fois) : c'est le design qui
  les lit.

### Validité de la mesure

- **Aucune allocation ni génération dans la région chronométrée.** Les entrées et le tampon
  de sortie d'un cas sont alloués et remplis à sa construction ; une passe ne fait
  qu'écrire `sortie[i] = f(entrée[i])` dans ce tampon (ou appeler la fonction de lot de la
  candidate sur des tampons déjà alloués : `multiply_matrix4_batch`,
  `box_transform_batch`).
- **Rien d'éliminé par le compilateur, sans fausser la boucle.** La barrière
  (`std::hint::black_box`) est posée une fois par passe, pas par élément : les entrées sont
  relues à travers elle au début de la passe, le tampon de sortie lui est passé à la fin.
  Aucune passe ne peut être fusionnée avec une autre ni supprimée, et la boucle sur les
  éléments reste libre d'être compilée comme dans une application.
- **Chaque boucle fait le travail annoncé : un contrôle hors de la région chronométrée.**
  Le tampon de sortie est d'abord rempli avec des valeurs fausses à dessein (les sorties
  des entrées décalées d'un rang, ou des zéros pour une fonction de lot) ; après les
  passes chronométrées, il doit être identique au bit près à `f` recalculée sur chaque
  entrée. Une passe qui n'écrirait rien, ou pas tout, échoue (`check_failed` dans le JSON,
  et le programme sort en erreur). L'exactitude face à une autre bibliothèque contrôle en
  plus que `f` calcule bien l'opération annoncée : à l'essai à blanc, aucune forme ne
  s'écarte de sa référence au-delà de l'arrondi attendu.

## Accès à la bibliothèque de Trillion3D

Elle se lit, ne se modifie jamais, et son code n'entre pas dans le dépôt.

- `kernels/Cargo.toml` en dépend par le chemin `trillion3d-math`, un **lien** que la
  commande crée à chaque lancement vers `packages/math/rust` du dépôt de Trillion3D, et que
  `kernels/.gitignore` écarte de git. Aucun chemin de la machine n'est écrit dans un
  fichier suivi.
- Le dépôt est celui que nomme `T3DD_TRILLION3D_MOTOR` ; à défaut, `Trillion3D-Motor` à côté
  de la copie principale de ce dépôt, trouvée par `git rev-parse --git-common-dir` : ainsi
  le banc le trouve aussi depuis un arbre de travail de lot, rangé plus profond, ce qu'un
  chemin relatif écrit dans le manifeste ne permettrait pas.
- `[workspace] exclude = ["trillion3d-math"]` : sans cela, une dépendance par chemin
  placée dans le dossier deviendrait membre du workspace du banc, et une commande Cargo
  lancée là (`cargo fmt --all`…) toucherait son code.
- La commande relève le commit du dépôt, refuse une mesure quand le paquet a des
  changements (un essai à blanc les note seulement), et vérifie qu'il est inchangé
  (commit, fichiers suivis, non suivis **et ignorés**, donc aussi un dossier de build qui y
  apparaîtrait) après le build et après les mesures. Elle ne vérifie que le paquet de maths,
  pas tout le dépôt : d'autres travaux y sont en cours et le changent sans lien avec le banc.

### Licence

La licence que déclare `trillion3d-math` (`PolyForm-Noncommercial-1.0.0`) n'est pas dans la
liste blanche de `deny.toml`. C'est le code du mainteneur, lu par un banc exclu du
workspace, jamais dans le moteur ; sa mise à disposition du moteur se règle à la porte de
`core.md`. Le contrôle des licences se fait avec le `deny.toml` de la racine, inchangé, et
une seule exclusion, nommée sur la ligne de commande (`cargo-deny` 0.21.0 l'offre :
`--exclude`, qui retire le paquet et ce qui n'est tiré que par lui, ici `libm`, sous
MIT) :

```
cargo deny --manifest-path bench/prep-maths/kernels/Cargo.toml --config deny.toml --locked \
  --exclude trillion3d-math check licenses bans sources
cargo deny --manifest-path bench/prep-maths/Cargo.toml --config deny.toml --locked check licenses bans sources
cargo deny --manifest-path bench/shared/Cargo.toml --config deny.toml --locked check licenses bans sources
```

Sans `--exclude`, le contrôle échoue sur `trillion3d-math` seulement.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut ; ceux qui sont posés
sont écrits dans le résultat (`environment`) avec les valeurs effectives (`params`) :

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MATHS_SIZES` | `16,1024,65536,1048576` | tailles, chacune multiple de 8 et au moins 16 |
| `T3DD_PREP_MATHS_SAMPLES` | `21` | échantillons par cas et par taille ; au moins 10 hors essai |
| `T3DD_PREP_MATHS_SAMPLE_MS` | `20` | durée minimale d'un échantillon, en ms |
| `T3DD_PREP_MATHS_WARMUP_MS` | `300` | échauffement de chaque cas et taille, en ms |
| `T3DD_PREP_MATHS_SEED` | `20261117` | graine des données |
| `T3DD_PREP_MATHS_VARIANTS` | les trois | variantes à construire et à lancer |
| `T3DD_TRILLION3D_MOTOR` | `Trillion3D-Motor` à côté de la copie principale | dépôt de Trillion3D |
| `T3DD_BENCH_LOAD_LIMIT_PERCENT`, `T3DD_BENCH_WAIT_LIMIT_SECONDS`, `T3DD_BENCH_POLL_SECONDS` | 400, 600, 10 | attente d'une machine calme (`bench/shared/README.md`) |

Options de la commande : `--trial` (essai à blanc, voir `bench/shared/README.md`) et
`--output <fichier>`.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_element.median`, `q1`, `q3`, `iqr` | ns | médiane, premier et troisième quartiles (interpolés entre les rangs voisins), écart interquartile des échantillons ; un échantillon = durée de ses passes ÷ (passes × N) |
| `samples_ns_per_element` | ns | chaque échantillon, dans l'ordre de mesure |
| `identical_share` | part | éléments dont toutes les composantes sont identiques au bit près à la référence |
| `max_ulp` | ULP | plus grand écart en unités de dernière position entre une composante et sa référence (dans la précision indiquée) |
| `max_relative_error` | sans unité | plus grande erreur relative d'un élément (voir « Exactitude ») |
| `agreeing_share` | part | décisions identiques à la référence (M6, M7) |
| `comparisons[].ratio_b_over_a`, `verdict` | — | rapport des médianes ; `a faster`, `b faster` ou `in the noise` selon la règle de bruit |

## Comparaison avec Unreal

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-maths.json` :

- l'enveloppe de `bench/shared/` : banc, essai ou non, date, commit du dépôt, propreté de
  l'arbre, commande, réglages `T3DD_*` posés, machine et OS, réglages d'attente, attente
  faite, conditions avant et après, compilateurs en cours avant et après, durées ;
- `result.trillion3d` : dépôt, paquet, comment il a été trouvé, commit, paquet propre,
  paquet inchangé ;
- `result.toolchain`, `result.resolved_versions` (nom, version, licence des candidates) ;
- `result.coverage` (la table ci-dessus), `result.noise_rule`, `result.comparisons` ;
- `result.variants[]` : nom, niveau, options, commande de build, puis le résultat du
  programme : extensions de CPU compilées, paramètres effectifs, et pour chaque cas son
  identifiant (`boucle/type/candidate/forme`), sa disposition, comment la candidate
  l'offre, ses mesures par taille, son exactitude, ses contrôles échoués.

Les chemins sous le dossier personnel y sont écrits `<home>` et le nom d'utilisateur
`<user>`.

## Seuils

Aucun seuil de critère. Les règles de décision sont celles de la demande et du design
(`core.md`, Q-M1 à Q-M6) ; le banc donne les chiffres et le verdict de bruit, il ne
tranche pas.

## Durée

Estimée sur la construction du banc, pas mesurée : environ 200 couples cas-taille pour la
variante `apple-m2`, 100 pour chacune des deux autres ; chacun prend 0,3 à 0,6 s
d'échauffement et 21 échantillons de 20 ms au moins (plus quand une passe est longue, à
N = 1 048 576), soit 10 à 15 minutes en tout, plus la génération des données et le calcul
de l'exactitude. La durée réelle de la mesure sera écrite ici (champ `seconds.run` du
résultat).

## Pièges connus

- Une machine pas au repos : P0 l'a payé d'un bruit fort. La commande attend une machine
  calme ; si la limite d'attente passe, le résultat dit `"quiet": false` et la mesure est
  à refaire.
- Le cœur : voir « Un seul thread, sur un cœur performance ».
- La limitation thermique : la mesure dure une dizaine de minutes sur un seul cœur ; l'état
  thermique est relevé avant et après, et l'alternance des cas répartit une dérive sur
  toutes les candidates.
- N = 16 mesure surtout le coût d'appel et de boucle : la barrière par passe y pèse
  davantage, également pour toutes les candidates.
- Les formes SoA traitent 4 ou 8 éléments par itération, ce qui n'a de sens qu'à N
  multiple de 8 : la commande refuse une autre taille.

## Essai à blanc

Le 2026-11-17, sur la machine de référence, au commit de départ du lot plus le banc non
committé, avec `T3DD_PREP_MATHS_SIZES=16,1024`, 3 échantillons de 1 ms, 2 ms
d'échauffement, sortie hors de `bench/resultats/P1/`. Il a montré que les trois variantes
se construisent et tournent, que chaque boucle de chaque candidate passe son contrôle de
résultat, que les mesures d'exactitude et la table de couverture sortent, et que le JSON a
tous ses champs. La machine n'était pas au repos (un autre agent compilait) : aucun de
ses chiffres n'est une mesure, aucun n'est publié.
