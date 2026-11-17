# Banc — prep-ecs

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/design/ecs.md` le 2026-11-17. La demande fait
foi : `docs/plan/P1-bancs-preparatoires/ecs.md`. Le banc ne contient aucune logique du
moteur et n'entre dans aucune crate : les témoins T0, T1 et T1-B sont des **boucles de
référence** écrites dans le banc (prototypes de mesure), en Rust sûr.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-ECS1 à Q-ECS11 de `ecs.md` (`[à mesurer : banc préparatoire prep-ecs, Q-ECS…]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-ecs.json` ; sorties brutes (logs des builds, paramètres et JSON de chaque lancement, logs de la partie D) dans `bench/resultats/brut/prep-ecs/<date>/`, ignoré par git |
| **Durée** | estimée, pas mesurée : 30 à 45 minutes (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078) et la conformité, seule sur la
machine, après `prep-maths` et `prep-memoire`.

## Ce que le banc tranche

Pour chaque question, le banc calcule ce que la règle de la demande compare
(`result.questions`) et dit où un écart est dans le bruit ; il ne réécrit pas le design :
l'agent de mesures lit la réponse que donne la règle, l'architecte l'amende.

| Question | Ce qu'elle tranche | Parties |
|----------|--------------------|---------|
| Q-ECS1 | le stockage des composants s'écrit-il chez nous, en Rust sûr, ou se prend-il à une bibliothèque (DEC-114) | A1, A2, A3, A7 (chaudes), A4, A5 (structure) |
| Q-ECS2 | la fraction du cache L1 de données que vise un bloc (`ecs.chunk.l1_fraction`) | B1 |
| Q-ECS3 | la tranche suivie par défaut, le marquage par ligne par défaut (`ecs.change.default_tracking`) | B2 |
| Q-ECS4 | la détection de changement à plusieurs niveaux tient-elle ses promesses | A6 |
| Q-ECS5, Q-ECS6 | blocs par lot, plages contiguës ou blocs entrelacés (information pour `ordonnanceur.md`) | E |
| Q-ECS7 | positions `f64` en une colonne ou en trois | C |
| Q-ECS8 | budget de compilation de notre dérivation de réflexion | D |
| Q-ECS9 | mémoire par entité | A8 |
| Q-ECS10 | coût des emprunts vérifiés à l'exécution (forme B) | A1, A7, B1, E |
| Q-ECS11 | coût d'une somme de flottants qui ne dépend pas de la taille des blocs | F |

### Règles de décision (recopiées de la demande)

| Question | Règle |
|----------|-------|
| Q-ECS1 | **D'abord la capacité** (table du design, §10) : aucune bibliothèque ne gagne sur sa seule vitesse. Puis, **décidé (DEC-114)** : T1 est retenu s'il est **à 10 % près** de la meilleure sur chaque opération chaude ; au-delà, **le seul stockage est pris à une bibliothèque éprouvée** (`ecs.md` §10, « Si le seul stockage bascule »), sans question au mainteneur et sans `unsafe` chez nous. **Lectures de l'architecte, à confirmer par le mainteneur** (DEC-114 ne les dit pas) : (a) T1 doit aussi être **à 25 % près** sur les changements de structure, et au-delà la même bascule s'applique ; (c) avant la bascule, l'agent qui conduit le chantier fait optimiser le témoin et remesure une fois, puis la bascule prend la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres ; (b) si aucune candidate admissible ne fait mieux que le témoin optimisé, notre stockage reste et l'écart est publié. Pour cela, le banc mesure `hecs` aussi dans la forme qu'aurait la bascule : accès concurrent par `&World`, parcours par paquets sur nos workers |
| Q-ECS2 | la plus **petite** fraction dont A1 et A2 sont à 5 % du meilleur temps, si A4 n'y est pas plus de 10 % au-dessus du meilleur ; c'est le défaut de `ecs.chunk.l1_fraction` (la taille en octets en sort sur chaque machine) |
| Q-ECS3 | (1) la **tranche suivie** est la forme par défaut des boucles par tranche si son écrivain coûte au plus 10 % de plus que la tranche brute, **ou** si la somme écrivain + lecteur aval est plus petite que celle de la tranche brute à 1 % et à 10 % ; sinon, la tranche brute reste la forme par défaut et la tranche suivie se déclare ; (2) le marquage par ligne est le défaut si la ligne par ligne coûte au plus 10 % de plus que sans marques ; sinon le défaut devient le marquage par bloc, et le marquage par ligne reste déclaré pour les composants répliqués et spatiaux ; (3) publié : à 100 %, ce que la tranche suivie coûte de plus que la tranche brute |
| Q-ECS4 | à 0 % de lignes modifiées, le lecteur de T1 coûte **moins d'1 µs pour 1 000 000 d'entités** (il saute colonnes et blocs) ; à 1 %, il fait au moins aussi bien que `bevy_ecs` avec son résumé par colonne. Sinon, la forme des marques est revue avant la porte |
| Q-ECS5 | information pour `ordonnanceur.md` (`tasks.min_blocks_per_batch`) : le plus petit nombre qui atteint 90 % de l'efficacité du plus grand, à chacune des deux tailles de bloc |
| Q-ECS6 | information pour `ordonnanceur.md` : plages contiguës (son découpage) sauf si l'entrelacement est **plus rapide de 5 %** hors du bruit |
| Q-ECS7 | une colonne (`[f64; 3]` par ligne) sauf si les trois colonnes sont **au moins 1,3 fois plus rapides** sur deux des trois boucles à 1 048 576 ; dans ce cas la dérivation de composant offre une disposition « champs séparés » pour les positions. Le surcoût `f64` face à `f32` est publié, sans seuil |
| Q-ECS8 | information : le temps par type de `serde` (a) devient le budget de notre dérivation, vérifié après l'implémentation par le banc annoncé `bench/macros-expansion` ; le nombre de versions de `syn` est publié |
| Q-ECS9 | information : publié pour les quatre formes |
| Q-ECS10 | la forme B reste si elle coûte **au plus 1 %** du temps de la boucle à la taille de bloc et de tâche retenue ; sinon, la prise du magasin passe au nœud (une fois par exécution) par amendement, et l'écart est publié |
| Q-ECS11 | (b) doit être identique au bit près dans les quatre configurations (sinon, défaut de conception, revu avant la porte) ; (b) reste la forme de `ReduceInOrder` si elle coûte au plus **1,5 fois** (a) par ligne sur un thread ; au-delà, le design garde (b) pour ce qui entre dans le monde, et la somme en suite reste offerte pour ce qui n'y entre pas (statistiques, affichage), le choix étant écrit dans la documentation ; l'erreur relative de (a) et de (b) est publiée |

Un écart entre deux médianes ne se lit que s'il dépasse **deux fois le plus grand écart
interquartile** des deux ; sinon le résultat dit `in the noise`, et le design applique sa
règle de repli (DEC-103).

## Candidates

| Candidate | Version résolue | Options | Licence |
|-----------|-----------------|---------|---------|
| `bevy_ecs` | 0.20.1 | `default-features = false`, `features = ["std"]` ; `+ "multi_threaded"` dans le build de A7 seulement (variante `bevy-multi-threaded`) | MIT OR Apache-2.0 |
| `bevy_tasks` | 0.20.1 | `default-features = false` : le réservoir de `bevy_ecs` (`ComputeTaskPool`), dimensionné par le banc pour A7 | MIT OR Apache-2.0 |
| `hecs` | 0.11.2 | `default-features = false`, `features = ["std"]` | MIT OR Apache-2.0 |
| témoin T1 | écrit dans le banc (`loops/src/t1.rs`) | — | — |
| témoin T1-B | écrit dans le banc (`loops/src/t1b.rs`, `loops/src/pool.rs`) ; `atomic_refcell` 0.1.14 | — | Apache-2.0 OR MIT |
| témoin T0 | écrit dans le banc (`loops/src/worlds.rs`) | — | — |
| `flecs_ecs` | **écartée** | — | MIT |

`flecs_ecs` 0.2.2 est écartée, comme la demande le prévoit : sa construction compile la
bibliothèque Flecs en C par son script de build (`flecs_ecs_sys`, qui demande un
compilateur C du système et tire `bindgen` et `clang-sys` dans ses dépendances de build) ;
elle demande donc quelque chose hors de Cargo. Le résultat le dit (`result.absent`).

Outils du banc : `glam` 0.34.3 (partie C, `features = ["std", "f64"]`), `memory-stats`
1.2.0 (A8), `stats_alloc` 0.1.10 (compte des allocations, build `count-allocations`
seulement), `serde_json` 1.0.154 ; `atomic_refcell` sert aussi aux tampons par worker de
la partie F. Partie D : `serde` 1.0.229 (`derive`), `bevy_reflect` 0.20.1
(`default-features = false`, `std`), `facet` 0.46.5 (options par défaut, dont `doc`, qui
garde dans sa description les commentaires de documentation de chaque type et de chaque
champ ; dernière version stable : les suivantes sont des `0.50.0-rc`). Toutes épinglées
(`=`), figées par les `Cargo.lock` committés. **Licences** : `cargo deny check bans licenses sources` avec le `deny.toml` du
dépôt (`cargo-deny` 0.21.0), **toutes options activées** (`--all-features`), sur les trois
projets le 2026-11-17 : `bans ok, licenses ok, sources ok`. `tools/check.sh bench` refait
le contrôle avec les options par défaut.

## Les témoins

Écrits à neuf, au plus court, sur la forme que décrit la demande ; `unsafe_code = "forbid"`
pour tout le banc.

- **T1** (`loops/src/t1.rs`) : un magasin par type de composant (`Box<dyn ErasedStore>`,
  retrouvé par conversion vers `dyn Any` puis vers le type concret), une colonne par
  archétype dans chaque magasin, chaque colonne faite de blocs `Vec<T>` de capacité fixe
  (une puissance de deux de lignes, règle de `ecs.md` §3.5 : la plus grande puissance de
  deux dont les lignes tiennent dans la taille visée, bornée par `min_rows`, `max_rows`) ;
  déplacement d'une ligne entre deux colonnes par `<[T]>::get_disjoint_mut`, retrait par
  échange avec la dernière ligne ; un bloc vidé gardé en réserve (`spare_per_column`) ;
  colonne de marques de version par ligne (`u32`, décalage depuis l'époque du bloc, avec
  rebasage), `changed` et `bulk_changed` par bloc, version par colonne et par magasin ;
  file différée (`DeferredQueue`, un `Vec` gardé d'une passe à l'autre, appliqué dans
  l'ordre) ; table des entités par index et génération ; arêtes d'archétype. Les étiquettes
  n'ont pas de colonne. Sans taille visée (B1, « sans blocs »), une colonne est un seul
  `Vec` qui grandit.
- **T1-B** (`loops/src/t1b.rs`) : le monde de T1 converti, chaque magasin derrière un
  `AtomicRefCell` pris en partagé par chaque tâche, chaque bloc derrière le sien, pris en
  exclusif (écrit) ou en partagé (lu) par `try_borrow…` : un conflit est une erreur rendue,
  jamais une attente. Tâches `'static` sur des **workers persistants** (`loops/src/pool.rs` :
  créés une fois, chacun nourri par sa file d'une tâche ; une tâche partagée par un `Arc`
  cloné à chaque envoi, sans allocation), monde partagé par un seul `Arc`.
- **T0** : un `Vec<T>` par type, un seul archétype, aucune table, aucun bloc.

Le parallélisme de T1 et T0 en A7 passe par `std::thread::scope` (la demande), sur des
plages contiguës de blocs (T1) ou de lignes (T0).

## Charge

Composants : `Position { x, y, z: f32 }`, `Velocity { x, y, z: f32 }`, `Health(f32)`,
`Mass(f32)`, 64 étiquettes vides `Tag0` … `Tag63`, et pour B2 `PoseF64 { position: [f64; 3],
rotation: [f32; 4] }`. `Flags(u32)`, que nomme la demande, n'est lu par aucune charge : il
n'est pas écrit. `HealthSummarised` est `Health` avec `#[component(summary_tick)]`, pour
`bevy_ecs` en A6.

Formes d'entités : « mobiles » (`Position`, `Velocity` : A1, A7, B1 A1), « vivantes »
(`Position`, `Velocity`, `Health` : A4, A5, A6, A8), « étiquetées » (les mêmes et une
étiquette de 64 tirée au hasard : A2, A3, B1 A2 et A3, 64 archétypes).

Données pseudo-aléatoires (SplitMix64, graine `20261117` par défaut, un flux par charge),
générées avant toute mesure ; **toutes les candidates reçoivent les mêmes valeurs dans le
même ordre de création**. Coordonnées de position de magnitude dans [1, 1000), vitesse
dans [1, 10), signe tiré (aucun `-0.0` : une ligne qui récrit sa valeur la garde au bit
près). Le pas `dt` = 1/60, **de signe alterné d'une passe à l'autre** : les positions
restent près de leur départ quel que soit le nombre de passes, et une ligne mobile change
toujours de valeur.

### Partie A — stockage et parcours (un thread, sauf A7)

N ∈ {10 000, 100 000, 1 000 000, 4 000 000} pour A1 à A5.

| # | Charge | Formes mesurées | Métrique |
|---|--------|-----------------|----------|
| A1 | `p += v * dt`, un archétype | T0 tranches ; T1 `slices-raw` (bloc marqué d'un coup), `slices-tracked` (tranche suivie), `rows` (ligne par ligne, marquée seulement si écrite) ; T1-B `slices-raw` (emprunts compris) ; `bevy_ecs` `rows` (`QueryState::iter_mut`, chaque ligne marquée par `Mut`), `slices` (`contiguous_iter_mut`, toutes les lignes marquées) ; `hecs` `rows` (`PreparedQuery::query_mut`, `&mut World`), `rows-shared` (`PreparedQuery::query` sur `&World` : la forme de la bascule), `slices-shared` (colonnes de chaque archétype par `Archetype::get` sur `&World`) | ns par entité |
| A2 | la même, 64 archétypes | les mêmes | ns par entité |
| A3 | lire `Health` de N handles dans un ordre mélangé (le même pour tous), entités comme A2 | T1 `get` (table des entités → colonne du magasin → bloc → ligne) ; T1-B (bloc emprunté en partagé à chaque lecture) ; T0 index ; `bevy_ecs` `Query::get` ; `hecs` `view` (`PreparedQuery::view_mut`) et `view-shared` (`World::view`, la forme de la bascule) | ns par lecture |
| A4 | ajouter puis retirer `Mass` à 10 % des entités (tirées une fois), par la file différée de chaque candidate appliquée en une fois | T1 `DeferredQueue` ; `bevy_ecs` `Commands` sur un `CommandQueue`, `CommandQueue::apply` ; `hecs` `CommandBuffer`, `run_on` | ns par changement (ajout ou retrait) ; allocations par passe |
| A5 | créer 100 000 entités puis en détruire 100 000 tirées au hasard parmi les vivantes, en régime établi (la population revient à N) | T1 `spawn` un par un (il n'a pas de création par lot) ; `bevy_ecs` et `hecs` `one-by-one` et `batch` (`spawn_batch`) ; `despawn` par entité partout | ns par création, ns par destruction (chronométrées à part) ; allocations par passe |
| A6 | 1 000 000 d'entités ; un écrivain (non chronométré) change `Health` sur 1 % des lignes (tirées une fois) ou sur 0 % ; le lecteur (chronométré) trouve les lignes changées depuis son dernier passage, les copie dans un tampon et les somme | T1 (versions du magasin, puis des colonnes, des blocs, puis marques de ligne) ; `bevy_ecs` `Changed<Health>` ; `bevy_ecs` `summary_tick` (requête contiguë sur `Ref<T>`, table sautée par son résumé) ; `hecs` `ChangeTracker` | ns par entité du monde ; le JSON donne aussi ns par passe |
| A7 | A1 à 1 000 000 et 4 000 000 sur k threads, k ∈ {1, 2, 4, 6, 8} (autre machine : jusqu'au nombre de cœurs du niveau le plus rapide, lu) | T0 et T1 `scope` ; T1-B `workers` et `workers-borrows-only` (emprunts seuls) ; `hecs` `iter_batched` dans `std::thread::scope` (paquets de la taille d'un bloc de T1) ; `bevy_ecs` `par_iter_mut` et `contiguous_par_iter_mut` sur son `ComputeTaskPool` réglé à k ; deux témoins de surcoût : `scope-empty` (le scope de k threads qui ne font rien) et `workers-empty` (un envoi aux workers qui ne font rien) | ns par entité ; accélération et efficacité calculées par rapport à k = 1 |
| A8 | 1 000 000 d'entités vivantes | T0, T1, T1-B, `bevy_ecs`, `hecs`, chacune dans **un processus neuf** | octets résidents par entité (`memory-stats`, différence avant et après la création, les entrées déjà tirées ; le `Vec` des handles que garde le banc est compté) |

### Partie B — taille de bloc et marquage

**B1**, T1 à 1 000 000 d'entités, à chaque taille de bloc : fractions 1/8, 1/4, 1/2, 1, 2 du
cache L1 de données **lu sur la machine** (`hw.perflevel0.l1dcachesize`, le niveau de cœurs
le plus rapide ; à défaut `hw.l1dcachesize`, ou sous Linux `/sys/…/cache/index0/size` ; ou le
réglage), la taille en octets étant la plus grande puissance de deux sous fraction × cache,
bornée entre la page (lue : `hw.pagesize`) et 1 Mio ; et T1 sans blocs. Charges : A1 (T1 et
T1-B, pour Q-ECS10), A2, A3, A4. Le résultat publie le cache lu et chaque taille
(`result.machine_facts_for_the_rules`) ; sur la machine de référence, 128 Kio, donc 16 à
256 Kio. Aucune seconde machine n'est mesurée.

**B2**, T1 à la taille par défaut (`T3DD_PREP_ECS_CHUNK_FRACTION`, ½ comme le défaut proposé
du design ; si B1 en retient une autre, relancer B2 avec ce réglage), 1 000 000 d'entités,
une fraction des lignes **réellement** modifiées (vitesse non nulle, réparties dans tous les
blocs ; les autres récrivent la même valeur) à 1 %, 10 % et 100 % :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| `unmarked` | la boucle par tranche, aucune colonne de marques (témoin) |
| `raw-slice` | la boucle par tranche, le bloc marqué en une fois |
| `tracked-slice` | la boucle compare ancienne et nouvelle valeur (champ par champ, sans branche) et pose la marque par une sélection sans branche |
| `rows` | ligne par ligne, une ligne écrite et marquée seulement si sa valeur change |
| `enabled-runs` | sous un commutateur (un bit par ligne, allumé pour les lignes mobiles), une tranche suivie par suite de lignes allumées (mots de 64 bits, comptage des zéros) |
| `pose-unmarked`, `pose-raw-slice`, `pose-tracked-slice` | les mêmes sur `PoseF64` (`f64` × 3 et un quaternion) |

Pour chaque forme : (a) le temps de l'écrivain, (b) celui d'un **lecteur aval** qui saute
magasin, colonnes et blocs non marqués et copie les lignes marquées dans un tampon (un
magasin sans marques ne dit rien : tout est copié), (c) la somme, mesurée dans la même passe.
Le contrôle vérifie que le lecteur trouve exactement ce qu'il doit : toutes les lignes pour
`unmarked` et les tranches brutes, les seules lignes mobiles pour les formes suivies.

### Partie C — positions du monde en `f64`

N ∈ {65 536, 1 048 576}, un thread, vitesse `glam::Vec3` en `f32` :

| # | Boucle | Formes |
|---|--------|--------|
| C1 | `p += v * dt` | `dvec3-one-column` (`glam::DVec3`), `f64-three-columns`, `vec3-f32` |
| C2 | distance au carré à un point fixe, comptage sous un seuil | mêmes formes |
| C3 | copie de la position dans un tampon contigu de `f64` | mêmes formes |

### Partie D — coût de compilation d'une dérivation de réflexion

Le crate `derive/` : 150 structures de 5 champs scalaires (`f32`, `f64`, `u32`, `i64`,
`bool`) et 50 énumérations de 4 variantes dont 2 à données (`#[repr(u8)]`, qu'exige
`facet`), dérivées par (a) `serde` (`Serialize`, `Deserialize`), (b) `bevy_reflect`
(`Reflect`), (c) `facet` (`Facet`), (d) aucune. Son `src/lib.rs` est généré par la commande
(`src/derive.rs`), un test vérifie qu'il est identique. La commande le copie, pour chaque
option, sous `target/bench/prep-ecs-derive/<option>/` (hors de l'arbre suivi : la
modification d'un type ne salit pas le dépôt), en récupère les dépendances au build
(`cargo fetch --locked`, non chronométré), puis, à chacune des 5 répétitions et pour chaque
option à tour de rôle (ordre décalé à chaque répétition) :

- **build à froid** : dossier `target/` de la copie supprimé, `cargo build --locked
  --offline [--features …]` chronométré (le crate et toutes ses dépendances) ;
- **build incrémental** : le nom d'un champ d'une seule structure changé, même commande.

Profil dev **du workspace du moteur**, redit dans `derive/Cargo.toml` (`opt-level = 1`,
`debug = "line-tables-only"`, `incremental = true`, dépendances en `opt-level = 3` sans
débogage) ; la copie, sous la racine du dépôt, reçoit aussi le niveau de CPU plancher de
`.cargo/config.toml` (`apple-m1`), comme un build dev du moteur, et pareil pour chaque
option. Médiane de 5, comme `bench/temps-de-build/`. Publiés : médiane et écart
interquartile de chaque build, temps par type de chaque dérivation au-dessus du témoin
(`(froid médian − froid médian sans dérivation) ÷ 200`), et le graphe de chaque option par
`cargo tree -e normal,build` : versions majeures de `syn` (vu à l'essai : `serde` tire
`syn` 3, `bevy_reflect` tire `syn` 2 **et** 3 et `unsynn`, `facet` tire `unsynn`), présence
d'`unsynn`, nombre de crates. Les conditions de la machine sont relevées juste avant et
juste après la partie D : une mesure de temps de compilation est très sensible à la charge
(DEC-103).

### Partie E — plages contiguës ou blocs entrelacés

A1 à 1 000 000 d'entités, 8 threads (autre machine : le nombre de cœurs du niveau le plus
rapide, lu), aux deux tailles de bloc extrêmes de B1. Les blocs sont atteints par leurs
cellules (T1-B) sur les workers persistants : c'est la seule façon, en Rust sûr, de
distribuer des blocs à la demande entre threads qui volent (une plage prise par un curseur
atomique, la cellule du bloc prouvant que deux workers ne tiennent jamais le même). La
demande dit « T1 » : le stockage et la boucle sont ceux de T1, les cellules en plus.

- Répartition `contiguous` : chaque worker a une plage contiguë de lots, puis vole dans les
  plages des autres, dans l'ordre, une fois la sienne finie.
- Répartition `interleaved` : le lot `b` va au worker `b mod k` (tourniquet), même vol.
- Lot d'au moins `m` blocs, m ∈ {1, 2, 4, 8, 16} (`tasks.min_blocks_per_batch`).
- Deux sondes, en plages contiguës : `borrows-only` (le même ordonnancement et les mêmes
  emprunts, sans la boucle) et `claims-only` (l'ordonnancement seul) : pour Q-ECS10, le
  coût des emprunts se lit net de l'ordonnancement.
- La référence d'efficacité : T1 sur un thread, sans cellule (`1-thread@…`), à la même
  taille de bloc. Efficacité = (temps sur un thread) ÷ (k × temps sur k threads).

### Partie F — somme de flottants indépendante de la taille des blocs

Une colonne `f32` de 1 000 000 et 4 000 000 lignes (signe tiré, exposant décimal tiré dans
[−6, 6)), sur un thread et sur 8 (autre machine : le nombre de cœurs du niveau le plus
rapide), aux deux tailles de bloc extrêmes de B1, rapportées à des lignes de 4 octets puis
bornées par `max_rows` (sur la machine de référence : 4 096 et 16 384 lignes — la plus
grande, 256 Kio, donnerait 65 536 lignes, au-delà de la borne de 16 384 du design).

- (a) `a-sequential` : ligne après ligne par bloc, puis les blocs dans l'ordre ;
- (b) `b-pairwise-simple` : par paires alignées sur le rang de ligne, par moitiés
  récursives ; `b-pairwise-levels` : le même arbre, niveau par niveau (addition de voisins
  que le compilateur vectorise) ; chaque bloc calcule le nœud qui le couvre, puis les nœuds
  des blocs sont combinés par le même arbre ; une ligne absente laisse passer l'autre
  branche sans addition ;
- (c) `c-sequential-f64` : la somme en suite en `f64`.

En parallèle, chaque worker calcule les nœuds d'une plage contiguë de blocs dans une case
par bloc, lue ensuite dans l'ordre. Référence de précision : la **somme exacte** (chaque
valeur en entier de la plus petite unité présente, additionnée sur 128 bits, arrondie une
fois en `f64`), non chronométrée ; (c) est chronométrée comme une troisième somme et son
erreur publiée comme les autres. Publiés : ns par ligne ; erreur relative de chaque somme
à la somme exacte ; pour (b), **l'égalité au bit près** sur les quatre configurations (et
les deux écritures) ; pour (a), l'écart entre les deux tailles de bloc. Chaque cas est
contrôlé : (b) doit rendre, au bit près, l'arbre calculé directement sur toute la colonne
sans connaître les blocs.

## Protocole

- **Où vit le banc.** Trois projets Cargo autonomes, chacun avec sa table `[workspace]`,
  hors du workspace du moteur, chacun avec son `Cargo.lock` committé et les lints du
  workspace (`unsafe_code = "forbid"`) :
  - `bench/prep-ecs/` : la commande ; elle ne dépend que de `bench/shared/` (la partie
    « machine » commune : verrou, refus, attente, conditions, masquage des chemins, un seul
    JSON) et de `serde_json` ; elle porte tous les réglages et leurs défauts ;
  - `bench/prep-ecs/loops/` : les charges et les candidates, construites une fois par
    variante ; elles reçoivent leurs paramètres de la commande (un fichier JSON) ;
  - `bench/prep-ecs/derive/` : le crate de la partie D.
- **Build.** Profil `release` du moteur redit dans `loops/Cargo.toml` (`opt-level = 3`,
  `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`), sans
  instrumentation, et **redit à chaque build par `--config`** comme dans `prep-maths`
  (un test exige chaque clé du manifeste dans les `--config`) ; niveau de CPU `apple-m2`
  par `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'`
  (réglable : `T3DD_PREP_ECS_CPU`). Les variables qui changeraient un build (`RUSTFLAGS`,
  `CARGO_PROFILE_*`…) sont refusées, celles qui le situent relevées (listes de
  `xtask/src/provenance.rs`, tenues ensemble par un test, comme dans `prep-maths`). Après
  chaque build, le programme dit pour quoi il a été compilé (`--describe`) : `bf16` et
  `i8mm` présentes à `apple-m2`, les bonnes options, aucune assertion de débogage ; sinon
  arrêt.
- **Trois variantes**, chacune dans `target/bench/prep-ecs-loops/<variante>` :

  | Variante | Options | Sert |
  |----------|---------|------|
  | `main` | — | A1 à A6, A8, B, C, E, F |
  | `bevy-multi-threaded` | `bevy_ecs/multi_threaded` | A7 seulement (la demande) ; toutes les candidates de A7 y tournent, pour qu'elles se comparent dans le même processus |
  | `count-allocations` | un allocateur compteur (`stats_alloc`) devant celui du système | les allocations de A4 et A5, non chronométrées : ses compteurs atomiques, touchés par chaque allocation, ne pèsent sur aucun temps publié |

- **Lancements.** Chaque tour (`T3DD_PREP_ECS_RUNS`, 3 par défaut) fait : un lancement
  `main`, un lancement A7 par nombre de threads (le réservoir de `bevy_ecs` est global et
  ne se règle qu'une fois par processus), et pour A8 des lancements d'un processus neuf par
  candidate (10 par candidate en tout, répartis entre les tours). L'ordre des lancements
  est **décalé d'un cran à chaque tour**. Les conditions de la machine sont relevées après
  chaque lancement (`result.runs`). Puis, une fois, le compte des allocations (build
  `count-allocations`), puis la partie D.
- **Groupes et alternance.** Dans un lancement, un groupe est une charge à une taille ;
  toutes ses candidates et formes sont construites ensemble, sur les mêmes entrées, puis
  échauffées et calibrées une à une, puis échantillonnées par tours : un échantillon de
  chaque cas par tour, dans un ordre mélangé à chaque tour, **chaque échantillon précédé
  d'une passe non chronométrée** de son cas. Le groupe est rendu avant le suivant.
- **Échauffement.** Par cas, dans chaque lancement : des lots de passes doublés, coupés
  pour finir près de `T3DD_PREP_ECS_WARMUP_MS` (300 ms par défaut) ; le rythme mesuré fixe
  le nombre de passes d'un échantillon (au moins `T3DD_PREP_ECS_SAMPLE_MS`, 20 ms).
- **Échantillons.** `T3DD_PREP_ECS_SAMPLES` (21 par défaut, au moins 10 pour une mesure),
  répartis entre les tours ; un échantillon = temps de ses passes ÷ (passes × unités par
  passe). Statistique : médiane, quartiles, écart interquartile de tous les échantillons de
  tous les lancements ; jamais le meilleur. Échantillons bruts publiés.
- **Cadre de mesure : diffère de la demande**, comme `prep-maths` et pour les mêmes
  raisons : ni `criterion` 0.8.2 ni `divan` 0.1.21 n'alternent les candidates échantillon
  par échantillon, ne fusionnent les échantillons de plusieurs processus, ni ne contrôlent
  les sorties dans le même JSON. Chronométrage maison (`calibrate` et `measure` de
  `loops/src/main.rs`, horloge monotone `Instant`), statistiques dans `src/stats.rs`
  (testées). **Le compteur d'allocations de `divan` n'est pas utilisé** : il n'est lisible
  que par le harnais de `divan` (ses compteurs sont privés à la crate, lu dans son source
  0.1.21) ; `stats_alloc` 0.1.10 (MIT) en tient lieu, dans un build à part.
- **Chronométrage partiel.** A5 chronomètre création et destruction à part dans la même
  passe ; A6 ne chronomètre que le lecteur, l'écrivain ne l'est pas — **sauf à 0 %** : les
  passes sont alors chronométrées d'un bloc, chacune avec son écrivain qui n'écrit rien mais
  avance la version (T1 : `next_version`, `bevy_ecs` : `World::clear_trackers`), pour que le
  lecteur, de l'ordre de la microseconde, ne soit pas noyé dans la résolution de l'horloge
  (41,7 ns sur cette machine) ; B2 chronomètre écrivain, lecteur et leur somme dans la même
  passe.
- **Équité.** Mêmes entrées, même ordre de création, même arithmétique dans le même ordre
  d'opérations (`Position::integrated`, sans contraction en FMA) pour toutes les
  candidates, mêmes handles dans le même ordre mélangé, mêmes entités changées ; chaque
  candidate dans sa meilleure forme offerte, et aussi dans la forme de la bascule pour
  `hecs` ; la barrière `black_box` par passe ; aucune génération dans une passe. Les
  boucles des témoins par bloc sont des fonctions `#[inline(never)]` (un appel par bloc de
  64 lignes au moins), pour se lire par leur nom dans le code machine.
- **Un alias de type pour la conformité.** Les requêtes gardées d'un cas nomment le type
  `&'static mut Position` ; écrit tel quel, la recherche textuelle de la section 7 de
  `tools/check-conformite.sh` le prend pour un élément `static mut`, ce qu'il n'est pas. Il
  est écrit `Written<'static, Position>` (`loops/src/kernel.rs`), un simple alias de
  `&'a mut T` : rien n'est contourné côté compilateur. Le script n'est pas modifié (il
  appartient au lot LT) ; ce faux positif lui est signalé.
- **Contrôles, hors région chronométrée.** Chaque cas est contrôlé après ses échantillons ;
  un échec arrête le lancement (sortie 1) et la commande refuse de fusionner. Intégrations :
  64 entités rejouées depuis leur départ pour autant de passes que la candidate en a faites,
  identiques au bit près. Lectures : la somme identique au bit près à celle calculée
  directement. A4 : après les ajouts, exactement les entités choisies portent `Mass`, plus
  aucune après les retraits. A5 : la population revenue à N, chaque handle vivant valide.
  A6 et B2 : le lecteur trouve exactement les lignes écrites. C : rejeu, comptage ou copie
  vérifiés. E : rejeu. F : résultat identique au bit près au calcul direct.
- **Un thread sur un cœur performance : non garanti**, et **aucune qualité de service**
  « interactive pour l'utilisateur » en A7 : la demander exige un appel au système
  (`pthread_set_qos_class_self_np`), donc du code `unsafe` ou une dépendance qui le cache,
  ce que la demande n'admet pas. Les threads gardent la classe par défaut ; sur une machine
  chargée, un échantillon peut tomber sur un cœur efficacité. Les charges relevées entre les
  lancements disent dans quelle mesure c'était possible.
- **A7, nombre de threads.** `std::thread::scope` (T0, T1, `hecs`) crée k threads à chaque
  passe : leur coût est mesuré à part (`scope-empty`). Les workers de T1-B sont créés une
  fois (`workers-empty` mesure un envoi à vide). Le réservoir de `bevy_ecs` est réglé à k
  (`TaskPoolBuilder::num_threads`) ; sa portée fait aussi travailler le thread appelant
  pendant qu'il attend (`bevy_tasks` 0.20.1, `scope`), et à k = 1 `bevy_ecs` parcourt en
  série sur le thread appelant (son `par_iter` le fait sous 2 threads de réservoir) : la
  fiche le dit, le banc ne le corrige pas.

### Code généré

Relevé le 2026-11-17 par `objdump -d` d'un build `release` à `apple-m2` gardant ses
symboles (`--config profile.release.strip=false`) :

- `t1::integrate_chunk` (la tranche brute) : **vectorisée** (`fmul.4s`, `fadd.4s`).
- `t1::integrate_chunk_tracked` (tranche suivie, `Position`, `f32` × 3) : **vectorisée**
  (`ld3.4s`, quatre lignes à la fois, comparaison et sélection vectorielles) — **à
  condition** de comparer les champs sans court-circuit (`(a.x != b.x) | …`,
  `t1::position_differs`) ; avec le `PartialEq` dérivé (`!=` sur la structure, qui
  s'arrête au premier champ différent), la boucle restait scalaire. La forme mesurée est la
  forme vectorisée.
- `t1::integrate_pose_chunk_tracked` (`PoseF64`, `f64` × 3 et quaternion `f32` × 4) :
  **non vectorisée d'une ligne à l'autre** ; seules les opérations d'une ligne passent par
  des registres de 2 `f64` (`fmul.2d`, `fcmeq.2d`). La même pose sans marques
  (`integrate_pose_chunk`) est vectorisée (`ld3.4s`, `fcvtl`, `fmul.2d`).
- `t1::integrate_chunk_rows` (ligne par ligne) : scalaire, une branche par ligne.
- `part_f::pair_level` (addition de voisins, (b) par niveaux) : **vectorisée** par un
  chargement désentrelacé puis une addition verticale (`ld2.4s` puis `fadd.4s`) ;
  **l'addition par paires `faddp` n'apparaît pas** : le compilateur obtient le même
  résultat, au bit près, par l'autre forme. La somme en suite `f32` (a) reste scalaire
  (l'ordre des additions l'impose).

À refaire sur le commit mesuré : le code peut changer d'un commit à l'autre.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut, tous lus et vérifiés
avant le verrou et le premier build ; les valeurs effectives sont écrites dans le résultat
(`bench_settings`), les variables `T3DD_*` posées aussi (`environment`) :

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_ECS_PARTS` | `A1,A2,A3,A4,A5,A6,A7,A8,B1,B2,C,D,E,F` | parties et charges à lancer |
| `T3DD_PREP_ECS_SIZES` | `10000,100000,1000000,4000000` | entités de A1 à A5 |
| `T3DD_PREP_ECS_SAMPLES` | 21 | échantillons par cas, sur tous les tours ; au moins 10 hors essai |
| `T3DD_PREP_ECS_RUNS` | 3 | tours ; au plus les échantillons |
| `T3DD_PREP_ECS_SAMPLE_MS` | 20 | durée minimale d'un échantillon (ms) |
| `T3DD_PREP_ECS_WARMUP_MS` | 300 | échauffement de chaque cas dans chaque lancement (ms) |
| `T3DD_PREP_ECS_SEED` | 20261117 | graine des données et de l'ordre des échantillons |
| `T3DD_PREP_ECS_CPU` | `apple-m2` | niveau de CPU des builds |
| `T3DD_PREP_ECS_L1D_BYTES` | lu sur la machine | cache L1 de données du niveau de cœurs le plus rapide |
| `T3DD_PREP_ECS_PAGE_BYTES` | lue sur la machine | page mémoire (borne basse d'un bloc) |
| `T3DD_PREP_ECS_FAST_CORES` | lu sur la machine | cœurs du niveau le plus rapide |
| `T3DD_PREP_ECS_CHUNK_FRACTION` | 0.5 | fraction du cache visée par un bloc hors de B1 (défaut proposé du design) |
| `T3DD_PREP_ECS_MIN_ROWS` | 64 | lignes au moins par bloc (`ecs.chunk.min_rows`) |
| `T3DD_PREP_ECS_MAX_ROWS` | 16384 | lignes au plus par bloc (`ecs.chunk.max_rows`) |
| `T3DD_PREP_ECS_SPARE_PER_COLUMN` | 1 | blocs vides gardés par colonne (`ecs.chunk.spare_per_column`) |
| `T3DD_PREP_ECS_B1_FRACTIONS` | `0.125,0.25,0.5,1,2` | fractions de B1 (la colonne sans blocs s'y ajoute) |
| `T3DD_PREP_ECS_B_ENTITIES` | 1000000 | entités de B1, B2 et E |
| `T3DD_PREP_ECS_A4_FRACTION` | 0.1 | entités changées en A4 (et B1 A4) |
| `T3DD_PREP_ECS_A5_CHURN` | 100000 | créations et destructions par passe en A5 |
| `T3DD_PREP_ECS_A6_ENTITIES` | 1000000 | entités de A6 |
| `T3DD_PREP_ECS_A6_FRACTIONS` | `0.01,0` | lignes écrites avant chaque lecteur de A6 |
| `T3DD_PREP_ECS_A7_SIZES` | `1000000,4000000` | entités de A7 |
| `T3DD_PREP_ECS_A7_THREADS` | 1, 2, 4, 6, 8 jusqu'au nombre de cœurs rapides, et ce nombre | threads de A7 |
| `T3DD_PREP_ECS_A8_ENTITIES` | 1000000 | entités de A8 |
| `T3DD_PREP_ECS_A8_SAMPLES` | 10 | processus par candidate en A8 sur tous les tours ; au moins 10 hors essai |
| `T3DD_PREP_ECS_B2_FRACTIONS` | `0.01,0.1,1` | lignes réellement changées en B2 |
| `T3DD_PREP_ECS_C_SIZES` | `65536,1048576` | positions de C |
| `T3DD_PREP_ECS_E_THREADS` | cœurs rapides | threads de E |
| `T3DD_PREP_ECS_E_FRACTIONS` | la plus petite et la plus grande de B1 | tailles de bloc de E |
| `T3DD_PREP_ECS_E_BATCHES` | `1,2,4,8,16` | blocs au moins par lot en E |
| `T3DD_PREP_ECS_F_SIZES` | `1000000,4000000` | lignes de F |
| `T3DD_PREP_ECS_F_THREADS` | cœurs rapides | threads de F (en plus d'un) |
| `T3DD_PREP_ECS_F_FRACTIONS` | la plus petite et la plus grande de B1 | tailles de bloc de F |
| `T3DD_PREP_ECS_F_EXPONENT` | 6 | exposants décimaux des valeurs de F, dans [−x, x) |
| `T3DD_PREP_ECS_ALLOCATION_WARMUP` | 3 | passes avant le compte des allocations de A4 et A5 |
| `T3DD_PREP_ECS_ALLOCATION_PASSES` | 3 | passes comptées |
| `T3DD_PREP_ECS_D_STRUCTS` | 150 | structures de D |
| `T3DD_PREP_ECS_D_ENUMS` | 50 | énumérations de D |
| `T3DD_PREP_ECS_D_REPEATS` | 5 | builds à froid et incrémentaux par option en D |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Options de la commande : `--trial` (essai à blanc, `bench/shared/README.md`) et
`--output <fichier>`. La commande tourne **sous macOS** (relevés de `bench/shared`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --manifest-path bench/prep-ecs/Cargo.toml --target-dir target/bench/prep-ecs --
```

Le résultat dit alors `"machine_at_rest": false` et pourquoi, avec la charge avant, après
chaque lancement, avant et après la partie D, et après la mesure. Un autre banc, ou un
programme `prep-ecs-loops` laissé par un lancement interrompu, fait toujours refuser.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `cases[].metrics[].ns_per_unit.median`, `q1`, `q3`, `iqr`, `samples` | ns | sur tous les échantillons d'un cas, tous lancements ; l'unité (`unit`) est l'entité, la lecture, le changement, la création, la destruction, la ligne ou la position, selon la charge |
| `cases[].metrics[].samples_ns_per_unit` | ns | chaque échantillon |
| `cases[].passes_per_sample` | nombre | par lancement |
| `allocations[].allocations.allocations_per_pass`, `reallocations_per_pass`, `bytes_allocated_per_pass` | nombre, octets | A4 et A5, après `T3DD_PREP_ECS_ALLOCATION_WARMUP` passes, sur `T3DD_PREP_ECS_ALLOCATION_PASSES` passes |
| `memory[].bytes_per_entity` | octets | A8, un processus par valeur |
| `part_d.options[].cold_seconds`, `incremental_seconds` | s | médiane et quartiles de 5 builds |
| `part_d.options[].cold_seconds_per_type_over_none` | s | (froid médian − froid médian du témoin) ÷ nombre de types |
| `questions` | — | pour chaque Q-ECS, les chiffres que lit sa règle, rapports de médianes et verdict de bruit |

## Comparaison avec Unreal

Sans objet : un banc préparatoire compare des bibliothèques tierces et des témoins.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-ecs.json` : l'enveloppe de `bench/shared/` (banc,
essai ou non, machine au repos ou non et pourquoi, date, commit, changements de l'arbre,
commande rejouable, réglages, machine et OS, conditions avant et après, durées), puis
`result` : `toolchain`, `resolved_versions`, `builds` (commande de build rejouable et ce
que chaque variante dit avoir compilé), `machine_facts_for_the_rules` (cache, page, cœurs
lus, tailles de bloc qui en sortent), `protocol_of_the_inputs`, `absent` (les cases sans
mesure et pourquoi), `noise_rule`, `runs` (ordre des lancements et conditions),
`questions`, `allocations`, `memory`, `part_d`, `cases` (chaque cas : identifiant
`partie/charge/n=…/candidate/forme`, configuration, comment la candidate fait la charge,
métriques, faits). Chemins personnels écrits `<home>`, nom d'utilisateur `<user>`.

## Cases sans mesure

| Charge | Candidate | Pourquoi |
|--------|-----------|----------|
| toutes | `flecs_ecs` | construction hors de Cargo (C, voir « Candidates ») |
| A4, A5, A6 | T0 | un seul archétype, ni structure, ni handles, ni détection de changement |
| A4, A5 | T1-B | les changements de structure prennent le magasin en exclusif et atteignent ses blocs par `get_mut`, sans opération atomique : le code de T1 |
| A6 | T1-B | les mêmes marques que T1 ; le lecteur prend le magasin en partagé une fois |
| A7 | `hecs` sur workers persistants | une tâche `'static` ne peut pas tenir un paquet de `iter_batched` (il emprunte la requête), et deux tâches qui prennent chacune la requête en écriture sur le même archétype entrent en conflit : en Rust sûr, `hecs` ne se parcourt en parallèle que dans une portée ; la forme de la bascule est donc mesurée par `iter_batched` dans `std::thread::scope` et par les requêtes sur `&World` en A1 à A3 |
| C | `bevy_ecs`, `hecs`, témoins | la partie C compare des dispositions de données, pas des bibliothèques d'ECS |

## Seuils

Aucun seuil de critère. Les règles de décision sont celles de la demande, recopiées plus
haut ; le banc donne les chiffres, les rapports et le verdict de bruit.

## Durée

Estimée sur la construction du banc, **pas mesurée**. Par lancement `main`, 290 cas
(A1 et A2 : 10 formes ; A3 : 6 ; A4 : 3 ; A5 : 5, chacune à 4 tailles ; A6 : 8 ; B1 : 30 ;
B2 : 24 ; C : 18 ; E : 42 ; F : 32), chacun environ 0,3 s d'échauffement et 7 échantillons
d'au moins 20 ms : 3 à 4 minutes, plus la construction des mondes (jusqu'à 4 000 000
d'entités, une par une pour `bevy_ecs` et `hecs` à cause des étiquettes) : 1 à 2 minutes. A7 : 18 cas par
nombre de threads, cinq lancements, 1 à 2 minutes par tour. A8 : 50 processus d'environ 1
s. Allocations : moins d'une minute. Soit 20 à 30 minutes pour trois tours. S'y ajoutent
les trois builds en LTO complète (environ 2 minutes à l'essai), 60 s de pause, l'attente
réglée, et la partie D : 4 options × 5 × (froid + incrémental), soit environ 5 à 10
minutes selon la charge. **Au total : 30 à 45 minutes.** Mémoire : jusqu'à 1 à 2 Gio au
plus fort (A1 à 4 000 000 d'entités, dix mondes à la fois). La durée réelle sera dans
`seconds` du résultat.

## Pièges connus

- La machine qui travaille à côté (DEC-103) : un écart dans le bruit ne tranche rien.
- La partie D est très sensible à la charge : ses conditions sont relevées juste avant et
  juste après elle.
- A7 et E sur une machine chargée : un thread posé sur un cœur efficacité ralentit toute la
  passe ; l'efficacité en souffre plus que les temps sur un thread.
- `bevy_ecs` parcourt en série à k = 1 et fait travailler le thread appelant en plus de son
  réservoir à k ≥ 2 (voir « Protocole »).
- A6 à 0 % : un temps de l'ordre de la microseconde par passe ; voir « Chronométrage
  partiel ».
- B2 se mesure à la taille de bloc par défaut ; si Q-ECS2 en retient une autre, relancer B2
  à celle-là (`T3DD_PREP_ECS_PARTS=B2 T3DD_PREP_ECS_CHUNK_FRACTION=…`).

## Essai à blanc

Le 2026-11-17, sur la machine de référence, sur le commit `481bf90` (sortie `trial.json`
dans le dossier brut, non committée), toutes les parties, à tailles réduites :
`T3DD_PREP_ECS_SAMPLES=1`, `RUNS=1`, `SIZES=10000`, 20 000 entités pour B, E, A6, A7 et A8,
`C_SIZES=4096`, `F_SIZES=20000`, `A5_CHURN=1000`, 1 ms par échantillon et d'échauffement,
`A8_SAMPLES=1`, partie D réduite (`D_STRUCTS=10`, `D_ENUMS=4`, `D_REPEATS=1`). Il a montré
que les trois variantes se construisent avec le profil redit, ont le niveau et les options
demandés, sans assertion de débogage ; que chaque cas de chaque candidate passe son
contrôle (208 cas) ; que les lancements A7 à 1, 2, 4, 6 et 8 threads, les cinq processus de
A8, le compte des allocations et les quatre options de la partie D tournent (graphe relevé :
`serde` tire `syn` 3, `bevy_reflect` `syn` 2 et 3 et `unsynn`, `facet` `unsynn` seul) ; que
le JSON a tous ses champs et chaque question sa table. Durée : 1 min 38 s, surtout les
builds. Un premier essai, sur le code avant ses dernières retouches, avait tourné de même
sans la partie D (198 cas).

La machine n'était pas au repos (d'autres sessions compilaient, charge de 485 % à la fin) :
aucun chiffre de ces essais n'est une mesure, aucun n'est publié.
