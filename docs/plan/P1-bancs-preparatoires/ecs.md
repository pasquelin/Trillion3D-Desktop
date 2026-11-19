# Demande de bancs préparatoires — design `ecs.md` (P1)

Auteur : l'architecte de `docs/design/ecs.md`, le 2026-11-17 ; version à jour de la relecture de conformité du design (quatrième version : DEC-105, tranches suivies, découpage laissé à l'ordonnanceur, somme de flottants par arbre aligné, Q-ECS11) ; puis, le 2026-11-18, la toolchain 1.100.0 (DEC-118) et la mesure avec les réponses de l'auteur (dernière section). Ce fichier se lit seul ; il est versé ici, dans `docs/plan/P1-bancs-preparatoires/ecs.md`. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `core.md`**
(`docs/plan/P1-bancs-preparatoires/core.md`, section « Contraintes communes ») : aucune logique du moteur,
aucun `unsafe` dans le code du banc, aucun nom venu du moteur de référence ; profil `release` du workspace,
sans instrumentation, niveau de CPU de la machine de mesure, lu sur elle (DEC-148 ; `apple-m2` sur le
M2 Max actuel), toolchain Rust 1.100.0 (DEC-118, celle du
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
| A7 | A1 à 1 000 000 et 4 000 000 d'entités sur 1, 2, 4, 6, 8 threads placés sur les cœurs performance de la machine de mesure (sur une autre machine : de 1 au nombre de cœurs du niveau le plus rapide, lu, DEC-105) (qualité de service « interactive pour l'utilisateur » si le cadre le permet sans `unsafe`, sinon le dire) | accélération et efficacité (accélération ÷ threads) ; T1 et T0 par `std::thread::scope`, T1-B par ses threads persistants (et le temps des emprunts seuls, rapporté au temps de la boucle), `hecs` par `iter_batched` dans `std::thread::scope`, `bevy_ecs` par `par_iter` sur son réservoir réglé au même nombre de threads |
| A8 | mémoire de 1 000 000 d'entités `Position`, `Velocity`, `Health` | octets résidents par entité (différence de mémoire résidente avant et après, `memory-stats`) |

## Partie B — taille de bloc et marquage (priorité 1)

**B1, taille de bloc, exprimée en fraction du cache** (DEC-105 : le design en fait une règle,
`auto` = une fraction du cache de données de premier niveau des cœurs de frame). T1 seul.
Fractions : 1/8, 1/4, 1/2, 1, 2 du cache L1 de données du niveau de cœurs où tourne le banc,
**lu sur la machine** (`hw.perflevel0.l1dcachesize` sur la machine de mesure : 128 Kio, donc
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

| Question | Comparaison | Règle de décision d'origine (écrite dans le design avant DEC-130 ; **la règle qui décide aujourd'hui est la lecture DEC-130**, table « Seuil retiré » plus bas) |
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
| Q-ECS10 | A1 sur un thread (T1-B contre T1), B1 (T1-B), A7 (`workers-borrows-only`), E | E mesuré aussi **à la taille par défaut** (½, 64 Kio sur la machine de mesure) en plus des deux tailles extrêmes, pour que la règle se lise à la taille retenue |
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

---

## Seconde passe (2026-11-18) : dix bancs neufs

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/ecs.md` §3.6, §3.9, §3.12, §3.17.2, §3.18 à §3.21,
§8, §9, §12 et §14 (seconde passe, DEC-151, T-ECS-1 à T-ECS-9, DEC-181), sur l'étude
`docs/references/etude-p1-ecs.md` §7 (B1 à B9) et sur `etude-usages-hors-jeu.md` §3.2 et §12 (B3).
**Ce qui précède ne change pas** : `prep-ecs` et son second tour gardent leurs questions et leurs
règles. Aucun chiffre ci-dessous n'est une mesure. Le design se retouche peut-être en ce moment : la
fiche suit le texte lu le 2026-11-18 ; un écart avec une version plus récente se signale à
l'architecte, il ne se corrige pas ici.

### Contraintes propres à ces bancs

- **Celles de la seconde passe** de `docs/plan/P1-bancs-preparatoires/core.md` (« Contraintes
  communes de la seconde passe »), et celles du premier tour de cette page : toolchain 1.100.0,
  `apple-m2`, `criterion` ou `divan`, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos** (`ecs.md` §14 : « un à la fois, machine au repos ») ; pour B8, **aucun chiffre
  n'est retenu sans machine au repos** (étude, §7) : un lancement sous charge se publie comme
  indicatif et se refait.
- **Aucune logique du moteur.** Comme le témoin T1 du premier tour, chaque mécanisme du design que ces
  bancs comparent (version de type, emprunt de magasin, magasin de paires, groupes, photo par bloc,
  opérations en masse) s'écrit en **maquette la plus courte**, en Rust sûr, d'après les phrases du
  design qui le décrivent ; jamais le code d'une crate. La maquette T1 corrigée du second tour de
  `prep-ecs` peut servir de base (le partage de code passe par un dossier commun sous `bench/`, comme
  `bench/shared`), sans que ces bancs deviennent une partie de `prep-ecs`.
- **Un projet par nom** (les noms sont ceux du design et de l'étude), chacun sa commande et son JSON
  dans `bench/resultats/P1/` ; ils se construisent et se mesurent l'un après l'autre, et chaque dossier
  de build s'efface après sa mesure versée (DEC-131).
- **Nombres de threads** : de 1 au nombre de processeurs logiques **lu** (DEC-148) ; le résultat écrit
  le plus grand nombre atteint (12 sur la machine de mesure, « ce qui ne dit rien de 96 », étude, §7).

### B1 — `bench/prep-ecs-contention/` (T-ECS-1)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.6, §3.9 (« L'emprunt du magasin, une fois par nœud »), §9 (`ecs.borrow.per_task`), §12 ; étude B1 (R1) |
| **Informe** | `ecs-L4` (version de type lue avant d'être écrite) ; `ecs-L6` (emprunt par nœud, option de build `borrow-per-task` en repli) |

**Question tranchée.** Quand toutes les tâches d'un nœud écrivent le même type, que coûte la ligne de
cache que chacune écrit, et les deux remèdes du design gagnent-ils : lire la version de type avant de
l'écrire (l'écrire seulement si elle diffère), et prendre l'emprunt partagé du magasin **une fois par
nœud** au lieu d'une fois par tâche ?

**Formes.** Version de type : (a) écrite par chaque tâche ; (b) lue puis écrite seulement si elle
diffère ; (c) une case par participant, fusionnée à la barrière. Emprunt du magasin : (d) pris et
rendu par chaque tâche (deux écritures atomiques sur le compteur du magasin, la forme B du premier
tour) ; (e) pris une fois au plan du nœud, rendu à sa fin, les tâches n'empruntant que leurs blocs.

**Charges.** Un nœud de 64 tâches qui écrivent un même type (valeur du design, §12) ; tâches d'un bloc
et de 64 blocs (étude) ; threads persistants (comme T1-B), de 1 à tous les processeurs logiques ; la
taille de bloc par défaut du design (½ du cache L1 de données lu).

**Mesures.** Temps d'un nœud (p50, p99) et d'une tâche ; part du temps passée hors du travail utile ;
versions écrites par nœud et par type (compteur, attendu : une en (b) et en (e)).

**Règle de décision, écrite avant la mesure** (étude, lue avec DEC-130) : une forme est retenue si elle
est la plus rapide **au-delà du bruit à tous les nombres de threads** ; si aucune ne l'est partout,
les formes en place du design restent ((b) et (e) : choisies pour les machines de beaucoup de cœurs,
que celle-ci ne montre pas) et se remesurent ; si (d) bat (e) au-delà du bruit à certains nombres de
threads seulement, l'architecte cherche la combinaison (DEC-130). Le résultat publie le nombre de
threads atteint.

**Conçu, non mesurable ici.** 64 cœurs et plus ; plusieurs domaines de cache ou nœuds mémoire ;
x86-64 (ligne de cache et cohérence d'un autre fabricant).

### B2 — `bench/prep-ecs-masse/` (T-ECS-3)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.19 (« Opérations en masse, au niveau du bloc ») ; étude B2 (R3) |
| **Informe** | `ecs-L5` (opérations en masse et leurs chemins par bloc) |

**Question tranchée.** Détruire, ajouter ou retirer un marqueur ou un composant, créer N entités : la
forme « en masse par requête », avec les chemins rapides du design (blocs d'un archétype entier
rendus à la réserve sans échange ; colonne qui change d'archétype pour un marqueur quand l'archétype
d'arrivée est vide ; création par tranches de bloc), bat-elle les mêmes opérations entité par entité ?

**Charges.** 10⁵ et 10⁶ entités ; trois formes d'archétype (étude ; **question ouverte n° 1**) ; un
marqueur (type sans taille) et un composant de 16 octets ; chaque opération en un seul pas.

**Mesures.** ns par entité touchée ; **temps du pire pas** (toute la masse dans un pas, publié) ;
allocations par passe en régime établi (attendu : 0, comme le test `bulk_allocates_nothing`) ;
empreinte du monde obtenu, comparée à celle de la forme par entité (contrôle hors chronométrage).

**Règle de décision, écrite avant la mesure** (étude, DEC-130) : la masse est retenue si elle est plus
rapide au-delà du bruit ; dans le bruit, elle reste (c'est la forme du design) et se remesure ; si la
forme par entité gagne au-delà du bruit sur un cas, l'architecte combine (le chemin par entité pour ce
cas). Le temps du pire pas est publié sans seuil.

### B3 — `bench/prep-ecs-photo-grain/` (T-ECS-5)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.17.2 (« La ligne ou le bloc, choisi par une part étalonnée »), §9 (`ecs.rollback.block_copy_margin`), §12 ; étude B3 (R5) |
| **Informe** | `ecs-L10` (photo par bloc ou par ligne, étalonnage, photo complète) ; le défaut 1 de `ecs.rollback.block_copy_margin` |

**Question tranchée.** Pour la photo d'un pas, laquelle coûte le moins selon la part de lignes
changées : ranger ligne par ligne, copier le bloc, choisir par bloc (l'hybride : une entrée de bloc si
`part × c_ligne > marge × c_bloc`, `c_ligne` et `c_bloc` étalonnés au démarrage sur un bloc
synthétique), ou copier tout ?

**Charges.** Lignes changées à 0,1, 1, 10, 50 et 100 % (valeurs du design, §12), réparties dans tous
les blocs ; blocs de 16, 64 et 256 Kio (valeurs du design ; ce sont, sur la machine de mesure, ⅛, ½ et
2 fois le cache L1 de données lu — **question ouverte n° 2**) ; dix pas de suite à 100 % ; un nombre
de lignes que le design ne donne pas (**question ouverte n° 2**, proposé : 10⁶, comme A6).

**Mesures.** Temps de la photo et du retour (p50, p99) ; octets rangés par pas ; temps de
l'étalonnage ; résultat du retour identique au bit près quelle que soit la forme (contrôle hors
chronométrage, comme `photo_forms_agree`) ; pour information, l'hybride aux marges 0,25, 0,5, 2 et 4
(bornes du réglage).

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.17.2, DEC-130) : l'hybride (marge 1) reste
s'il n'est battu **nulle part** au-delà du bruit ; si une forme gagne partout, elle reste seule, par
amendement ; si chacune gagne quelque part sans que l'hybride suive, l'architecte cherche la
combinaison (une autre marge ne change de défaut que par amendement). Le cas à 100 % doit marcher
(toutes les entrées sont des entrées de bloc).

### B4 — `bench/prep-ecs-groupes/` (T-ECS-4)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.19 (« Regrouper par clé, parcourir un seul groupe »), la phase d'une famille (« B4 dit laquelle coûte le moins »), §14 (L7) ; étude B4 (R4) |
| **Informe** | `ecs-L3`, `ecs-L4` (groupes, `Query::groups`, `Query::group`) ; `ecs-L7` (la profondeur comme clé de groupe, **seulement si** ce banc le justifie) |

**Question tranchée.** Parcourir un seul groupe d'une clé coûte-t-il moins que parcourir tout
l'archétype en filtrant ? La profondeur dans la hiérarchie vaut-elle une clé de groupe pour la
propagation ? La phase d'une famille (« un pas sur n ») se range-t-elle mieux par une clé de groupe
ou par une colonne dense d'un octet comparée ligne par ligne ?

**Charges.** 10⁶ entités en 1 000 cellules (la cellule est la clé) : un groupe, quelques groupes, tous
les groupes un à un, face au parcours filtré ; une hiérarchie de profondeur 1 à 6, propagée niveau par
niveau avec la profondeur en clé, face au parcours filtré par profondeur ; une phase « un pas sur n »
(n : **question ouverte n° 3**) sous les deux formes.

**Mesures.** ns par entité visitée et par passe ; coût d'un changement de groupe (une ligne déplacée) ;
place perdue dans le dernier bloc de chaque groupe.

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.19, DEC-130) : `group_by` est gardé s'il
gagne au-delà du bruit, sinon retiré par amendement ; la profondeur devient la clé de la propagation
seulement si elle gagne au-delà du bruit (`ecs-L7`), sinon rien ne change ; pour la phase, les deux
formes restent offertes au choix du module, et le banc dit laquelle coûte le moins (publié, pour la
documentation).

### B5 — `bench/prep-ecs-xarch/` (T-ECS-6) : un test de CI, pas un banc de vitesse

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.20, §3.21, §8, §12 (« identité entre architectures ») ; étude B5 (R6) |
| **Informe** | tout type `predicted` ou `replicated` : un échec est **bloquant** |

**Question tranchée.** Après 100 pas du script d'invariance, avec les seules fonctions de `t3dd_math`,
les empreintes par composant sont-elles égales au bit près sur arm64, x86-64 et WebAssembly ?

**Ce qui ne peut pas être préparatoire.** Le test demande `t3dd_math` et le script d'invariance du
monde : du code du moteur, qui n'existe qu'après les lots (`core-L2`, lots de `ecs.md`). Il vit donc en
CI, après eux (question ouverte n° 4). Ce qui peut se faire avant la porte, sans code du moteur : une
**maquette** en bibliothèque standard qui intègre des positions `f64` avec les seules opérations que
la norme IEEE 754 arrondit exactement (addition, soustraction, multiplication, division, racine carrée,
sans multiplication-addition fusionnée), puis les mêmes avec les fonctions de la bibliothèque standard
(`sin`, `cos`, `exp`, `ln`, `powf`, `mul_add`) ; empreintes comparées entre les trois cibles. Elle
montre que la première famille est identique et dit lesquelles de la seconde diffèrent : c'est ce qui
justifie la liste fermée que la dérivation refuse (§3.21).

**Règle de décision, écrite avant la mesure** (étude, design) : un bit d'écart sur le test réel bloque
tout type `predicted`. Maquette : la première famille doit être identique au bit près sur les trois
cibles (sinon, défaut de la prémisse, revu avant la porte) ; les écarts de la seconde famille sont
publiés.

**Conçu, non mesurable ici.** x86-64 : seulement en CI ou sur une machine x86-64 (une traduction
d'instructions sur la machine de mesure ne vaut pas preuve, DEC-148) ; WebAssembly : par un moteur
d'exécution WebAssembly, en CI de préférence (question ouverte n° 4).

### B6 — `bench/prep-ecs-simd/` (T-ECS-7) : un constat du code machine

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.21, §8 (« largeur des instructions vectorielles ») ; étude B6 (R7) |
| **Informe** | la ligne T-ECS-7 du design (constat) ; aucune forme du code ne dépend de ce banc |

**Question tranchée.** Les boucles de bloc — tranche brute, tranche suivie, pose de positions `f64`,
somme par paires — se vectorisent-elles pour x86-64 au niveau de base (SSE2) et au niveau x86-64-v3
(AVX2), sans `unsafe` ni `target_feature` dans le code ?

**Méthode.** Les mêmes boucles en Rust sûr (celles du premier tour, B2 et F), compilées sans
exécution pour une cible x86-64 aux deux niveaux (`-C target-cpu=x86-64` et `x86-64-v3`) et pour
aarch64 (`apple-m2`), code machine émis (`--emit asm`) ; par boucle, le compte des instructions
larges (registres de 128 et de 256 bits sur x86-64, NEON sur aarch64, addition de voisins par paires).
La compilation croisée se fait sur la machine de mesure ; elle demande la cible x86-64 du compilateur
(de la place sur le disque, retirée après, DEC-131).

**Règle de décision** (étude) : un constat, publié par boucle et par niveau ; une boucle sans
instruction large est signalée à l'architecte, avec le code machine en cause (extrait dans le
résultat, le reste effacé). Aucune vitesse n'est publiée pour x86-64.

**Conçu, non mesurable ici.** La vitesse sur un PC (aucune machine x86-64).

### B7 — `bench/prep-ecs-relations/` (T-ECS-2)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.18 (liens entre entités) ; étude B7 (R2) |
| **Informe** | `ecs-L3` (magasin de paires et ses index), `ecs-L5` (`relate`, `unrelate`, nettoyage au nœud de plan) |

**Question tranchée.** Le magasin de paires hors archétype, avec son index inverse et le nettoyage au
point d'application, coûte-t-il moins qu'un lien qui fragmente (une paire, un archétype), pour poser
les liens, trouver les sources d'une cible et nettoyer quand la cible meurt ?

**Charges.** 10⁵ entités qui visent la même cible, puis la cible détruite (étude), sous les règles
`remove` et `destroy_source` de `ecs.relation.on_target_destroyed` (§9 ; `keep_dangling` ne nettoie
rien, publiée pour information).

**Mesures.** Temps de pose des 10⁵ liens, de la liste des sources, du nettoyage ; nombre d'archétypes
créés ; mémoire ; allocations par passe.

**Règle de décision, écrite avant la mesure** (`ecs.md` §3.18, DEC-130) : le magasin de paires est
gardé s'il gagne au-delà du bruit ; s'il perd sur un point, on combine ; dans le bruit, il reste (forme
du design, qui ne fragmente pas les archétypes) et se remesure.

### B8 — `bench/prep-ecs-positions/` (suite de Q-ECS7)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.12, §8 (ligne « Cellules entières plus décalage `f32` »), §12 ; étude B8 |
| **Informe** | `ecs-L2` (une disposition « champs séparés » offerte par la dérivation, ou non) ; `ecs-L7` (propagation) |

**Question tranchée.** Les positions du monde en `f64` : une colonne (`[f64; 3]` par ligne, la forme
en place), trois colonnes, ou une cellule entière (`i64` × 3) plus un décalage `f32` — laquelle est la
plus rapide, boucle par boucle ?

**Charges.** Intégration, distance à un point avec comptage sous un seuil, propagation (parent ×
local), publication (positions `f32` relatives à la caméra écrites dans un tampon contigu, comme M9
de `prep-maths` et C3 du premier tour) ; 65 536 et 1 048 576 positions ; un thread. Exactitude de la
forme cellule face à `f64` (écart maximal, en mètres et en ULP), publiée.

**Règle de décision, écrite avant la mesure** (étude, DEC-130 ; Q-ECS7 relue) : sur **chaque boucle**,
la forme la plus rapide au-delà du bruit ; si elles se partagent les boucles, la dérivation offre deux
formes au choix du composant, avec un défaut mesuré ; dans le bruit, une colonne. La forme cellule est
**comparée, pas une forme du design** : **question ouverte n° 5**.

### B9 — `bench/prep-ecs-classique/` (T-ECS-9)

| | |
|---|---|
| **Demandé par** | `ecs.md` §8 (T-ECS-9), §12 ; étude B9 |
| **Informe** | rien n'est décidé : un point de référence avec la littérature |

**Question tranchée.** Où se placent nos mesures face aux charges classiques des bancs d'ECS publiés ?

**Charges.** Les charges de `ecs_bench_suite` (l'étude en nomme six : insertion de 10 000 entités,
parcours simple, parcours fragmenté, ordonnancement, calcul lourd, ajout et retrait ; la septième et
les paramètres de chacune se relèvent dans son dépôt à l'écriture du banc, avec sa licence : on
reprend ses charges, pas son code, sauf licence admise) ; candidates : `bevy_ecs` 0.20.1, `hecs`
0.11.2, la maquette T1 corrigée du second tour de `prep-ecs`, et le témoin « `hecs` + nos marques »
(T-ECS-9).

**Règle** : **aucun seuil** ; le tableau est publié (étude, §7).

### `bench/prep-grande-maquette/` (DEC-181 ; B3 de l'étude des usages hors jeu)

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.20 (« Un monde ne contient pas tout un document »), §12 ; `scene.md` §3.20 (charge différée), §12 ; étude `etude-usages-hors-jeu.md` §3.2, §12 |
| **Informe** | `ecs.md` §14 : un levier décidé par amendement s'il le faut (ne pas garder de `GlobalPlacement` à part pour une racine immobile) ; la règle de projection partielle de `scene.md` |

**Question tranchée.** Un monde tient-il 10⁶ et 10⁷ entités placées quand seule une part du document
est projetée — quelle mémoire, quel temps de propagation ? Et quelle erreur fait une position `f32`
relative à la caméra, loin de l'origine, face à `f64` ?

**G1 — mémoire et propagation.** Maquette en colonnes, aux tailles du design : `Placement` (56
octets) et `GlobalPlacement` (64 octets) par entité placée (§3.12) ; un document de D objets,
D ∈ {10⁶, 10⁷} ; une part projetée et une forme de hiérarchie que le design ne donne pas (**question
ouverte n° 6** ; proposé : 1, 10 et 100 % projetés ; des racines et trois niveaux). Mesures : octets
résidents par entité et au total ; temps d'une passe de propagation quand 0, 1 et 100 % des entités
bougent ; avec et sans le levier (racine immobile sans `GlobalPlacement` à part). **Garde-fou
(DEC-148)** : le banc lit la mémoire physique et refuse une taille dont l'estimation passe une part
d'elle (proposé : un quart), et le dit ; il ne suppose jamais la mémoire de la machine de mesure.

**G2 — précision.** Positions à 10 km, 100 km et 6 400 km de l'origine (valeurs du design) ; caméra à
1 m, 100 m et 10 km de l'objet (proposé) ; formes : (a) différence en `f64` puis conversion en `f32`
(la forme du design) ; (b) différence de deux `f32` absolus (le témoin naïf). Erreur face à la
différence exacte : maximum et p99, en mètres et en ULP de la distance relative. L'ordre de grandeur
que l'étude calcule (environ 1 mm de pas à 10 km en `f32` absolu) est un calcul ; le banc le mesure.

**Règle de décision.** Le design n'en donne aucune, au-delà de « un levier, décidé par amendement s'il
le faut » : **question ouverte n° 6**. Lecture proposée, à confirmer par l'architecte avant la mesure :
G1 publié ; le levier est proposé à l'amendement s'il réduit la mémoire par entité (un compte, pas une
durée) sans ralentir la propagation au-delà du bruit. G2 : la forme (a) doit rester sous une ULP de la
distance relative (sinon, défaut, revu avant la porte) ; la forme (b) est publiée.

**Conçu, non mesurable ici.** Ce qui dépasse la mémoire de la machine (10⁸ entités) ; x86-64.

**Sorties et nettoyage.** `bench/resultats/P1/prep-grande-maquette.json` ; aucun jeu de données gardé.

### `bench/prep-monde-cle/` (troisième passe : T-MON-1, DEC-217)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/ecs.md` au commit `920ae5c` : §3.19 (« Regrouper par
clé », « Un seul index de cases »), §3.22.1, §4 (`CellKey`), §8 (ligne T-MON-1), §12 (ligne « clé de
cellule ») et §14 (L3) ; sur T-MON-1 (`docs/regles/03-techniques-de-pointe.md`), DEC-217 et DEC-130
(`docs/plan/decisions.md`), et sur `docs/references/etude-monde-ouvert.md` §8. Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `ecs.md` §3.22.1 (« le banc `prep-monde-cle` confirme ou fait changer par amendement »), §8 (T-MON-1), §12 ; DEC-217 |
| **Informe** | `ecs-L3` (« réponses de `prep-monde-cle` » : la forme de `CellKey`, ses deux largeurs, son ordre) ; l'index de cases du monde (§3.19), que les groupes d'un composant de case rangent par `CellKey` |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-monde-cle/Cargo.toml --target-dir target/bench/prep-monde-cle --` ; parties choisies par `T3DD_PREP_MONDE_CLE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-monde-cle.json` |

**Ce qui est en place, avant la mesure.** La clé tient en **64 bits** par défaut, découpés **6/20/18/20**
(niveau, x, y, z) ; l'option de compilation `cell-key-128` la passe à **128 bits**, découpés
**8/40/40/40** (DEC-217, `ecs.md` §3.22.1). L'index rangé par clé est une **table triée** (§3.19 :
« une recherche dans une petite table triée ») ; les groupes se rangent dans l'ordre du mot (niveau
d'abord, puis x, y, z) ; un ordre en courbe de Morton n'entre que si ce banc le justifie (§3.22.1). Ce
banc ne change rien de lui-même : il confirme ce défaut ou le rouvre, et un changement passe par un
amendement de `ecs.md` (DEC-217).

**Questions tranchées.** Q-MC1 : la clé de 128 bits coûte-t-elle plus que celle de 64 bits, et où ?
Q-MC2 : la table triée ou une table de hachage, pour trouver une cellule et parcourir les cellules
dans l'ordre ? Q-MC3 : l'ordre de Morton range-t-il mieux la table triée que l'ordre du mot ?

**Ce qu'il ne mesure pas.** Le parcours des entités d'un groupe (`prep-ecs-groupes`, B4) ; la précision
des positions loin de l'origine (`prep-grande-maquette`, G2 ; `prep-monde-precision` en P6) ; le
chargement des cellules (P6) ; des lectures de l'index par plusieurs threads à la fois.

#### Maquettes et candidates

Aucune logique du moteur (contraintes de la seconde passe, plus haut) : la clé s'écrit en
**maquette la plus courte**, en Rust sûr, d'après les phrases du design (§3.22.1, §4) : un mot `u64`
ou `u128` ; une construction `new(niveau, x, y, z)` qui refuse une coordonnée hors des bits ; des
lectures par champ ; l'ordre du mot comme ordre de la clé. Les coordonnées signées sont rangées
**décalées** (la valeur plus la moitié de la plage du champ), pour que l'ordre du mot soit celui des
coordonnées (question n° 1, **tranchée** par `ecs.md` §3.22.1 : décalées).

| Forme | Ce qui la porte dans ce banc | Rôle |
|-------|------------------------------|------|
| clé de 64 bits, 6/20/18/20 | maquette, `u64` | en place (DEC-217) |
| clé de 128 bits, 8/40/40/40 | maquette, `u128` | l'option `cell-key-128` |
| table triée | deux colonnes : les clés triées, puis les valeurs, dans le même ordre ; recherche par `binary_search` de la bibliothèque standard | en place (§3.19) |
| table triée, recherche par plage | la même table ; pour une rangée de cellules voisines, une seule recherche, puis une lecture en suite tant que la clé reste dans la rangée | la meilleure forme de la table en streaming : la table de hachage n'a pas d'équivalent |
| table de hachage | `hashbrown` 0.17.1 (options de `core.md` §10), hachage `rustc-hash` 2.1.3 : la `FastMap` de `core.md` §3.4, aucun paquet de plus pour le moteur | candidate |
| table de hachage, `foldhash` | `hashbrown` avec `foldhash` 0.2.0 à graine fixe (la `SeededMap` de `core.md`) | **pour information** : les clés de cellule sont choisies par le moteur, la `FastMap` est la forme qui s'appliquerait |
| témoin T0, sans recherche | la même boucle qui fabrique les clés demandées et les additionne, sans rien chercher | le plancher : le coût de la boucle elle-même, publié à côté de chaque ligne |
| témoin dense | une grille indexée directement par (x, y, z) dans la boîte du jeu de clés | **pour information**, borne haute de la recherche ; seulement pour les jeux de clés qui sont des boîtes (S et V ci-dessous) |

Valeur rangée avec chaque clé : **une plage de blocs, deux `u32` (premier bloc, nombre de blocs), 8 octets**
(question n° 2, **tranchée** par `ecs.md` §3.22.1 ; la case de la table compte ces 8 octets en K1 et K2).
Versions de `hashbrown`, `foldhash` et `rustc-hash` : celles de `core.md` §10 ; l'auteur du banc refait
`cargo deny check licenses bans sources` avec le `deny.toml` du dépôt et l'écrit dans la fiche.

#### Jeux de clés (10⁶ cellules ; question n° 3 tranchée par `ecs.md` §12 : retenus tels quels)

| Jeu | Contenu | Pourquoi |
|-----|---------|----------|
| S « surface » | 1 000 × 1 000 cellules au niveau 0, y = 0, x et z de −500 à 499 | un monde ouvert à plat ; les coordonnées négatives et positives se côtoient |
| V « volume » | 100 × 100 × 100 cellules au niveau 0, de −50 à 49 sur chaque axe | un monde en volume (espace, sous-sol) |
| H « hiérarchie » | quatre niveaux sur la même surface, cellules deux fois plus grandes à chaque niveau : côtés 866, 433, 217 et 109, soit 996 415 cellules | des cases emboîtées, comme le veut la clé (niveau, x, y, z) |

Les trois jeux sont les mêmes pour les deux largeurs et toutes les formes ; les requêtes et la
trajectoire sont tirées d'une **graine fixe**, écrite dans le résultat. Une seconde copie de chaque jeu,
décalée près du bord de la plage de 64 bits, sert aux contrôles d'exactitude seulement (pas au
chronométrage).

#### Partie K1 — recherche d'une cellule (Q-MC1, Q-MC2)

Un thread. Trois formes d'accès :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| streaming | un point suit une trajectoire fixe (graine), à 0,1 et à 2 cellules par pas ; à chaque pas, il cherche toutes les cellules à moins de r = 8 cellules de lui (17 × 17 en S et à chaque niveau de H, 17 × 17 × 17 en V), dans l'ordre x, puis y, puis z ; 10 000 pas |
| aléatoire | 10⁶ requêtes tirées uniformément parmi les cellules présentes, en ordre mélangé |
| aléatoire, mi-absentes | 10⁶ requêtes, une sur deux vers une cellule absente (dans la boîte élargie d'un quart) |

**Mesures.** ns par recherche et recherches par seconde (l'inverse), pour chaque largeur, chaque
forme de table, chaque forme d'accès et chaque jeu de clés ; le témoin T0 à côté de chaque ligne.
Contrôle hors chronométrage : toutes les formes rendent les mêmes valeurs pour les mêmes requêtes.

#### Partie K2 — mémoire (Q-MC1, Q-MC2, publiée)

Pour chaque largeur et chaque forme, les 10⁶ cellules rangées : (a) le compte exact, en octets par
cellule (capacité × taille d'une case pour la table triée ; taille de l'allocation rendue par
`hashbrown` pour la table de hachage, cases de contrôle comprises) ; (b) la mémoire résidente avant et
après la construction (`memory-stats` 1.2.0, comme A8 de `prep-ecs`). La taille d'une case de chaque
table est publiée : une clé de 128 bits est alignée sur 16 octets, ce qui fait grandir aussi la case
de la valeur qui l'accompagne. Une table construite pour 10⁶ cellules d'un coup, et la même construite
par les entrées du streaming de K5.

#### Partie K3 — tri et parcours dans l'ordre (Q-MC1, Q-MC2)

(a) Trier 10⁶ clés par `sort_unstable` de la bibliothèque standard, partant d'un ordre mélangé, puis de
l'ordre d'arrivée du streaming (presque trié) ; 64 contre 128 bits. (b) **Parcourir toutes les clés dans
l'ordre** (ce que fait `Query::groups()`, qui rend les groupes dans l'ordre des clés, §3.19) : la table
triée se lit en suite ; la table de hachage rassemble ses clés, les trie, puis les lit. Mesures : ns par
clé. Contrôle hors chronométrage : l'ordre obtenu est celui des quadruplets (niveau, x, y, z) comparés
champ par champ, coordonnées négatives comprises.

#### Partie K4 — ordre de Morton (Q-MC3)

La table triée rangée dans l'ordre de Morton (les bits de x, y et z entrelacés, niveau d'abord), en Rust
sûr, sans instruction propre à un processeur. Mesures : (a) ns par clé pour fabriquer la clé de Morton,
64 et 128 bits ; (b) K1, formes streaming et aléatoire, sur la table triée en ordre de Morton contre la
même en ordre du mot, la fabrication de la clé demandée **comprise** dans le temps de chaque recherche ;
(c) K3 (b) dans les deux ordres. La table de hachage n'est pas concernée (son ordre ne compte pas).

#### Partie K5 — cellules qui entrent et qui sortent (Q-MC2, structure)

Le point de K1 garde chargées toutes les cellules à moins de R cellules de lui, R choisi pour que
l'ensemble chargé fasse environ 10⁶ cellules (R = 500 sur une surface : 1 001² ≈ 1,0 × 10⁶, proposé). À chaque
pas, les cellules qui entrent sont ajoutées, celles qui sortent retirées : dans la table triée, par
**une fusion par pas** (les entrées triées, les sorties marquées, une passe) ; dans la table de hachage,
par ajouts et retraits. Aux deux vitesses de K1, 10 000 pas. Mesures : ns par cellule entrée ou sortie ;
temps d'un pas (p50, p99) ; allocations par pas en régime établi. Ajouté par cette fiche : le design ne le
nomme pas (question n° 4, **tranchée** par `ecs.md` §12 : mesurée et publiée, combinaison si la table de hachage gagne sur K5 seul).

#### Protocole

- Contraintes de la seconde passe de cette page et de `core.md` : Rust 1.100.0, profil `release` du
  workspace recopié (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`), `apple-m2`, sans
  instrumentation, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos demandée** ; sinon, la levée du refus est décidée par l'agent qui conduit le
  chantier (DEC-103), et le résultat le dit, charge avant et après.
- `divan` 0.1.21 ou `criterion` 0.8.2 ; **au moins 10 échantillons** par cas, chaque échantillon une
  passe complète de la charge ; échauffement exclu (une passe au moins, durée écrite dans la fiche du
  banc) ; **cas joués en alternance** (64 et 128 bits, table triée et table de hachage), pour qu'une
  dérive de la machine ne tombe pas sur une seule forme ; les tables sont construites hors du
  chronométrage, sauf en K5.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103). Le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ».
- **Une chose à la fois** : chaque comparaison ne change qu'une variable ; Q-MC1 compare les deux
  largeurs à forme de table, forme d'accès et jeu de clés égaux ; Q-MC2 les deux tables à largeur égale ;
  Q-MC3 les deux ordres sur la seule table triée.
- Le cache de données de premier niveau, la ligne de cache, la taille de page et la mémoire physique
  sont **lus** au départ et écrits dans le résultat (DEC-148) ; aucun paramètre n'en dépend ici.
- **Durée, estimée, pas mesurée** : de l'ordre de 5 à 10 minutes de mesure, plus la construction ;
  l'auteur du banc la remplace par la durée relevée.

#### Règles de décision, écrites avant la mesure (DEC-130)

Partout : l'option plus rapide au-delà du bruit est prise, **quelle que soit la taille du gain**, sans
seuil de 10 % ; dans le bruit, l'option en place reste et se remesure ; quand chacune gagne sur des
lignes différentes, on cherche à combiner avant de choisir. Un compte (octets, allocations) n'a pas de
bruit : il se compare tel quel.

| Question | Lignes lues | Règle |
|----------|-------------|-------|
| Q-MC1, largeur | K1 (toutes les lignes : table, accès, jeu), K3 | (1) si la clé de 128 bits n'est plus rapide au-delà du bruit sur **aucune** ligne, le défaut de 64 bits est **confirmé** ; ce que coûte l'option `cell-key-128` (rapport des médianes, octets par cellule) est publié, sans seuil, pour sa documentation ; (2) si elle est plus rapide au-delà du bruit sur **au moins une** ligne et la clé de 64 bits sur **aucune**, le défaut est **rouvert** : l'architecte écrit l'amendement, avec la mémoire de K2, et le design revient au mainteneur (DEC-107, DEC-217) ; (3) si chacune gagne sur des lignes différentes, l'architecte cherche la combinaison ; d'ici là, 64 bits reste |
| Q-MC2, structure | K1 et K3 (b) : les opérations courantes ; K5 : la structure | à largeur de 64 bits (le défaut ; les lignes de 128 bits sont publiées) : la table triée est lue dans sa meilleure forme (point par point ou par plage). (1) Si la table de hachage est plus rapide au-delà du bruit sur **au moins une** ligne courante et la table triée sur **aucune**, la table de hachage (la `FastMap` de `core.md`) entre par amendement ; (2) si la table triée gagne ou si tout est dans le bruit, elle reste ; (3) si chacune gagne sur des lignes différentes (par exemple la table de hachage en accès aléatoire, la table triée en streaming ou dans le parcours ordonné), **combinaison d'abord** : l'architecte la conçoit dans `ecs.md` ; (4) K5 est publié ; un gain de la table de hachage sur K5 seul ne change pas la structure, il se traite par combinaison (même lecture que la règle de structure du second tour de `prep-ecs`) ; (5) K2 est publiée et ne décide rien seule (question n° 5, **tranchée** par `ecs.md` §12) |
| Q-MC3, ordre de Morton | K4 (b) et (c), table triée, 64 bits | l'ordre de Morton entre par amendement s'il est plus rapide au-delà du bruit en streaming sur S **et** sur H, et plus lent au-delà du bruit sur **aucune** autre ligne de K4 ; s'il gagne le streaming et perd ailleurs, l'architecte cherche la combinaison ; sinon, l'ordre du mot reste. Si Q-MC2 retient la table de hachage, Q-MC3 ne se lit que sur le parcours ordonné |

Contrôles qui arrêtent la lecture s'ils échouent (défaut de la maquette, corrigé avant toute
conclusion) : les mêmes valeurs rendues par toutes les formes ; l'ordre de K3 égal à celui des
quadruplets ; aucune clé hors de ses bits acceptée par `new`.

#### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64**, sur la machine de mesure du moment : ses chiffres ne valent que pour elle.
**Conçu, non mesurable ici** : la vitesse sur **x86-64** (une autre mémoire cache, un autre coût du
hachage et des mots de 128 bits), à mesurer sur une machine x86-64 ; **WebAssembly**, où un mot de
128 bits n'a pas d'instruction à lui et se calcule en deux mots de 64 bits ; les consoles et les
téléphones. Ce que la CI couvre déjà, et seulement cela : l'**ordre** de la clé identique sur arm64 et
x86-64 (`cell_key_orders_same_any_machine`, L3, joué sur les trois systèmes de la CI, et l'étape
`ecs-options` de `core-LT7`, qui construit et teste la crate avec `cell-key-128`) ; ce test dit que
l'ordre est le même, pas ce qu'il coûte.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les jeux de clés sont fabriqués en mémoire
à chaque lancement, aucun n'est gardé ; le dossier de build du banc s'efface après la mesure versée.

#### Questions (`prep-monde-cle`), tranchées par `ecs.md` (§3.22.1 et §12, troisième passe)

Réponses : (1) rangement **décalé** ; (2) une **plage de blocs**, deux `u32`, 8 octets ; (3) jeux S, V,
H, r = 8, vitesses 0,1 et 2 **retenus** ; (4) K5 **mesurée et publiée**, combinaison si la table de
hachage gagne sur K5 seul ; (5) la mémoire est **publiée**, elle ne décide pas ; (6) « tableau » est la
**table triée** de §3.19, la grille dense reste un témoin pour information. Les questions telles que la
fiche les posait :

1. **Rangement des coordonnées signées.** Le design dit « entiers signés, rangés dans un seul mot » et
   « l'ordre total de la clé : le mot rangé ». Rangées telles quelles (complément à deux), les
   coordonnées négatives se classent après les positives : l'ordre reste total et le même partout,
   mais x = −1 et x = 0 ne sont plus voisins dans la table. Recommandé : le rangement décalé de la
   maquette, où l'ordre du mot est celui des coordonnées, ce qui garde voisines dans la table les
   cellules voisines dans le monde. À confirmer dans `ecs.md` §3.22.1.
2. **La valeur rangée avec la clé** : un `u32` (le rang d'un groupe) est-il la bonne taille, ou l'index
   range-t-il autre chose (une liste de blocs, une plage) ? Elle change la taille d'une case, donc K2
   et un peu K1.
3. **Les jeux de clés et la forme d'accès** : les trois jeux (surface, volume, hiérarchie), le rayon
   r = 8 et les deux vitesses sont proposés par cette fiche ; le design et l'étude ne donnent que
   « 10⁶ cellules ».
4. **K5, les cellules qui entrent et qui sortent** : le design nomme recherche, mémoire et tri, pas la
   mise à jour ; or une table triée paie chaque entrée par une fusion, une table de hachage non.
   Recommandé : la mesurer, et la lire comme ci-dessus (publiée ; combinaison si elle s'oppose aux
   recherches).
5. **La mémoire entre-t-elle dans Q-MC2 ?** Le design n'a pas de budget de mémoire pour l'index.
   Lecture proposée : publiée seulement ; DEC-130 tranche sur la vitesse. Si la table de hachage gagne
   la vitesse au prix de plusieurs fois la mémoire, l'architecte le dit dans l'amendement.
6. **« Tableau »** : la fiche lit « tableau » comme la table triée du design (§3.19). Si le design
   voulait dire une grille dense indexée directement (une fenêtre qui suit le point, sans recherche),
   le témoin dense devient une candidate, et ses règles se relisent.

### Questions ouvertes de la seconde passe (`ecs.md`)

1. **B2** : quelles sont les « trois formes d'archétype » de l'étude ? Le design ne les nomme pas.
   Lecture proposée : un archétype entier visé ; une part d'un archétype ; plusieurs archétypes.
2. **B3** : les blocs de 16, 64 et 256 Kio sont-ils des tailles fixes, ou des fractions du cache lu
   (⅛, ½, 2), comme le veut la règle de taille de bloc (DEC-105, DEC-148) ? Et combien de lignes ?
3. **B4** : quelle valeur de n pour la phase « un pas sur n », et quelle forme de hiérarchie pour la
   profondeur de 1 à 6 ?
4. **B5** : le test réel est-il un test de CI après `core-L2` et les lots de `ecs.md` (seul possible :
   il demande `t3dd_math`), et la maquette en bibliothèque standard part-elle avant la porte ?
   Recommandé : les deux. Qui ajoute le travail de CI (x86-64 et WebAssembly), et sur quel moteur
   d'exécution WebAssembly ?
5. **B8** : si la cellule entière plus décalage gagne au-delà du bruit, la forme est-elle rouverte
   (DEC-130), ou reste-t-elle « comparée, non retenue » (§8) ? Recommandé : rouverte par amendement,
   jamais d'office.
6. **`prep-grande-maquette`** : la règle de décision (lecture proposée ci-dessus), la part projetée, la
   forme de la hiérarchie et les distances de la caméra.
