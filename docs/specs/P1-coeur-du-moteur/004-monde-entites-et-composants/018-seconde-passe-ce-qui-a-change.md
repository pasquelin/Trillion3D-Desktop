# 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 2/3)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après la relecture de l'agent qui conduit le chantier, DEC-105 et la lecture des brouillons
de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| A1 taille de bloc | `auto` : une fraction du cache L1 de données des cœurs de frame, lu sur la machine ; la mesure tranche la fraction | §3.5, §9 |
| A2 invariance | la clé d'ordre porte sur le rang de bloc et la ligne dans le bloc, jamais sur le lot ni le worker, et l'ordre qu'elle donne ne dépend pas de la taille des blocs ; les handles des entités créées sont donnés à l'application ; somme de flottants par paires alignées sur les rangs de ligne ; test à deux tailles de bloc, 1, 2, 3, 8, 64 participants et dix graines de mélange | §3.3, §3.8, §3.16, §12 |
| A3 cadence supposée | budget de chargement en fraction du pas ; rétention du journal en pas | §3.8, §3.6, §9 |
| A4 machine de mesure | règles pour N workers et une très petite ou très grosse machine ; page d'index qui suit la page mémoire | §6.4, §3.5, §9 |
| A5 un seul découpage | l'ordonnanceur découpe ; deux réglages du monde retirés | §3.7, §9 |
| B1 sections exclusives | nœuds exclusifs dans le graphe du pas (R1) ; tampons dans le monde ; ce qui reste au conducteur ; sans ordonnanceur | §3.8, §3.9, §5, §4 |
| B2 boucle vectorisée | tranches suivies (comparaison et sélection sans branche), suites allumées sous `Enabled<T>` ; tranche brute seulement déclarée | §3.6, §3.7, §12, Q-ECS3 |
| B3 coût d'un pas immobile | une version par type, lue d'abord ; budget revu | §3.6, §6.5 |
| B4 propagation | table de hiérarchie en ordre de parcours ; deux formes au seuil mesuré ; banc annoncé | §3.12, §12 |
| B5 cisaillement | placement global affine | §3.12, §4 |
| B6 clés de type | locales au processus ; empreintes par noms stables | §3.4, §3.13, §3.16 |
| B7 une seule dérivation | formats `serde` pilotés par la réflexion, proposés aux trois designs | §3.14 |
| B8 `Structural` | précisé | §3.9 |
| B9 l'auteur d'un jeu | paramètres en vrais types ; alias, fonctions auxiliaires, regroupements, erreurs, test d'un système seul | §3.9, §4, §6.6 |
| Accord avec `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`7a8bf74`) : possession partagée | tenue par le nœud, prise à la liaison du graphe (temps 2 de `ordonnanceur.md` §3.7) ; `TaskContext::input()` disparaît ; nœud exclusif et `run_graph_owned` fournis | §3.8, §3.9, §13 |
| … : découpage | l'ordonnanceur seul ; aucune taille minimale de lot connue du monde ; le plan peut donner le nombre de lignes occupées | §3.7, §3.9 |
| … : ordre des changements différés | rang de bloc, jamais rang de lot ; voies par participant, sortie rangée par bloc lue dans l'ordre, sans tri ni fusion | §3.8, §6.1, §11 |
| … : `WorkerLocal` et `BlockOutput` | le contrat entre dans la documentation ; ce que chaque nœud du socle utilise ; somme de flottants par arbre aligné sur les rangs de ligne, `REDUCTION_ROWS` retirée | §3.8, §3.9, §3.12, §9, §11 |
| … : même worker, groupes de cache | promesse retirée ; conçue pour Linux et Windows seulement, par `task.range_affinity` | §3.5, §6.4 |
| … : `NodeRank`, `shuffle_seed`, `atomic_refcell` par son L0 | acceptés | §3.6, §12, §14 |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`1125d30`) et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`428e254`) | valeur de départ d'un type d'argument et `field_mut` par rang donnés ; graine réfléchie unique dans `t3dd_reflect` ; acceptations de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` notées, `Mat3` encore attendu | §3.14, §13 |
| Tour d'accord final : graphe du pas | phases `boundary`, `simulate`, `react`, `publish` ; propagation en `react` ; fabrique des nœuds d'application par point | §5, §3.12 |
| … : « le pas a-t-il écrit ? » | `World::written_in`, en O(types écrits), sans compteur partagé ; version de type écrite seulement si une ligne a changé ; `change_counter` et le compte de lignes marquées par bloc retirés | §3.6, §4, §5 |
| … : commandes des systèmes | `DeferredWriter::send` (le paramètre `Deferred` est renommé), même clé ; `drain_sent_commands` au nœud 1 du pas suivant ; commande interdite refusée à la compilation | §3.8, §4 |
| … : un seul lecteur de valeurs | `ReflectReader` à événements dans `t3dd_reflect`, adaptateurs `serde` en option ; alias de variantes | §3.14, §4 |
| … : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | colonne détachée, `CreationBatch` à sections, handles réservés et groupes, `EntityHandle::DANGLING`, `ObjectLink`, index qui refuse, préfixe de module vérifié ; réservation en bloc dans un nœud exclusif | §3.3, §3.4, §3.8, §3.15, §13 |
| … : réglages | `SettingsPublisher` implémenté par le monde, étape 1c ; colonne « Machine » dans la table ; `ecs.log.retained_ticks` en pas | §3.1, §3.10, §9 |
| … : `WorldAccess` | accès aux ressources par fermeture, pas par référence nue (raison écrite) | §3.16, §13 |
| … : cisaillement publié | décomposition la plus proche et bit « cisaillé » en P1 ; forme matrice au rendu (P3) | §3.12 |
| Relecture de conformité : événements pilotables (B1) | `world.event.list`, `world.event.read`, `world.event.add` ; compteurs dans `world.status` ; sujet `world.identity_refused` | §3.10, §9 |
| … : possession partagée (M1) | `StorageShare` opaque sans `Clone`, prise hors d'un pas seulement, comptée ; `World::cells` retiré ; ligne D1 corrigée ; question 5 | §3.9, §4, §7, §13 |
| … : lots (M2) | identités et empreintes à L3 ; observateur de structure pour la table de hiérarchie ; lots en suite ; tests et coquilles attribués | §14 |
| … : journal (M3) | un segment par pas, jamais coupé dans un pas ; `ecs.log.max_bytes` dérivé de la mémoire permise ; `retained_ticks` = 2 × `max_backlog_ticks` ; provenances | §3.6, §6, §9 |
| … : valeurs supposées (M4) | `parallel_min_moves` retiré (l'ordonnanceur décide sur `WorkPlan`) ; propagation choisie par coûts étalonnés au démarrage ; repli de cache en constante nommée | §3.5, §3.8, §3.12, §9 |
| … : noms | identifiants repris d'une autre bibliothèque renommés (table ci-dessous) ; « (Actor) » retiré | partout |
| … : mineurs | tests nommés ; C-10 au plan de mesures ; question 4 selon DEC-083 et DEC-086 ; `serde` à l'exécution ; `syn` avec `full` ; alignement par `CacheAligned` ; tailles recalculées ; contradictions levées ; `reserve_entities` sur une tranche fournie ; `shipyard` aux alternatives ; commutateur qui marque la ligne | §3.3, §3.5, §3.6, §3.10, §10, §11, §12, §13 |
| Tour de clôture | `WorldRead` et `WorldAccess` par `World`, `StorageReadView`, `BoundaryReadsResource` ; règle d'étalement de l'ordonnanceur pour les nœuds de magasin ; étalonnage de la propagation sur des workers de frame ; `World::trim` au nœud S5 avec `ResourceDecl::trim` ; lot de service au lieu du « point de service du conducteur » | §3.8, §3.12, §3.16, §4, §5, §13 |

**Noms à nous** (relecture de conformité, tranché par l'agent qui conduit le chantier : un terme
générique du métier reste permis — `World`, `Entity`, `Component`, `Resource`, `Query`,
`System`, `With`, `Without`, `Reflect` au sens de « réflexion » ; une tournure propre à une
autre bibliothèque ne l'est pas). Les autres designs qui citent l'ancien nom s'alignent :

| Ancien nom | Nouveau nom | Pourquoi |
|------------|-------------|----------|
| `EntityRef` | `EntityHandle` | `EntityRef` est un type de `bevy_ecs` (une vue en lecture d'une entité), autre chose que notre handle |
| `ChildOf` | `ParentLink` | composant de hiérarchie de `bevy_ecs` |
| `Res<T>`, `ResMut<T>` | `ResourceRead<T>`, `ResourceWrite<T>` | paramètres de `bevy_ecs` |
| `QueryData`, `QueryFilter` | `RowAccess`, `RowFilter` | traits de `bevy_ecs` |
| `SystemParam`, `#[derive(SystemParams)]` | `SystemNeed`, `#[derive(SystemNeeds)]` | trait et dérivation de `bevy_ecs` |
| `run_system_once` | `run_system_alone` | méthode de `bevy_ecs` |
| `Changed<T>`, `Added<T>`, `Removed<K>` | `RowsChanged<T>`, `RowsAdded<T>`, `RowsRemoved<K>` | filtres de `bevy_ecs` |
| `Spawned`, `Despawned` (filtres du journal) | `Created`, `Destroyed` | vocabulaire « spawn » de `bevy_ecs` |
| `Mut<T>` | `TrackedMut<T>` | type de `bevy_ecs` |
| `EventReader<E>`, `EventWriter<E>` | `EventInbox<E>`, `EventOutbox<E>` | paramètres de `bevy_ecs` |
| `SpawnBatch`, `World::spawn_batch` | `CreationBatch`, `World::apply_creation_batch` | méthode de `bevy_ecs` |
| `spawn_now`, `despawn_now` ; `DeferredWriter::spawn`, `despawn` ; enregistrements `Spawn`, `Despawn` | `create_now`, `destroy_now` ; `create`, `destroy` ; `Create`, `Destroy` | vocabulaire « spawn » |
| `ReflectRef` | `BorrowedValue` | type de `bevy_reflect` |
| `Deferred` (paramètre) | `DeferredWriter` | déjà au tour d'accord : `Deferred` est aussi une bande de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| `SystemInput`, `#[derive(SystemInputs)]` (nom de la relecture précédente) | `SystemNeed`, `#[derive(SystemNeeds)]` | seconde lecture de conformité : `SystemInput` est un trait de `bevy_ecs` |
| `apply_deferred_now` | `write_queued_now` | `apply_deferred` est un nom de `bevy_ecs` |
| `ReflectSer` | `ValueToSerde` | `ReflectSerializer` de `bevy_reflect` en est trop proche |
| `AttachedTo` (nom de la relecture précédente) | `ParentLink` | trop proche du vocabulaire d'attache du moteur de référence |

**Seconde lecture de conformité (`d2e5430`).** B1, M1, M3 et M4 confirmés corrigés. Restaient :
deux tests de la part de stockage rattachés à tort à L3 — `storage_share_not_in_step` passe à L4
(le monde ne sait qu'il est dans un pas qu'avec `written_in`), `storage_shares_released_with_graph`
à L6 (il lui faut un graphe et des nœuds) ; trois restes de texte (« empreintes » au contenu de L8,
« références locales » à celui de L5, « seul `ecs.chunk.target_bytes` est dérivé » alors que
`ecs.log.max_bytes` l'est aussi, `Added` pour `RowsAdded`) ; et quatre noms, tranchés par l'agent
qui conduit le chantier (table ci-dessus, quatre dernières lignes) : `SystemNeed`,
`write_queued_now`, `ValueToSerde`, `ParentLink`.

**Alignement sur la suite des graphes (`ordonnanceur.md` §3.7, troisième lecture de conformité).**
La prise des parts suit les trois temps compilé, **lié**, installé : `World::storage_binding()`
remplace `World::share_storage()` (retirée de l'API publique) ; `StorageBinding::share()` est la
seule voie vers une part ; un pas ne s'ouvre pas tant qu'une liaison vit ; les tests suivent
(§3.9, §4, §12, §14).

**Identité réservée avant le monde (dernière lecture de conformité, `1773564`).** La comparaison
d'identité à la liaison empêchait une piste de naître : ses graphes sont compilés avant que S2
crée son monde. L'identité se réserve donc avant lui (`WorldId::reserve`, `ReservedWorldId`,
`World::with_reserved_id`), §3.9, §4, §12, §14.

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| Le stockage n'est pas une table par archétype qui porte toutes ses colonnes : les entités sont groupées par archétype, chaque type de composant a son magasin (§3.5) | un accès de plus par lecture par handle ; une méthode par magasin pour déplacer une entité ; mesurés par `prep-ecs` (§12) : la lecture par handle du témoin coûte 1,85 à 2,37 fois celle de `hecs`, ce qui fait jouer DEC-114 (question 6) ; l'ajout et le retrait restent à 25 % près | emprunts au grain du type déclaré, application parallèle par magasin, et la forme A laissée ouverte |
| La hiérarchie et le placement vivent dans `t3dd_ecs` (module `spatial`) | une crate du socle un peu plus grande | tout le moteur les lit ; une crate de plus ne servirait pas D14 |
| `t3dd_ecs` dépend de `t3dd_tasks`, `t3dd_command` et `t3dd_settings` (couche 1) | ordre de compilation | nœuds et contexte de tâche, commandes, réglages ; aucun cycle (§3.1) |
| Dépendances tierces : `atomic_refcell` (exécution), `serde` sans dérivation (optionnelle, `t3dd_reflect`), `syn` 3, `quote`, `proc-macro2` (compilation, déjà dans l'arbre) | deux bibliothèques sans dépendance propre | tâches `'static` de l'ordonnanceur ; formats éprouvés sans seconde dérivation |
| Des implémentations sur des n-uplets jusqu'à 8 (`RowAccess`) | du code généré à la compilation, borné | les paramètres de système sont de vrais types (B9) ; mesuré par `bench/macros-expansion` |

### Risques

- **Le Rust sûr trop lent** sur une opération chaude (Q-ECS1) : **le risque s'est réalisé** pour
  le témoin tel qu'il est (§12) : lecture par handle 1,85 à 2,37 fois `hecs`, parcours de très
  grands archétypes 1,6 à 1,8 fois, au-delà du bruit, sur une machine chargée. L'issue est
  tranchée (DEC-114, lue avec DEC-130) : le seul stockage serait pris à `hecs` (§10) ; le tour
  d'optimisation qui la précède est décidé par le mainteneur (question 6 (a), DEC-128). Ce qui
  reste à craindre : que le second tour, sur une machine aussi chargée, ne sorte pas mieux du
  bruit que le premier ; le moyen est de le lancer à un moment calme. Et, depuis DEC-130, qu'il
  ne reste plus de marge : un gain de `hecs` de quelques pour cent au-delà du bruit, sur une
  seule ligne courante, fait basculer ; un bruit plus petit sur une machine calme rend lisibles
  des écarts plus petits, dans les deux sens. Moyen : la combinaison (reprendre l'idée qui gagne)
  avant la bascule, que le second tour essaie déjà.
- **Des résultats partagés** (DEC-130) : si, au second tour, chacun gagne au-delà du bruit sur des
  lignes différentes, la règle ne choisit pas seule ; il faut concevoir une combinaison qui garde
  les deux gains, ce qui prend une précision de plus, présenté au mainteneur (DEC-128 ; depuis
DEC-223, après la validation, le code partant sur notre stockage, TM-E1).
- **La bascule du stockage elle-même**, désormais probable. Avec `hecs`, une colonne qui grandit
  est recopiée entière : un pic au moment où un archétype dépasse sa capacité (D15). Moyen :
  capacité réservée au chargement, pire temps publié par `bench/ecs-structure`. Et les marques
  de changement, tenues par nous à côté de colonnes qui ne sont pas à nous, doivent suivre
  chaque déplacement de ligne : le modèle naïf de L5 et `same_world_any_machine` le vérifient ;
  avec le suivi par bloc par défaut (Q-ECS3), ces colonnes parallèles sont plus rares (types
  répliqués, spatiaux, `authored`, déclarés `rows`), mais les blocs de marques n'ont plus de blocs de données
  en face : ils se rangent par plages de lignes de la colonne de `hecs`, de la taille de la règle
  du §3.5. **Zéro allocation non prouvé** : le banc a compté le tampon de commandes de `hecs`
  (4 allocations et 1 réallocation par entité changée en A4, en régime établi), que la bascule
  n'emploierait pas, mais pas ses `insert` et `remove` directs, par lesquels nos voies
  appliqueraient les changements ; s'ils allouent (un ensemble de colonnes ou une arête
  d'archétype construits à chaque déplacement), C-2 tombe. Moyen : ce compte est demandé au second
  tour (`insert`/`remove` directs de `hecs`, compteur d'allocations, A4 et A5), et, si la bascule a
  lieu sans second tour, un test d'allocation à L5 (`apply_plan_allocates_nothing` sur le stockage
  de `hecs`) avant tout autre lot. Si aucune candidate admissible ne comble l'écart, notre stockage
  reste et l'écart est publié (lecture de l'architecte, confirmée par DEC-128, §10).
- **Le suivi par bloc par défaut** (Q-ECS3) : un lecteur aval qui voulait la ligne et ne l'a pas
  déclarée voit tout le bloc changé et travaille plus, sans faute de résultat. Moyen : marques de
  ligne d'office pour les types répliqués, spatiaux et `authored` ; demande à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour ses deux
  ensembles (§13) ; `component.list` montre le marquage de chaque type.
- **Le nœud exclusif** est maintenant fourni par `ordonnanceur.md` (§3.7, §3.8) et essayé
  (`r1-essai`) ; le risque qui reste est son coût par pas (quatre barrières au moins), mesuré
  par le banc « un pas » de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et par `bench/ecs-structure`.
- **La ligne du compteur d'emprunt d'un magasin** est partagée par toutes les tâches qui
  touchent ce type ; sur une très grosse machine, des centaines de lots la font passer d'un
  cœur à l'autre. Moyen : `task.min_blocks_per_batch` assez grand, et le banc « emprunts » de
  `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; `prep-ecs` Q-ECS10 n'a rien pu lire hors du bruit (§12 : au plus 0,6 % à
  4 000 000 d'entités, 5 à 10 % en médiane à 16 Kio par bloc) ; dès que ce coût est lisible
  au-delà du bruit (DEC-130, plus de seuil de 1 %), la prise du magasin passe au nœud (une fois par exécution, comptée par un compteur que
  le dernier lot rend), par précision.
- **Le nombre de voies différées** suit le nombre de participants, donc la machine : une voie
  de plus quand la règle des workers en ajoute un (une allocation, comptée, une fois, au point
  de service). La sortie rangée par bloc grandit avec le nombre de blocs d'un plan, sans
  allocation sous sa capacité gardée (`ordonnanceur.md` §3.18).
- **Le plan séquentiel** devient le goulot quand des centaines de milliers de changements
  tombent dans le même pas. Moyen : `bench/ecs-structure` publie sa part ; au-delà de la moitié
  du temps d'application, un plan découpé par archétype source se conçoit par précision.
- **L'explosion du nombre d'archétypes** : commutateurs et magasin par clé pour les états,
  avertissement au-delà de `ecs.archetype.warn_tail_fraction` de mémoire vide, `world.archetype.list`.
- **La table de hiérarchie** se reconstruit, pour un arbre, à chaque rattachement ou
  détachement dans cet arbre : un jeu qui rattache sans cesse dans un très grand arbre paie la
  taille de l'arbre. Moyen : le banc `bench/ecs-hierarchie` ajoute cette charge ; si elle
  pèse, la reconstruction se limite au sous-arbre déplacé, par précision.
- **Le niveau « textes » absent d'un jeu livré piloté par `link`** : le projet choisit (réglage
  de build) ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` l'a accepté, son catalogue le dit (`texts: "absent"`).

### Réponses aux attentes des autres designs

Lues sur `develop` le 2026-11-17, puis au tour d'accord final (page de l'agent qui conduit le
chantier, treize points) : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`55080b6`) §3.7, §3.9, §3.10 et §13 ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
(`7a8bf74`) §13 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`89b2829`) §13 ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`1125d30`) §13 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
(`428e254`) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`26b08a8`) §13.

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** (seconde passe et tour d'accord)

| Attente | Réponse |
|---------|---------|
| 1. Le monde est une valeur possédée, `Send`, déplaçable, sans état global ; plusieurs mondes | **acceptée** : `World` (§4) ; les nœuds tiennent une part du stockage, prise à la liaison de leur graphe (§3.9) ; le monde se déplace dans le lot avec elle |
| Graphe du pas : phases `boundary`, `simulate`, `react`, `publish` ; la fabrique des nœuds d'application | **acceptée** (§5) : les systèmes déclarent leur phase (défaut `simulate`) ; la propagation et les réactions sont en `react` ; `apply_nodes(world, point)` fabrique la suite plan ▪ → magasins → entités et journal ▪ pour chacun des deux points d'application (après `simulate`, après `react`) ; sans rien à appliquer au second, ses deux nœuds exclusifs rendent `Continue` aussitôt et ses nœuds de magasins ont un plan nul |
| (a) `World::written_in(versions du pas, nœuds exécutés)`, en O(colonnes écrites), sans compteur partagé pendant les tâches | **acceptée, mieux** : en O(**types** écrits par les nœuds exécutés), à partir des versions de type (§3.6) ; une version de type n'est écrite que par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur d'emprunt qu'elle a déjà prise ; `change_counter` disparaît |
| (b) rien pour l'extraction : les voies remplacent le compte par tranche | **acceptée** : le compte de lignes marquées par bloc est retiré (§3.6) ; les tâches d'extraction lisent les marques de `GlobalPlacement` et écrivent dans le `BlockOutput` du nœud de publication ; le bilan échange les cases contre les voies (§3.9, tableau « Réduire en parallèle ») |
| (c) `DeferredWriter` porte aussi les commandes des systèmes | **acceptée** (tour d'accord, point 5) : `DeferredWriter::send`, même clé ; lues au nœud 1 du pas suivant par `World::drain_sent_commands`, dans l'ordre de la clé (§3.8). Le nom du paramètre devient `DeferredWriter` (il s'appelait `Deferred`, qui est aussi le nom d'une bande de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). **À aligner chez `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** : son §3.7 écrit encore « un tampon par plage de parcours, possédé par l'état du système, fusion des k listes triées » ; la forme retenue est celle de §3.8 ici (voies par participant et cases par bloc, dans le monde ; ni tri ni fusion) |
| (d) la fabrique des nœuds d'application | **acceptée** : ci-dessus |
| (e) la propagation écrit `GlobalPlacement` avec `set_if_changed` | **acceptée** (§3.12) |
| `ecs.log.retained_versions` exprimé en pas | **acceptée** : `ecs.log.retained_ticks`, `machine = none` (§9). **Changé depuis le tour d'accord** (relecture de conformité, M3) : le défaut n'est plus 128 pas sans provenance, mais `auto` = 2 × `frame.sim.max_backlog_ticks` (un lecteur hors du pas passe au moins une fois par lot), borné par une mémoire `ecs.log.max_bytes` dérivée de `memory.allowed_bytes` ; et le pas en cours n'est jamais coupé. Avec les défauts de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`max_pending_ticks` = `max_backlog_ticks`), c'est la valeur que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` proposait (2 × `max_pending_ticks`) |
| Personne ne garde le placement précédent | **acceptée** : la règle « dernier publié » de son interpolateur suffit (son §3.9) ; le monde ne garde rien |
| 3. Activation des systèmes : `SimClock` « à chaque pas », `WakeAt`, sinon « sur changement » | **acceptée** (§3.6) ; `SimClock` n'est pas comptée par `written_in` |
| 4. Type de la transformation, téléportation | **acceptée avec un changement** : placement global affine ; une ligne cisaillée est publiée par sa décomposition la plus proche, avec un bit « cisaillé » dans ses drapeaux, et comptée ; la forme matrice exacte est au rendu (P3) (§3.12). Téléportation : un bit par ligne de `Placement`, effacé après publication |
| 5. Tampons différés appliqués au point d'application ; même ordre | **acceptée** (§3.8) |
| 6. Aucun système de simulation ne reçoit le temps réel | **acceptée** |
| 7. L'étape `trim` du monde | **acceptée** : dans le lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), un nœud parallèle par magasin (`trim_nodes`), puis le nœud exclusif qui appelle `World::trim` pour le reste et vide les modules l'un après l'autre (forme alignée le 2026-11-19) |
| §3.4 : qui crée un monde et sa piste | **tranché chez lui** (`scene.open {into: new_track}`, piste créée au lot de service) ; ce design fournit `World::new` et ne déclare pas de `world.create` |

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`**

| Attente | Réponse |
|---------|---------|
| 1. Systèmes en `FrameTask` `'static` : « plan » = nombre de morceaux (0 si rien n'a changé), « run » = une plage | **acceptée** : un élément est un bloc de la requête (§3.7, §3.9) ; la part du stockage est tenue par le nœud, prise à la liaison du graphe (son §3.7 ; aligné en §3.9) |
| 2. Emprunts vérifiés à l'exécution, sans attente, `atomic_refcell`, granularité choisie par le monde | **acceptée** : magasin en partagé, bloc en exclusif ou partagé (forme B, §3.9) |
| 3. `AccessSet` sur des identifiants attribués par l'ECS ; changements structurels hors de toute exécution de graphe | **acceptée pour les accès** (les clés de type, §3.4) ; **remplacée pour l'application** par la direction R1 : l'application se fait **dans** le graphe du pas, par des nœuds exclusifs et un nœud par magasin (§3.8) ; le **nœud exclusif** est fourni (son §3.7, §3.8) |
| 4. `bench/ecs-scaling` relève la classe de chaque participant | **acceptée** (§12) |
| 5. Un module éteint ne fournit aucun nœud | **acceptée** (§3.2) |
| Réglages de découpage | **un seul découpe : l'ordonnanceur** (`task.min_blocks_per_batch`, `task.batches_per_participant`) ; les réglages de découpage du monde sont retirés (point A5) ; le monde ne connaît pas de taille minimale de lot, il peut donner le nombre de lignes occupées du plan (§3.9) |

Ses réponses de seconde passe (son §13, « Attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` », neuf points), et ce que ce
design en fait :

| Sa réponse | Ici |
|------------|-----|
| 1. Possession partagée de `WorldCells` tenue par le nœud, prise à sa construction | **alignée, puis précisée** (suite des graphes, troisième lecture de conformité de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) : prise à la **liaison** du graphe, dans le lot de service, par `StorageBinding` ; §3.9 (« Le nœud généré », tableau de la forme B) ; plus rien n'y passe par la boucle des workers |
| 2. Graphe depuis `SystemDecl`, rangs comme versions (`NodeRank`) | **accepté** : §3.6 ; la base du pas avance du nombre de nœuds du graphe joué, donc les versions restent croissantes quand le graphe est recompilé |
| 3. `task.access_conflict` ; rien ne tourne pendant l'application, encadrée par les barrières « plan » et « entités et journal » | **accepté** : §3.8 |
| 4. Même worker pour la même plage, groupes de cache : refusés sous macOS ; `task.range_affinity` sous Linux et Windows | **accepté** : la promesse est retirée de §3.5 et de §6.4, qui l'écrivent comme conçue pour Linux et Windows seulement, par son réglage |
| 5. Portée sûre sans allocation : non offerte en P1 | **accepté** : la forme A reste ouverte, rien n'en dépend (§3.9) |
| 6. Systèmes `exclusive` en nœuds exclusifs, `&mut World` par l'entrée | **accepté** : §3.9 ; `TaskContext::input()` disparaît de ce design |
| 7. `task.test.shuffle_seed` | **accepté** : le test d'invariance (§12) le joue sur dix graines, en plus de 1, 2, 3, 8, 64 participants |
| 8. `atomic_refcell` par son lot L0 | **accepté**, puis précisé par `005-table-des-lots.md` : ce design ne l'ajoute pas lui-même ; la clé est écrite par la passe `core-L0b` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, dont dépend son lot L3 (§14) |
| 9. Le contrat de son §3.18 dans la documentation des systèmes qui réduisent | **accepté** : §3.9 (« Réduire en parallèle ») ; et ce que les nœuds du socle utilisent : voies + `BlockOutput` pour les changements différés, `BlockOutput` pour la liste de propagation et pour l'extraction, `WorkerLocal<u64>` pour les compteurs, ni l'un ni l'autre pour le bilan (nœud exclusif) ; l'ordre des changements différés porte sur le **rang de bloc** (§3.8), et une somme de flottants qui entre dans le monde suit un arbre fixé par les rangs de ligne, pour ne pas dépendre de la taille des blocs, qui suit la machine (§3.8) |

Ses réponses au tour d'accord (`13a337d`, §13, points 10 à 13), dont ce design prend acte :

- **`BlockOutput<T>` construit par le monde et rangé dans `WorldCells`** : accepté tel quel ; sa
  remise à zéro est `begin`, à une barrière, et rend `task.output_busy` si une case est encore
  empruntée (§3.8) ;
- **`WorkPlan { blocks, rows: Option<u32> }`** : accepté ; ce design y met le nombre de lignes
  occupées pour un système (§3.9) et le nombre de déplacements pour un nœud de magasin (§3.8) ;
- **le rappel de fin de nœud existe** : `FrameTask::finish`, un appel indirect par nœud, sur le
  thread qui finit le dernier lot. Si la prise du magasin par tâche coûte quoi que ce soit de
  lisible au-delà du bruit (Q-ECS10, banc « emprunts » ; DEC-130, plus de seuil de 1 %), la prise
  du magasin passe au nœud et `finish` la rend, par précision ;
- **l'arène de tâche pour la propagation** : `TaskContext::scratch()` (§3.12).

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`**

| Attente | Réponse |
|---------|---------|
| 1. Une structure de réglages publiée comme ressource, lue par `&` ; coût d'obtention par exécution d'un système | **acceptée** : une ressource ; coût par tâche : un emprunt partagé du magasin de la ressource (deux opérations atomiques) et une conversion de type vérifiée |
| 2. Une version par écriture ; un système « seulement si changé » | **acceptée** : version de type (§3.6) ; un système qui lit la ressource est « sur changement » |
| 3. Réflexion : descripteurs statiques, `range`, `length`, `pattern`, `unit`, documentation, variantes en `snake_case` | **acceptée** ; les fichiers de réglages se lisent par `toml_edit` pour la syntaxe et par `ReflectReader` pour le sens, sans `serde` (§3.14, tour d'accord point 6) ; le défaut s'écrit une fois dans `#[setting(default = …)]`, et `TypeDesc::default_value` le reprend du `Default` du type |
| 4. Le registre est-il une ressource du monde ? | **réglé chez lui** (son §3.9) : le registre a un seul écrivain, une tâche du lot de service ; chaque monde tient sa **copie publiée** par ensemble, ressource du monde, mise à jour à l'étape 1c par `SettingsPublisher`, que le monde implémente (§3.10) |
| `t3dd_settings` ne dépend pas de `t3dd_ecs` | **accepté par lui** (§3.1) |
| Chaque réglage dit s'il dépend du matériel (`machine = none` ou `derived`) | **fait** : table de §9 ; deux réglages sont dérivés de la machine : `ecs.chunk.target_bytes` (faits `cpu.levels`, `memory.page_bytes`) et `ecs.log.max_bytes` (fait `memory.allowed_bytes`) ; `l1_fraction` est une part du cache lu, `level_pass_margin` un multiple de coûts étalonnés au démarrage sur la machine même ; `parallel_min_moves` est retiré (l'ordonnanceur décide, sur l'estimation du plan) |

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`**

| Attente | Réponse |
|---------|---------|
| La réflexion porte la documentation, les bornes, les unités, les motifs | **acceptée** ; aucune dérivation `serde` sur les types de commandes : `serde_json` lit par `ReflectSeed` et écrit par `ValueToSerde`, les deux dans `t3dd_reflect`, option `serde` (§3.14, tour d'accord point 6) |
| Le monde implémente `WorldAccess` ; lectures parallèles à la frontière | **acceptée pour `as_any` et `as_any_mut`** (le monde lui-même, que le gestionnaire convertit en `World`). **Refusée telle qu'écrite pour `resource` et `resource_mut`**, avec la raison : une ressource vit dans une cellule à emprunt contrôlé de `WorldCells`, que les nœuds tiennent aussi ; même `&mut World` ne donne pas de référence nue sans garde d'emprunt, et une garde ne peut pas être rendue derrière `&dyn Any` sans allocation. Forme que ce design implémente : `with_resource(&self, id, f: &mut dyn FnMut(&dyn Any)) -> bool` et `with_resource_mut(&mut self, id, f: &mut dyn FnMut(&mut dyn Any)) -> bool` (une fermeture, ni allocation ni attente) ; **repris** par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`391a616`) |
| (tour de clôture, `1a9ad54`) `World` implémente `WorldRead` et `WorldAccess` ; la vue du nœud de lecture sur sa `StorageShare` implémente `WorldRead` ; une ressource `BoundaryReads` par monde | **acceptée** (§3.16, §4) : `StorageReadView` pour la vue ; `BoundaryReadsResource`, ressource du socle créée avec chaque monde, qui enveloppe le type de `t3dd_command` |
| `CommandSender` | **devient** `DeferredWriter::send` (tour d'accord, point 5 ; §3.8) |
| (troisième passe) la valeur de départ d'un type et `field_mut` par rang pour tout type d'argument | **donnés** : `TypeDesc::default_value`, exigée pour un type d'argument et refusée à l'enregistrement de la commande sinon ; `field_mut` dans le trait `Reflect` pour tout type dérivé et tout type fourni (§3.14) |
| `applied_at_frame` et l'indice de pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7) | sans objet ici |

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (§3.9, ligne `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) : handles, `define_handle!`, pools par blocs, arène de
tâche, `FastMap`, `WorldPosition`, étiquette par module — **acceptés**. Sa troisième passe
accepte les six demandes de ce design : `from_array` et `to_array` sur `WorldPosition`,
`Vec3`, `Quat`, et `WorldPosition::offset_rotated` (la propagation, §3.12, s'en sert) ; les
collections du socle ; `ModuleDeclarations::components` ; les étiquettes `ecs.*` ; le comptage
des allocations par thread. Qui assemble les nœuds de `StartOutput` en graphe : **tranché**
(tour d'accord, point 1) — `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fournit le gabarit, ce design les nœuds,
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` compile. **`Mat3` : acceptée** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `1d68a3f`) : `Mat3` (`f32`, colonnes
`x_axis`, `y_axis`, `z_axis`, `from_cols_array`, `to_cols_array`) et
`WorldPosition::offset_linear(linear, local)`, que la propagation emploie (§3.12) pour
`global.position = parent.position + parent.linear × local.position`, en `f64`. Tour de clôture (`ee9006c`) : `World::trim` est appelé au nœud S5 du lot de service, par le nœud
exclusif qui vide ensuite les modules par `RunningModule::trim`, qui ne reçoit plus le monde ; les
magasins sont vidés avant, un nœud parallèle par magasin (`trim_nodes`) ; ce qu'un module garde dans le monde est vidé
par `World::trim`, par la fonction de vidage que sa ressource déclare (§5). `TrackId` vit dans
`t3dd_base` : ce design ne le nomme pas (un monde ne connaît pas sa piste).

### Ce que ce design fournit à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, et ce qu'il lui laisse

§3.15, ligne par ligne. Rien n'en est retiré à la seconde passe. Ce qui a changé de forme :
`read_reflected` rend une valeur réfléchie empruntée (`BorrowedValue`), le temps d'un emprunt ;
`World::type_by_name` résout un nom stable, ses alias, et nomme le module absent ; le
composant d'identité s'appelle `StableIdentity` ; les empreintes rangent par noms stables ; le
texte de la scène se lit par `ReflectReader`, nourri des événements de `toml_parser`, sans
`serde`, qui garde au besoin les champs inconnus dans un réceptacle (§3.14) ; `CreationBatch` a un
budget en fraction du pas ; une entité créée **par un système** est une entité en attente
jusqu'à l'application.

**Réponses à son §13 « Attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` » (huit points, `26b08a8`) :**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | une colonne typée par type de composant, hors archétype, qui copie vers les colonnes d'un `CreationBatch` | **acceptée** : `DetachedColumn`, créée par `ComponentDecl::detached` (§3.8, §4) |
| 2 | `CreationBatch` avec des handles réservés en bloc et des groupes jamais coupés | **acceptée** (§3.8) ; un groupe plus gros que le budget s'applique entier, seul dans son pas, et se compte |
| 3 | un `EntityHandle` sentinelle, toujours périmé | **acceptée** : `EntityHandle::DANGLING` (§3.3) |
| 4 | des alias sur les variantes d'énumération | **acceptée** (§3.14) |
| 5 | `ObjectLink { document, object }`, type du socle | **acceptée** : dans `t3dd_ecs`, module `identity`, genre de réflexion `object_link` (§3.3) |
| 6 | l'index des identités stables rend une erreur au lieu de remplacer | **acceptée** : `IdentityTaken` dans un nœud exclusif ; pour un changement différé, l'ajout de l'identité est retiré, signalé et compté (§3.3) |
| 7 | les composants `authored` se copient | **acceptée** : `Clone` exigé par la dérivation pour ce rôle, copie monomorphisée (§3.8) |
| 8 | `insert_reflected` marque la ligne ; le nom stable commence par le nom du module | **confirmé** : les deux (§3.4, §3.15) ; le gel refuse un préfixe qui ne correspond pas au module |
| §3.11 | « réserver d'un coup les `EntityHandle` de tous les objets, pour remplir les références avant la création » reste-t-il possible, puisque la seconde passe donne les handles des entités créées par un système à l'application ? | **oui, sous cette forme** : `World::reserve_entities(n)` dans un **nœud exclusif** (la frontière, ou un nœud du lot de service), où un seul thread touche la table, donc dans un ordre déterministe. Ce que la seconde passe a retiré, c'est la réservation depuis des tâches parallèles. Conséquence pour son étape 2 : la réservation se fait au lot de service (ou à la frontière), **avant** le travail de fond qui remplit les colonnes ; elle ne peut pas se faire dans le travail de fond lui-même, qui ne tient pas le monde. Coût : un aller et retour de plus entre le lot de service et le travail de fond, une fois par chargement (§3.3). **Retenu par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** (`35b7bf8`, au nœud S4 du lot de service, avant le travail de fond) ; la forme sans aller et retour (références locales au lot) proposée au tour d'accord n'est donc pas fournie |
| §3.4 | un réceptacle des champs inconnus qui reçoit le texte d'origine | **acceptée** : `UnknownFields::Keep` rend le chemin et l'empan de toute la valeur ; la scène tire le texte de son tampon (§3.14) |
| §3.5 | le contrôle de version ne refuse que le genre changé d'un champ existant | **acceptée** (§3.14) |
| budget | son §3.11 cite `ecs.apply.batch_budget_us` | le réglage est `ecs.apply.batch_budget_fraction`, en fraction du pas (DEC-105) |

