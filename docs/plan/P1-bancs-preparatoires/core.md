# Demande de bancs préparatoires — design `core.md` (P1)

Auteur : l'architecte de `docs/design/core.md`, le 2026-11-17 (mise à jour à la quatrième
passe du design ; le 2026-11-18, après la mesure de `prep-memoire` : version de Rust fixée par
DEC-118 et suite demandée, en fin de page). Versée à `docs/plan/P1-bancs-preparatoires/core.md`. Pour l'agent de
mesures (rôle `mesures`, modèle `opus` pour écrire le banc). Chaque question ci-dessous
tranche un choix du design, qui reprend sa règle en une phrase (§12 de `core.md`, table
« Chaque choix qu'un banc tranche »). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/gabarits/banc.md`.

**Lecture selon DEC-130 (2026-11-18).** Plus aucun seuil relatif ne protège l'option en
place : entre deux options mesurées, celle qui est plus rapide au-delà du bruit de DEC-103 est
prise, quelle que soit la taille du gain ; un écart dans le bruit garde l'option en place et se
remesure ; quand chacune gagne sur un point, on cherche à combiner avant de choisir. Les
règles ci-dessous qui disaient « au moins 10 % », « à 10 % près », « au moins 20 % » ou « au
moins 2 fois » (Q-M4, Q-A2, Q-B1, Q-C1, Q-C2, Q-D1, Q-G1 ; Q-M1 se lisait déjà hors du
bruit, DEC-122) se lisent ainsi : depuis la passe de cohérence du 2026-11-19, chacune est **écrite**
selon DEC-130, et son seuil d'origine n'y est plus cité que comme retiré. Les budgets absolus
ne changent pas : 90 % rendus (Q-A3, Q-A3 bis), 90 % et 10 % de Q-A4, 100 µs par lecture
(Q-D2). Aucun verdict déjà rendu ne change (`core.md` §12). Les questions 10 à 12 de `core.md`
sont répondues (DEC-129) : la suite, en fin de page, en tient compte.

Deux bancs préparatoires, indépendants, lancés l'un après l'autre (un seul banc à la fois) ;
depuis la seconde passe du design (2026-11-18), un troisième et trois compléments, décrits en fin
de page (« Seconde passe ») :

| Banc proposé | Tranche | Priorité |
|--------------|---------|:---:|
| `bench/prep-maths/` | ce qu'il y a sous `t3dd_math` (glam, la bibliothèque de maths de Trillion3D) et la place du SIMD portable (`wide`) ; **seconde passe** : complément B5, `fearless_simd` face à `wide` | 1 |
| `bench/prep-memoire/` | allocateur global, arènes de tâche, pools, horloge, lecture de la pression, allocateur de comptage, tables, journal : ce que le Rust sûr et les bibliothèques éprouvées coûtent ; **seconde passe** : compléments B1 (mimalloc récent) et B3 (gros blocs directs) | 1 (parties A, B, C, G), 2 (D, E, F) |
| `bench/prep-temps-rationnel/` (**seconde passe**, neuf) | coût de la cadence rationnelle, dérive sur 24 h, aller-retour du code temporel (DEC-181) | 1 |

Seul macOS est mesuré (machine de référence) : les lectures de la machine sous Linux et
Windows que le design conçoit ne sont pas dans ces bancs.

## Contraintes communes

- **Aucune logique du moteur, aucun `unsafe`, aucun nom d'Unreal.** Seuls des appels aux
  bibliothèques candidates et à la plateforme. Là où une candidate n'offre pas la boucle
  telle quelle, le banc écrit la **boucle de référence la plus courte** avec les opérations
  de la candidate (une dizaine de lignes, nommée `reference_*`), la même pour toutes les
  candidates ; les **témoins** en Rust sûr demandés plus bas sont dans ce cas. Si l'agent
  juge qu'un témoin dépasse « boucle de référence », il le retire et le dit.
- **Compilateur : Rust 1.100.0**, celui que fixe `rust-toolchain.toml` (DEC-118, qui remplace
  1.99.1) ; la version lue est écrite dans le résultat. `prep-maths` a été mesuré en 1.99.1,
  avant DEC-118 (`bench/resultats/P1/prep-maths.json`) ; sa rotation et `prep-memoire`, en
  1.100.0.
- **Profil `release` du workspace** (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`,
  `opt-level = 3`), **sans instrumentation** (DEC-094). Niveau de CPU : `apple-m2` pour
  toutes les mesures ; le banc maths refait ses mesures f32 à `apple-m1` (plancher,
  T-BUILD-2), pour information.
- **Machine au repos**, secteur, mode haute performance, état thermique relevé avant et
  après (`08-machine-de-reference.md`). P0 a montré un bruit fort quand la machine n'était
  pas au repos : la commande du banc attend une machine calme comme
  `bench/temps-de-build/measure.sh`.
- **Statistique** : médiane d'au moins 10 échantillons après échauffement, avec l'écart
  interquartile ; jamais le meilleur essai. Un écart entre deux candidates ne se lit que
  s'il dépasse **deux fois le plus grand écart interquartile** des deux ; sinon le résultat
  dit « dans le bruit ».
- **Cadre de mesure** : `criterion` 0.8.2 (`default-features = false`) ou `divan` 0.1.21,
  au choix de l'agent (licences contrôlées : toutes dans la liste blanche) ; `divan`
  compte aussi les allocations par banc, ce qui sert la partie B.
- **Où vit le banc.** Chaque banc est un projet Cargo autonome sous `bench/<nom>/`, **exclu
  du workspace** du moteur (son propre `[workspace]`), pour que ses dépendances n'entrent
  ni dans `Cargo.lock` ni dans le contrôle des crates du moteur. Il passe tout de même
  `cargo deny check licenses bans sources` avec le `deny.toml` du dépôt (fait par
  l'architecte le 2026-11-17 sur toutes les candidates ci-dessous, `cargo-deny` 0.21.0 :
  **licenses ok**).
- **Sortie** : un JSON par banc dans `bench/resultats/P1/prep-maths.json` et
  `bench/resultats/P1/prep-memoire.json` (machine, OS, commit, commande, date, versions
  résolues des candidates, options, paramètres, métriques), et la fiche `README.md`.

## Banc 1 — `bench/prep-maths/`

### Candidates

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `glam` | 0.34.3 | `default-features = false`, `features = ["std", "f64"]` | lu dans son source le 2026-11-17 : voie NEON pour `Vec3A`, `Vec4`, `Mat2`, `Mat4`, `Quat` en `f32` sur `aarch64` (`src/f32/neon/`), aucune instruction FMA dans le produit de `Mat4` ; les types `f64` (`DVec3`, `DMat4`, `DAffine3`, `DQuat`) sont scalaires |
| `glam` scalaire | 0.34.3 | idem + `scalar-math` | **construit à part** (les features s'unifient) : mesure ce que la voie NEON de glam apporte |
| bibliothèque de maths de Trillion3D | `trillion3d-math` 0.1.0, commit `4daee7ff4c` du dépôt `Trillion3D-Motor` (`packages/math/rust`) | aucune feature | **lecture seule**. Dépendance par chemin **relatif** vers le dépôt voisin (le fichier local des chemins des bases d'étude, ignoré par git, donne la racine ; aucun chemin personnel dans le dépôt). Sa licence déclarée (`PolyForm-Noncommercial-1.0.0`) n'est pas dans la liste blanche : elle n'entre que dans ce projet de banc exclu du workspace, jamais dans le moteur ; la fiche le dit. Calcul scalaire, surtout `f64`, résultats identiques au bit près à ceux du moteur web. |
| `wide` | 1.7.1 | `default-features = false`, `features = ["std"]` | SIMD portable ; sur `aarch64`, `f32x4` et `f64x2` sont des registres NEON, `f32x8` et `f64x4` deux registres |
| `ultraviolet` | 0.10.0 | `features = ["f64"]` | types SoA bâtis sur `wide` (`Vec3x4`, `Vec3x8`, `DVec3x2`…) ; il tire `wide` 0.7.33, une autre version : noter le doublon |

### Boucles à mesurer

Chaque boucle traite **N éléments**, N ∈ {16, 1 024, 65 536, 1 048 576} (16 : coût d'appel ;
1 024 : tient dans le cache L1 de données de 128 Kio d'un cœur performance ; 65 536 : dans
le L2 de 16 Mio ; 1 048 576 : au-delà, bande passante mémoire). Données pseudo-aléatoires à
graine fixe, mêmes entrées pour toutes les candidates, matrices affines bien conditionnées,
quaternions normés. Un seul thread, sur un cœur performance (classe de qualité de service
« interactive pour l'utilisateur » si le cadre le permet sans `unsafe` ; sinon le dire).
Métrique : nanosecondes par élément.

| # | Boucle | f32 | f64 | Forme glam | Forme Trillion3D | Forme SoA |
|---|--------|:---:|:---:|------------|------------------|-----------|
| M1 | transformer N points par une même matrice affine | oui | oui | `Affine3A::transform_point3a` ; `Mat4::transform_point3` ; `DAffine3::transform_point3` | `matrix::transform_point` (f64), `transform_point_f32` | `wide` `f32x4`/`f32x8` et `f64x2`/`f64x4` ; `ultraviolet` `Vec3x8` |
| M2 | produit de N paires de matrices 4×4 (monde = parent × local) | oui | oui | `Mat4 * Mat4` ; `Affine3A * Affine3A` ; `DMat4 * DMat4` | `multiply_matrix4_batch` (f64), `multiply_matrix4::<f32>` | — |
| M3 | composer N matrices depuis translation, rotation, échelle | oui | oui | `Affine3A::from_scale_rotation_translation`, `DAffine3::…` | `compose_trs` (f64) | — |
| M4 | tourner N vecteurs par N quaternions ; interpoler N paires par slerp (t aléatoire) | oui | oui | `Quat * Vec3A`, `Quat::slerp`, `DQuat::…` | `quaternion::rotate`, `slerp_arc` + `slerp_weights` | `ultraviolet` `Rotor3x8` pour la rotation, pour information |
| M5 | transformer N boîtes englobantes alignées sur les axes par N matrices | oui | oui | boucle de référence avec `Vec3A`/`Mat3A` (méthode des valeurs absolues) | `box_transform_batch` (f64) | `wide` `f32x4` |
| M6 | N tests rayon contre boîte (méthode des dalles), réussite et échec mélangés | oui | oui | boucle de référence avec `Vec3A` | `ray_box::ray_aabb` | `wide` `f32x4` (4 boîtes par rayon) |
| M7 | N sphères contre les 6 plans d'un frustum (cull CPU) | oui | non | boucle de référence avec `Vec4::dot` | `vecn::dot` | `wide` `f32x4`/`f32x8` en SoA ; `ultraviolet` |
| M8 | normaliser N vecteurs | oui | oui | `Vec3A::normalize`, `DVec3::normalize` | `vec3::normalize` (f64) | `wide` |
| M9 | N positions du monde en `f64` ramenées en `f32` relatives à la caméra (D12) | — | oui → f32 | `(DVec3 - DVec3).as_vec3()` | `vecn::sub` puis conversion | `wide` `f64x4` → `f32x4` |
| M10 | interpoler N transformations (lerp de la translation, slerp de la rotation, lerp de l'échelle) puis composer la matrice (T-CPU-6) | oui | oui | `Vec3A::lerp`, `Quat::slerp`, `Affine3A::from_…` | `vecn::lerp`, `slerp_*`, `compose_trs` | — |
| M11 | inverser N matrices affines | oui | oui | `Affine3A::inverse`, `DAffine3::inverse` | décomposition de `matrix::linear` si elle offre l'inverse ; sinon « sans objet » | — |

### Exactitude (aussi importante que la vitesse)

Pour chaque boucle en `f64` où glam et Trillion3D calculent la même chose : la part des
résultats **identiques au bit près** à ceux de Trillion3D (référence : le moteur web) et
l'écart maximal en ULP. Pour chaque boucle `f32` de glam : l'erreur relative maximale face
au résultat `f64` de Trillion3D arrondi en `f32`. Pour les formes SoA : la même chose face
à leur forme scalaire.

### Ce que chaque mesure tranche, et la règle qui décidera

| Question | Comparaison | Règle de décision (écrite dans le design, `[à mesurer : banc préparatoire prep-maths]`) |
|----------|-------------|-------------------------------|
| Q-M1 : sous `t3dd_math`, pour les boucles chaudes du natif, glam ou Trillion3D ? | glam f32 et f64 face à Trillion3D, M1 à M11, N = 1 024 et 65 536 | une famille de boucles prend la forme la plus rapide **hors du bruit** (DEC-122, DEC-103), des deux côtés : glam s'il est plus rapide hors du bruit ; si c'est Trillion3D, hors du bruit, sa méthode est **réécrite** dans `t3dd_math`, sous nos noms et sur nos types (DEC-122), jamais versée ni prise en dépendance ; dans le bruit : glam (dépendance imposée, types `f32` SIMD) |
| Q-M2 : là où l'identité des résultats avec le web compte (préparation des assets, export), Trillion3D est-il indispensable ? | part de résultats identiques au bit près, glam `f64` face à Trillion3D | si glam `f64` donne **100 %** de résultats identiques sur une boucle, Trillion3D n'y est pas indispensable ; sinon Trillion3D reste la voie « exacte » de cette boucle, quelle que soit sa vitesse |
| Q-M3 : faut-il une voie SoA vectorisée par `wide` dans `t3dd_math` (T-CPU-2) ? | SoA `wide` face à glam AoS, M1, M5, M6, M7, M9, N ≥ 1 024 | une API de lots SoA entre dans `t3dd_math` pour une boucle dès qu'elle est plus rapide que glam AoS **hors du bruit** (DEC-123, qui remplace le seuil de 1,5 fois) ; sinon les lots s'écrivent en glam AoS. La rotation d'une série de vecteurs (M4-rotate) reçoit une forme SoA `wide`, mesurée à part (DEC-123) |
| Q-M4 : `ultraviolet` plutôt que `wide` écrit à la main dans `t3dd_math` ? | ultraviolet face à `wide` direct, mêmes boucles | ultraviolet n'entre que s'il est **plus rapide que `wide` direct au-delà du bruit** (DEC-103, DEC-130), quelle que soit la taille du gain ; dans le bruit, `wide` direct reste (une dépendance de moins). Le seuil d'origine (au moins 10 %) est retiré. Mesuré : il ne l'est nulle part, verdict inchangé |
| Q-M5 : que vaut la voie NEON de glam ? | glam face à glam `scalar-math` | information : si l'écart est dans le bruit, le levier est la disposition SoA (Q-M3), pas glam |
| Q-M6 : le niveau `apple-m2` change-t-il les maths ? | M1 à M11 f32 à `apple-m1` et `apple-m2` | information pour T-BUILD-2 et P7 (DEC-096) |

## Banc 2 — `bench/prep-memoire/`

### Partie A — allocateur global (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| allocateur du système (macOS 27) | — | aucune ; relever quelle implémentation le système donne au processus si une lecture sans `unsafe` le permet, sinon le dire |
| `mimalloc` (bibliothèque mimalloc 3.3.2 embarquée) | 0.1.52 | `default-features = false` (la version 3 est le défaut de cette crate) ; `extended` seulement pour lire `stats_json()` |
| `mimalloc` version 2 (2.3.2 embarquée) | 0.1.52 | `features = ["v2"]` |
| `snmalloc-rs` (référence) | 0.7.6 | défaut |
| `tikv-jemallocator` (référence) | 0.7.0 | défaut |

Charges (chacune à 1, 4, 8 et 12 threads indépendants, sauf mention) :

| # | Charge | Mesure |
|---|--------|--------|
| A1 | petites allocations du même thread : tailles 16, 64, 256, 1 024 octets ; lots de 1 000 allocations puis libérations, en ordre inverse et dans l'ordre | ns par paire allocation + libération |
| A2 | libération par un autre thread : un producteur alloue, un consommateur libère, passage par `crossbeam-queue` 0.3.14 `ArrayQueue` bornée ; 1→1 et 4→4 | ns par paire (EX-3) |
| A3 | grandes allocations de « frame » : un `Vec<u8>` qui croît par ajouts jusqu'à 256 Kio, 4 Mio et 64 Mio puis est libéré, 1 000 cycles ; et une allocation qui alterne 120 Kio et 136 Kio à chaque cycle (autour du seuil de 128 Kio relevé par la spec, `MEM-F11`) | µs par cycle, empreinte mémoire |
| A4 | même charge que A3 mais en gardant la capacité (`clear()`) : le témoin « rien ne se rend » | µs par cycle |
| A5 | retour de la mémoire au système : allouer 1 Gio en blocs de 64 Kio, tout libérer, puis relever à 0, 10, 100 ms, 1 s et 5 s **deux** grandeurs : l'empreinte physique (`phys_footprint`, celle que montre le Moniteur d'activité ; par `libproc` 0.15.0 (MIT) `pidrusage`, ou à défaut par la commande `/usr/bin/footprint` du système) et la mémoire résidente (`memory-stats` 1.2.0, qui lit `resident_size`). Les deux diffèrent quand la mémoire est rendue en « réutilisable » (CL-3 de la spec) : c'est ce que le design doit savoir | Mio rendus au système en fonction du temps, par grandeur |
| A6 | démarrage : coût de la première allocation, empreinte d'un programme qui n'alloue presque rien | µs, Mio |

| Question | Règle de décision |
|----------|-------------------|
| Q-A1 : mimalloc (imposé) reste-t-il le défaut ? | mimalloc reste, sauf si l'allocateur du système est **dans le bruit ou plus rapide** sur A1 à A3 à 8 threads **et** rend la mémoire au moins aussi vite (A5) : la question remonte alors au mainteneur (écart à la stack, chiffres à l'appui ; on gagnerait un script de build C en moins) |
| Q-A2 : version 3 ou version 2 de mimalloc ? | la 3 (défaut de la crate), sauf si la 2 gagne **au-delà du bruit en moyenne** sur A1 et A2 à 8 threads (règle de combinaison du complément 1, DEC-130) sans rendre la mémoire moins vite ; lue sur la mesure au calme (DEC-129). Le seuil d'origine (au moins 10 %) est retiré |
| Q-A3 : faut-il forcer le retour au système par un appel à mimalloc (donc une crate-frontière) ? | non si mimalloc 3 rend **au moins 90 %** de la mémoire libérée dans son délai de purge par défaut (1 s, lu dans `options.c` de la version embarquée) ; sinon la demande remonte au mainteneur |
| Q-A4 : la mémoire rendue en « réutilisable » (défaut de mimalloc) suffit-elle, ou faut-il la rendre fermement (`Q-6` de la spec) ? Mesure : A5, mimalloc 3, mode `active`, 5 s après la libération : l'empreinte rendue F et le résident rendu R (déjà relevés), et la mémoire que macOS tient pour **reprenable** dans le processus (total de la colonne `Reclaimable` de `/usr/bin/footprint`), relevée avant l'allocation et 5 s après la libération | Sur macOS, mimalloc rend la mémoire par `madvise(MADV_FREE_REUSABLE)` (source de mimalloc 3, `src/prim/unix/prim.c`, `_mi_prim_decommit`, commentaire « immediate rss accounting », option `purge_decommits` à 1 par défaut, `src/options.c` ; lue dans `libmimalloc-sys` 0.1.49, la version que `mimalloc` 0.1.52 résout, d'après le verrou du banc) ; que cela sorte la mémoire de l'empreinte (ce que le système compte au processus : limites, Moniteur d'activité, pression) sans la sortir du résident est **attendu, à confirmer par A5** : R proche de zéro n'est alors pas un défaut. Soit G = F − R, ce qui a quitté l'empreinte en restant résident. « Réutilisable » reste si la hausse de `Reclaimable` entre les deux relevés couvre **au moins 90 %** de G : le système reprend cette mémoire sans l'écrire ni la compresser. Sinon, la question d'une crate-frontière (ou de l'option de mimalloc) qui rend fermement remonte au mainteneur. Si G est sous 10 % de la mémoire libérée, il n'y a rien de « réutilisable » à juger : la règle est sans objet et le résultat le dit (ce qui n'a pas quitté l'empreinte relève de Q-A3). Le mode `idle` est publié pour information |

### Partie B — arènes de tâche (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| `bumpalo` (imposée) | 3.20.4 | `features = ["collections"]` |
| `bumpalo-herd` (arènas par thread, durée de vie partagée) | 0.1.3 | défaut ; lu dans son source : `Herd::get` prend un `Mutex` de la bibliothèque standard, une fois par membre |
| `bump-scope` (portées et arènas par thread) | 2.4.1 | défaut ; `BumpPool` (lu dans `src/bump_pool.rs` : `Mutex` à la prise d'une arène) |
| `blink-alloc` | 0.4.0 | `features = ["sync"]` (`SyncBlinkAlloc` partagée, `LocalBlinkAlloc` par thread) |
| témoin « tas » | — | une `Box` par objet, sur mimalloc 3 |
| témoin « capacité gardée » | — | un `Vec<T>` typé par thread, `clear()` à chaque frame |

Charge : une frame alloue K objets de S octets (K ∈ {1 000, 100 000} ; S ∈ {16, 64, 256}),
plus 16 tranches de 1 à 4 Kio et une tranche de 1 Mio, puis remise à zéro ; 1 000 frames ;
1, 4 et 8 threads, chacun avec sa part d'arène. Mesures : ns par allocation ; coût de la
remise à zéro ; **nombre d'allocations du tas global par frame après échauffement**
(compté par `cap` 0.1.2 avec `stats`, ou par `divan`) ; mémoire gardée après la remise à
zéro.

| Question | Règle de décision |
|----------|-------------------|
| Q-B1 : bumpalo (imposée) suffit-elle pour l'arène d'un thread ? | oui, sauf si une autre est **plus rapide au-delà du bruit** par allocation (DEC-130) **et** n'alloue rien dans le tas global en régime établi. Le seuil d'origine (au moins 20 %) est retiré. Mesuré : aucune ne l'est, sur aucune grandeur : verdict inchangé |
| Q-B2 : que coûtent les arènes partagées entre threads (`bumpalo-herd`, `bump-scope`, `blink-alloc`), que le design n'offre pas (le partage entre tâches d'une étape passe par un tampon possédé) ? | information, aucun choix : le dossier garde leur coût face à l'arène possédée par la boucle du worker |
| Q-B3 : une arène fait-elle mieux que le témoin « capacité gardée » ? | information, aucun choix : le design garde les deux formes (arène de tâche, tampon typé gardé) |

### Partie C — pools à handles générationnels (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| `slotmap` | 1.1.1 | défaut ; `SlotMap` et `DenseSlotMap` |
| `slab` (sans générations, référence de vitesse) | 0.4.12 | défaut |
| `thunderdome` | 0.6.1 | défaut |
| témoin en Rust sûr | — | `Vec<Emplacement>` où un emplacement est `enum { Libre { suivant: u32 }, Pris(T) }` avec un `u32` de génération à côté, liste libre ; une quarantaine de lignes, aucun `unsafe` |
| témoin en Rust sûr **par blocs** (ajout de la seconde passe) | — | le même emplacement, rangé dans des blocs de taille fixe (une puissance de deux d'emplacements, bloc de 64 Kio par défaut), table des blocs réservée à la création : le bloc par décalage, l'emplacement par masque ; grandir = allouer un bloc, sans déplacer |

Opérations, T de 16, 64 et 256 octets, N ∈ {1 024, 65 536, 1 048 576} : insérer N ; lire par
handle valide dans un ordre aléatoire ; lire par handle périmé ; retirer la moitié au
hasard ; parcourir tous les vivants ; réinsérer (réutilisation des emplacements).

| Question | Règle de décision |
|----------|-------------------|
| Q-C1 : le pool générationnel de `t3dd_alloc` s'écrit-il chez nous en Rust sûr, ou enveloppe-t-il `slotmap` ? | tranchée par DEC-129, écrite selon DEC-130 : **chez nous** ; chaque opération où `slotmap` est plus rapide au-delà du bruit se corrige, en reprenant au besoin son idée ; `bench/pool`, lot L9 de `core.md`, vérifie qu'il n'en reste aucune. La règle d'origine (« à 10 % près » de `slotmap`) est retirée |
| Q-C2 : le pool par blocs coûte-t-il à la lecture et au parcours face au témoin à plat ? Et que coûte une croissance (à plat : réallocation et déplacement ; par blocs : un bloc), mesurée en µs **au moment où elle arrive** ? | la forme la plus rapide au-delà du bruit sur chaque opération (DEC-130) ; quand chaque forme gagne sur un point, on combine ; on publie aussi le pire temps d'une insertion qui fait grandir, pour les deux formes (D15). Mesuré : la forme à plat gagne en lecture et en parcours, les blocs à la croissance ; combinaison : blocs par défaut, forme à plat au choix par pool. La règle d'origine (« à 10 % près ») est retirée ; même résultat |

### Partie D — horloge (priorité 2)

`std::time::Instant::now()` face à `quanta` 0.13.0 (`default-features = false`) `Instant::now()` :
ns par appel, monotonie sur 10⁸ appels répartis sur 8 threads.

| Question | Règle |
|----------|-------|
| Q-D1 : quelle source de temps sous `t3dd_base` ? | `std` sauf si `quanta` est **moins cher au-delà du bruit** par appel (DEC-130), monotone, sans thread de fond. Le seuil d'origine (au moins 2 fois) est retiré. Mesuré : 13,4 fois moins cher, `quanta` : verdict inchangé |
| Q-D2 : que coûte une lecture de `kern.memorystatus_vm_pressure_level` par `sysctl` 0.7.1 (`Ctl::new` une fois, puis `value()`), en µs et en allocations par lecture ? | le défaut de `memory.pressure.poll_interval_ms` reste à 1 s si une lecture coûte **moins de 100 µs** ; sinon il devient l'intervalle qui ramène la lecture à 0,01 % d'un cœur ; les allocations par lecture sont publiées (la lecture tourne hors de la frame) |

### Partie E — allocateur de comptage pour C-2 (priorité 2)

`cap` 0.1.2 (`stats`) autour de mimalloc 3, `stats_alloc` 0.1.10 (`INSTRUMENTED_SYSTEM`,
seul constructeur `const` en stable), `allocation-counter` 0.8.1 (compte **par thread et
par portée** ; déclare lui-même l'allocateur global : binaire de banc à part ; ajout de la
seconde passe), et l'allocateur seul : surcoût par paire
allocation + libération à 1 et 8 threads ; et **exactitude** : N allocations connues
→ le compteur avance de N (`stats_alloc`) ou de leurs octets (`cap`), réallocations
comprises.

| Question | Règle |
|----------|-------|
| Q-E1 : quelle bibliothèque compte les allocations de **tout le processus** dans le test global de C-2 ? | celle qui compte juste ; à exactitude égale, celle qui enveloppe mimalloc (le test voit l'allocateur livré) |
| Q-E2 : `allocation-counter` compte-t-il juste **par thread**, y compris quand d'autres threads allouent en même temps (essai de l'architecte : oui sur un cas), et que coûte-t-il par allocation à 1 et 8 threads ? | il sert le test par thread de C-2 et le test de frontière de `commandes.md` s'il compte juste ; son coût est publié, sans seuil (test seulement) |

### Partie F — tables de hachage (priorité 2)

`hashbrown` 0.17.1 (hachage par défaut `foldhash`), `std::collections::HashMap`
(SipHash), `hashbrown` avec `rustc-hash` 2.1.3 : recherche réussie et ratée, insertion,
clés `u64` et clés de 32 octets, N ∈ {1 024, 1 048 576}.

| Question | Règle |
|----------|-------|
| Q-F1 : quel hachage par défaut pour les tables du socle ? | le plus rapide hors du bruit sur la recherche ; à égalité, `foldhash` (défaut de hashbrown, aucune dépendance de plus) |

### Partie G — anneau par thread ou file partagée (priorité 1, ajout de la seconde passe)

Pour le journal du moteur (`core.md` §3.5) : des enregistrements de 128 octets (la taille de son format) écrits par
1, 4, 8 et 12 threads simultanés (les 8 cœurs performance, puis les 12), pendant 1 s, et lus
par un seul thread.

| Candidate | Version | Forme |
|-----------|---------|-------|
| `rtrb` | 0.4.1 (MIT OR Apache-2.0, licences contrôlées) | un anneau à un producteur et un consommateur **par thread écrivain** ; le lecteur parcourt les anneaux |
| `crossbeam-queue` | 0.3.14 | **une seule** `ArrayQueue` partagée par tous les écrivains ; pleine : `force_push` (écrase le plus ancien) |

Mesures : ns par écriture (médiane et 99e centile), à chaque nombre d'écrivains ; débit du
lecteur ; pertes.

| Question | Règle |
|----------|-------|
| Q-G1 : un anneau par thread, ou une file partagée ? | l'anneau par thread, sauf si la file partagée est **plus rapide au-delà du bruit** par écriture à 8 et à 12 écrivains (DEC-130). La règle d'origine (« à 10 % près », qui aurait pris la file partagée pour sa simplicité) est retirée. Mesuré dans le bruit : l'anneau reste et `bench/journal` remesure |

## Ce que l'architecte attend en retour

Pour chaque question Q-…, la réponse que donne la règle, avec les chiffres (médiane,
écart interquartile, N, type, threads) et le chemin du résultat JSON. Le design
`docs/design/core.md` porte chaque question marquée `[à mesurer : banc préparatoire
prep-maths, Q-…]` ou `[à mesurer : banc préparatoire prep-memoire, Q-…]` ; un amendement
du design, ou la passe qui suit la mesure avant la porte, y reporte les réponses.

Reporté : `prep-maths` (`core.md` §3.11.3) ; `prep-memoire` le 2026-11-18 (`core.md` §12,
« Résultats de `prep-memoire` »).

## Suite de la mesure du 2026-11-18

Résultat mesuré : `bench/resultats/P1/prep-memoire.json`, commit `4979a19`, Rust 1.100.0,
machine de référence **pas au repos** (DEC-103). Deux constats demandent une suite :
mimalloc 3 n'a rien rendu du Gio libéré en 5 s (Q-A3 : 0 % pour 90 %), et la comparaison des
deux versions de mimalloc (Q-A2) n'a pas pu se lire sur A2 (dans le bruit partout). Le
mainteneur a retenu les options qui demandent les deux compléments ci-dessous (questions 10 (a)
et 11 (a) de `core.md` §13, **DEC-129**, 2026-11-18) : **ils sont à mesurer**. Même banc (`bench/prep-memoire`), mêmes contraintes
communes, et cette fois une machine au repos (`machine_at_rest: true`) ; un seul banc à la fois.

### Complément 1 — Q-A2 sur machine calme (question 10, option (a))

| Charge | Paramètres |
|--------|------------|
| A1 | mimalloc 3 et mimalloc 2 seuls ; tailles 16, 64, 256, 512, 1 024 et 4 096 octets ; lots de 100, 1 000 et 10 000 allocations (`T3DD_PREP_MEMOIRE_A1_BATCH`) ; 1, 4, 8 et 12 threads |
| A2 | mimalloc 3 et mimalloc 2 ; 1→1 et 4→4 ; mêmes tailles |

Règle : celle de Q-A2, lue avec DEC-130 (plus de seuil de 10 %) et sur cette seule mesure
(DEC-129), avec **la façon de combiner des résultats mêlés, écrite avant la mesure** (la
première mesure a montré la 2 cinq fois plus rapide à 1 Kio et la 3 devant à 16 et 64
octets) : à 8 threads, pour chacun des huit cas de A1 de la question (16, 64, 256 et
1 024 octets, deux ordres de libération) et des quatre cas de A2 (4→4), le rapport des
médianes, temps de la 2 sur temps de la 3, s'il est hors du bruit, et 1 s'il est dans le bruit
(DEC-103). **La 2 remplace la 3 dès que la moyenne géométrique des douze rapports est sous
1** (elle gagne au-delà du bruit en moyenne, quelle que soit la taille du gain), sans rendre la
mémoire moins vite (A5) ; à 1 exactement (tout dans le bruit), la 3 reste et se remesure ;
au-dessus de 1, la 3 reste. Combiner les deux versions, comme DEC-130 le demande quand chacune
gagne sur un point, n'est pas possible : un processus n'a qu'un allocateur global, d'où la
moyenne. Les tailles comptent à égalité (supposition : la répartition des tailles que le moteur
demande n'est pas connue). Pour mémoire, cette règle aurait donné 0,76 sur la mesure chargée
du 2026-11-18 ; elle ne se lit que sur la mesure au calme. Les tailles 512 et 4 096 octets, les autres
nombres de threads et la taille des lots sont publiés pour information : ils disent si
l'écart de la version 3 suit le passage d'une page, comme la fiche du banc le suppose.

### Complément 2 — Q-A3 bis : ce que rend une purge provoquée, et ce qu'elle coûte (question 11)

A5, mimalloc 3, des modes de plus que `idle` et `active`, 10 processus neufs chacun. Les deux
voies sans `unsafe` ni dépendance nouvelle, que le mainteneur a retenues (option (a) de la
question 11, DEC-129) :

| Mode | Ce qui change |
|------|---------------|
| `purge-zero` | le processus est lancé par la commande du banc avec `MIMALLOC_PURGE_DELAY=0` (mimalloc purge alors à chaque page libérée : « purge directly », `mi_arena_schedule_purge` dans `arena.c` de la version embarquée). C'est une exception voulue à la liste des variables refusées : la commande la pose elle-même pour ce seul mode et l'écrit dans le résultat ; elle refuse toujours une variable `MIMALLOC_*` venue de l'environnement de l'appelant. **A3 et A4 tournent aussi dans ce mode**, face au délai par défaut : c'est le coût de la voie (snmalloc, qui rend à chaque libération, est 2,3 à 2,8 fois plus lent sur A3 à 64 Mio) |
| `nudge` | le processus en activité comme `active` ; à 1 100 ms après la libération (au-delà du délai de purge de 1 s), il alloue puis libère un bloc de 64 Mio, bien au-delà des classes de taille de mimalloc, pour qu'il prenne et rende ses propres pages ; puis les relevés habituels. Les deux valeurs sont des réglages du banc, avec ces défauts |

Pas maintenant : seulement si les deux échouent, que la question 11 revient et qu'elle retient
alors (b) ou (c), et après vérification de `brk_alloc`
(licences de toute sa chaîne, options de `mimalloc` qu'elle active, `cargo deny check licenses
bans sources` avec le `deny.toml` du dépôt, ancienneté ; aujourd'hui elle n'est lue que sur
docs.rs, déclarée MIT, publiée le 2026-10-30) :

| Mode | Ce qui change |
|------|---------------|
| `collect` | un appel à `brk_alloc::collect()` (qui appelle `mi_collect(true)` ; l'`unsafe` reste dans la bibliothèque, comme pour `mimalloc`) après la libération, puis les relevés habituels |

Relevés : ceux de A5 (empreinte, résident, à 0, 10, 100 ms, 1 s, 1,5 s et 5 s ; `Reclaimable`,
`Dirty` et `(Swapped)` avant l'allocation et au dernier instant), plus la durée du coup de
pouce et de l'appel `collect()`.

| Question | Règle |
|----------|-------|
| Q-A3 bis : la purge provoquée rend-elle la mémoire ? | une voie convient si elle rend **au moins 90 %** de la mémoire libérée en empreinte **à 1,5 s** ; et « réutilisable » se vérifie comme Q-A4 : la hausse de `Reclaimable` couvre au moins 90 % de ce qui a quitté l'empreinte en restant résident (ce qui confirme ou non la lecture de `Q-6` faite sur snmalloc) ; pour `purge-zero`, en plus, A3 et A4 ne sont pas plus lents hors du bruit qu'avec le délai par défaut (« sans ralentir le reste », DEC-129 ; DEC-130 : tout ralentissement lisible compte). Parmi les voies qui conviennent, la première dans l'ordre de la question 11 (le délai à zéro, puis le coup de pouce) ; si aucune ne convient, la question 11 revient au mainteneur avec ces chiffres |

## Seconde passe (2026-11-18) : un banc neuf et trois compléments

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/core.md` §3.13, §3.14, §6.7, §10 et §12
(« Tests et mesures de la seconde passe ») et sur l'étude `docs/references/etude-usages-hors-jeu.md`
§12. **Rien de ce qui précède ne change** : les parties déjà mesurées gardent leurs règles et leurs
verdicts. Aucun chiffre ci-dessous n'est une mesure. Là où le design ne dit pas assez pour écrire
une règle chiffrée, la fiche le dit comme **question ouverte** et donne une lecture proposée, que
l'architecte de `core.md` confirme ou corrige avant la mesure.

### Contraintes communes de la seconde passe

Elles valent pour les bancs neufs et les compléments de **tous** les fichiers de ce dossier ; les
autres fiches y renvoient.

- **Celles de « Contraintes communes » ci-dessus**, avec Rust 1.100.0 (DEC-118), profil `release`
  du workspace, `apple-m2`, aucun `unsafe` dans le code du banc, aucune logique du moteur, aucun nom
  d'Unreal. Quand une candidate n'offre pas la boucle telle quelle, le banc écrit la boucle de
  référence la plus courte (`reference_*`), d'après une formule publique ou une phrase du design,
  jamais le code d'une crate du moteur.
- **Machine au repos demandée** (`P1-lots.md` §1.8) : la commande attend une machine calme avec les
  réglages par défaut de `bench/shared` ; si elle ne se calme pas, c'est l'agent qui conduit le
  chantier qui décide de lancer avec la levée du refus (DEC-103), et le résultat le dit
  (`machine_at_rest`, charge avant et après).
- **Un seul banc à la fois** ; aucun agent ne compile, aucun commit n'entre dans l'arbre mesuré
  pendant la mesure (DEC-124) ; Unreal n'est pas lancé (DEC-068).
- **Bruit et lecture** : un écart ne se lit que s'il dépasse deux fois le plus grand écart
  interquartile des deux séries (DEC-103) ; l'option plus rapide au-delà du bruit est prise, quelle
  que soit la taille du gain ; dans le bruit, l'option en place reste et se remesure ; quand chacune
  gagne sur un point différent, on cherche à combiner avant de choisir (DEC-130). Les budgets
  absolus du design restent.
- **Rien ne suppose la machine (DEC-148)** : nombre de processeurs logiques et de niveaux de cœurs,
  taille des caches, taille de page et mémoire physique sont **lus** au départ et écrits dans le
  résultat. Un paramètre qui en dépend se dit en fraction ou en rapport de ce qui est lu (« le
  nombre de cœurs du niveau le plus rapide », « la moitié des processeurs logiques ») ; une valeur
  fixe venue d'un design est gardée telle quelle et nommée comme valeur du design.
- **Conçu, non mesurable ici** : chaque fiche le dit. Une partie qui ne demande qu'une autre machine
  (Windows, Linux, x86-64, téléphone, plus de 12 processeurs logiques, plusieurs domaines de cache)
  s'écrit quand même dans le banc ; elle ne produit aucun chiffre ici et ne se présente jamais comme
  mesurée (DEC-142, DEC-148).
- **Rien ne traîne (DEC-131)** : les sorties brutes vont dans `bench/resultats/brut/` et s'effacent
  dès que le résultat est versé ; les fichiers générés (jeux de données, dépôts git d'essai,
  relevés de `footprint`, code machine émis) vivent dans un dossier temporaire du banc, effacé à la
  fin de la commande, même en cas d'échec ; le dossier de build du banc (`target/`) s'efface après
  la mesure versée ; aucun essai à blanc ne reste. Un complément écrit un fichier à part : le premier
  résultat reste tel quel (comme le second tour de `prep-ecs`).
- **Relecture complète (DEC-078) et conformité avant la mesure** ; un banc corrigé par elles se
  relance et ses chiffres remplacent les premiers.

### Banc neuf — `bench/prep-temps-rationnel/`

| | |
|---|---|
| **Demandé par** | `core.md` §3.13 et §12 (DEC-181) ; lu aussi par `frame.md` §3.16, point 1 ; étude `etude-usages-hors-jeu.md` §12, B1 |
| **Informe** | `core-L1` (`Rate`, `RationalTime`, `Timecode`), qui ne l'attend plus (DEC-223) : il code les défauts des points C-M1 et C-M2 de `core.md` §13, revus par amendement après la mesure ; `frame-L1` le lit (`rational_rate_never_drifts`) |
| **Sortie** | `bench/resultats/P1/prep-temps-rationnel.json` |

**Question tranchée.** La cadence rationnelle (`num / den`, instant de l'image `k` égal à
`⌊k × 10⁹ × den / num⌋` nanosecondes, calculé en entiers de 128 bits) coûte-t-elle plus, par pas, que
la formule entière qu'avaient les designs (`⌊k × 10⁹ / cadence⌋`) ? Garde-t-elle zéro dérive sur une
journée ? Le code temporel à images sautées fait-il l'aller-retour exact sur 10⁶ valeurs ?

**Ce qui est mesuré.** Trois parties, chacune sa commande ; toutes sur un thread.

| Partie | Formes et paramètres | Mesures |
|--------|----------------------|---------|
| T1 — coût par pas | `reference_integer` : `⌊k × 10⁹ / cadence⌋` en 64 bits ; `reference_rational` : `⌊k × 10⁹ × den / num⌋` en 128 bits ; `reference_rational_den1` : la même, avec une branche qui prend la formule entière quand `den = 1` (**le défaut du design** depuis la préparation de la validation, point C-M1 de `core.md` §13) ; et l'inverse de chacune, l'image qui contient un instant : **l'inverse corrigé** de `core.md` §3.13, `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, la dernière image qui commence au plus à `ns` (l'ancienne forme, `⌊ns × num / (10⁹ × den)⌋`, est fausse quand la période n'est pas un nombre entier de nanosecondes : le banc écrit l'a montré par T2, de 1 381 020 à 6 912 000 images perdues ou doublées par jour, de `24000/1001` à `120`). Cadences : `60`, `120` (défaut, DEC-116), `1000` (borne haute de `frame.sim.rate_hz`), `24000/1001`, `30000/1001`, `60000/1001`. Indices : consécutifs depuis un `k₀` (ce que fait un conducteur), proches de la fin d'une journée, et la famille `past_64_bits` (depuis le premier indice où `k × 10⁹ × den` dépasse 2⁶⁴), que le banc ajoute. **À ajouter au banc** (point C-M2 de `core.md` §13) : dans `past_64_bits`, la **forme décomposée**, `k = q × num + r`, instant = `q × 10⁹ × den + ⌊r × 10⁹ × den / num⌋`, et son inverse (`ns + 1 = q × D + r` avec `D = 10⁹ × den` : `q × num − 1` si `r = 0`, sinon `q × num + ⌊(r × num − 1) / D⌋`), là où `num × 10⁹ × den` tient en 64 bits ; son accord avec la forme de 128 bits est vérifié avant tout chronométrage, comme pour les autres formes. `num` et `den` passent par `std::hint::black_box` : dans le moteur, ce sont des réglages lus en marche, jamais des constantes que le compilateur plie | ns par appel, médiane et écart interquartile, sur au moins 10 échantillons de 10⁶ appels après échauffement |
| T2 — dérive sur 24 h | cadences `24000/1001`, `30000/1001`, `60000/1001`, `120` ; tous les indices d'une journée et la première image du jour suivant. Contrôle indépendant de l'arrondi : `instant × num ≤ k × 10⁹ × den < (instant + 1) × num`, en 128 bits. Témoins, pour chiffrer ce qu'on évite : somme de périodes en `f64`, somme de périodes arrondies à la nanoseconde, produit `k / cadence` en `f64`, et la cadence `30` jouée contre `30000/1001` (le calcul de l'étude : environ 108 images par heure) | pour la forme rationnelle : images perdues ou doublées (`index_at(instant(k)) = k` et `index_at(instant(k + 1) − 1) = k`), écart maximal à la fraction exacte, en ns ; pour chaque témoin : dérive en images et en ns à 1 h et à 24 h |
| T3 — code temporel | `reference_timecode` : la règle publique des images sautées (numéros 0 et 1 sautés au début de chaque minute qui n'est pas un multiple de dix à `30000/1001`, 0 à 3 à `60000/1001`) ; 10⁶ numéros d'image par format, avec et sans images sautées : consécutifs depuis 0, tirés au hasard sur une journée (graine écrite), et autour de chaque changement de minute ; codes de numéros sautés ; passage de 24 h ; au moins dix valeurs publiques de référence, citées avec leur source à l'écriture du banc | allers-retours image → code → image faux (attendu : 0) ; codes sautés refusés (attendu : tous) ; jours rendus à part au-delà de 24 h ; ns par conversion, dans chaque sens |

**Règle de décision, écrite avant la mesure** (`core.md` §12) :

1. La cadence rationnelle **reste** : c'est décidé (DEC-181), le banc ne la remet pas en cause.
2. Coût (point C-M1 de `core.md` §13 ; **réécrite à la préparation de la validation**, DEC-223,
   DEC-103, DEC-130) : le défaut est la branche `den = 1` (`core-L1` l'écrit). À chaque cadence
   entière, `reference_rational` (avec `den = 1`) face à `reference_integer` : la branche ne part
   que si la formule unique de 128 bits est **plus rapide au-delà du bruit** à chaque cadence
   entière ; dans le bruit, ou plus lente, la branche reste (dans le bruit, elle se remesure). Le
   banc dit aussi si `reference_rational_den1` est dans le bruit de `reference_integer` (sinon, la
   question revient à l'architecte avec les chiffres). *Était* : « dans le bruit, une seule
   formule », qui retirait le défaut sur un écart illisible, contre DEC-103.
3. Dérive : la forme rationnelle doit donner **0** image perdue ou doublée et **0** ns d'écart à la
   fraction exacte sur 24 h, aux quatre cadences. Code temporel : **0** aller-retour faux, tous les
   codes sautés refusés. Un seul écart est un défaut de la formule du design, revu par l'architecte ;
   rien ne se règle dans le banc pour qu'il passe. Ce point a déjà joué : l'ancien inverse est
   corrigé dans `core.md` §3.13 ; le banc compte désormais les images perdues ou doublées avec
   **l'inverse corrigé** (à reprendre dans son code, `timed/src/drift.rs` et `forms.rs`).
4. Publiés sans règle : le coût à `den = 1001`, celui de l'inverse et du code temporel, la dérive
   des témoins.
5. Au-delà de 64 bits (point C-M2 de `core.md` §13, ajouté à la préparation de la validation) : dans
   la famille `past_64_bits`, la forme décomposée face à `reference_rational` (chemin long), à
   chaque cadence où elle s'applique ; elle prend le chemin long, et lui seul, si elle est plus
   rapide au-delà du bruit à chacune ; dans le bruit, la formule unique de 128 bits reste.

**Conçu, non mesurable ici.** Le coût sur x86-64 (la division de 128 bits y passe aussi par une
fonction de la bibliothèque du compilateur, d'un autre coût) et sur wasm32 (P8b) ; les cœurs plus
lents d'un téléphone. L'exactitude, elle, ne dépend d'aucune machine : elle est aussi tenue par les
tests de `core-L1` sur la CI des trois systèmes (`rate_instants_exact_over_a_day`,
`timecode_drop_frame_roundtrip`).

**Sorties et nettoyage.** Le JSON seul (machine, commande, commit, cadences, nombre d'indices,
métriques) ; aucune liste d'instants n'est gardée.

### Complément B1 de `prep-memoire` — mimalloc récent (DEC-154)

| | |
|---|---|
| **Demandé par** | `core.md` §6.7 (« mimalloc à la dernière 3.x publiée ») et §12 |
| **Informe** | `core-L0` (la version de la crate `mimalloc` prise dans `[workspace.dependencies]`) |
| **Sortie** | dans le fichier à part du second lancement de `prep-memoire` (nom proposé : `bench/resultats/P1/prep-memoire-tour2.json`), `prep-memoire.json` restant tel quel |

**Question tranchée.** La version de la crate `mimalloc` qui embarque la plus récente 3.x (au moins
3.4.1 d'après l'étude, qui corrige les nœuds mémoire et les blocs de plus de 4 Gio) est-elle aussi
rapide que 3.3.2 (`mimalloc` 0.1.52) et rend-elle la mémoire aussi bien ?

**Candidates.** `mimalloc` 0.1.52 (3.3.2) ; la version de la crate qui embarque la dernière 3.x,
relevée sur crates.io à l'écriture du banc, avec la version de `libmimalloc-sys` et de la
bibliothèque C embarquée, écrites dans le résultat ; licences refaites par `cargo deny`. Deux
binaires de banc à part (un processus n'a qu'un allocateur global, et deux versions 0.1.x de la même
crate s'unifient). **S'il n'existe pas encore de crate qui embarque une 3.x plus récente, le
complément est « sans objet »**, le résultat le dit, et `core-L0` garde 3.3.2 (le design le prévoit).

**Charges.** A1, A2, A3 et A5 de la partie A, mêmes paramètres, aux nombres de threads de la partie
A (pour se lire avec elle ; sur une autre machine : 1, la moitié et la totalité du niveau de cœurs le
plus rapide, et tous les processeurs logiques, lus). **Lancé dans la même session que le complément
1** (qui compare déjà mimalloc 3 et 2 sur A1 et A2, machine au calme) : un troisième binaire, la
même fenêtre calme.

**Règle de décision, écrite avant la mesure** (`core.md` §6.7, §12) : pour chaque cas de A1 (taille,
ordre de libération, threads), de A2 (1→1, 4→4), de A3 (tailles et alternance) et pour la mémoire
rendue de A5 (à 1 s et à 5 s, médiane des 10 processus), le rapport « dernière 3.x sur 3.3.2 » est
publié avec son verdict de bruit. **Une perte au-delà du bruit, sur un seul cas, revient au
mainteneur**, chiffres à l'appui, et `core-L0` attend sa réponse ; sans aucune perte lisible,
`core-L0` prend la dernière 3.x. Les gains sont publiés ; la moyenne géométrique des rapports, à la
façon du complément 1, est publiée pour information, sans décider.

**Conçu, non mesurable ici.** Ce que la nouvelle version corrige justement : plusieurs nœuds
mémoire et la machine qui les porte ; les blocs de plus de 4 Gio n'y sont pas une charge du banc.

### Complément B3 de `prep-memoire` — gros blocs rendus au système (T-CPU-9)

| | |
|---|---|
| **Demandé par** | `core.md` §6.7 (« Les gros blocs d'octets rendus au système, sans `unsafe` »), §10, §12 ; réglage `memory.block.direct_min_bytes` (`to_measure: B3`) |
| **Informe** | `core-L3` (`DirectBuffer<T: Pod>` sur `memmap2`, ou un `Vec` dessous) ; le défaut de `memory.block.direct_min_bytes` |
| **Sortie** | le fichier du second lancement de `prep-memoire` (ci-dessus) |

**Question tranchée.** Un gros tampon de types simples pris directement au système par une mémoire
anonyme de `memmap2` (`MmapMut::map_anon`, sûre) et vu par `bytemuck` (sûr pour un type `Pod`)
rend-il sa mémoire au système à sa destruction, et à quel coût face au même tampon pris à
l'allocateur courant ?

**Candidates.** `memmap2` 0.9.12 (`map_anon`, puis destruction) et `bytemuck` (la version que tire
déjà `wide`, `derive`), licences refaites par `cargo deny` ; témoin : un `Vec<u8>` de la même taille
sur mimalloc 3 (l'allocateur du moteur : 3.3.2, ou la version que retient B1 si elle est connue au
moment de la mesure).

**Charges.** Tailles 1, 4, 16 et 64 Mio (valeurs du design), et la taille que donne la règle du
défaut sur la machine (le plus grand de 2 Mio et de 128 pages, page **lue**), pour information. Par
taille, des cycles « prendre, écrire chaque page une fois (ce que fait le propriétaire, comme le
pré-chauffage `memory.prefault`), rendre » ; et, pour information, « prendre, rendre » sans écrire.

**Mesures.** Durée de la prise, de l'écriture complète et de la remise (µs : médiane, écart
interquartile, p99) ; empreinte du processus (`/usr/bin/footprint`, et `phys_footprint` comme en A5)
et mémoire résidente, avant la prise, après l'écriture, juste après la remise, puis à 10 ms, 100 ms
et 1 s ; part rendue = (empreinte après l'écriture − empreinte après la remise) ÷ taille.

**Règle de décision, écrite avant la mesure** (`core.md` §6.7) : `DirectBuffer` sur `memmap2` est
**retenu** s'il rend **au moins 90 %** de la mémoire (en empreinte) et si son coût est « dans le
bruit du banc d'allocation courant ». Sinon, `DirectBuffer` garde son interface et prend un `Vec`
dessous ; ses utilisateurs ne changent pas. Tout `unsafe` pour cela ne s'envisage qu'après cette
mesure et la recherche écrite de DEC-083.
**Question ouverte (n° 1 de la fin de page)** : la phrase « coût dans le bruit du banc d'allocation
courant » ne dit pas ce qui est comparé. Lecture proposée : à chaque taille, le cycle complet
(prise, écriture, remise) de `DirectBuffer` n'est pas plus lent au-delà du bruit que le même cycle
avec le témoin ; s'il ne l'est qu'au-dessus d'une taille, c'est une combinaison au sens de DEC-130 :
la plus petite taille à partir de laquelle il ne perd plus est publiée comme la donnée du seuil
`memory.block.direct_min_bytes`, dont le défaut ne change que par amendement.

**Conçu, non mesurable ici.** Les conseils de Linux sur un bloc direct (« remplir pour écrire »,
grandes pages, DEC-154) ; la mémoire anonyme sous Windows ; les pages de 4 et 64 Kio (les règles y
sont tenues par les tests de CI de T-CPU-16, pas leur coût) ; la première écriture sur une machine à
plusieurs nœuds mémoire.

### Complément B5 de `prep-maths` — `fearless_simd` face à `wide` (T-CPU-12)

| | |
|---|---|
| **Demandé par** | `core.md` §3.14, §10 (`fearless_simd` au banc seulement, DEC-154), §12 |
| **Informe** | `core-L2` (les séries de `t3dd_math`) : `fearless_simd` n'entre dans le workspace que par amendement, licence et chaîne vérifiées, s'il gagne |
| **Sortie** | `bench/resultats/P1/prep-maths-simd.json` (nom proposé) ; `prep-maths.json` et `prep-maths-rotation.json` restent tels quels |

**Question tranchée.** Sur les séries que `t3dd_math` écrit en `wide`, `fearless_simd` (choix du jeu
d'instructions à l'exécution) fait-il mieux que `wide` ?

**Candidates.** `wide` 1.7.1, dans les formes SoA du banc ; `fearless_simd` 1.0, version relevée sur
crates.io à l'écriture du banc. **Sa licence n'est pas vérifiée** (l'étude l'a lue sur 0.4.1) : le
banc la contrôle par `cargo deny` avec toute sa chaîne ; si elle n'est pas dans la liste blanche, le
complément n'est pas mesuré et le dit. Seule son interface sûre est appelée ; le résultat écrit le
jeu d'instructions que la bibliothèque a choisi en marche.

**Charges.** Les séries M1 (`f32`, `f64`), M5 (`f32`, `f64`), M6 (`f32`, `f64`), M7 (`f32` : la
boucle n'a pas de forme `f64`), M8 (`f32`, `f64`) et M9 (`f64` vers `f32`), aux quatre tailles du banc
(16, 1 024, 65 536, 1 048 576 éléments), mêmes données et mêmes graines que le banc 1, un thread,
même protocole. Les formes `wide` de M5 et M6 en `f64`, que le premier lancement n'avait pas, sont
écrites à côté. Exactitude : erreur face à la forme scalaire, comme au banc 1.

**Règle de décision, écrite avant la mesure** (DEC-130, `core.md` §12) : par série et par type, la
plus rapide au-delà du bruit aux quatre tailles. `fearless_simd` plus rapide : son entrée se décide
par amendement de `core.md` (licence et chaîne vérifiées) ; dans le bruit ou `wide` plus rapide :
`wide` reste. Si les tailles se contredisent sur une série, le banc publie la table et l'architecte
cherche la combinaison (DEC-130). Une forme moins exacte que la forme scalaire au-delà de ce que le
banc 1 admettait est signalée, quelle que soit sa vitesse.

**Conçu, non mesurable ici.** Ce qui fait l'intérêt de `fearless_simd` : le choix à l'exécution
entre les niveaux de x86-64 (SSE2, AVX2, au-delà). Ici, seul NEON tourne. **Question ouverte n° 2** :
un verdict « `wide` reste » rendu sur NEON seul ferme-t-il T-CPU-12, ou la question reste-t-elle
ouverte pour x86-64 jusqu'à une machine qui le mesure (le niveau x86-64-v3 livré à côté du niveau de
base, T-BUILD-2, couvre déjà une partie du besoin) ?

### Questions ouvertes de la seconde passe (`core.md`)

1. **B3** : que compare « coût dans le bruit du banc d'allocation courant » ? Lecture proposée
   ci-dessus (le cycle complet face au même tampon sur mimalloc, et le seuil comme combinaison).
2. **B5** : NEON seul suffit-il à clore T-CPU-12 ?
3. **B1 et complément 2** : si `core-L0` prend une 3.x plus récente, le verdict du complément 2
   (purge provoquée), mesuré sur 3.3.2, vaut-il encore ? Recommandé : jouer les modes `purge-zero` et
   `nudge` avec les deux versions dans la même session ; coût : dix processus de plus par mode.
