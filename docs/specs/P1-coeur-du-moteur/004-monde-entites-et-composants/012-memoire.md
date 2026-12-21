# 6. Mémoire … 6.6 Ce qui borne le temps de compilation (D14, C-1)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

## 6. Mémoire

### 6.1 Disposition

| Donnée | Disposition | Taille |
|--------|-------------|--------|
| table des entités | blocs de `ecs.entity.block_entries` entrées ; table des blocs réservée au démarrage | 12 octets par entité |
| colonne d'un composant | blocs `Vec<T>` de `rows_per_chunk` lignes, contigus, un tableau par type (SoA au grain du composant) | `size_of::<T>()` par ligne |
| marques de ligne | une colonne de `u32` par composant `tracking = rows` — répliqué, spatial ou déclaré tel ; le défaut est `chunks` (Q-ECS3, §3.6) — (et une de plus pour les types dont on filtre les ajouts) | 4 octets par ligne et par composant suivi par ligne |
| commutateurs | un bit par ligne et un compteur par bloc | 1 bit par ligne |
| en-tête de bloc | époque (8), `changed` (8), `bulk_changed` (8), compteur d'emprunt (8, forme B), longueur (4) | 36 octets, 40 avec l'alignement, par bloc et par colonne |
| versions de type | une valeur atomique de 64 bits par magasin, sur sa ligne de cache | une ligne de cache par type |
| table archétype → colonne d'un magasin | dense, indexée par archétype | 4 octets par paire (archétype, type) |
| magasin par clé | tableau dense de `(EntityHandle, T)` ; pages d'index d'une page mémoire chacune (`page / 4` entrées), allouées à la demande | 8 + `size_of::<T>()` par ligne ; une page par page d'index utilisée |
| table de hiérarchie | segments en ordre de parcours, par arbre, dans des blocs : `{ entité (8), rang du parent dans le segment (4), archétype (4), ligne (4) }` | 20 octets par entité attachée ou racine d'un arbre (24 avec l'alignement de l'entité sur 8) |
| journal de structure | un segment par pas, enregistrements de 16 octets (§3.6) | au plus `ecs.log.max_bytes`, plus le pas en cours |
| voies différées | par système `Structural` et par participant : enregistrements de 24 octets, files typées, capacité gardée ; plus une case par bloc du plan (sortie rangée, §3.8) | plus haut niveau observé |

**Ce que pèse une entité.** `Position`, `Velocity`, `Health` avec marques par ligne :
12 (table des entités) + 8 (colonne des handles de l'archétype) + 12 + 12 + 4 (données) +
3 × 4 (marques) = **60 octets**, plus les en-têtes de bloc divisés par le nombre de lignes.
Sans marques par ligne : 48 — c'est désormais le cas par défaut de ces trois types, qui ne sont
ni répliqués ni spatiaux (§3.6). La spec relève qu'une entité du cadre orienté données de l'app de référence
pèse la somme de ses données plus 8 octets d'identifiant, et qu'un objet de jeu de
l'éditeur pèse au moins 1 128 octets avant ses composants (relevé en build d'éditeur ; un jeu
cuit est plus petit d'une quantité non relevée, `[à vérifier]` dans la spec : aucun choix n'en
dépend). **Mesuré** (Q-ECS9, A8, 1 000 000 d'entités `Position`, `Velocity`, `Health`, mémoire
résidente avant et après, dix processus neufs par forme, EIQ sous 0,05 octet ; ces comptes ne
dépendent pas de la charge de la machine) : témoin T1, avec marques par ligne, **66,1 octets**
par entité, dont 8 pour la liste des handles que garde le banc, soit environ 58 pour le monde ;
le témoin ne suit par ligne que `Position` et `Health` (`Velocity` lue seulement,
`bench/prep-ecs/loops/src/worlds.rs`), donc la prévision comparable est 56 octets (60 moins une
colonne de marques), plus les en-têtes de bloc et la réserve ; T1-B 66,3 ; `hecs` 52,2 ; `bevy_ecs` 111,3 ; un simple `Vec` par type (T0,
sans handles) 28,1, la donnée seule.

### 6.2 Allocateurs et durées de vie

| Donnée | Allocateur (`core.md` §6.1) | Fin de vie |
|--------|-----------------------------|-----------|
| blocs de colonnes, pages du magasin par clé, blocs de la table des entités et de la table de hiérarchie | tas, par bloc ; grandit d'un bloc, jamais par réallocation de l'ensemble | blocs de réserve gardés (`ecs.chunk.spare_per_column`) ; le reste rendu à l'étape `trim` |
| table de travail de la propagation | arène de tâche (`TaskScratch`) | fin de la tâche |
| voies différées, files d'événements, listes de déplacements du plan | `FrameBuffer` / `RetainedVec` : capacité gardée, `recycle` à l'application | à l'étape `trim`, au-delà du plus haut niveau récent |
| journal de structure | segments `FrameBuffer` à capacité gardée, un par pas gardé | rendus quand ils sortent de la fenêtre ; capacité rendue à l'étape `trim` |
| descripteurs de la réflexion, déclarations de composants et de systèmes | statiques (binaire) | — |
| accès d'un système (liste) | tas, à la construction du système | avec le module |
| valeur construite par `default_value` (réflexion) | tas | jamais dans une frame : chargement, commandes, outils |

Étiquettes mémoire déclarées par le monde (`core.md` §6.5) : `ecs.storage`, `ecs.entities`,
`ecs.deferred`, `ecs.log`, `ecs.index`, `ecs.hierarchy`. Les données d'un module sont comptées
sous `ecs.storage` (elles appartiennent au monde) ; ce que le module garde à lui (ressources,
caches) est sous ses propres étiquettes.

### 6.3 Budget d'allocation par frame

| Chemin | Allocations du tas en régime établi |
|--------|:---:|
| parcours, lecture par handle, écritures suivies, ligne par ligne ou par suites, commutateurs | 0 |
| enregistrer des changements, émettre des événements, envoyer des commandes, sous le plus haut niveau des voies | 0 |
| appliquer des changements dont les blocs de destination existent ou sont en réserve | 0 |
| emprunts des tâches, propagation | 0 (compteurs atomiques, arène de tâche) |
| première apparition d'un archétype, croissance d'une colonne au-delà de ses blocs de réserve, croissance d'une voie au-delà de son plus haut niveau, voie de plus quand la règle des workers ajoute un participant (une voie par participant, §3.8), segment du journal de structure plus grand que son plus haut niveau, segments d'un arbre reconstruit plus grands qu'avant | quelques-unes, **comptées par C-2 et visibles** (journal, `world.status`) : pas un régime établi |
| commandes `entity.*` et `component.*` qui rendent une liste ou une valeur réfléchie | sur le thread du point d'entrée, hors de la frame (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §6) |

### 6.4 Ce que la machine change, et ce qu'elle ne change pas (DEC-105)

Le monde ne suppose aucune machine : ce qui dépend du matériel est une règle, lue au
démarrage, recalculée quand le matériel disponible change en marche.

| Ce qui dépend du matériel | Règle | Très petite machine (un ou deux cœurs, un niveau, cache L1 de 32 Kio, pages de 4 Kio) | M2 Max (exemple de la machine de mesure) | Très grosse machine (64 cœurs ou plus) |
|---------------------------|-------|------|------|------|
| taille visée d'un bloc | fraction du cache L1 de données des cœurs de frame (§3.5) | 16 Kio | 64 Kio | 32 Kio (L1 de 64 Kio) |
| page d'index du magasin par clé | une page mémoire, `page / 4` entrées | 1 024 entrées | 4 096 entrées | selon la page |
| alignement des compteurs partagés | `CacheAligned` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : constante de compilation, 128 octets sur `aarch64` et `x86_64`, signalée si la ligne lue la dépasse | 128 octets | 128 octets | 128 octets (signalé si la machine a plus) |
| découpage en lots | celui de l'ordonnanceur seul : une plage de blocs coupée en deux à la demande, sur le nombre de participants lu (`ordonnanceur.md` §3.7) ; le monde n'en sait rien | un ou deux lots par système ; le monde tourne en série sans rien changer d'autre | 8 workers de frame | des centaines de lots : la ligne du compteur d'emprunt d'un magasin est partagée par plus de tâches (risque, §13) |
| voies de changements différés | une par participant et par système `Structural` (§3.8) | une ou deux | 8 à 12 | une par participant, créée quand la règle des workers en ajoute |
| plages au même worker, plages voisines sur un cache partagé | **non promis** : sous macOS un worker n'est attaché à aucun cœur ; conçu pour Linux et Windows seulement, par le réglage mesuré `task.range_affinity` de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (défaut `off`) | sans objet | sans objet (macOS) | sous Linux et Windows, selon les groupes de cache lus, si la mesure le retient |

Ce que la machine **ne change pas** : le monde lui-même (invariance, §3.8). Ce qui ne se
mesure que sur la machine de mesure — la fraction du cache, le coût des emprunts — est
conçu pour les autres par la règle ci-dessus, et le dit ; les bancs publient la machine avec
leurs chiffres. Les blocs de colonnes sont des allocations séparées d'au moins une page :
deux tâches qui écrivent deux blocs n'écrivent jamais la même ligne de cache. Aucune grande
page (`core.md` §6.3, T-CPU-7).

**C-4 pour N workers.** Le critère se lit pour les N workers de frame que l'ordonnanceur place
sur le niveau de cœurs le plus rapide de la machine : efficacité = accélération à N ÷ N. Sur la
machine de mesure, N = 8 (les huit cœurs performance) : c'est le seuil du critère. Le banc
`bench/ecs-scaling` relève la courbe de 1 à N, et le niveau de chaque participant
(`task.thread.list`) ; sur une machine à un seul niveau, N est le nombre de cœurs moins ce que
l'ordonnanceur réserve.

### 6.5 Quand rien ne change

Scène chargée, aucune entrée, aucun mouvement : aucun changement différé (le nœud de plan lit
« vide » et repart) ; chaque système sur changement lit une version par type lu et ne tourne
pas ; la propagation ne trouve aucune ligne marquée ; la publication ne lit aucune ligne ; le
journal de structure n'est pas écrit ; aucune allocation. Coût, pour le monde, d'un pas
immobile : **une lecture atomique par type lu par chaque système, plus les barrières vides**,
indépendant du nombre d'archétypes, de blocs et d'entités (§3.6). Budget proposé pour la part
du monde : **au plus 5 µs pour 200 systèmes qui lisent chacun trois types**, quel que soit le
monde `[à mesurer : banc annoncé bench/ecs-changement]` ; le coût d'un nœud vide de
l'ordonnanceur est dans son propre budget. Un pas immobile n'est d'ailleurs souvent pas joué :
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10 endort la piste quand le bilan dit que rien n'a changé.

### 6.6 Ce qui borne le temps de compilation (D14, C-1)

1. Les deux crates de macros dépendent de `syn` 3, `quote` et `proc-macro2`, que
   `serde_derive` 1.0.229, `rkyv_derive` 0.8.18 et `clap_derive` 4.6.8 tirent déjà (vérifié
   sur le registre le 2026-11-17) : aucune bibliothèque d'analyse de plus dans l'arbre, et une
   seule version majeure de `syn` (`bevy_reflect_derive` 0.20.1 en ajouterait une seconde,
   `syn` 2).
2. Le code généré est **linéaire** : par type, un descripteur statique et trois `match` sur les
   champs ; par système, un nœud concret proportionnel à ses paramètres.
3. Les seules implémentations sur des n-uplets sont celles de `RowAccess`, jusqu'à 8 éléments,
   écrites par une macro déclarative de quatre lignes (essai C) ; `SystemNeed` n'en a aucune
   (un regroupement passe par `#[derive(SystemNeeds)]`). `bevy_ecs` 0.20.1 en génère jusqu'à
   16 éléments, sur 18 sites (`all_tuples!`, lu dans son source).
4. Les macros vivent dans leurs crates `*_macros` ; `t3dd_reflect` n'a qu'une dépendance
   optionnelle (`serde`, sans dérivation), `t3dd_ecs` une seule (`atomic_refcell`), deux si la
   bascule de DEC-114 fait entrer `hecs` (question 6), avec la seule option `std`, donc sans son
   option `macros` (sa dérivation, `hecs-macros`) ni macro procédurale.
5. Budget : celui de `serde` par type, **mesuré** (Q-ECS8, §12 ; crate de 200 types, profil dev
   du moteur, médiane de 5 builds) : **11,1 ms par type en build incrémental** (2,31 s, EIQ
   0,22 s, contre 0,093 s sans dérivation) et 41,6 ms par type à froid, dépendances comprises.
   Pour comparaison : `facet` 12,2 ms par type en incrémental, `bevy_reflect` 58,0 (5,2 fois
   `serde`, et une seconde version de `syn`, la 2, plus `unsynn`, dans l'arbre). La machine était
   très chargée juste avant la partie D (882 %, 166 % juste après) : un temps de compilation y est
   très sensible, et **le budget se lit donc en rapport à `serde` mesuré dans le même lancement**,
   pas en millisecondes. Il est vérifié par le banc annoncé `bench/macros-expansion` ; une crate
   feuille de 200 types et 50 systèmes doit rester sous C-1 (5 s en incrémental).

### Précisions de cette partie

Ces précisions complètent le texte de cette partie. Quand l'une contredit un passage plus haut, la précision l'emporte ; entre deux précisions, celle au numéro le plus haut l'emporte.

#### Précision 51 : Mémoire de l'ECS comptée juste

Les octets que l'ECS dit tenir sont ceux que le tas lui a donnés, ni plus, ni moins.

- **51.1** **`ArchetypeLayout::bytes` (`src/storage/layout.rs`) compte toutes les listes de la disposition, par leur place (la capacité, pas la longueur)** : les groupes et la liste de blocs de chacun, les deux arbres de sommes partielles, les états des cases et les cases libres, les entités des lignes avec leur liste de listes, les listes gardées pour les groupes vidés et celles réservées pour des groupes pas encore faits, chacune avec sa liste. Dans `develop`, il ne comptait que les entités des lignes (sans leur liste de listes) et les listes gardées ; le reste n'était compté nulle part. `Stores::resident_bytes` (`src/storage/mod.rs`) additionne ce compte à celui des blocs des colonnes *(§6)*
- **51.2** **`held_by_table` (`src/held.rs`) compte le bloc entier d'une table de hachage** : toutes les cases, pleines ou vides, avec leur octet de contrôle et les octets de contrôle au-delà de la dernière case ; 0 pour une table qui n'a jamais pris de bloc. Lu dans la disposition du bloc, en temps constant. `StableIndex::bytes` (`src/identity/stable_index.rs`) la prend : dans `develop`, il comptait la capacité fois la taille d'une entrée, sans les cases vides ni les octets de contrôle *(§6)*
- **51.3** **Pourquoi c'est juste** : un compte de mémoire qui oublie des listes, ou les cases vides d'une table, annonce moins que le tas ne tient, et la borne d'un compte (`ecs.*`) se laisse alors dépasser sans qu'on le voie. Deux essais le prouvent contre le tas lui-même, sans passer par un calcul : `the_bytes_of_a_layout_are_what_the_heap_holds_for_it` (`src/storage/layout.rs`) construit une disposition (trois groupes dont un vidé, des listes réservées, de la place au-delà de la longueur) et attend que `bytes()` soit égal aux octets que le tas tient pour elle ; `a_table_is_counted_as_the_heap_gave_it` (`src/held.rs`) attend que `held_by_table` soit égal aux octets que le tas a donnés à la table, et plus grand que ses seules entrées. Le coût : un calcul de plus de quelques additions, hors de tout chemin d'un pas *(§6)*

#### Précision 68 : Attribut `#[system(passes = …)]` : chemin de la constante du réglage

- **68.1** **`passes` prend un texte ou un chemin** : `#[system(passes = "ecs.spatial.depth_passes")]`, comme avant, ou `#[system(passes = EcsSpatialSettings::DEPTH_PASSES_NAME)]`, le chemin de la constante `<CHAMP>_NAME` qu'écrit `#[settings]` pour le champ (`001-socle-du-moteur-et-reglages/236-reglages-decision-058-le-nom-de-chaque-reglage-une-constante-une-le.md`), pour que le nom du réglage ne soit écrit qu'une fois, dans sa déclaration. La déclaration du système prend la constante elle-même (`passes: Some(EcsSpatialSettings::DEPTH_PASSES_NAME)`), jamais une copie de son texte. La propagation du placement passe au chemin (`spatial/propagate.rs`) *(`crates/t3dd_ecs_macros/src/system.rs`, `crates/t3dd_ecs/src/spatial/propagate.rs`)*
- **68.2** **La grammaire de la clé, vérifiée sous les deux formes** : un texte se vérifie à l'expansion, comme avant ; un chemin, à la compilation, par une constante écrite par l'aide commune des vérifications de la macro (`names::engine_check`, comme celles du module, du nom, de l'ordre, de la phase et de la famille), sur `t3dd_ecs::__support::is_dotted_name` (la règle de `t3dd_base`, désormais exportée par le soutien de la macro) ; le refus est la même phrase (`ecs.passes_refused`, « the key of a setting is segments … joined by dots »). Une valeur qui n'est ni un texte ni un chemin est refusée par la phrase de la clé (« `passes` takes a text or the path of its constant… »), pas par les mots de l'analyseur *(`crates/t3dd_ecs_macros/src/system.rs`, `crates/t3dd_ecs/src/stage/support.rs`)*
- **68.3** **Ce qui reste écrit** : l'exemple d'une clé dans la phrase de refus (`ecs.spatial.depth_passes`), une crate de macros procédurales n'exportant ni constante ni vérification (`001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md` point 4 (b)) *(—)*
- **68.4** **Le manuel** : `docs/help/en/world/systems.md` (la table des clés de `#[system]`) et `docs/help/en/world/placement.md` montrent les deux formes *(`docs/help/en/world/{systems,placement}.md`)*
- **68.5** **Ce qui change de visible** : rien ; la déclaration du système porte le même texte. **Coût** : aucun à l'exécution (une constante vérifiée à la compilation). Essais : ceux de `attribute_tests.rs` (le chemin pris tel quel et sa vérification de grammaire, la phrase du refus d'une valeur d'une autre forme) *(§6)*

**État de l'art (DEC-313)** : vérifié sur internet le 2026-12-14, avec les sources de `001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md` (son paragraphe « État de l'art ») : une assertion de compilation sur une expression constante est la forme courante (`static_assertions`, `const_assert!` ; la référence du langage, « Constant evaluation »), et un attribut de macro procédurale qui prend un chemin plutôt qu'un littéral évite de recopier une valeur déclarée ailleurs (`syn`, `ParseNestedMeta::value`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `010-commandes-api-publique.md` (« Les noms que d'autres crates lisent »)). **Défauts évités** : D14 (aucune forme générique), D16 (rien de plus calculé) ; les autres sans objet.
