# Demande de bancs préparatoires — design `ecs.md` (P1)

Auteur : l'architecte de `docs/design/ecs.md`, le 2026-11-17 ; version à jour de la relecture de conformité du design (quatrième version : DEC-105, tranches suivies, découpage laissé à l'ordonnanceur, somme de flottants par arbre aligné, Q-ECS11) ; puis, le 2026-11-18, la toolchain 1.100.0 (DEC-118) et la mesure avec les réponses de l'auteur (dernière section). Ce fichier se lit seul ; il est versé ici, dans `docs/plan/P1-bancs-preparatoires/ecs.md`. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `core.md`**
(`docs/plan/P1-bancs-preparatoires/core.md`, section « Contraintes communes ») : aucune logique du moteur,
aucun `unsafe` dans le code du banc, aucun nom venu du moteur de référence ; profil `release` du workspace,
sans instrumentation, niveau de CPU `apple-m2`, toolchain Rust 1.100.0 (DEC-118, celle du
dépôt) ; mesure lancée dès que le banc est prêt,
même si la machine travaille à côté (DEC-103), avec les conditions de la machine relevées
avant et après et dites dans la fiche ; médiane d'au moins 10
échantillons, écart interquartile publié, écart lisible seulement au-delà de deux fois le
plus grand écart interquartile ; `criterion` 0.8.2 ou `divan` 0.1.21 ; projet Cargo autonome
**exclu du workspace** ; sortie JSON dans `bench/resultats/P1/prep-ecs.json` et fiche
`README.md`. Un seul banc à la fois sur la machine : celui-ci passe après `prep-maths` et
`prep-memoire`.

Un banc : `bench/prep-ecs/`, six parties.

| Partie | Tranche | Priorité |
|--------|---------|:---:|
| A | stockage des composants : écrire le nôtre en Rust sûr, ou partir d'une bibliothèque | 1 |
| B | taille de bloc, coût du marquage des changements par ligne | 1 |
| C | disposition des positions du monde en `f64` | 2 |
| D | coût de compilation d'une dérivation de réflexion (le budget de la nôtre) | 2 |
| E | parcours parallèle : plages contiguës ou blocs entrelacés | 2 |
| F | somme de flottants dont le résultat ne dépend pas de la taille des blocs | 2 |

## Candidates

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `bevy_ecs` | 0.20.1 | `default-features = false`, `features = ["std"]` ; `+ "multi_threaded"` pour A7 seulement | tables par archétype, colonnes qui grandissent par réallocation (`storage/blob_array.rs`) ; versions de changement par ligne sur 32 bits et, depuis 0.20, un résumé par colonne (`#[component(summary_tick)]`) ; son parcours parallèle passe par son propre réservoir de threads (`ComputeTaskPool`) : le banc le dit dans la fiche |
| `hecs` | 0.11.2 | `default-features = false`, `features = ["std"]` | tables par archétype, colonnes contiguës qui grandissent par copie (`archetype.rs`, `grow_exact`) ; requêtes concurrentes sur `&World` par emprunts atomiques ; pas de détection de changement intégrée (`ChangeTracker` compare des copies et exige `&mut World`) ; parcours par lots (`iter_batched`) |
| témoin T1 « colonnes par type, en blocs, Rust sûr » | écrit dans le banc, `#![forbid(unsafe_code)]` | — | **boucle de référence** au sens de la demande de `core.md` : un magasin par type de composant (`Vec` de colonnes, une par archétype), chaque colonne faite de blocs `Vec<T>` de capacité fixe ; déplacement d'une ligne entre deux colonnes par `<[T]>::get_disjoint_mut` ; accès typé par `dyn Any` (conversion d'un objet de trait vers `dyn Any`, stable depuis Rust 1.86) ; une colonne de marques de version par ligne (`u32`, décalage depuis une époque par bloc) activable ; parallélisme par `std::thread::scope` sur des plages de blocs. L'architecte a compilé et testé cette forme dans un essai hors du dépôt (8 tests, toolchain 1.99.1 à la date de l'essai, avant DEC-118, édition 2024, `unsafe_code = "forbid"`) ; l'agent l'écrit à neuf, au plus court, et le banc se construit en Rust 1.100.0 (DEC-118) |
| témoin T1-B « le même, blocs derrière des emprunts vérifiés à l'exécution » | écrit dans le banc ; `atomic_refcell` 0.1.14 (Apache-2.0 OR MIT, aucune dépendance) | — | la forme retenue par le design (§3.9, forme B, alignée sur `ordonnanceur.md`) : magasins derrière `AtomicRefCell`, pris en partagé par chaque tâche ; chaque bloc derrière son `AtomicRefCell`, pris en exclusif (écrit) ou en partagé (lu) ; tâches `'static` sur des threads **persistants** (créés une fois, nourris par une file), monde partagé par un seul `Arc` ; l'architecte a compilé et testé cette forme (essai B, 3 tests) |
| témoin T0 « un `Vec<T>` par type, un seul archétype » | écrit dans le banc | — | borne haute du parcours : aucune table, aucun bloc |
| `flecs_ecs` | 0.2.2 | défaut | **pour information seulement**, et seulement si sa construction ne demande rien hors de Cargo (bibliothèque C compilée par son script de build) ; sinon l'écarter et le dire |

Licences : `bevy_ecs` 0.20.1 (`std`, `multi_threaded`), `hecs` 0.11.2 et `glam` 0.34 résolus
ensemble le 2026-11-17, `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : **licenses ok**.
L'agent refait le contrôle avec les options exactes du banc (`flecs_ecs` compris s'il le
garde).

Composants des charges : `Position { x, y, z: f32 }`, `Velocity { x, y, z: f32 }`,
`Health(f32)`, `Mass(f32)`, `Flags(u32)`, et pour la fragmentation 64 étiquettes vides
(`Tag0` … `Tag63`). Données à graine fixe, mêmes entrées pour toutes les candidates.

## Partie A — stockage et parcours (priorité 1)

Un thread sur un cœur performance, sauf A7. N ∈ {10 000, 100 000, 1 000 000, 4 000 000}.

| # | Charge | Métrique |
|---|--------|----------|
| A1 | parcourir N entités `Position`, `Velocity` : `p += v * dt` ; un archétype | ns par entité |
| A2 | même chose avec N entités réparties sur 64 archétypes (chaque entité porte une étiquette `TagK`, K tiré au hasard) | ns par entité |
| A3 | lire `Health` de N handles tirés au hasard (ordre mélangé), entités réparties comme A2 | ns par lecture |
| A4 | ajouter puis retirer `Mass` à 10 % des entités, tirées au hasard, par une file différée de la candidate (son tampon de commandes) appliquée en une fois | ns par changement ; allocations du tas par passe après échauffement (compteur de `divan`) |
| A5 | créer 100 000 entités `Position`, `Velocity`, `Health`, puis en détruire 100 000 tirées au hasard, en régime établi | ns par création, par destruction ; allocations par passe |
| A6 | 1 000 000 d'entités ; un « écrivain » modifie `Health` sur 1 % des lignes (tirées au hasard) ou sur 0 % ; un « lecteur » trouve les lignes changées depuis son dernier passage | ns pour le lecteur, à 1 % et à 0 % ; T1 avec son résumé par bloc et par colonne, `bevy_ecs` avec `Changed<Health>` (avec et sans `summary_tick`), `hecs` avec `ChangeTracker` |
| A7 | A1 à 1 000 000 et 4 000 000 d'entités sur 1, 2, 4, 6, 8 threads placés sur les cœurs performance de la machine de référence (sur une autre machine : de 1 au nombre de cœurs du niveau le plus rapide, lu, DEC-105) (qualité de service « interactive pour l'utilisateur » si le cadre le permet sans `unsafe`, sinon le dire) | accélération et efficacité (accélération ÷ threads) ; T1 et T0 par `std::thread::scope`, T1-B par ses threads persistants (et le temps des emprunts seuls, rapporté au temps de la boucle), `hecs` par `iter_batched` dans `std::thread::scope`, `bevy_ecs` par `par_iter` sur son réservoir réglé au même nombre de threads |
| A8 | mémoire de 1 000 000 d'entités `Position`, `Velocity`, `Health` | octets résidents par entité (différence de mémoire résidente avant et après, `memory-stats`) |

## Partie B — taille de bloc et marquage (priorité 1)

**B1, taille de bloc, exprimée en fraction du cache** (DEC-105 : le design en fait une règle,
`auto` = une fraction du cache de données de premier niveau des cœurs de frame). T1 seul.
Fractions : 1/8, 1/4, 1/2, 1, 2 du cache L1 de données du niveau de cœurs où tourne le banc,
**lu sur la machine** (`hw.perflevel0.l1dcachesize` sur la machine de référence : 128 Kio, donc
16 à 256 Kio), et T1 sans blocs (une colonne contiguë). Pour chaque fraction : A1, A2, A3, A4 à
1 000 000. La fiche publie le cache lu et la taille en octets qui en sort. Si l'agent a accès à
une seconde machine d'un autre cache (aucune n'est exigée), il refait B1 pour information.

**B2, coût du marquage, à l'écriture et en aval** (une boucle vectorisée qui marquerait tout le bloc rendrait « changé » tout ce qu'elle touche). T1, à
la taille retenue, 1 000 000 d'entités, quatre formes d'écriture de `Position` :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| sans marques | la boucle par tranche, aucune colonne de marques (témoin) |
| tranche brute | la boucle par tranche, le bloc marqué en une fois |
| tranche suivie | la boucle compare l'ancienne et la nouvelle valeur et pose la marque de la ligne par une sélection sans branche (`marque = si différent { version } sinon { marque }`) ; l'agent relève si elle se vectorise (code machine), pour `Position` (`f32` × 3) et pour une position `f64` × 3 avec un quaternion |
| ligne par ligne | un accès qui marque la ligne seulement quand on l'écrit vraiment |
| suites allumées | sous un commutateur, une tranche suivie par suite de lignes allumées |

Pour chaque forme, des lignes **réellement** modifiées réparties dans tous les blocs à 1 %,
10 % et 100 % (les autres récrivent la même valeur) ; on mesure : (a) le temps de l'écrivain ;
(b) le temps d'un **lecteur aval** qui ne traite que les lignes marquées depuis son dernier
passage (il lit les marques, saute les blocs non marqués, copie les lignes marquées dans un
tampon : ce que font la propagation et l'extraction) ; (c) la somme des deux.

## Partie C — positions du monde en `f64` (priorité 2)

Pas de chevauchement avec `prep-maths` M9 (conversion relative à la caméra), qui reste la
référence pour la conversion. N ∈ {65 536, 1 048 576}, un thread.

| # | Boucle | Formes |
|---|--------|--------|
| C1 | intégrer `p += v * dt` (vitesse `f32`, position du type indiqué) | `glam::DVec3` en colonne (AoS) ; trois colonnes `f64` séparées (SoA) ; `glam::Vec3` (`f32`) pour comparaison |
| C2 | distance au carré de chaque position à un point, comptage sous un seuil | mêmes formes |
| C3 | lire la position et l'écrire dans un tampon contigu de `f64` (ce que ferait une extraction) | mêmes formes |

## Partie D — coût de compilation d'une dérivation de réflexion (priorité 2)

Un crate de 200 types (150 structures de 5 champs scalaires, 50 énumérations de 4 variantes
dont 2 à données), dérivés par : (a) `serde` 1.0.229 (`Serialize`, `Deserialize`, dérivation
sur `syn` 3) ; (b) `bevy_reflect` 0.20.1 (`Reflect`, dérivation sur `syn` 2) ; (c) `facet`
0.46.5 (dernière version stable, dérivation sur `unsynn`) ; (d) aucun (témoin). Mesures : build
à froid du crate et de ses dépendances, build incrémental après la modification d'un seul
type, en profil dev (C-1) ; nombre de versions majeures de `syn` dans l'arbre. Les mêmes règles
de mesure que le banc `bench/temps-de-build/` (médiane de 5), avec la réserve de DEC-103 :
une mesure de temps de compilation est très sensible à la charge de la machine, la fiche dit
de combien elle était chargée.

## Partie E — parcours parallèle : plages contiguës ou blocs entrelacés (priorité 2)

T1, A1 à 1 000 000, 8 threads (sur une autre machine : le nombre de cœurs du niveau le plus
rapide). Deux répartitions : chaque thread prend une plage contiguë de blocs (vol seulement en
fin de plage) ; ou les blocs sont distribués un à un, en tourniquet. Plus le nombre minimal de
**blocs** par lot (l'élément que l'ordonnanceur découpe, `tasks.min_blocks_per_batch`) : 1, 2,
4, 8, 16, à deux tailles de bloc. Le résultat va à `ordonnanceur.md` : le découpage est le
sien.

## Partie F — somme de flottants indépendante de la taille des blocs (priorité 2)

Une colonne `f32` de N = 1 000 000 et 4 000 000 lignes (valeurs tirées d'une graine fixe, de
signes et d'ordres de grandeur mêlés), sur un thread puis sur 8 threads (autre machine : le
nombre de cœurs du niveau le plus rapide), à deux tailles de bloc (la plus petite et la plus
grande de la partie B1). Trois sommes : (a) en suite, ligne après ligne, par bloc, puis les
blocs dans l'ordre (témoin le plus rapide) ; (b) **par paires alignées sur le rang de ligne** :
la ligne 2i avec la ligne 2i+1, puis les paires deux à deux, chaque bloc calculant le nœud de
l'arbre qui le couvre, puis les blocs combinés par le même arbre ; écrite en Rust sûr, d'abord
simple, puis en laissant le compilateur vectoriser l'addition de voisins (relever dans le code
machine si l'addition par paires `faddp` apparaît) ; (c) la somme exacte en `f64` (référence
de précision). Mesures : ns par ligne ; erreur relative à (c) ; et, pour (b), **l'égalité au
bit près** du résultat aux deux tailles de bloc et à 1 et à 8 threads (pour (a), l'écart entre
les deux tailles de bloc).

## Ce que chaque mesure tranche, et la règle qui décidera

Les questions portent le préfixe `Q-ECS` pour ne pas se confondre avec celles de
`prep-memoire`.

| Question | Comparaison | Règle de décision (écrite dans le design, `[à mesurer : banc préparatoire prep-ecs, Q-ECS…]`) |
|----------|-------------|---------------------------------------------------------------|
| Q-ECS1 : le stockage des composants s'écrit-il chez nous, en Rust sûr ? | T1 face à la meilleure de `bevy_ecs` et `hecs`, A1, A2, A3, A7 (opérations chaudes) et A4, A5 (changements de structure) | **D'abord la capacité** (table du design, §10) : aucune bibliothèque ne gagne sur sa seule vitesse. Puis, **décidé (DEC-114)** : T1 est retenu s'il est **à 10 % près** de la meilleure sur chaque opération chaude ; au-delà, **le seul stockage est pris à une bibliothèque éprouvée** (`ecs.md` §10, « Si le seul stockage bascule »), sans question au mainteneur et sans `unsafe` chez nous. **Lectures de l'architecte, à confirmer par le mainteneur** (DEC-114 ne les dit pas) : (a) T1 doit aussi être **à 25 % près** sur les changements de structure, et au-delà la même bascule s'applique ; (c) avant la bascule, l'agent qui conduit le chantier fait optimiser le témoin et remesure une fois, puis la bascule prend la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres ; (b) si aucune candidate admissible ne fait mieux que le témoin optimisé, notre stockage reste et l'écart est publié. Pour cela, le banc mesure `hecs` aussi dans la forme qu'aurait la bascule : accès concurrent par `&World`, parcours par paquets sur nos workers |
| Q-ECS2 : quelle **fraction** du cache L1 de données vise un bloc ? | partie B1, A1 à A4 | la plus **petite** fraction dont A1 et A2 sont à 5 % du meilleur temps, si A4 n'y est pas plus de 10 % au-dessus du meilleur ; c'est le défaut de `ecs.chunk.l1_fraction` (la taille en octets en sort sur chaque machine) |
| Q-ECS3 : la tranche suivie est-elle la forme par défaut, et le marquage par ligne le défaut ? | partie B2 | (1) la **tranche suivie** est la forme par défaut des boucles par tranche si son écrivain coûte au plus 10 % de plus que la tranche brute, **ou** si la somme écrivain + lecteur aval est plus petite que celle de la tranche brute à 1 % et à 10 % ; sinon, la tranche brute reste la forme par défaut et la tranche suivie se déclare ; (2) le marquage par ligne est le défaut si la ligne par ligne coûte au plus 10 % de plus que sans marques ; sinon le défaut devient le marquage par bloc, et le marquage par ligne reste déclaré pour les composants répliqués et spatiaux ; (3) publié : à 100 %, ce que la tranche suivie coûte de plus que la tranche brute |
| Q-ECS4 : la détection de changement à trois niveaux tient-elle ses promesses ? | A6 | à 0 % de lignes modifiées, le lecteur de T1 coûte **moins d'1 µs pour 1 000 000 d'entités** (il saute colonnes et blocs) ; à 1 %, il fait au moins aussi bien que `bevy_ecs` avec son résumé par colonne. Sinon, la forme des marques est revue avant la porte |
| Q-ECS5 : combien de blocs au moins par lot ? | partie E | information pour `ordonnanceur.md` (`tasks.min_blocks_per_batch`) : le plus petit nombre qui atteint 90 % de l'efficacité du plus grand, à chacune des deux tailles de bloc |
| Q-ECS6 : plages contiguës ou blocs entrelacés ? | partie E | information pour `ordonnanceur.md` : plages contiguës (son découpage) sauf si l'entrelacement est **plus rapide de 5 %** hors du bruit |
| Q-ECS7 : les positions `f64` en une colonne ou en trois ? | partie C | une colonne (`[f64; 3]` par ligne) sauf si les trois colonnes sont **au moins 1,3 fois plus rapides** sur deux des trois boucles à 1 048 576 ; dans ce cas la dérivation de composant offre une disposition « champs séparés » pour les positions. Le surcoût `f64` face à `f32` est publié, sans seuil |
| Q-ECS8 : quel budget de compilation pour notre dérivation de réflexion ? | partie D | information : le temps par type de `serde` (a) devient le budget de notre dérivation, vérifié après l'implémentation par le banc annoncé `bench/macros-expansion` ; le nombre de versions de `syn` est publié |
| Q-ECS9 : que coûte la mémoire par entité ? | A8 | information : publié pour les quatre formes |
| Q-ECS10 : que coûtent les emprunts vérifiés à l'exécution (forme B) ? | T1-B face à T1, A1 et A7, et parties B1 et E (taille de bloc, blocs par lot) | la forme B reste si elle coûte **au plus 1 %** du temps de la boucle à la taille de bloc et de tâche retenue ; sinon, la prise du magasin passe au nœud (une fois par exécution) par amendement, et l'écart est publié |
| Q-ECS11 : que coûte une somme de flottants qui ne dépend pas de la taille des blocs ? | partie F | (b) doit être identique au bit près dans les quatre configurations (sinon, défaut de conception, revu avant la porte) ; (b) reste la forme de `ReduceInOrder` si elle coûte au plus **1,5 fois** (a) par ligne sur un thread ; au-delà, le design garde (b) pour ce qui entre dans le monde, et la somme en suite reste offerte pour ce qui n'y entre pas (statistiques, affichage), le choix étant écrit dans la documentation ; l'erreur relative de (a) et de (b) est publiée |

**Depuis DEC-130 (2026-11-18)**, les seuils relatifs de cette table (10 %, 25 %, 5 %, 90 %, 1,3 fois,
1 %, 1,5 fois) ne protègent plus l'option en place : l'option plus rapide au-delà du bruit est prise,
quelle que soit la taille du gain. Chaque règle relue est dans « Second tour (DEC-128) », plus bas ;
les budgets absolus (1 µs à 0 % en Q-ECS4, budget de `serde` en Q-ECS8) restent.

## Ce que l'architecte attend en retour

Pour chaque question `Q-ECS…`, la réponse que donne la règle, avec les chiffres (médiane,
écart interquartile, N, threads, archétypes) et le chemin du résultat JSON. Le design
`docs/design/ecs.md` porte chaque choix marqué `[à mesurer : banc préparatoire prep-ecs,
Q-ECS…]` et dit, en une phrase, la règle de chaque question (son §12, « Choix décidés par un banc préparatoire ») ; il y reporte les réponses, par amendement, avant la porte.

## Mesure et réponses de l'auteur de la demande (2026-11-18)

**Mesuré** : `bench/resultats/P1/prep-ecs.json` (fiche `bench/prep-ecs/README.md`), commit
`4979a19`, Rust 1.100.0, MacBook Pro M2 Max, le 2026-11-18, **machine pas au repos** (charge des
autres programmes de 629 % à la lecture qui a lancé la mesure, 549 % au relevé d'avant, 376 à 1 127 % après les 69 premiers lancements, 166 % après la partie D, 167 % à la fin ; lancé
avec `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, DEC-103). Les réponses des
règles, avec leurs chiffres, sont dans `docs/design/ecs.md` §12, « Résultats de `prep-ecs` ».

**Les deux questions que la fiche pose à l'auteur de la demande**, tranchées avec les chiffres :

1. **Le verdict de Q-ECS1 en A7 garde-t-il le coût de la pose de la classe dans les threads de
   scope ?** Oui, il la garde, comme la règle le veut (« chaque thread qui calcule »). La question
   ne change aucun verdict : la pose seule (`scope-empty` moins `scope-empty-unposed`) est dans le
   bruit aux dix points (−1,5 à +15 µs par passe, EIQ de 19 à 81 µs là où des threads sont créés),
   et la seule ligne A7 hors des 10 % au-delà du bruit est à un thread, où aucun thread n'est créé.
   Le coût de **création** des threads (31 à 115 µs par passe), que l'ordonnanceur du design ne
   paie pas, reste publié à côté de chaque ligne, avec la forme B sur workers persistants.
2. **Q-ECS5, une référence commune** (le même ordonnanceur sur un worker au plus grand lot
   minimal) plutôt qu'une référence par lot : **retenue**, c'est la lecture voulue : avec une
   référence par lot, le coût propre des petits lots se retrouve des deux côtés du rapport et
   s'efface, alors que c'est lui que la règle doit voir. L'autre lecture, publiée à côté, donne ici
   les mêmes nombres (8 blocs à 16 Kio, 1 bloc à 256 Kio).

**Lectures de règle restées au mainteneur** (questions 6 et 7 de `ecs.md` §13) : le tour
d'optimisation du témoin et la seconde mesure avant la bascule de DEC-114 (lecture (c) de
Q-ECS1) ; et, pour Q-ECS2, Q-ECS3 (1), Q-ECS4 (à 1 %) et Q-ECS10, toutes dans le bruit, la
lecture « le défaut écrit reste, et se remesure ». Le mainteneur a répondu (a) aux deux le
2026-11-18 (DEC-128) : la consigne du second tour suit.

## Second tour (DEC-128)

Consigne pour l'agent de mesures (rôle `mesures`, modèle `opus` : il modifie le banc). Décision :
DEC-128 (questions 6 et 7 de `docs/design/ecs.md`, réponses (a)). Le banc reste celui de la
première mesure, `bench/prep-ecs/`, avec ses contraintes (aucun `unsafe`, aucune logique du moteur,
aucun nom venu du moteur de référence, Rust 1.100.0, profil `release`, `apple-m2`, alternance des
cas, contrôles hors chronométrage) ; il passe par la relecture complète et la conformité avant la
mesure (DEC-078), comme la première fois. L'architecte n'écrit rien dans `bench/`.

### Les trois corrections de la maquette T1

Ce sont trois écarts de la maquette au design (`ecs.md` §3.5, §3.7, §3.8), pas des changements du
design. La forme actuelle de chaque charge **reste mesurée**, sous son nom, à côté de la forme
corrigée : la fiche publie les deux, et la règle lit la meilleure forme de T1, comme au premier tour.

1. **Lecture par handle (A3).** Aujourd'hui, `t1/get` fait : table des entités (génération,
   archétype, ligne) → table archétype → colonne du magasin (`column_of`) → liste des blocs de la
   colonne → bloc → ligne. Correction : la **requête préparée** du design. Une fois par passe (par
   exécution du système, hors de la boucle), la requête construit, pour le type lu, une table
   indexée par archétype qui donne directement la liste des blocs de sa colonne (ou « absent ») ;
   chaque lecture fait alors : table des entités → table préparée → bloc → ligne, génération
   toujours comparée. Nouvelle forme `t1/get-prepared` (et `t1b/get-prepared` : un emprunt partagé
   par bloc, comme aujourd'hui). La construction de la table est chronométrée avec la passe.
2. **Rangement des paquets (A1, A2, A7, B1).** Aujourd'hui, chaque bloc est un `Vec<T>` alloué à
   part. Correction : les blocs d'une colonne sont rangés **côte à côte, par segments** de
   `T3DD_PREP_ECS_SEGMENT_BLOCKS` blocs (réglage du banc, défaut 16, une puissance de deux ; 1
   redonne la forme actuelle) : un segment est un seul `Vec<T>` de capacité fixe, jamais
   réalloué ; un bloc est une plage de lignes de son segment, atteinte par découpage de tranche
   (`split_at_mut`, `chunks_mut`), en Rust sûr ; la colonne grandit d'un segment, jamais par
   réallocation de toute la colonne (D15 tenu) ; les marques, versions et époques restent par bloc.
   Nouvelles formes `t1/slices-raw-segmented` (A1, A2, A7, B1 à chaque fraction) et la même en
   A7. Pour T1-B, seulement si c'est faisable sans `unsafe` avec un emprunt par bloc ; sinon T1-B
   garde ses blocs séparés, et la fiche dit pourquoi (la règle de Q-ECS10 se lit alors sur la forme
   actuelle).
3. **Créations, destructions, ajouts et retraits (A4, A5).** Aujourd'hui, T1 crée une entité à la
   fois et rend tout bloc vidé au-delà du premier (`spare_per_column` = 1). Corrections, comme le
   design : (a) **création par lots** (`ecs.md` §3.8, `CreationBatch`) : les handles sont pris dans
   l'ordre en une passe sur la table des entités, puis chaque magasin pousse ses lignes d'un coup
   (remplissage du dernier bloc, puis blocs neufs ou de réserve) ; (b) **destruction groupée par
   magasin** : le plan (séquentiel) range les lignes à retirer, puis chaque magasin les retire par
   échange dans un ordre qui ne déplace jamais une ligne déjà retirée ; (c) **mémoire rendue
   seulement à `trim`** : un bloc vidé reste dans la réserve de sa colonne, sans plafond, jusqu'à
   un appel explicite de `trim`, que le banc ne fait qu'entre deux groupes, hors chronométrage ;
   s'applique aussi à la file différée de A4. Nouvelles formes `t1/batch` (A5) et la file de A4
   corrigée sous son nom actuel plus `-kept-blocks`. Attendu, et contrôlé : **0 allocation par
   passe** en régime établi pour T1 en A4 et A5 (build `count-allocations`).

### Le compte des allocations de `hecs` dans la forme de la bascule

La bascule appliquerait nos changements par les `insert` et `remove` directs de `hecs`, pas par son
tampon de commandes (qui alloue 4 fois et réalloue une fois par entité changée en A4 au premier
tour). Le banc ajoute en A4 la forme `hecs/insert-remove` (`World::insert_one`, `World::remove_one`
sur `&mut World`, dans l'ordre de la liste des entités changées) et compte, pour elle et pour
`hecs/one-by-one` et `hecs/batch` en A5, les allocations, réallocations et octets par passe après
échauffement (build `count-allocations`, mêmes réglages qu'au premier tour). Chronométrée aussi :
elle entre dans la règle de structure comme meilleure forme possible de `hecs`.

### Ce qui se remesure

| Question | Parties | Ce qui change par rapport au premier tour |
|----------|---------|-------------------------------------------|
| Q-ECS1, opérations courantes | A1, A2, A3 aux quatre tailles ; A7 à 1 000 000 et 4 000 000, sur 1, 2, 4, 6, 8 threads | formes corrigées (1) et (2) en plus des actuelles |
| Q-ECS1, structure | A4, A5 aux quatre tailles ; allocations | formes corrigées (3), `hecs/insert-remove` |
| Q-ECS2 | B1 (A1, A2, A3, A4 à chaque fraction et sans blocs) | formes corrigées (1), (2), (3) dans B1 aussi |
| Q-ECS3 (1) | B2, à la fraction que donne Q-ECS2 au second tour (½ si rien ne sort du bruit) | aucune |
| Q-ECS4 à 1 % | A6 | aucune (les chiffres à 0 % sortent avec, et sont republiés) |
| Q-ECS10 | A1 sur un thread (T1-B contre T1), B1 (T1-B), A7 (`workers-borrows-only`), E | E mesuré aussi **à la taille par défaut** (½, 64 Kio sur la machine de référence) en plus des deux tailles extrêmes, pour que la règle se lise à la taille retenue |
| Q-ECS7 (rouvert par DEC-130) | C, aux deux tailles | aucune ; au premier tour, trois colonnes gagnaient la distance à 65 536 au-delà du bruit (1,31 fois), tout le reste dans le bruit : sans le seuil de 1,3 fois, la question n'est plus tranchée |

Les chiffres de Q-ECS5 et Q-ECS6 sortent de E avec Q-ECS10 : publiés comme information, ils ne
changent rien à `ordonnanceur.md` sauf écart au-delà du bruit, que la fiche signale.

### Ce qui ne se remesure pas

A8 (Q-ECS9 : des comptes de mémoire, que la charge ne change pas), D (Q-ECS8, budget fixé en
rapport à `serde`), F (Q-ECS11, tranché au-delà du bruit),
Q-ECS3 (2) (tranché au-delà du bruit : `ecs.change.default_tracking = chunks`) et Q-ECS4 à 0 %
(tenu au-delà du bruit). Commande : `T3DD_PREP_ECS_PARTS=A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E`. La partie
B2 se lance après B1 si Q-ECS2 change de fraction (`T3DD_PREP_ECS_CHUNK_FRACTION`, « Pièges
connus » de la fiche).

### La règle de décision (DEC-128, lue avec DEC-130)

DEC-128 disait : « si l'écart dépasse encore 10 % sur une opération courante (25 % sur les
créations, destructions, ajouts et retraits), le stockage est pris à `hecs` sans revenir au
mainteneur (DEC-114), sinon le nôtre reste ». **DEC-130 retire ces seuils** ; la règle du second
tour est donc :

1. **Opérations courantes** (A1, A2, A3 aux quatre tailles ; A7 aux deux tailles et cinq nombres de
   threads). Pour chaque ligne, la meilleure forme de T1 (corrigée ou non) contre la meilleure
   bibliothèque admissible (`hecs`, toutes formes) : le banc publie le rapport des médianes, les
   deux écarts interquartiles et le verdict « au-delà du bruit » ou non (DEC-103 : l'écart dépasse
   deux fois le plus grand des deux), **sans seuil relatif**.
2. Si `hecs` est plus rapide au-delà du bruit sur **au moins une** ligne courante, quelle que soit
   la taille du gain, et que T1 ne l'est sur **aucune** : le stockage est pris à `hecs`, sans
   revenir au mainteneur.
3. Si chacun gagne au-delà du bruit sur des lignes différentes : **combinaison d'abord**
   (DEC-130) ; l'agent de mesures le signale, l'architecte conçoit dans `ecs.md` la combinaison qui
   garde les deux gains (notre stockage reprenant l'idée de `hecs`, ou `hecs` sous nos couches),
   et elle est représentée au mainteneur avec le design (DEC-107).
4. Si aucune ligne n'est lisible au-delà du bruit en faveur de `hecs` : notre stockage reste.
5. **Structure** (A4, A5) : publiée de même, ligne par ligne, sans seuil ; un gain lisible de
   `hecs` (ou de `bevy_ecs`) se traite par combinaison (reprendre son idée dans notre application
   des changements, ou, en cas de bascule, appliquer nos changements par `hecs/insert-remove`) ; il
   ne fait pas basculer le stockage à lui seul (DEC-130 fait trancher le stockage par les
   opérations courantes).

### Les autres règles de cette demande, lues avec DEC-130

Partout, l'option plus rapide au-delà du bruit est prise, quelle que soit la taille du gain ; un
écart dans le bruit garde l'option en place (le défaut écrit du design, DEC-128 question 7) et se
remesure ; quand chacune gagne sur un point différent, on cherche à combiner avant de choisir ; les
budgets absolus restent. Le banc publie pour chaque comparaison le rapport, les deux écarts
interquartiles et le verdict de bruit ; ses constantes de seuil relatif (`Q_ECS1_HOT_MARGIN`,
`Q_ECS1_STRUCTURE_MARGIN`, `Q_ECS2_TRAVERSAL_FACTOR`, `Q_ECS2_CHANGES_FACTOR`,
`Q_ECS3_WRITER_FACTOR`, `Q_ECS5_SHARE_OF_THE_LARGEST`, `Q_ECS6_INTERLEAVED_FACTOR`,
`Q_ECS7_THREE_COLUMNS_SPEEDUP`, `Q_ECS10_BORROWS_SHARE`, `Q_ECS11_PAIRWISE_FACTOR`) ne décident
plus rien : le verdict se lit sans elles (elles peuvent rester publiées, pour comparaison avec le
premier tour, marquées comme telles).

| Question | Seuil retiré | Lecture |
|----------|--------------|---------|
| Q-ECS2 | 5 % sur A1 et A2, 10 % sur A4 | la fraction qu'aucune autre ne bat au-delà du bruit sur A1, A2, A3 et A4 ; dans le bruit, ½ ; si une fraction gagne le parcours et une autre A4, combinaison cherchée, sinon le parcours l'emporte (lecture de l'architecte) |
| Q-ECS3 (1) | 10 % sur l'écrivain | la forme dont écrivain plus lecteur aval coûte le moins au-delà du bruit à 1 % et à 10 % devient le défaut ; dans le bruit, la tranche suivie |
| Q-ECS3 (2) | 10 % | non remesuré (tranché au-delà du bruit, même conclusion sans seuil) |
| Q-ECS4 | aucun ; 1 µs à 0 % est un budget absolu, gardé | à 1 %, si le résumé par colonne de `bevy_ecs` gagne au-delà du bruit, son idée est reprise dans nos marques |
| Q-ECS5 | 90 % de l'efficacité du plus grand lot | le plus petit lot minimal qu'aucun autre ne bat au-delà du bruit, à chaque taille de bloc ; dans le bruit, 1 (le défaut de `ordonnanceur.md`) |
| Q-ECS6 | 5 % | l'entrelacement est pris s'il gagne au-delà du bruit, quel que soit le gain |
| Q-ECS7 | 1,3 fois sur deux boucles | trois colonnes si elles gagnent au-delà du bruit ; si chaque disposition gagne une boucle différente, la dérivation offre les deux (combinaison), avec un défaut mesuré ; dans le bruit, une colonne |
| Q-ECS10 | 1 % du temps de la boucle | la forme B reste si son coût (T1-B contre T1 ; emprunts nets de l'envoi en A7 et de l'ordonnancement en E) n'est pas lisible au-delà du bruit ; dès qu'il l'est, la prise du magasin passe au nœud |
| Q-ECS11 | 1,5 fois | non remesuré : (b) est déjà la plus rapide au-delà du bruit |

### Conditions et durée

**À un moment calme si possible** (DEC-128) : lancer d'abord **sans** lever le refus et l'attente
(réglages par défaut de `bench/shared` : la mesure part quand la charge des autres programmes passe
sous 400 %, et attend au plus `T3DD_BENCH_WAIT_LIMIT_SECONDS`, 600 s par défaut) ; si la machine ne
se calme pas, l'agent qui conduit le chantier décide de lancer avec
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` (DEC-103), et le résultat le dit.
Un seul banc à la fois ; aucun commit pendant la mesure (DEC-124). Sortie dans un fichier à part,
le premier résultat restant tel quel : `--output bench/resultats/P1/prep-ecs-tour2.json`.

**Durée, estimée, pas mesurée** : le premier tour a pris 18 min 12 s de mesure (toutes les
parties) et 3 min 23 s de builds et de pause. Sans A8, D et F (dont D, à elle seule, environ
5 minutes de builds), avec C (18 cas, rouvert par DEC-130), avec environ 70 cas de plus (formes corrigées, `hecs/insert-remove`, et les 26 cas de
E à une troisième taille), soit à peu près autant de cas qu'au premier tour dans le lancement
principal, le second tour devrait prendre **environ 12 à 16 minutes de mesure,
plus 3 à 4 minutes de builds et de pause, soit 15 à 20 minutes**, plus l'attente d'une machine
calme. L'écriture des formes, leurs tests et la relecture complète ne sont pas comptés.

### Ce qui revient à l'architecte

Le résultat et la fiche à jour ; l'architecte applique la règle ci-dessus et reporte dans
`docs/design/ecs.md` : le stockage retenu (§10, §11, §14, licence de `hecs`), les quatre points de
la question 7, et toute forme corrigée qui serait retenue (par exemple les segments de blocs, qui
deviendraient un réglage du design, avec son défaut et sa provenance) ; puis le design est
représenté au mainteneur (DEC-107).
