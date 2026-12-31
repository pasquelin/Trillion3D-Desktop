# ordonnanceur — 3. Architecture … 3.7 Le graphe d'une étape (partie 2/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

### 3.7 Le graphe d'une étape

**Ce qu'on lui donne.** Un `GraphSpec` : des nœuds dans un ordre de déclaration, chacun avec
un nom statique, le module qui le possède, sa bande, son affinité éventuelle (un thread
attaché), son **ensemble d'accès** (`AccessKey` lus et écrits : les clés du monde, attribuées
par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.4) et des contraintes d'ordre, et sa **sorte** :

| Sorte de nœud | Ce qu'il reçoit | Combien de tâches | Exemples |
|---------------|-----------------|-------------------|----------|
| **parallèle** (`FrameTask`) | `TaskContext` et une plage de blocs ; il atteint le stockage par la part qu'il tient depuis la liaison du graphe (§3.7, §3.8) | autant que de lots (ci-dessous) | les systèmes de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, l'application des changements différés « un nœud par magasin », la publication |
| **exclusif** (`ExclusiveTask`) | `&mut` sur l'**entrée** de l'exécution (le monde de la piste et ce qui va avec : §3.8), par un emprunt contrôlé qui n'attend jamais | une | la frontière de commandes et l'horloge, le plan d'application des changements différés, la table des entités et le journal, le bilan du pas, la création en lot, les systèmes déclarés `exclusive` par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` |
| **jalon** | rien ; il finit quand quelqu'un appelle `signal_milestone` | aucune | une fin de chargement attendue par une étape |

Qui construit le `GraphSpec` (accord de ce passage avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9 et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7) :
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fixe les phases d'un pas et leurs barrières ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` fournit les nœuds de
systèmes, leurs accès et `conflicts` ; ce design compile (hors de la frame), lie (dans le lot de
service, hors d'un pas), installe (S6 pour le graphe de pas, le conducteur pour le graphe de
service, au retour du lot) et exécute : les trois temps ci-dessous, et non « installé à la
frontière », formule d'une passe précédente (corrigée le 2026-11-19).

**Compilation** (hors de la frame ; elle alloue) :

1. arêtes : deux nœuds parallèles sont ordonnés s'ils sont en conflit (`conflicts` de
   `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; le premier déclaré passe avant ; plus les contraintes d'ordre ; **un nœud
   exclusif est une barrière** : il passe après tous les nœuds déclarés avant lui et avant
   tous ceux déclarés après lui ; deux nœuds exclusifs ne sont jamais concurrents
   (`task.graph_exclusive_unordered` sinon) ; un cycle est refusé (`task.graph_cycle`) ; un
   nœud de bande de frame qui dépend d'un nœud de bande de service ou de fond est refusé
   (`task.graph_band_inversion`) ;
2. réduction transitive des arêtes ;
3. tableaux plats : prédécesseurs, suivants, compteurs atomiques par nœud ;
4. **rang** de chaque nœud : sa place dans l'ordre topologique où les égalités se départagent
   par l'ordre de déclaration. Le rang est stable tant que le `GraphSpec` ne change pas ; il
   change, avec le numéro de version du graphe, quand le graphe est recompilé. `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` s'en
   sert comme version d'un système et comme clé d'ordre de ses changements différés
   (`NodeRank`, donné par `TaskContext`).

Le même `GraphSpec` donne toujours le même graphe.

**Exécution** (zéro allocation) :

1. **départ** : le soumetteur remet le compteur de nœuds restants, écrit la **base de
   versions** de l'exécution (ci-dessous), et pose **une seule** tâche de départ dans la
   bande de l'exécution, ce qui réveille au plus un worker. Il n'évalue **aucun plan** et
   n'exécute rien : c'est le worker qui prend le départ qui traite les racines. Pour un pas
   ou un lot de service de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, la racine est un nœud exclusif, qui a toujours du
   travail (accord de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 : le conducteur garde sa borne, indépendante du nombre
   de systèmes, et une piste dont les pas ne changent rien s'endort au lieu de lancer des
   lots vides) ;
2. **un nœud devient prêt** quand son dernier prédécesseur finit, et c'est le worker qui a
   fini ce prédécesseur qui le traite aussitôt, dans l'ordre des rangs : si le nœud porte un
   indicateur de présence de module (`ModulePresence`, ci-dessous) qui dit « absent », le
   nœud finit sur place sans plan ni tâche ; sinon il évalue le **plan** d'un nœud
   parallèle ; un plan nul finit le nœud **sur place** (ni file, ni
   réveil), et ses suivants sont traités de même, par une pile de nœuds finis réservée à la
   compilation (sa taille est le nombre de nœuds ; aucune récursion, aucune allocation) ; le
   **premier** nœud prêt qui a du travail — un nœud exclusif, ou la plage d'un nœud
   parallèle — va dans l'**emplacement de suite** de ce worker (§3.6), sans passer par une
   file ; les suivants vont dans sa file locale, ce qui réveille un dormeur si personne ne
   cherche (§3.9). Quand une fin rend prêts plus de `task.inline_plans_max` nœuds d'un coup
   (une phase de centaines de systèmes), les plans au-delà ne sont pas évalués en série :
   ils forment une **plage de nœuds à planifier**, posée et coupée en deux à la demande
   comme une plage de blocs, que les autres participants volent ;
3. un nœud parallèle dont le plan rend `k` blocs devient **une seule tâche de plage**
   `[0, k)` ; celui qui la prend en garde la moitié basse et repose la moitié haute, jusqu'à
   arriver à la taille d'un lot (ci-dessous), qu'il traite ; un voleur prend toujours
   la moitié la plus ancienne, donc la plus grosse. Une plage de `k` blocs n'occupe jamais
   plus de ⌈log₂ k⌉ emplacements d'une file, **quel que soit le nombre de participants** :
   les files restent de taille fixe (A2, ci-dessous) ;
4. un lot fini décrémente le compteur de lots de son nœud ; le dernier finit le nœud : il
   remet ses compteurs à leur valeur de départ, **décompte le nœud** de l'exécution, **puis**
   libère ses suivants (dans cet ordre : l'essai `r1-essai` a montré qu'en libérant d'abord
   les suivants, le nœud final pouvait finir et réarmer le graphe avant ce décompte, et le
   pas suivant finissait un nœud trop tôt) ;
5. un nœud exclusif rend l'une de quatre suites : `Continue` (le graphe continue) ;
   `RepeatStep`, réservé au nœud final (vérifié à la compilation) : **réarmer** le même graphe
   pour le pas suivant — remettre le compteur de nœuds, avancer la base de versions, traiter
   la racine **sur le même worker**, sans allocation, sans file, sans passer par le
   conducteur ; `Finish`, au nœud final : l'entrée et le bilan partent dans le port de fin ;
   **`EndRun`**, permis à **tout** nœud exclusif : l'exécution **finit tout de suite**, sans
   jouer les nœuds qui restent (ci-dessous, « Fin anticipée »).

**Fin anticipée d'une exécution** (demande de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 : une pause appliquée par le
nœud de frontière au pas k). Un nœud exclusif est une barrière : quand il tourne, aucune
tâche de l'exécution n'est en vol, et aucun nœud qui le suit n'a été rendu prêt, donc leurs
compteurs sont intacts. `EndRun` n'a donc rien à défaire : le nœud remet son propre
compteur, l'entrée et le bilan partent aussitôt dans le port, avec
`RunOutcome::Ended { node, steps_completed }`. Coût : celui d'un dépôt dans le port, rien
de plus. `EndRun` ne joue pas le bilan du propriétaire : ce que l'entrée laisse ouvert, le
propriétaire le referme dans son port de fin (§3.8, « Qui referme… » ; pour un pas,
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 décide la pause avant d'ouvrir le pas). Un nœud parallèle ne peut pas finir l'exécution (il n'a pas l'entrée, et d'autres
lots du même nœud peuvent tourner) ; s'il doit l'obtenir, il le dit par une donnée que le
nœud exclusif suivant lit. Un essai compilé hors du dépôt (`chain-essai`, Rust sûr, graphe
du pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, alors compté à cinq nœuds exclusifs ; il en a au moins six, §3.8) montre que la forme s'écrit sans `unsafe` et
tourne : une pause posée au milieu d'un lot arrête l'exécution à la frontière, aucun nœud
suivant ne tourne, le monde revient et le lot suivant joue tous ses pas — essai, pas une
mesure ; le test « fin anticipée » de §12 en prend la place.

**Enchaîner les nœuds exclusifs sur un même worker, sans s'endormir** (demande de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 : un pas a **au moins six** nœuds exclusifs, 1, 4, 6, 8a, 8b et 10, plus un par
système déclaré `exclusive` ; à 5 µs la barrière, un pas vide coûterait 30 µs, au-delà du seuil de
25 µs ; compte corrigé le 2026-11-19, il était de cinq). C'est la conséquence des étapes 2 et 5, pas un mode à part :

- quand tous les nœuds parallèles entre deux nœuds exclusifs ont un plan nul, le worker qui
  finit le premier nœud exclusif finit sur place les nœuds vides, trouve le nœud exclusif
  suivant prêt, le met dans **son** emplacement de suite et l'exécute aussitôt. Rien ne passe
  par une file, donc personne n'est réveillé, et rien ne peut le lui voler (l'emplacement de
  suite n'est pas volable) ;
- le nœud final réarme le pas et la racine suivante prend le même chemin : **un lot de n pas
  où rien ne change tourne entier sur un seul worker, pour un seul réveil** (celui du
  départ) ;
- dès qu'un nœud parallèle a du travail, sa plage est prise par ce même worker, qui la coupe
  et pose les moitiés dans sa file : les autres sont réveillés **seulement** à ce moment ;
- coût d'un pas vide : la somme des sections exclusives, des plans, et des fins de nœuds
  (deux écritures et une décrémentation par nœud, §5) ; aucune barrière, aucun réveil.

Le même essai compilé (`chain-essai`) montre que l'enchaînement s'écrit en Rust sûr et
tourne : sur des lots de pas où rien ne change, seul le départ passe par une file, et les
pas se jouent sans faute ; quand des systèmes travaillent, la plage se répartit entre les
participants — essai, pas une mesure. Ce que coûte un pas vide, avec et sans enchaînement,
et le seuil de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (≤ 25 µs de CPU par pas où rien ne change, tous threads), se
jugent au banc `bench/ordonnanceur`, partie « pas vide » (§12).

**La base de versions** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, demande (d) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6). Une exécution ne reçoit
plus d'indice d'image : elle reçoit la **base de versions de la piste**, un entier 64 bits
que le conducteur garde d'un lot à l'autre. `TaskContext::version()` rend la base plus le
rang du nœud (`NodeRank`) ; à chaque réarmement, l'ordonnanceur avance la base du nombre de
nœuds du graphe ; le bilan (`RunReport::version_base_end`) rend la base atteinte, que le
conducteur garde pour le lot suivant. Les versions restent ainsi croissantes d'un pas à
l'autre, d'un lot à l'autre, et quand le graphe est recompilé avec un autre nombre de nœuds.

**Les lots et la taille des files, à toute échelle (A2).** Le nombre de lots d'un nœud est
`max(1, min(k, participants × task.batches_per_participant))`, chaque lot faisant au moins
`task.min_blocks_per_batch` blocs ; il ne remplit plus de file, puisque la plage se coupe
à la demande. Avec 64 participants, un nœud de 4 096 blocs à 4 lots par participant donne
256 lots de 16 blocs : la file de celui qui le prend contient au plus 8 moitiés en attente
(log₂ 256), pas 256 lots. Avec 256 participants : 1 024 lots, au plus 10 moitiés. Les 256
emplacements d'une file locale suffisent donc à toute échelle ; la file globale ne reçoit
que les dépôts des threads qui ne sont pas des participants et les débordements, et sa
taille suit le nombre maximal de participants (`auto` : 16 par participant, au moins
1 024) ; la réserve de tâches à charge fixe aussi (`auto` : 64 par participant, au moins
4 096). La suite de tests tourne à 64 et 256 participants forcés (§12).

**Plages de blocs et ordre stable (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`).** La plage d'un lot est faite de **blocs**
contigus (l'unité de stockage de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; le découpage en lots dépend du nombre de
participants, les blocs non : tout ce qui doit être identique d'une exécution à l'autre
(changements différés, réductions) se range par **rang de bloc**, jamais par lot ni par
worker (§3.18). Qu'une même plage revienne au même worker d'une frame à l'autre n'est **pas**
promis : sans épinglage, un worker n'est attaché à aucun cœur, donc ni à un cache ; c'est
proposé comme réglage mesuré (`task.range_affinity`, défaut `off`, §13) ; le rapprochement
par groupe de quatre cœurs est sans objet sous macOS.

**Ordre mélangé, pour les tests (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, attente 7).** Le réglage de développement
`task.test.shuffle_seed` mélange, à graine donnée, l'ordre des nœuds prêts en même temps et
l'ordre de prise des lots : une dépendance non déclarée change alors le résultat. Coupé, il
ne coûte qu'une comparaison par nœud prêt ; absent d'un jeu livré.

**Plusieurs exécutions en même temps.** Chaque graphe a son emplacement et ses compteurs ;
deux graphes différents peuvent tourner ensemble (simulation N+1 et préparation du rendu
N, D3). Un même graphe ne tourne qu'une fois à la fois (`task.graph_busy`). Une exécution
peut être armée pour partir à la fin d'une autre (`run_graph_after`).

**Deux graphes par piste** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.4, A3). Chaque piste a son graphe de **pas** et son
graphe de **service** (§3.12) ; ils ne tournent jamais en même temps (le monde de la piste
est dans l'entrée de l'un ou de l'autre), mais les graphes de pistes différentes, oui.

**Changer le graphe à chaud : une seule suite, en trois temps.** Un module éteint n'a plus
aucun nœud (DEC-101). Tout graphe — de pas ou de service, premier ou remplaçant — passe par
les trois mêmes temps, dans cet ordre, et l'ordre est tenu par les types :

1. **Compilé** (`Scheduler::compile_graph(GraphSpec) -> CompiledGraph`) hors de la frame,
   par un travail de fond, **sans le monde** : l'ordre, les conflits, les nœuds, chacun avec
   une **place vide** là où il tiendra sa part du stockage.
2. **Lié** (`CompiledGraph::bind(self, binding: &mut dyn Any) -> Result<BoundGraph,
   BindRefused>`) dans le lot de service, **hors d'un pas**, le monde étant dans l'entrée du
   lot : chaque nœud qui atteint le stockage reçoit sa `StorageShare`, une fois. C'est là, et
   seulement là, que les parts se prennent — **au nœud S6 pour une piste qui tourne, au nœud
   S2 pour une piste qui naît**.
3. **Installé** (`Scheduler::install_graph(slot, BoundGraph)`) : le graphe de pas par S6,
   juste après l'avoir lié ; le graphe de service par le conducteur, au retour du lot.
   `install_graph` ne prend qu'un `BoundGraph` : **un graphe qui n'est pas lié n'est jamais
   installé**, et c'est le compilateur qui le garantit. `BoundGraph::keep_names` (lot
   `frame-graphe-remplace`, F1.4 de la boucle d'image) garde d'avance les noms des nœuds,
   sur le fil qui dépose le graphe : `install_graph` n'a alors ni verrou de nom ni allocation.

**Le mécanisme du temps 2, en Rust sûr, sans que `t3dd_tasks` voie le stockage et sans
générique entre crates.** Avant d'être installé, un graphe compilé est une valeur possédée
par celui qui le tient (une boîte dans l'entrée du lot de service) : `bind` prend `self`, donc
`&mut` sur chacun de ses nœuds, sans cellule ni compteur. Pour chaque nœud, dans l'ordre des
rangs, il appelle `FrameTask::bind(&mut self, binding: &mut dyn Any)` (et
`ExclusiveTask::bind`, de même) ; la méthode a un défaut qui ne fait rien, pour un nœud qui
n'atteint pas le stockage. Ce que contient `binding`, `t3dd_tasks` l'ignore : c'est une
valeur de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, la **`StorageBinding`**, que le nœud qui lie obtient par
`World::storage_binding(&self) -> Result<StorageBinding, EcsError>` (hors d'un pas
seulement, `EcsError::ShareInStep` sinon) ; un nœud de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` la retrouve par
`binding.downcast_mut::<StorageBinding>()` et y prend sa part par
`StorageBinding::share(&mut self) -> StorageShare`. `StorageBinding` est `'static` (elle
tient la possession privée du stockage, sans l'exposer), n'est pas `Clone`, et ne vit que le
temps de la liaison : S6 ou S2 la crée, lie, puis la rend. Un nœud qui ne trouve pas la
valeur attendue (une autre valeur, un monde dans un pas) rend `BindError`, et le graphe
entier est refusé : `BindRefused` rend le `CompiledGraph`, pour un nouvel essai au service
suivant, et le journal nomme le nœud (`task.bind_failed`). Un graphe refusé est relié en entier au service suivant. Chaque nœud reprend sa part dans la nouvelle liaison et ne refuse jamais parce qu'il a déjà pris. Coût : un appel par nœud et une
part par nœud qui atteint le stockage, seulement quand un graphe change ; jamais dans un
pas.

**Ce que coûte la place vide à l'exécution.** Rien de mesurable. Un nœud d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` tient sa
part dans un champ à lui (`Option<StorageShare>`) ; un graphe non lié n'est jamais installé,
donc l'exécution ne voit jamais un nœud dont la place est vide : la lecture du champ est une
comparaison toujours vraie, sur une donnée déjà dans la ligne du nœud, prédite sans faute.
Si elle était fausse, ce serait un défaut nommé (`task.node_unbound`), jamais une attente ni
un accès.

**Qui installe quoi, et quand.**

- **Le graphe de pas** d'une piste qui tourne est lié puis installé par le nœud exclusif S6
  du **lot de service** de la piste (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) : à ce moment, aucune exécution du
  graphe de pas de cette piste n'est en vol, puisque le monde de la piste est dans l'entrée
  du lot de service. **S6 est le seul endroit où un graphe de pas est remplacé.**
- **Le graphe de service d'une piste est installé par le conducteur, entre deux lots de cette
  piste : avant son premier lot, puis au retour de son lot de service, quand aucun de ses
  lots n'est en vol.** S6 ne le remplace jamais : il appartient lui-même au graphe de service,
  qui est en vol. S6 **lie** le graphe de service suivant, et le rend dans la sortie du lot ;
  le conducteur l'installe **au cycle où ce lot rentre, avant de lancer le lot suivant de la
  piste** : `install_graph` sur l'emplacement du graphe de service, une prise exclusive de la
  cellule et un échange de pointeur, sans allocation ni compilation ; la prise réussit,
  puisque le monde de la piste est revenu chez lui et qu'aucune exécution de cet emplacement
  n'est en vol. Le graphe de service change de forme quand un magasin apparaît ou disparaît (le
  nœud S5 a **un nœud parallèle par magasin, puis un nœud exclusif** qui vide les modules servis
  l'un après l'autre, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 ; un module servi qui apparaît ou disparaît ne change donc
  pas la forme du graphe ; forme alignée le 2026-11-19, ce qui ferme le point ouvert du §13) : le lot de service le relève et le rend dans son bilan ; un travail de fond le
  recompile (temps 1). Un graphe qui n'est pas encore compilé à un lot de service attend le
  suivant ; l'ancien graphe, complet, sert d'ici là — vrai pour un **ajout** (un magasin neuf
  attend le service suivant pour son vidage, ce qui ne coûte rien) ; pour un **retrait**,
  voir « Changer le jeu de modules d'une piste », ci-dessous.
- **Naissance d'une piste** : **une commande qui crée une piste n'arrive au nœud S2 qu'avec
  les deux premiers graphes de la piste déjà compilés**, par le travail de fond qui prépare la
  piste (avec leurs deux emplacements, réservés par `reserve_graph_slot` hors de la frame).
  S2 crée le monde et **lie les deux graphes** ; le conducteur **les installe tous les deux**
  au retour du lot, avant le premier lot de la piste. Ce sont des premières installations,
  dans des emplacements neufs, pas des remplacements : S6 reste le seul endroit où un graphe
  de pas est remplacé. **Une piste n'existe jamais sans ses graphes** : si l'un des deux
  manque ou ne se lie pas, S2 refuse la commande (sa réponse le dit) et aucune piste n'est
  ajoutée.

**Changer le jeu de modules d'une piste : en deux temps.**

- **D'abord**, les graphes qui correspondent au nouveau jeu de modules (pas et service) sont
  compilés, hors de la frame, par un travail de fond. Les nœuds d'un module sont connus dès la
  fin de son `prepare` (ses systèmes sont dans sa valeur préparée, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7 : `install`
  ne fait que les inscrire), ce qui permet de compiler avant que le module soit installé.
  Tant que ces graphes ne sont pas prêts, le changement attend (`module.enable` ou
  `module.disable` restent `pending`), et rien n'a bougé dans le monde.
- **Puis, à un même point de service** : S3 arrête ou installe le module ; S6 lie et installe
  le graphe de pas, et lie le graphe de service ; le conducteur installe le graphe de service
  au retour du lot. **Le pas suivant ne joue donc jamais un nœud d'un module arrêté**, et
  n'oublie jamais un nœud d'un module installé.
- **Tout nœud d'un module absent a un plan nul et ne prend aucun accès — nœuds de pas
  compris.** C'est ce qui tient la règle précédente même quand le nouveau graphe ne s'installe
  pas : si, au point de service où S3 vient d'arrêter un module, la liaison ou l'installation
  du graphe de pas est refusée à S6 (`BindRefused`, `task.inbox_too_small`), l'ancien graphe
  sert jusqu'au service suivant, mais ses nœuds du module arrêté ne font rien. De même, dans
  le lot de service en vol, le nœud exclusif de S5 saute un module que le S3 du même lot vient
  d'arrêter (son `ModulePresence` est à « absent »).
  **L'indicateur de présence, une seule forme** :
  - **ce que c'est** : `ModulePresence`, un type de `t3dd_tasks` qui ne sait rien des
    modules — une valeur atomique booléenne partagée (une possession partagée
    d'infrastructure, comme le port de fin : son compte ne bouge qu'à la création et à la
    compilation d'un graphe). Fonctions : `ModulePresence::new_absent() -> ModulePresence`,
    `set_present(&self)`, `set_absent(&self)`, `is_present(&self) -> bool` ; `Clone` copie la
    poignée, pas la valeur ;
  - **qui le crée** : l'hôte des modules (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `t3dd_module`), **une fois par module**,
    à son étape `declare`, à « absent » ; il le garde toute la vie du moteur ;
  - **qui le pose** : le nœud S3, et lui seul — à « présent » quand `install` du module a
    réussi, à « absent » au début de `stop`, avant que `stop` ne rende quoi que ce soit ;
    aucun pas de la piste ne tourne à ce moment (son monde est dans le lot de service), et le
    lot de service en vol voit la nouvelle valeur aux nœuds qui suivent S3 ;
  - **qui le tient** : chaque nœud d'un module, dès sa compilation : `NodeSpec::presence`
    reçoit une copie de la poignée du module qui fournit le nœud (aucune pour un nœud du
    socle) ;
  - **ce que lit l'ordonnanceur, pas le nœud** : au moment où un nœud devient prêt (étape 2
    de §3.7), le worker lit `is_present()` **avant** d'appeler le plan ; « absent » finit le
    nœud sur place, comme un plan nul : le plan n'est pas appelé, aucune tâche n'est posée,
    aucun emprunt n'est pris ; un nœud exclusif d'un module absent est sauté de même. Le nœud
    n'a rien à écrire pour cela ;
  - **son coût** : une lecture atomique relâchée par nœud de module et par exécution, sur une
    ligne qui n'est écrite qu'à S3 ; rien pour un nœud du socle.
  **Un magasin, lui, ne disparaît pas d'un monde en marche** : d'après `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`0da3e15`, §3.2,
  §3.4), les types d'un module sont déclarés à `declare`, qu'il soit allumé ou non, et restent
  au registre gelé ; arrêter un module vide ses magasins `runtime` sans les retirer. La règle
  ne vaut donc, en P1, que pour les modules ; elle vaudra pour un magasin le jour où le
  registre se regèle en marche (P7, rechargement du code).
- Tests. **Ici, lot `ordonnanceur-L3`, avec des faux** (un graphe dont des nœuds portent un
  `ModulePresence`, sans module ni conducteur réels) : `absent_node_plans_nothing` (indicateur
  à « absent » : le plan n'est jamais appelé, aucune tâche, aucun emprunt, un nœud exclusif
  sauté, les suivants libérés ; remis à « présent », le nœud tourne de nouveau) et
  `refused_bind_keeps_absent_nodes_idle` (une liaison refusée après la pose à « absent » :
  l'ancien graphe tourne 10³ pas sans exécuter aucun nœud marqué absent). **Dans
  `t3dd_module`, au lot `core-L6`**, qui les prend (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`, point 5), et qui a l'hôte des
  modules et dépend de `frame-L3` (S3, S6, le conducteur) — `t3dd_module` dépend de
  `t3dd_frame`, pas l'inverse : ces tests ne peuvent pas vivre dans `t3dd_frame` —
  : `module_change_waits_for_graphs` (un module allumé pendant
  que ses graphes compilent : rien ne bouge avant qu'ils soient prêts ; au point de service
  suivant, S3, S6 et le conducteur agissent ensemble ; aucun pas ne joue un nœud du module
  arrêté, aucun pas n'en oublie un du module installé ; une liaison refusée à S6 après
  l'arrêt : le pas suivant ne joue aucun nœud du module) et
  `stopped_module_node_plans_nothing` (le nœud exclusif de S5 saute le module arrêté par le S3
  du même lot, et ne prend pour lui aucun emprunt).

**Le mécanisme sans verrou de l'emplacement, et le retrait de l'ancien graphe.**

| Pièce | Forme | Qui y touche, quand |
|-------|-------|---------------------|
| emplacement de graphe | un numéro de version (`AtomicU64`, sur sa propre ligne) et `AtomicRefCell<Option<Arc<GraphBody>>>`. **L'`Arc` naît à la compilation**, dans le travail de fond qui compile (temps 1, qui alloue de toute façon) : `CompiledGraph` porte un `Arc<GraphBody>` dont il est le seul possesseur ; `CompiledGraph::bind` atteint les nœuds par `Arc::get_mut`, qui réussit toujours puisque personne d'autre ne le tient (sinon `task.bind_failed`, un défaut nommé) ; `BoundGraph` porte le même `Arc`. `install_graph` ne fait donc que **déplacer** cet `Arc` dans la cellule : un échange de pointeur, **sans allocation**, chez S6 comme chez le conducteur (corrigé le 2026-11-19 : la passe précédente mettait le graphe « sous `Arc` » à l'installation, ce qui aurait alloué chez le conducteur) | écrit seulement par `install_graph` : prise **exclusive** de la cellule, qui réussit toujours puisque aucune exécution de cet emplacement n'est en vol (si elle échoue, c'est un défaut nommé, `task.graph_busy`, jamais une attente) ; le nouveau graphe remplace l'ancien, la version avance |
| cache d'un participant | une petite table à lui, `task.graph_cache_entries` entrées (emplacement, version, `Arc<GraphBody>`) | à chaque tâche, il compare la version de l'emplacement à celle de son entrée : **une lecture**, aucune écriture, sur une ligne qui n'est écrite qu'à l'installation. Si elle diffère (ou s'il n'a pas d'entrée), il prend la cellule en **partagé**, clone l'`Arc`, rend la cellule : trois opérations atomiques, **une fois par participant et par installation** |
| ancien graphe | gardé par l'ordonnanceur dans une liste de retraits, avec le numéro d'installation | rendu (libéré) par une **tâche de service**, quand chaque participant a annoncé, à son passage au repos, qu'il a vidé de son cache les entrées dont la version est dépassée ; celui qui prend une place y écrit d'abord la dernière installation, avant de lire un graphe, et ne tient donc jamais un graphe que la tâche croit libre ; le joueur d'une boucle qui ne joue plus rend sa place, ou annonce son repos s'il la garde (demande 163, `002-boucle-d-image` A34.2) (l'ancien texte `031-les-retouches-de-la-conformite-de-la-tache-d-amorcage` (archive) point 36). Ainsi la dernière référence n'est jamais celle d'un participant : aucune libération sur un worker, aucune dans une frame. Il est toujours libéré : la tâche qui remet un graphe relit les annonces après une barrière et refait un tour si plus personne n'est en retard, le repos qui annonce lit la liste après une barrière, l'installation qui range un graphe lève le drapeau sans relire la liste (l'ancien texte `031-les-retouches-de-la-conformite-de-la-tache-d-amorcage` (archive) point 40), et la tâche efface son drapeau par un échange, une seule fois, à son début ; elle est postée comme un jeton, jamais refusé, qu'une étagère pleine garde dans sa liste des reprises (l'ancien texte `031-les-retouches-de-la-conformite-de-la-tache-d-amorcage` (archive) points 30, points 32 et 33) |

**Un fil qui ne tient aucun graphe n'en retient aucun** (demande 242). Il l'annonce, et la tâche de
retrait ne l'attend pas et ne le réveille pas. Trois sortes de fils le disent :

- un aide de préparation, qui ne prend jamais une tâche de graphe ;
- un fil attaché qui n'a encore rien joué : il annonce la dernière installation avant sa première tâche ;
- le fil principal, dès que son tour finit : il vide son cache, car il dort dans la boucle du système, qu'un réveil
  de participant ne termine pas.

Un repos poste la tâche de retrait seulement si le fil retenait un graphe (`held_back`) : le fil principal, à jour,
ne la poste donc pas à chaque tour.

Tests : `a_main_thread_asleep_keeps_no_replaced_graph`, `helpers_asleep_keep_no_replaced_graph`,
`a_main_thread_that_keeps_nothing_posts_no_retirement`, `retire_after_a_rest_that_empties_frees_the_graph`.

Ce que cela coûte, et le compte de références : en régime établi, **une lecture par tâche**
et aucune opération sur un compte ; à une installation, chaque participant qui exécute
ensuite une tâche de ce graphe clone l'`Arc` une fois (une opération atomique sur le compte,
hors régime établi), puis le rend quand il purge son cache au repos. Le compte bouge donc à
l'installation et au retrait d'un graphe, **jamais en régime établi** — et non « jamais dans
une frame », comme l'écrivait la passe précédente.

Le fil principal fait exception (demande 242). Il vide son cache à la fin de son tour, pour ne garder
aucun graphe remplacé pendant son repos. Il reprend donc l'`Arc` une fois par graphe et par tour
où il joue une tâche de ce graphe. Ce coût n'est pas mesuré ; seuls des essais et un banc font
jouer ce fil aujourd'hui.

Une bibliothèque d'échange de pointeur
(`arc-swap`) aurait évité le cache, mais au prix d'une dépendance de plus, à `unsafe`, et
sans régler la libération hors des workers : écartée (§11). Tests :
`graph_reinstall_under_load` (10⁴ installations pendant que d'autres pistes tournent, chaque
tâche voit un graphe complet, l'ancien est libéré par une tâche de service),
`graph_count_steady` (compte inchangé sur 1 000 frames sans installation),
`service_graph_replaced_between_lots` (côté ordonnanceur, lot `ordonnanceur-L3` : le graphe de service
d'une piste remplacé 10³ fois par le conducteur entre deux lots, un module servi de plus puis
de moins à chaque fois, pendant que d'autres pistes tournent : jamais `task.graph_busy`, le
lot suivant part avec le nouveau graphe, un graphe pas encore compilé attend le lot suivant,
l'ancien est libéré par une tâche de service ; **et une piste qui naît** : ses deux graphes,
compilés d'avance, liés par S2, installés par le conducteur avant son premier lot ; une
création sans ses deux graphes compilés est refusée, et aucune piste n'existe sans graphe ;
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` a son propre test, `service_graph_installed_between_lots`, dans son lot `frame-L3`),
`unbound_graph_cannot_be_installed` (test de compilation qui doit échouer : `install_graph`
avec un `CompiledGraph`), `bind_refused_returns_graph` (une liaison faite dans un pas, ou avec
une autre valeur, rend `BindRefused` avec le graphe, nomme le nœud, et rien n'est installé).

**La table des graphes grandit hors exécution, sans plafond fixé au démarrage.** Elle part de
`task.graphs.initial` emplacements ; quand il en faut plus, un **segment** de taille double
du précédent est alloué par la tâche de compilation (hors de la frame) et ajouté au bout.
La table est un tableau fixe de 32 `OnceLock<Box<[GraphSlot]>>` (un par segment possible) :
un segment s'écrit une seule fois, et le lire ne coûte qu'une lecture. Les segments ne
bougent jamais : une référence prise sur un emplacement reste valable, aucun participant
n'attend, rien n'est recopié (même forme que la table des pistes de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`,
qui double). Les emplacements des graphes d'une piste retirée sont repris, avec une
génération qui invalide les anciens `RunTicket`. La seule borne, `task.graphs.limit`, est une
garde contre une boucle qui créerait des mondes sans fin ; elle se change à chaud ; au-delà,
`task.too_many_graphs`. La limite de structure est celle du format d'une `TaskRef` : 14 bits
d'emplacement, soit 16 384 graphes vivants à la fois : 8 192 pistes qui ne prédisent pas (deux
graphes chacune), 5 461 pistes qui prédisent (trois graphes chacune, §3.22), un mélange entre les
deux sinon (corrigé le 2026-11-19).

